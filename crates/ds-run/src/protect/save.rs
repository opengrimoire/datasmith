//! Writes a protected copy to its destination. The tables of the project are read and prepared as in every other run, so
//! the same questions stop it, but it learns nothing about the files.

use super::about::guesses;
use super::measure::{Block, is_worse};
use super::plan::{CopiedKey, Plan};
use super::report::{self, Facts};
use super::{Finished, Made, still, try_copy};
use crate::again::beside_others;
use crate::destination::{asks_to_replace, last_saved, structure};
use crate::loads::Loads;
use crate::prepare::{Context, Snapshot};
use crate::run::{Run, State};
use crate::save::{self, Book, Decision, Depth, Target, cause, is_source, tidy_with};
use crate::shares::Measured;
use crate::site::{Reach, Site};
use crate::tables::Count;
use crate::{RunError, server, written};
use ds_engine::Work;
use ds_engine::copied::in_order;
use ds_engine::facts::digits;
use ds_engine::risk::{Risk, Use};
use ds_engine::rows::keep_finished;
use ds_output::OutputError;
use ds_output::dictionary::Dictionary;
use ds_output::sqlite::{Found, Writer, resolve, unfinished};
use ds_output::table::{Table, tables};
use ds_project::runs::{self, Cause, Outcome, Record, TableCount};
use ds_protect::key::Key;
use ds_recipe::about::About;
use ds_recipe::check::{Column, ColumnType, States};
use ds_recipe::copies::ProtectedCopy;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::place::Place;
use ds_recipe::recipe::{self, Input, Recipe, Way};
use jiff::Timestamp;
use std::collections::BTreeMap;

/// How the writing of a copy ended.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// The destination has the copy.
    Saved {
        /// The rows of each table.
        tables: Vec<(TableId, u64)>,
        /// What can still be learned from it.
        risk: Box<Risk>,
    },
    /// The tables of the project need an answer first. The destination did not change.
    Waits(Decision),
    /// The copy must not be written like this. The destination did not change.
    Refused(Refusal),
}

/// Why a copy is not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Something in it must change first.
    Blocks(Vec<Block>),
    /// Nobody accepted what can still be learned from it.
    NotAccepted,
    /// More can be learned from it than what a person accepted.
    Worse(Box<Risk>),
    /// The place has the original, or another copy.
    Original,
    /// The database also has tables of others.
    Shared,
}

/// Reads the files again, makes the copy, measures it and writes it, with its dictionary and its report. The old copy
/// stays when something stops it. `copies` is the number of copies that were written with the same key before.
///
/// # Errors
///
/// When something is wrong or a person stopped it. The destination did not change then.
pub fn save(
    run: &Run,
    work: &Work,
    (snapshot, context): (&Snapshot, Context),
    (copy, key, copies): (&ProtectedCopy, &Key, u64),
    target: Target<'_>,
) -> Result<End, RunError> {
    run.read_servers_again();
    let (path, reach);
    let (site, place) = match target.place {
        Place::File(place) => {
            let real = resolve(place);
            path = real.clone().unwrap_or_else(|_| place.clone());
            (real.map(|_| Site::File(&path)), path.clone().into())
        }
        Place::Server(server) => {
            let owner = copy.id.to_string();
            reach = Reach::new(server, target.password, owner, Some(work));
            (Ok(Site::Server(&reach)), target.place.clone())
        }
    };
    tidy_with(target.runs, site.ok())?;
    let record = Record::new(Timestamp::now(), place);
    let mut book = Book::start(target.runs, record)?;
    let result = site.map_err(RunError::from).and_then(|site| {
        let project = (snapshot, context);
        let copy = (copy, key, copies);
        let book = (&mut book, Depth::Save);
        job(run, work, project, copy, (site, target), book)
    });
    let (outcome, cause) = match &result {
        Ok(End::Saved { .. }) => (Outcome::Saved, None),
        Ok(End::Waits(decision)) => (Outcome::NeedsDecision, Some(decision.cause())),
        Ok(End::Refused(_)) => (Outcome::NeedsDecision, Some(Cause::Protection)),
        Err(error) if error.is_stopped() => (Outcome::Cancelled, None),
        Err(error) => (Outcome::Failed, Some(cause(*error))),
    };
    if outcome == Outcome::NeedsDecision {
        run.wait();
    }
    book.end(outcome, cause);
    result
}

/// Reads the files, makes the copy and measures it as [`save`] does, and stops before the destination changes. It
/// writes no record. [`End::Saved`] means here that the copy can be written.
///
/// # Errors
///
/// When something is wrong or a person stopped it.
pub fn check(
    run: &Run,
    work: &Work,
    (snapshot, context): (&Snapshot, Context),
    (copy, key): (&ProtectedCopy, &Key),
    target: Target<'_>,
) -> Result<End, RunError> {
    run.read_servers_again();
    let (path, reach);
    let (site, place) = match target.place {
        Place::File(place) => {
            path = resolve(place)?;
            (Site::File(&path), path.clone().into())
        }
        Place::Server(server) => {
            let owner = copy.id.to_string();
            reach = Reach::new(server, target.password, owner, Some(work));
            (Site::Server(&reach), target.place.clone())
        }
    };
    let mut book = Book::quiet(target.runs, Record::new(Timestamp::now(), place));
    let project = (snapshot, context);
    let book = (&mut book, Depth::Check);
    job(run, work, project, (copy, key, 0), (site, target), book)
}

fn job(
    run: &Run,
    work: &Work,
    (snapshot, context): (&Snapshot, Context),
    (copy, key, copies): (&ProtectedCopy, &Key, u64),
    (site, target): (Site<'_>, Target<'_>),
    (book, depth): (&mut Book<'_>, Depth),
) -> Result<End, RunError> {
    let on_server = matches!(copy.destination, recipe::Destination::Postgres { .. });
    if site.file().is_none() != on_server {
        return Err(RunError::Unknown);
    }
    // The measurement looks at the name of this place too.
    if snapshot.private.copies.get(&copy.id) != Some(target.place) {
        return Err(RunError::Unknown);
    }
    let Some(accepted) = &copy.accepted else {
        return Ok(End::Refused(Refusal::NotAccepted));
    };
    if is_taken(snapshot, copy, site) {
        return Ok(End::Refused(Refusal::Original));
    }
    // Only a database can have tables of others. A folder or a workbook of others is found before the writing.
    if let Site::File(place) = site
        && files(copy, site).is_none()
        && beside_others(target.runs, place)?.is_some()
    {
        return Ok(End::Refused(Refusal::Shared));
    }
    let read = save::read(run, work, snapshot, context, (target.accepted, false))?;
    let read = match read {
        Ok(read) => read,
        Err(decision) => return Ok(End::Waits(decision)),
    };
    let mut areas = read.areas();
    let accepts = (target.accepted, &mut *book);
    let of_files = (&mut areas, read.files());
    let prepared = save::prepare(run, work, (snapshot, context), of_files, accepts)?;
    let finished = match prepared {
        Ok((finished, _)) => finished,
        Err(decision) => return Ok(End::Waits(decision)),
    };
    let finished = finished.into_iter();
    let finished = Finished(
        finished
            .map(|(id, table)| (id, (table.name, table.count.rows)))
            .collect(),
    );
    // The record is about the copy, and not about the tables that it comes from.
    book.record.tables.clear();
    let names = finished.names().map(str::to_owned);
    let names: Vec<String> = names.chain(areas.made()).collect();
    keep_finished(work, &names)?;
    run.go(State::Checking);
    let originals = finished.originals();
    let guesses = guesses(work, snapshot, &originals)?;
    let made = try_copy(work, snapshot, (copy, key), &originals, &guesses)?;
    let result = if !made.remains.blocks.is_empty() {
        Ok(End::Refused(Refusal::Blocks(made.remains.blocks.clone())))
    } else if is_worse(&made.remains, accepted) {
        let risk = Box::new(made.remains.risk.clone());
        Ok(End::Refused(Refusal::Worse(risk)))
    } else {
        still(work, snapshot, &made, &originals, &guesses).and_then(|used| {
            if depth == Depth::Check {
                let tables = made.tables.iter();
                return Ok(End::Saved {
                    tables: tables.map(|(id, table)| (*id, table.rows)).collect(),
                    risk: Box::new(made.remains.risk.clone()),
                });
            }
            let made = (&made, &used, copies);
            write(run, work, (snapshot, copy), made, (site, target), book)
        })
    };
    let removed = made.remove(work);
    // After the writing the copy is there, so a problem with the working data is not one of the run. The next one
    // removes the tables.
    if !matches!(result, Ok(End::Saved { .. })) {
        removed?;
    }
    result
}

/// True when the place belongs to the project, to one of its sources or to another copy.
fn is_taken(snapshot: &Snapshot, copy: &ProtectedCopy, site: Site<'_>) -> bool {
    let private = &snapshot.private;
    let copies = private.copies.iter().filter(|(id, _)| **id != copy.id);
    let sources = private.places.values();
    let mut places = private
        .destination
        .iter()
        .chain(copies.map(|(_, place)| place));
    match site {
        Site::File(own) => {
            let same = |place: &Place| {
                let place = place.file();
                place.is_some_and(|place| resolve(place).is_ok_and(|place| place == own))
            };
            let has_files = matches!(copy.destination, recipe::Destination::Files { .. });
            places.any(same)
                || is_source(snapshot, own)
                || (has_files && written::has_source(snapshot, own))
        }
        Site::Server(reach) => places
            .chain(sources)
            .any(|place| matches!(place, Place::Server(server) if reach.is_at(server))),
    }
}

fn write(
    run: &Run,
    work: &Work,
    (snapshot, copy): (&Snapshot, &ProtectedCopy),
    (made, used, copies): (&Made, &Use, u64),
    (site, target): (Site<'_>, Target<'_>),
    book: &mut Book<'_>,
) -> Result<End, RunError> {
    let form = Form::new(snapshot, copy, &made.plan)?;
    let mut finished = BTreeMap::new();
    let mut lengths = BTreeMap::new();
    for table in &made.plan.tables {
        let copied = made.tables.get(&table.id).ok_or(RunError::Unknown)?;
        let name = in_order(work, &copied.name, table.columns.len(), copied.rows)?;
        let kinds: Vec<_> = table.columns.iter().map(|column| column.kind).collect();
        let is_number =
            |kind: &ColumnType| matches!(kind, ColumnType::Integer | ColumnType::Decimal { .. });
        let numbers = kinds.iter().enumerate();
        let numbers = numbers.filter(|(_, kind)| is_number(kind));
        let places: Vec<usize> = numbers.map(|(place, _)| place).collect();
        let longest = digits(work, &name, &places)?;
        let mut digits = vec![0; kinds.len()];
        for (place, longest) in places.into_iter().zip(longest) {
            digits[place] = longest;
        }
        lengths.insert(table.id, digits.clone());
        let ready = save::Finished {
            name,
            kinds,
            digits,
            count: Count {
                read: copied.rows,
                saved: copied.rows,
                rows: copied.rows,
                ..Count::default()
            },
            stages: Vec::new(),
            measured: Measured::default(),
        };
        finished.insert(table.id, ready);
    }
    let described = form.tables(&lengths);
    if described.len() != finished.len() {
        return Err(RunError::Unknown);
    }
    book.record.tables = described
        .iter()
        .filter_map(|table| {
            let rows = finished.get(&table.id)?.count.rows;
            Some(count(table, rows))
        })
        .collect();
    let end = || End::Saved {
        tables: finished
            .iter()
            .map(|(id, table)| (*id, table.count.rows))
            .collect(),
        risk: Box::new(made.remains.risk.clone()),
    };
    let tables = (&*described, &finished);
    let last = last_saved(target.runs, site)?;
    let known = (last.as_ref(), target);
    let waits = if let Some((format, place)) = files(copy, site) {
        let place = (place, format);
        if let Err(decision) = written::before(&described, place, target)? {
            return Ok(End::Waits(decision));
        }
        written::write((run, work), place, tables, known, book, || ())?.err()
    } else {
        run.go(State::Saving);
        let loads = Loads::without_files(work);
        let mut numbering = loads.number(site, tables, (None, None))?;
        match site {
            Site::Server(reach) => {
                server::replace(work, tables, (loads, numbering), reach, known, book)?
            }
            Site::File(place) => {
                if let Some(there) = site.there(Way::Replace)? {
                    let mark = there.mark.as_deref().ok_or(OutputError::InUse)?;
                    if let Some(decision) = asks_to_replace(mark, last.as_ref(), (site, target))? {
                        return Ok(End::Waits(decision));
                    }
                }
                let temporary = unfinished(place)?;
                book.record.temporary = Some(temporary.clone());
                book.write()?;
                let mut writer = Writer::new(place, &temporary)?;
                if let Found::Database(mark) = writer.before()
                    && let Some(decision) =
                        asks_to_replace(mark.as_str(), last.as_ref(), (site, target))?
                {
                    return Ok(End::Waits(decision));
                }
                save::write(work, tables, &mut numbering, &mut writer)?;
                drop(numbering);
                loads.close()?;
                let ready = writer.finish()?;
                book.record.structure = structure(&described, site);
                book.record.number = ready.mark().number();
                book.record.mark = Some(ready.mark().as_str().to_owned());
                book.write()?;
                work.check()?;
                ready.replace()?;
                None
            }
        }
    };
    if let Some(decision) = waits {
        return Ok(End::Waits(decision));
    }
    book.record.dictionary = Some(form.write(&described, made, &book.record, target));
    let facts = Facts {
        made,
        used,
        described: &described,
        copies,
    };
    let page = facts.report(snapshot, copy);
    book.record.report = Some(report::place(&book.record, target, &page));
    Ok(end())
}

fn files<'a>(
    copy: &ProtectedCopy,
    site: Site<'a>,
) -> Option<(recipe::FilesFormat, &'a std::path::Path)> {
    let recipe::Destination::Files { format } = copy.destination else {
        return None;
    };
    Some((format, site.file()?))
}

fn count(table: &Table, rows: u64) -> TableCount {
    TableCount {
        table: table.id,
        name: table.title.clone(),
        read: rows,
        saved: rows,
        joined: 0,
        set_aside: 0,
        removed: 0,
        rows,
        added: 0,
        changed: None,
        new_numbers: false,
        guarded: 0,
        as_text: Vec::new(),
    }
}

/// The tables of a copy as a recipe of their own. It has no source, step or note, so nothing that describes the copy can
/// say where it comes from.
struct Form {
    recipe: Recipe,
    states: BTreeMap<TableId, States>,
}

impl Form {
    fn new(snapshot: &Snapshot, copy: &ProtectedCopy, plan: &Plan) -> Result<Self, RunError> {
        let original = snapshot.checked.usable(&snapshot.recipe);
        let mut recipe = Recipe::new(original.id, copy.name.clone());
        let mut states = BTreeMap::new();
        for table in &plan.tables {
            let own = original.tables.iter().find(|own| own.id == table.id);
            let own = own.ok_or(RunError::Unknown)?;
            let known = snapshot.checked.tables.get(&table.id);
            let known = known.ok_or(RunError::Unknown)?;
            let last: Option<Vec<Column>> = table
                .columns
                .iter()
                .map(|column| {
                    let known = known.last.get(column.place)?;
                    Some(Column {
                        kind: column.kind,
                        ..known.clone()
                    })
                })
                .collect();
            let last = last.ok_or(RunError::Unknown)?;
            let is_there = |id: &ColumnId| last.iter().any(|column| column.id == *id);
            let key = match &table.key {
                CopiedKey::None => None,
                CopiedKey::Generated | CopiedKey::Columns(_) => own.key.clone(),
            };
            recipe.tables.push(recipe::Table {
                id: own.id,
                name: own.name.clone(),
                input: Input::Areas {
                    areas: Vec::new(),
                    columns: Vec::new(),
                },
                steps: Vec::new(),
                key,
                required: own.required.iter().copied().filter(is_there).collect(),
                notes: Vec::new(),
                refused: Vec::new(),
                existing: own.existing,
                about: About::default(),
            });
            let relations = original.relations.iter();
            let relations = relations.filter(|relation| table.relations.contains(&relation.id));
            recipe.relations.extend(relations.cloned());
            states.insert(
                table.id,
                States {
                    last,
                    ..States::default()
                },
            );
        }
        Ok(Self { recipe, states })
    }

    fn tables(&self, digits: &BTreeMap<TableId, Vec<u8>>) -> Vec<Table> {
        tables(
            &self.recipe,
            |id| self.states.get(&id),
            |id, place| {
                let digits = digits.get(&id).and_then(|digits| digits.get(place));
                digits.copied().unwrap_or(u8::MAX)
            },
        )
    }

    /// Writes the dictionary of the copy. The copy is there already, so a problem here is not one of the run.
    fn write(
        &self,
        described: &[Table],
        made: &Made,
        saved: &Record,
        target: Target<'_>,
    ) -> runs::Dictionary {
        let changed = |table, column| report::changed(made, table, column);
        crate::dictionary::place(saved, target, described, |written| {
            Dictionary::of_copy(&self.recipe, described, written, &changed)
        })
    }
}
