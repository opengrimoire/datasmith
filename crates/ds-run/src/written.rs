//! Saves the tables as files: a workbook, or a folder with one file for each table.

use crate::RunError;
use crate::destination::last_saved;
use crate::prepare::Snapshot;
use crate::run::{Run, State};
use crate::save::{Book, Decision, Finished, Target};
use crate::site::Site;
use ds_engine::Work;
use ds_engine::export::texts;
use ds_engine::files::{extents, parquet};
use ds_output::OutputError;
use ds_output::files::{
    Extent, Found, Writer, aside, is_exact, look, misfit, put_back, remove_aside, unfit,
};
use ds_output::sqlite::{Mark, resolve, unfinished};
use ds_output::table::{Table, tables};
use ds_project::runs::{Aside, Outcome, Record};
use ds_recipe::ids::TableId;
use ds_recipe::place::Place;
use ds_recipe::recipe::FilesFormat;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// It changes when the same tables would become other files.
pub(crate) const FILES: u8 = 1;

/// True when a source is at the place, or one of both is inside the other.
pub(crate) fn has_source(snapshot: &Snapshot, place: &Path) -> bool {
    let mut places = snapshot.private.places.values().filter_map(Place::file);
    places.any(|source| {
        let source = resolve(source);
        source.is_ok_and(|source| source.starts_with(place) || place.starts_with(source))
    })
}

/// Looks at the place before the files are read. Gives the mark of what the new files replace, or a question.
pub(crate) fn before(
    snapshot: &Snapshot,
    (place, format): (&Path, FilesFormat),
    target: Target<'_>,
) -> Result<Result<Option<Mark>, Decision>, RunError> {
    if format == FilesFormat::Excel {
        let recipe = snapshot.checked.usable(&snapshot.recipe);
        let described = tables(recipe, |id| snapshot.checked.tables.get(&id), |_, _| 0);
        if let Some((table, why)) = unfit(&described) {
            return Ok(Err(Decision::NotInExcel { table, why }));
        }
    }
    let last = last_saved(target.runs, Site::File(place))?;
    let known = last.as_ref().map_or(&[][..], |last| &*last.names);
    let found = look(place, format, known)?;
    Ok(match asks(&found, last.as_ref(), target) {
        Some(decision) => Err(decision),
        None => Ok(match found {
            Found::Files(mark) => Some(mark),
            Found::Nothing | Found::Strange(_) => None,
        }),
    })
}

/// Asks before files go away that are not the result of the last run.
fn asks(found: &Found, last: Option<&Record>, target: Target<'_>) -> Option<Decision> {
    match found {
        Found::Nothing => None,
        Found::Strange(name) => Some(Decision::StrangeFile { name: name.clone() }),
        Found::Files(mark) => {
            let mark = mark.as_str();
            let is_known = last.is_some_and(|last| last.mark.as_deref() == Some(mark));
            let is_accepted = target.accepted.database.as_deref() == Some(mark);
            (!is_known && !is_accepted).then(|| Decision::Destination {
                mark: mark.to_owned(),
                changed: last.is_some(),
                others_stay: false,
            })
        }
    }
}

/// Writes all tables, and gives the new files their place. `learn` runs before that, because nothing can fail after.
/// Gives a question when the files cannot have the tables.
pub(crate) fn write<T>(
    (run, work): (&Run, &Work),
    (place, format): (&Path, FilesFormat),
    (described, finished): (&[Table], &BTreeMap<TableId, Finished>),
    (last, target): (Option<&Record>, Target<'_>),
    book: &mut Book<'_>,
    learn: impl FnOnce() -> T,
) -> Result<Result<T, Decision>, RunError> {
    let mut as_text = BTreeMap::new();
    if format == FilesFormat::Excel {
        for table in described {
            let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
            match for_excel(work, table, ready)? {
                Ok(columns) => as_text.insert(table.id, columns),
                Err(decision) => return Ok(Err(decision)),
            };
        }
    }
    run.go(State::Saving);
    // The names are in the record before the files are there, so a crash cannot leave files that nobody knows.
    let temporary = unfinished(place)?;
    let known = last.map_or(&[][..], |last| &*last.names);
    let old = aside(place)?;
    book.record.files = Some(format);
    book.record.temporary = Some(temporary.clone());
    book.record.aside = format.is_folder().then(|| Aside {
        place: old.clone(),
        names: known.to_vec(),
    });
    book.write()?;
    let mut writer = Writer::new((place, format), &temporary, known, work.folder())?;
    if let Some(decision) = asks(writer.before(), last, target) {
        return Ok(Err(decision));
    }
    let is_again = *writer.before() != Found::Nothing;
    for table in described {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        let columns = as_text.remove(&table.id).unwrap_or_default();
        let guarded = fill(work, (table, ready), &columns, (&mut writer, format))?;
        let mut counts = book.record.tables.iter_mut();
        let count = counts.find(|count| count.table == table.id);
        let count = count.ok_or(RunError::Unknown)?;
        count.guarded = guarded;
        count.new_numbers = is_again && table.generated.is_some();
        let names = columns.iter().filter_map(|place| table.columns.get(*place));
        count.as_text = names.map(|column| column.title.clone()).collect();
    }
    book.record.names = writer.names().to_vec();
    let ready = writer.finish()?;
    book.record.mark = Some(ready.mark().as_str().to_owned());
    book.write()?;
    let learned = learn();
    // After this moment the new files are there, so nothing can stop or fail anymore.
    work.check()?;
    ready.replace(&old)?;
    Ok(Ok(learned))
}

/// Finds the columns whose values a workbook would change, or says why it cannot have the table.
fn for_excel(
    work: &Work,
    table: &Table,
    ready: &Finished,
) -> Result<Result<Vec<usize>, Decision>, RunError> {
    let found = extents(work, &ready.name, &ready.kinds)?;
    let found = found.into_iter().map(|extent| Extent {
        longest: extent.longest,
        low: extent.low,
        high: extent.high,
    });
    let found: Vec<Extent> = found.collect();
    if let Some(why) = misfit(table, ready.count.rows, &found) {
        let table = table.id;
        return Ok(Err(Decision::NotInExcel { table, why }));
    }
    let columns = ready.kinds.iter().zip(&found).enumerate();
    let columns = columns.filter(|(_, (kind, extent))| !is_exact(**kind, extent));
    Ok(Ok(columns.map(|(place, _)| place).collect()))
}

/// Writes one table. Gives the number of texts that got a mark.
fn fill(
    work: &Work,
    (table, ready): (&Table, &Finished),
    as_text: &[usize],
    (writer, format): (&mut Writer, FilesFormat),
) -> Result<u64, RunError> {
    if format == FilesFormat::Parquet {
        let names: Vec<&str> = table.columns.iter().map(|column| &*column.name).collect();
        let made = parquet(work, &ready.name, &names, table.generated.as_deref())?;
        let copied = fs::copy(&made, writer.file(table));
        // The next file has the same name, so a file that stays here does no harm.
        let _ = fs::remove_file(&made);
        copied.map_err(OutputError::from)?;
        return Ok(0);
    }
    let mut rows = writer.table(table, as_text)?;
    let mut position: u64 = 0;
    texts::<RunError>(work, &ready.name, &ready.kinds, |cells| {
        position += 1;
        rows.row(table.generated.is_some().then_some(position), cells)?;
        Ok(())
    })?;
    if position != ready.count.rows {
        return Err(RunError::Unknown);
    }
    Ok(rows.finish()?)
}

/// Looks if the place has the files that a run wrote.
pub(crate) fn has_result(
    record: &Record,
    (place, format): (&Path, FilesFormat),
) -> Result<bool, OutputError> {
    let found = look(place, format, &record.names)?;
    Ok(matches!(&found, Found::Files(mark) if record.mark.as_deref() == Some(mark.as_str())))
}

/// Gives an old folder its name again when a crash came before the new one got it.
pub(crate) fn recover(record: &Record) {
    if let Some(aside) = &record.aside
        && let Some(place) = record.destination.file()
        && record.outcome != Outcome::Saved
    {
        // The record keeps the name, so the next time tries it again.
        let _ = put_back(place, &aside.place);
    }
}

/// Removes an old folder when the new files are there. The record forgets a folder that is not there anymore.
pub(crate) fn clear(record: &mut Record) {
    let Some(aside) = &record.aside else {
        return;
    };
    if record.outcome == Outcome::Saved {
        // The record keeps the name, so the next time tries it again.
        let _ = remove_aside(&aside.place, &aside.names);
    }
    // A disk that is not connected now can still have it.
    let is_seen = aside.place.parent().is_some_and(Path::is_dir);
    if is_seen && fs::symlink_metadata(&aside.place).is_err() {
        record.aside = None;
    }
}
