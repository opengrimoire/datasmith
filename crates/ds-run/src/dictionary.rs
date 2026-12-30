//! The dictionary that a run leaves with its result.

use crate::prepare::Snapshot;
use crate::save::Target;
use ds_output::dictionary::{Dictionary, Written};
use ds_output::table::{Table, tables};
use ds_project::runs::{self, Record};
use ds_recipe::ids::{ColumnId, TableId};
use std::path::Path;

/// How a workbook keeps the numbers or the days of a column that it would change.
const TEXT: &str = "text";

/// Writes the dictionary of what `saved` made. The tables are there already, so a problem here is not one of the run.
/// The next run tries it again, also when it has nothing new.
pub(crate) fn write(snapshot: &Snapshot, saved: &Record, target: Target<'_>) -> runs::Dictionary {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    // The digits only say how a database keeps a number, and the record has that.
    let described = tables(recipe, |id| snapshot.checked.tables.get(&id), |_, _| 0);
    place(saved, target, &described, |written| {
        Dictionary::new(recipe, &described, written)
    })
}

/// Writes a dictionary for the tables of a run. `make` gets what only the run knows about them.
pub(crate) fn place(
    saved: &Record,
    target: Target<'_>,
    described: &[Table],
    make: impl FnOnce(&Written<'_>) -> Dictionary,
) -> runs::Dictionary {
    // A server has no place beside it.
    let (place, folder) = match saved.destination.file() {
        Some(place) => (place, None),
        None => (target.beside, target.beside.parent()),
    };
    match describe(saved, described, make).write(place, target.language) {
        Ok(name) => runs::Dictionary::Written {
            name,
            folder: folder.map(Path::to_path_buf),
        },
        Err(_) => runs::Dictionary::Failed {},
    }
}

/// Describes the tables from what the run wrote down, without looking at any row.
fn describe(
    saved: &Record,
    described: &[Table],
    make: impl FnOnce(&Written<'_>) -> Dictionary,
) -> Dictionary {
    let count = |table: TableId| saved.tables.iter().find(|one| one.table == table);
    let in_database = |table: TableId, column: ColumnId| {
        let table = saved.structure.iter().find(|one| one.table == table)?;
        let column = table.columns.iter().find(|one| one.column == column)?;
        Some(column.stored.clone())
    };
    let in_workbook = |table: TableId, column: ColumnId| {
        let own = described.iter().find(|one| one.id == table)?;
        let own = own.columns.iter().find(|one| one.id == column)?;
        let is_text = count(table)?.as_text.contains(&own.title);
        is_text.then(|| TEXT.to_owned())
    };
    let written = Written {
        stored: &|table, column| in_database(table, column).or_else(|| in_workbook(table, column)),
        guarded: &|table| count(table).map_or(0, |count| count.guarded),
    };
    make(&written)
}
