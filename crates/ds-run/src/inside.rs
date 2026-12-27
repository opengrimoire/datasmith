//! Saves the tables in a database that keeps its rows: it adds the new ones, and changes others when a person wants it.

use crate::RunError;
use crate::compare::Accepted;
use crate::destination::structure;
use crate::save::{Book, Decision, Finished};
use ds_engine::Work;
use ds_engine::export::marked;
use ds_output::OutputError;
use ds_output::sqlite::{Compared, Found, Inside, Mark, Staging, look, sign};
use ds_output::table::Table;
use ds_project::runs::{Changed, Record};
use ds_recipe::ids::TableId;
use ds_recipe::recipe::{Blanks, Destination, Existing, Others, Recipe, Way};
use std::collections::BTreeMap;
use std::path::Path;

/// The file where the rows wait. The working data of a project belongs to one program at a time.
const STAGED: &str = "staged.sqlite";

/// A database that a run left at its place, and that is still there.
#[derive(Clone, Copy)]
pub(crate) struct Kept<'a> {
    pub(crate) place: &'a Path,
    pub(crate) last: &'a Record,
}

/// How the recipe saves.
pub(crate) fn way(recipe: &Recipe) -> Way {
    recipe
        .destination
        .map_or_else(Way::default, |Destination::Sqlite { way }| way)
}

/// What is at a place that keeps its rows. The mark is `None` when a program has the database open: nobody can say then
/// if somebody changed it, but it is still the one of this program.
pub(crate) fn see(place: &Path) -> Result<Option<Option<Mark>>, OutputError> {
    match look(place) {
        Ok(Found::Nothing) => Ok(None),
        Ok(Found::Database(mark)) => Ok(Some(Some(mark))),
        Err(OutputError::InUse) => match sign(place)? {
            Some(sign) if sign.is_ours => Ok(Some(None)),
            _ => Err(OutputError::InUse),
        },
        Err(error) => Err(error),
    }
}

/// What a run changes in one table.
struct Plan {
    compared: Compared,
    /// What a blank cell does, when rows of the database get the values of the files.
    updates: Option<Blanks>,
}

impl Plan {
    /// Rows of the database that change.
    const fn updated(&self) -> u64 {
        match self.updates {
            None => 0,
            Some(Blanks::Keep) => self.compared.others,
            Some(Blanks::Empty) => self.compared.changed,
        }
    }

    fn changed(&self) -> Result<Changed, RunError> {
        let Compared {
            before,
            rows,
            new,
            changed,
            blanks,
            unsaid,
            ..
        } = self.compared;
        let updated = self.updated();
        let there = new
            .checked_add(updated)
            .and_then(|written| rows.checked_sub(written));
        Ok(Changed {
            inserted: new,
            updated,
            there: there.ok_or(RunError::Unknown)?,
            kept: match self.updates {
                None => changed,
                Some(Blanks::Keep) => blanks,
                Some(Blanks::Empty) => 0,
            },
            unsaid,
            total: before.checked_add(new).ok_or(RunError::Unknown)?,
        })
    }
}

/// How a run in a database that keeps its rows ended.
pub(crate) enum Put {
    /// The rows are there.
    Saved,
    /// The database had all of them, and did not change.
    Nothing,
    /// It waits for an answer, and the database did not change.
    Waits(Decision),
}

/// Puts the rows of the finished tables into the database, all of them or none. `content` is a hash of what the run
/// would save, so an answer is only good for it.
pub(crate) fn put(
    work: &Work,
    recipe: &Recipe,
    (described, finished): (&[Table], &BTreeMap<TableId, Finished>),
    Kept { place, last }: Kept<'_>,
    (accepted, content): (&Accepted, &str),
    book: &mut Book<'_>,
) -> Result<Put, RunError> {
    let staged = stage(work, described, finished)?;
    // The mark is only good while nothing is open, so this is the last moment to look.
    let mark = see(place)?.ok_or(OutputError::Changed)?;
    let is_known = mark.is_some() && mark.as_ref().map(Mark::as_str) == last.mark.as_deref();
    let mut inside = staged.begin(place)?;
    let seen = format!("{content} {}", mark.as_ref().map_or("", Mark::as_str));
    let mut plans = Vec::with_capacity(described.len());
    for (index, table) in described.iter().enumerate() {
        let compared = inside.compare(index)?;
        let mut tables = recipe.tables.iter();
        let own = tables.find(|own| own.id == table.id);
        let existing = own.ok_or(RunError::Unknown)?.existing;
        match plan(table.id, compared, way(recipe), existing) {
            Ok(plan) => plans.push((table.id, plan)),
            Err(decision) => return Ok(Put::Waits(decision)),
        }
    }
    let overwrites = plans.iter().find(|(_, plan)| plan.updated() > 0);
    if let Some((table, plan)) = overwrites.filter(|_| !is_known) {
        let decision = accepted.open(Decision::Overwrites {
            table: *table,
            rows: plan.updated(),
            hash: seen,
        });
        if let Some(decision) = decision {
            return Ok(Put::Waits(decision));
        }
    }
    let is_new = |(_, plan): &(TableId, Plan)| plan.compared.new > 0 || plan.updated() > 0;
    let changes = plans.iter().any(is_new);
    for (id, plan) in &plans {
        let mut records = book.record.tables.iter_mut();
        if let Some(record) = records.find(|record| record.table == *id) {
            record.changed = Some(plan.changed()?);
        }
    }
    if !changes {
        return Ok(Put::Nothing);
    }
    let after = write(work, &mut inside, &plans)?;
    book.record.structure = structure(described);
    // After a crash, a database with this number has the rows, and one without it does not.
    book.record.number = Some(inside.number());
    book.write()?;
    // After this moment the rows are there, so nothing can stop or fail anymore.
    work.check()?;
    inside.commit(&after)?;
    // Without a mark, the next run cannot say if somebody changed the database, and asks when it matters.
    book.record.mark = match look(place) {
        Ok(Found::Database(mark)) => Some(mark.as_str().to_owned()),
        _ => None,
    };
    Ok(Put::Saved)
}

/// Takes the rows out of the working data, so the database of the person is only locked for a short time.
fn stage(
    work: &Work,
    described: &[Table],
    finished: &BTreeMap<TableId, Finished>,
) -> Result<ds_output::sqlite::Staged, RunError> {
    let mut staging = Staging::new(&work.folder().join(STAGED))?;
    for table in described {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        let mut rows = staging.table(table)?;
        marked::<RunError>(work, &ready.name, &ready.kinds, |cells, unsaid| {
            Ok(rows.row(cells, unsaid)?)
        })?;
        if rows.finish()? != ready.count.rows {
            return Err(RunError::Unknown);
        }
    }
    Ok(staging.finish()?)
}

/// Decides what happens with a table, or asks.
fn plan(
    table: TableId,
    compared: Compared,
    way: Way,
    existing: Existing,
) -> Result<Plan, Decision> {
    let others = match way {
        Way::Update => Some(Others::Update),
        Way::Add | Way::Replace => existing.others,
    };
    let updates = match others {
        None if compared.changed > 0 => {
            return Err(Decision::OtherValues {
                table,
                rows: compared.changed,
            });
        }
        None | Some(Others::Keep) => None,
        Some(Others::Update) if compared.blanks > 0 && existing.blanks.is_none() => {
            return Err(Decision::BlankValues {
                table,
                rows: compared.blanks,
            });
        }
        // Without a blank cell, both answers do the same.
        Some(Others::Update) => Some(existing.blanks.unwrap_or(Blanks::Keep)),
    };
    Ok(Plan { compared, updates })
}

/// Changes the tables, and gives the rows that each one must have then.
fn write(
    work: &Work,
    inside: &mut Inside,
    plans: &[(TableId, Plan)],
) -> Result<Vec<u64>, RunError> {
    let mut after = Vec::with_capacity(plans.len());
    for (index, (_, plan)) in plans.iter().enumerate() {
        let mut updated = 0;
        if let Some(blanks) = plan.updates.filter(|_| plan.updated() > 0) {
            updated = inside.update::<RunError>(index, blanks, || Ok(work.check()?))?;
        }
        let inserted = inside.insert::<RunError>(index, || Ok(work.check()?))?;
        let changed = plan.changed()?;
        if updated != changed.updated || inserted != changed.inserted {
            return Err(RunError::Unknown);
        }
        after.push(changed.total);
    }
    Ok(after)
}
