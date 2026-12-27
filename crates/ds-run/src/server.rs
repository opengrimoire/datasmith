//! Saves the tables in a schema of a Postgres server, in one transaction.

use crate::RunError;
use crate::compare::Accepted;
use crate::destination::{asks_to_replace, structure};
use crate::inside::{Kept, Open, Plans, Put, Tables, fill_some};
use crate::loads::{Loads, Numbering};
use crate::save::{Book, Decision, RowWriter, Target, fill};
use crate::site::{Before, Reach, Site};
use ds_engine::Work;
use ds_output::OutputError;
use ds_output::compared::{Compared, Difference};
use ds_output::table::Table;
use ds_postgres::{Aim, Finished, Inside, PostgresError, Staging, TableWriter};
use ds_project::runs::Record;
use ds_recipe::ids::TableId;
use ds_recipe::recipe::{Blanks, Recipe};
use std::collections::BTreeMap;

impl RowWriter for TableWriter<'_> {
    fn row(&mut self, cells: &[Option<&str>], unsaid: Option<&str>) -> Result<(), RunError> {
        Ok(self.row(cells, unsaid)?)
    }

    fn numbered(&mut self, number: i64, cells: &[Option<&str>]) -> Result<(), RunError> {
        Ok(self.numbered(number, cells, None)?)
    }

    fn finish(self) -> Result<u64, RunError> {
        Ok(self.finish()?)
    }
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

    // The session itself looks if the work must stop.
    fn update(&mut self, _: &Work, table: usize, blanks: Blanks) -> Result<u64, RunError> {
        Ok(self.update(table, blanks)?)
    }

    fn insert(&mut self, _: &Work, table: usize) -> Result<u64, RunError> {
        Ok(self.insert(table)?)
    }

    fn order(&self, _: usize) -> Vec<usize> {
        self.order()
    }
}

/// Sends the rows of all tables to the server, where only this run sees them. A text with a zero byte is a question,
/// because Postgres has no such text.
fn stage(
    mut staging: Staging,
    described: &[Table],
    mut fill: impl FnMut(&Table, TableWriter<'_>) -> Result<(), RunError>,
) -> Result<Result<Staging, Decision>, RunError> {
    for table in described {
        let written = match staging.table(table) {
            Ok(rows) => fill(table, rows),
            Err(error) => Err(error.into()),
        };
        match written {
            Ok(()) => {}
            Err(RunError::Server(PostgresError::Zero(column))) => {
                return Ok(Err(Decision::ZeroByte {
                    table: table.id,
                    column,
                }));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Ok(staging))
}

/// Makes the tables of the server equal to the finished ones. Rows that are equal stay as they are, because tables of
/// others can refer to them. `None` says that the server has them now.
pub(crate) fn replace(
    work: &Work,
    (described, finished): Tables<'_>,
    (loads, mut numbering): (Loads<'_>, BTreeMap<TableId, Numbering>),
    reach: &Reach,
    (last, target): (Option<&Record>, Target<'_>),
    book: &mut Book<'_>,
) -> Result<Option<Decision>, RunError> {
    let staging = reach.before()?.stage(Aim::All)?;
    let staged = stage(staging, described, |table, rows| {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        fill(work, ready, numbering.get_mut(&table.id), rows)
    })?;
    let staging = match staged {
        Ok(staging) => staging,
        Err(decision) => return Ok(Some(decision)),
    };
    drop(numbering);
    loads.close()?;
    let mut inside = staging.lock()?;
    if let Some(mark) = inside.mark()
        && let Some(decision) = asks_to_replace(mark, last, (Site::Server(reach), target))?
    {
        inside.leave();
        return Ok(Some(decision));
    }
    if let Some(decision) = make_room(&mut inside)? {
        inside.leave();
        return Ok(Some(decision));
    }
    let order = inside.order();
    let mut removed = vec![0; described.len()];
    let rows = |place: usize| {
        let table = described.get(place).ok_or(RunError::Unknown)?;
        let table = finished.get(&table.id).ok_or(RunError::Unknown)?;
        Ok::<_, RunError>(table.count.rows)
    };
    for place in &order {
        let compared = inside.compare(*place)?;
        if compared.changed > 0 && inside.update(*place, Blanks::Empty)? != compared.changed {
            return Err(RunError::Unknown);
        }
        if inside.insert(*place)? != compared.new {
            return Err(RunError::Unknown);
        }
        let now = compared.before.checked_add(compared.new);
        let gone = now.and_then(|now| now.checked_sub(rows(*place).ok()?));
        *removed.get_mut(*place).ok_or(RunError::Unknown)? = gone.ok_or(RunError::Unknown)?;
    }
    // A row goes after the ones that refer to it.
    for place in order.iter().rev() {
        let gone = removed.get(*place).copied().unwrap_or_default();
        if gone > 0 && inside.remove(*place)? != gone {
            return Err(RunError::Unknown);
        }
    }
    let after = (0..described.len())
        .map(rows)
        .collect::<Result<Vec<_>, _>>()?;
    book.record.structure = structure(described, Site::Server(reach));
    commit(work, inside.finish(&after)?, reach, book)?;
    Ok(None)
}

/// Makes the tables again when the ones of the server are others, and asks when something of other people is in the
/// way of the change.
fn make_room(inside: &mut Inside) -> Result<Option<Decision>, RunError> {
    if inside.fits() {
        let blocked = inside.blocked()?.into_iter().next();
        return Ok(blocked.map(|blocked| Decision::RowsInUse {
            name: blocked.table,
            rows: blocked.rows,
        }));
    }
    if let Some(name) = inside.taken()? {
        return Ok(Some(Decision::NameTaken { name }));
    }
    let things = inside.others()?;
    if !things.is_empty() {
        return Ok(Some(Decision::InTheWay {
            things: things.into(),
        }));
    }
    inside.make_again()?;
    Ok(None)
}

/// Puts the rows of the finished tables into the ones of the server, all of them or none. `content` is a hash of what
/// the run would save, so an answer is only good for it.
pub(crate) fn put(
    work: &Work,
    recipe: &Recipe,
    (tables, loads): (Tables<'_>, Loads<'_>),
    (reach, Kept { last, known, .. }): (&Reach, Kept<'_>),
    (accepted, content): (&Accepted, &str),
    book: &mut Book<'_>,
) -> Result<Put, RunError> {
    let (described, finished) = tables;
    let mut before = Before::Server(Box::new(reach.before()?));
    let choices = match loads.choose(&mut before, described, known, accepted)? {
        Ok(choices) => choices,
        Err(decision) => return Ok(Put::Waits(decision)),
    };
    let Before::Server(before) = before else {
        return Err(RunError::Unknown);
    };
    let staged = stage(before.stage(Aim::More)?, described, |table, rows| {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        fill_some(work, ready, choices.get(&table.id), rows)
    })?;
    let staging = match staged {
        Ok(staging) => staging,
        Err(decision) => return Ok(Put::Waits(decision)),
    };
    let mut inside = staging.lock()?;
    if !inside.fits() {
        return Err(PostgresError::Changed.into());
    }
    let mark = inside.mark().unwrap_or_default().to_owned();
    let plans = match Plans::new(&mut inside, tables, &choices, recipe)? {
        Ok(plans) => plans,
        Err(decision) => return Ok(Put::Waits(decision)),
    };
    let seen = format!("{content} {mark}");
    if last.mark.as_ref() != Some(&mark)
        && let Some(decision) = plans.overwrites(accepted, seen)
    {
        inside.leave();
        return Ok(Put::Waits(decision));
    }
    plans.note(&mut book.record)?;
    book.record.loaded = loads.after(known, &choices)?;
    loads.close()?;
    if !plans.has_changes() {
        // The files count as loaded now, also when a person left out all their rows.
        book.record.number = known.map(|known| known.number);
        inside.leave();
        return Ok(Put::Nothing);
    }
    let after = plans.write(work, &mut inside)?;
    book.record.structure = structure(described, Site::Server(reach));
    commit(work, inside.finish(&after)?, reach, book)?;
    Ok(Put::Saved)
}

/// Makes the change final. When the connection ends in this moment, it connects again and looks which of both
/// happened.
fn commit(
    work: &Work,
    finished: Finished,
    reach: &Reach,
    book: &mut Book<'_>,
) -> Result<(), RunError> {
    let number = finished.number();
    // After a crash, a server with this number has the rows, and one without it does not.
    book.record.number = Some(number);
    book.record.mark = Some(finished.mark().to_owned());
    book.write()?;
    let error = if let Err(error) = work.check() {
        finished.leave();
        error.into()
    } else {
        match finished.commit() {
            Ok(()) => return Ok(()),
            Err(error @ (PostgresError::Lost | PostgresError::Stopped)) => {
                match reach.was_saved(number) {
                    Ok(true) => return Ok(()),
                    Ok(false) => error.into(),
                    // The number stays in the record, so the next run can look.
                    Err(_) => return Err(RunError::Unsure),
                }
            }
            Err(error) => error.into(),
        }
    };
    book.record.number = None;
    book.record.mark = None;
    Err(error)
}

/// A server that nobody can ask now keeps the record of the run open for the next one.
pub(crate) fn has_result(record: &Record, site: Option<Site<'_>>) -> Result<bool, RunError> {
    match (site, record.number) {
        (Some(site @ Site::Server(reach)), Some(number)) if site.is(&record.destination) => {
            Ok(reach.was_saved(number)?)
        }
        (_, None) => Ok(false),
        _ => Err(OutputError::Denied.into()),
    }
}
