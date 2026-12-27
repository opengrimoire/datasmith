//! Saves the tables in a database that keeps its rows: it adds the new ones, and changes others when a person wants it.

use crate::RunError;
use crate::compare::Accepted;
use crate::destination::structure;
use crate::loads::{Choice, Known, Loads};
use crate::save::{Book, Decision, Finished, RowWriter};
use crate::site::{self, Site};
use ds_engine::Work;
use ds_engine::export::{marked, texts};
use ds_output::OutputError;
use ds_output::compared::{Compared, Difference};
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
    pub(crate) site: Site<'a>,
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
pub(crate) type Tables<'a> = (&'a [Table], &'a BTreeMap<TableId, Finished>);

/// The transaction of a run, where the rows of the files wait beside the tables of the database. A table is its place
/// in the list of tables.
pub(crate) trait Open {
    /// Counts what is equal and what is not.
    fn compare(&mut self, table: usize) -> Result<Compared, RunError>;

    /// Finds some cells where the files say something else.
    fn differences(
        &mut self,
        table: usize,
        only_blank: bool,
        most: u8,
    ) -> Result<Vec<Difference>, RunError>;

    /// Gives rows of the database the values of the files.
    fn update(&mut self, work: &Work, table: usize, blanks: Blanks) -> Result<u64, RunError>;

    /// Adds the rows that are not there.
    fn insert(&mut self, work: &Work, table: usize) -> Result<u64, RunError>;

    /// The order in which `tables` tables get their rows.
    fn order(&self, tables: usize) -> Vec<usize>;
}

impl Open for Inside {
    fn compare(&mut self, table: usize) -> Result<Compared, RunError> {
        Ok(self.compare(table)?)
    }

    fn differences(
        &mut self,
        table: usize,
        only_blank: bool,
        most: u8,
    ) -> Result<Vec<Difference>, RunError> {
        Ok(self.differences(table, only_blank, most)?)
    }

    fn update(&mut self, work: &Work, table: usize, blanks: Blanks) -> Result<u64, RunError> {
        self.update::<RunError>(table, blanks, || Ok(work.check()?))
    }

    fn insert(&mut self, work: &Work, table: usize) -> Result<u64, RunError> {
        self.insert::<RunError>(table, || Ok(work.check()?))
    }

    // SQLite looks at the references at the end.
    fn order(&self, tables: usize) -> Vec<usize> {
        (0..tables).collect()
    }
}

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

/// What a run changes in all tables of a database that keeps its rows.
pub(crate) struct Plans(Vec<(TableId, Plan)>);

impl Plans {
    /// Compares all tables, or finds the first question.
    pub(crate) fn new(
        open: &mut impl Open,
        (described, finished): Tables<'_>,
        choices: &BTreeMap<TableId, Choice>,
        recipe: &Recipe,
    ) -> Result<Result<Self, Decision>, RunError> {
        let mut plans = Vec::with_capacity(described.len());
        for (index, table) in described.iter().enumerate() {
            let compared = open.compare(index)?;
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
                Err(decision) => return Ok(Err(with_examples(decision, open, index)?)),
            }
        }
        Ok(Ok(Self(plans)))
    }

    /// Asks before rows change in a database that somebody changed since the last run. `seen` is a hash of both sides.
    pub(crate) fn overwrites(&self, accepted: &Accepted, seen: String) -> Option<Decision> {
        let (table, plan) = self.0.iter().find(|(_, plan)| plan.updated() > 0)?;
        accepted.open(Decision::Overwrites {
            table: *table,
            rows: plan.updated(),
            hash: seen,
        })
    }

    /// Whether the database gets another row or another value.
    pub(crate) fn has_changes(&self) -> bool {
        let is_new = |(_, plan): &(TableId, Plan)| plan.compared.new > 0 || plan.updated() > 0;
        self.0.iter().any(is_new)
    }

    /// Writes down the counts of each table.
    pub(crate) fn note(&self, record: &mut Record) -> Result<(), RunError> {
        for (id, plan) in &self.0 {
            let mut tables = record.tables.iter_mut();
            if let Some(table) = tables.find(|table| table.table == *id) {
                table.changed = Some(plan.changed()?);
            }
        }
        Ok(())
    }

    /// Changes the tables, and gives the rows that each one must have then.
    pub(crate) fn write(&self, work: &Work, open: &mut impl Open) -> Result<Vec<u64>, RunError> {
        let mut after = vec![0; self.0.len()];
        for index in open.order(self.0.len()) {
            let (_, plan) = self.0.get(index).ok_or(RunError::Unknown)?;
            let mut updated = 0;
            if let Some(blanks) = plan.updates.filter(|_| plan.updated() > 0) {
                updated = open.update(work, index, blanks)?;
            }
            let inserted = open.insert(work, index)?;
            let changed = plan.changed()?;
            if updated != changed.updated || inserted != changed.inserted {
                return Err(RunError::Unknown);
            }
            *after.get_mut(index).ok_or(RunError::Unknown)? = changed.total;
        }
        Ok(after)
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

/// Puts the rows of the finished tables into the database at `place`, all of them or none. `content` is a hash of what
/// the run would save, so an answer is only good for it.
pub(crate) fn put(
    work: &Work,
    recipe: &Recipe,
    (tables, loads): (Tables<'_>, Loads<'_>),
    (place, last, known): (&Path, &Record, Option<&Known>),
    (accepted, content): (&Accepted, &str),
    book: &mut Book<'_>,
) -> Result<Put, RunError> {
    let (described, _) = tables;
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
    let mut before = site::Before::File(Before::new(place)?);
    let staged = if let Some(staged) = early {
        staged
    } else {
        match loads.choose(&mut before, described, known, accepted)? {
            Ok(chosen) => choices = chosen,
            Err(decision) => return Ok(Put::Waits(decision)),
        }
        stage(work, tables, &choices)?
    };
    let site::Before::File(before) = before else {
        return Err(RunError::Unknown);
    };
    let mut inside = staged.begin(before)?;
    let seen = format!("{content} {}", mark.as_ref().map_or("", Mark::as_str));
    let plans = match Plans::new(&mut inside, tables, &choices, recipe)? {
        Ok(plans) => plans,
        Err(decision) => return Ok(Put::Waits(decision)),
    };
    if !is_known && let Some(decision) = plans.overwrites(accepted, seen) {
        return Ok(Put::Waits(decision));
    }
    plans.note(&mut book.record)?;
    book.record.loaded = loads.after(known, &choices)?;
    loads.close()?;
    if !plans.has_changes() {
        // The files count as loaded now, also when a person left out all their rows.
        book.record.number = known.map(|known| known.number);
        return Ok(Put::Nothing);
    }
    let after = plans.write(work, &mut inside)?;
    book.record.structure = structure(described, Site::File(place));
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
        fill_some(work, ready, choices.get(&table.id), staging.table(table)?)?;
    }
    Ok(staging.finish()?)
}

/// Writes the rows that the database can need: the chosen ones, or all of a table with its own key.
pub(crate) fn fill_some(
    work: &Work,
    ready: &Finished,
    choice: Option<&Choice>,
    mut rows: impl RowWriter,
) -> Result<(), RunError> {
    let expected = if let Some(choice) = choice {
        let mut place = 0;
        let mut number = choice.first;
        texts::<RunError>(work, &ready.name, &ready.kinds, |cells| {
            if choice.rows.has(place) {
                rows.numbered(number, cells)?;
                number += 1;
            }
            place += 1;
            Ok(())
        })?;
        choice.rows.rows()
    } else {
        marked::<RunError>(work, &ready.name, &ready.kinds, |cells, unsaid| {
            rows.row(cells, unsaid)
        })?;
        ready.count.rows
    };
    if rows.finish()? != expected {
        return Err(RunError::Unknown);
    }
    Ok(())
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
    open: &mut impl Open,
    index: usize,
) -> Result<Decision, RunError> {
    match &mut decision {
        Decision::OtherValues { examples, .. } => {
            *examples = open.differences(index, false, EXAMPLES)?;
        }
        Decision::BlankValues { examples, .. } => {
            *examples = open.differences(index, true, EXAMPLES)?;
        }
        _ => {}
    }
    Ok(decision)
}
