//! Saves the tables in a database that keeps its rows: it adds the new ones, and changes others when a person wants it.

use crate::RunError;
use crate::compare::Accepted;
use crate::destination::structure;
use crate::loads::{Choice, Known, Loads};
use crate::save::{Book, Decision, Finished};
use ds_engine::Work;
use ds_engine::export::{marked, texts};
use ds_output::OutputError;
use ds_output::compared::Compared;
use ds_output::sqlite::{Before, Found, Inside, Mark, Staging, look, sign};
use ds_output::table::Table;
use ds_project::runs::{Changed, Record};
use ds_recipe::ids::TableId;
use ds_recipe::recipe::{Blanks, Existing, Others, Recipe, Way};
use std::collections::BTreeMap;
use std::path::Path;

/// Rows that a question shows.
const EXAMPLES: u8 = 3;

/// The file where the rows wait. The working data of a project belongs to one program at a time.
pub(crate) const STAGED: &str = "staged.sqlite";

/// A database that a run left at its place, and that is still there.
#[derive(Clone, Copy)]
pub(crate) struct Kept<'a> {
    pub(crate) place: &'a Path,
    pub(crate) last: &'a Record,
    /// The files that its tables without a key have.
    pub(crate) known: Option<&'a Known>,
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

/// The tables of a run, as the database has them and as the working data has them.
type Tables<'a> = (&'a [Table], &'a BTreeMap<TableId, Finished>);

/// What a run changes in one table.
struct Plan {
    compared: Compared,
    /// Rows of the files that are not compared here, because the run knows that they are there.
    known: u64,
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
            .and_then(|written| rows.checked_sub(written))
            .and_then(|there| there.checked_add(self.known));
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
    (tables, loads): (Tables<'_>, Loads<'_>),
    Kept { place, last, known }: Kept<'_>,
    (accepted, content): (&Accepted, &str),
    book: &mut Book<'_>,
) -> Result<Put, RunError> {
    let (described, finished) = tables;
    let mut choices = BTreeMap::new();
    // Other programs can still write until the first look at the database, so it comes as late as possible.
    let early = if loads.is_empty() {
        Some(stage(work, tables, &choices)?)
    } else {
        None
    };
    // The mark is only good while nothing is open.
    let mark = see(place)?.ok_or(OutputError::Changed)?;
    let is_known = mark.is_some() && mark.as_ref().map(Mark::as_str) == last.mark.as_deref();
    let mut before = Before::new(place)?;
    let staged = if let Some(staged) = early {
        staged
    } else {
        match loads.choose(&mut before, described, known, accepted)? {
            Ok(chosen) => choices = chosen,
            Err(decision) => return Ok(Put::Waits(decision)),
        }
        stage(work, tables, &choices)?
    };
    let mut inside = staged.begin(before)?;
    let seen = format!("{content} {}", mark.as_ref().map_or("", Mark::as_str));
    let mut plans = Vec::with_capacity(described.len());
    for (index, table) in described.iter().enumerate() {
        let compared = inside.compare(index)?;
        let mut tables = recipe.tables.iter();
        let own = tables.find(|own| own.id == table.id);
        let existing = own.ok_or(RunError::Unknown)?.existing;
        match plan(table.id, compared, recipe.way(), existing) {
            Ok(mut plan) => {
                if let Some(choice) = choices.get(&table.id) {
                    let rows = finished.get(&table.id).ok_or(RunError::Unknown)?.count.rows;
                    let known = rows.checked_sub(choice.rows.rows());
                    plan.known = known.ok_or(RunError::Unknown)?;
                }
                plans.push((table.id, plan));
            }
            Err(decision) => return Ok(Put::Waits(with_examples(decision, &mut inside, index)?)),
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
    book.record.loaded = loads.after(known, &choices)?;
    loads.close()?;
    if !changes {
        // The files count as loaded now, also when a person left out all their rows.
        book.record.number = known.map(|known| known.number);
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
    (described, finished): Tables<'_>,
    choices: &BTreeMap<TableId, Choice>,
) -> Result<ds_output::sqlite::Staged, RunError> {
    let mut staging = Staging::new(&work.folder().join(STAGED))?;
    for table in described {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        let mut rows = staging.table(table)?;
        let expected = if let Some(choice) = choices.get(&table.id) {
            let mut place = 0;
            let mut number = choice.first;
            texts::<RunError>(work, &ready.name, &ready.kinds, |cells| {
                if choice.rows.has(place) {
                    rows.numbered(number, cells, None)?;
                    number += 1;
                }
                place += 1;
                Ok(())
            })?;
            choice.rows.rows()
        } else {
            marked::<RunError>(work, &ready.name, &ready.kinds, |cells, unsaid| {
                Ok(rows.row(cells, unsaid)?)
            })?;
            ready.count.rows
        };
        if rows.finish()? != expected {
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
                examples: Vec::new(),
            });
        }
        None | Some(Others::Keep) => None,
        Some(Others::Update) if compared.blanks > 0 && existing.blanks.is_none() => {
            return Err(Decision::BlankValues {
                table,
                rows: compared.blanks,
                examples: Vec::new(),
            });
        }
        // Without a blank cell, both answers do the same.
        Some(Others::Update) => Some(existing.blanks.unwrap_or(Blanks::Keep)),
    };
    Ok(Plan {
        compared,
        known: 0,
        updates,
    })
}

/// Shows a person some of the cells that a question of [`plan`] is about.
fn with_examples(
    mut decision: Decision,
    inside: &mut Inside,
    index: usize,
) -> Result<Decision, RunError> {
    match &mut decision {
        Decision::OtherValues { examples, .. } => {
            *examples = inside.differences(index, false, EXAMPLES)?;
        }
        Decision::BlankValues { examples, .. } => {
            *examples = inside.differences(index, true, EXAMPLES)?;
        }
        _ => {}
    }
    Ok(decision)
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
