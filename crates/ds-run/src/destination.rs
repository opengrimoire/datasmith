//! What the place of a run has now, and what the last run left there.

use crate::again::beside_others;
use crate::error::RunError;
use crate::inside::Kept;
use crate::loads::Known;
use crate::prepare::Snapshot;
use crate::save::{Decision, Finished, Target};
use ds_output::sqlite::{Mark, has_tables, sign, stored};
use ds_output::table::{Table, tables};
use ds_project::runs::{Outcome, Record, Runs, SavedColumn, SavedReference, SavedTable};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, TableId};
use std::collections::BTreeMap;
use std::path::Path;

/// The last run that saved in this place.
pub(crate) fn last_saved(runs: &Runs, place: &Path) -> Result<Option<Record>, RunError> {
    let runs = runs.last(usize::MAX).map_err(|_| RunError::Record)?;
    let mut runs = runs.into_iter().map(|(_, run)| run);
    let is_there = |run: &Record| run.destination.file() == Some(place);
    Ok(runs.find(|run| run.outcome == Outcome::Saved && is_there(run)))
}

/// The run that left a database which keeps its rows, and what the runs before put in its tables without a key.
///
/// The database says its number itself, so this also finds the right run for an older copy that somebody put back. A
/// number that no run knows comes from another program, and then only the place says which run it was.
pub(crate) fn last_inside(
    runs: &Runs,
    place: &Path,
) -> Result<(Option<Record>, Option<Known>), RunError> {
    let sign = sign(place)?.filter(|sign| sign.is_ours);
    let Some(number) = sign.map(|sign| sign.number) else {
        return Ok((last_saved(runs, place)?, None));
    };
    let all = runs.last(usize::MAX).map_err(|_| RunError::Record)?;
    let all = all.into_iter().map(|(_, run)| run);
    let mut all = all.filter(|run| run.number == Some(number));
    // A run that only left out rows knows more than the one that saved, and did not change the database.
    let Some(newest) = all.next() else {
        return Ok((last_saved(runs, place)?, None));
    };
    let known = Known {
        number,
        tables: newest.loaded.clone(),
    };
    let saved = std::iter::once(newest)
        .chain(all)
        .find(|run| run.outcome == Outcome::Saved);
    match saved {
        Some(saved) => Ok((Some(saved), Some(known))),
        None => Ok((last_saved(runs, place)?, None)),
    }
}

/// Asks before a database goes away that is not the result of the last run.
pub(crate) fn asks_to_replace(
    mark: &Mark,
    last: Option<&Record>,
    (place, target): (&Path, Target<'_>),
) -> Result<Option<Decision>, RunError> {
    let is_known = last.is_some_and(|last| last.mark.as_deref() == Some(mark.as_str()));
    let is_accepted = target.accepted.database.as_deref() == Some(mark.as_str());
    if is_known || is_accepted {
        return Ok(None);
    }
    Ok(Some(Decision::Destination {
        mark: mark.as_str().to_owned(),
        changed: last.is_some(),
        others_stay: beside_others(target.runs, place)?.is_some(),
    }))
}

/// What is not the same in a database that keeps its rows and in the tables of a run.
pub(crate) struct Difference {
    /// The table, when the recipe still has it.
    pub(crate) table: Option<TableId>,
    /// The column whose numbers got longer, when nothing else is different.
    pub(crate) longer: Option<ColumnId>,
}

/// Compares the tables of a run with the ones that the last run left. The record knows more than the database: a number
/// that is kept as a text does not show there how many decimals it has.
pub(crate) fn differs(
    Kept { place, last, .. }: Kept<'_>,
    described: &[Table],
) -> Result<Option<Difference>, RunError> {
    let by_table = |tables: Vec<SavedTable>| -> BTreeMap<TableId, SavedTable> {
        let tables = tables.into_iter();
        tables.map(|table| (table.table, table)).collect()
    };
    let now = by_table(structure(described));
    let before = by_table(last.structure.clone());
    if let Some((id, table)) = now
        .iter()
        .find(|(id, table)| before.get(id) != Some(*table))
    {
        return Ok(Some(Difference {
            table: Some(*id),
            longer: before.get(id).and_then(|before| longer(before, table)),
        }));
    }
    if before.len() != now.len() {
        return Ok(Some(Difference {
            table: None,
            longer: None,
        }));
    }
    if has_tables(place, described)? {
        return Ok(None);
    }
    // Somebody changed the database itself.
    let mut different = None;
    for table in described {
        if !has_tables(place, std::slice::from_ref(table))? {
            different = Some(table.id);
            break;
        }
    }
    Ok(Some(Difference {
        table: different,
        longer: None,
    }))
}

/// The first column that only has another type in the database because of the length of its numbers. `None` when
/// something else is different too.
fn longer(before: &SavedTable, now: &SavedTable) -> Option<ColumnId> {
    let mut same = before.clone();
    let mut longer = None;
    for (old, new) in same.columns.iter_mut().zip(&now.columns) {
        if old.column == new.column && old.kind == new.kind && old.stored != new.stored {
            old.stored.clone_from(&new.stored);
            longer = longer.or(Some(new.column));
        }
    }
    longer.filter(|_| same == *now)
}

/// The column of the last run with the same kind of values.
fn before(
    last: Option<&Record>,
    table: TableId,
    column: ColumnId,
    kind: ColumnType,
) -> Option<&SavedColumn> {
    let table = last?.structure.iter().find(|known| known.table == table)?;
    let mut columns = table.columns.iter();
    columns.find(|known| known.column == column && known.kind == kind)
}

/// Describes the tables that a run writes. Exact numbers that the database keeps as text stay a text, also when the
/// numbers of this run are short, because a program that reads the database expects it.
pub(crate) fn describe(
    snapshot: &Snapshot,
    finished: &BTreeMap<TableId, Finished>,
    last: Option<&Record>,
) -> Result<Vec<Table>, RunError> {
    let digits = |id: TableId, place: usize| {
        let table = finished.get(&id);
        let digits = table.and_then(|table| table.digits.get(place));
        // A number that nobody counted is kept as an exact text.
        let digits = digits.copied().unwrap_or(u8::MAX);
        let states = snapshot.checked.tables.get(&id);
        let was_long = states
            .and_then(|states| states.last.get(place))
            .is_some_and(|column| {
                before(last, id, column.id, column.kind)
                    .is_some_and(|known| known.stored == stored(column.kind, u8::MAX))
            });
        if was_long { u8::MAX } else { digits }
    };
    let described = tables(
        &snapshot.recipe,
        |id| snapshot.checked.tables.get(&id),
        digits,
    );
    if described.len() != finished.len() || described.is_empty() {
        return Err(RunError::Unknown);
    }
    Ok(described)
}

/// Asks when the database would keep the numbers of a column in another way than the last time, only because of their
/// length. `content` says what the answer is good for.
pub(crate) fn asks_about_numbers(
    tables: &[Table],
    last: Option<&Record>,
    (target, content): (Target<'_>, &str),
) -> Option<Decision> {
    let mut longer = tables.iter().flat_map(|table| {
        let columns = table.columns.iter().filter(|column| {
            before(last, table.id, column.id, column.kind)
                .is_some_and(|known| known.stored != stored(column.kind, column.digits))
        });
        columns.map(|column| (table.id, column.id))
    });
    let (table, column) = longer.next()?;
    target.accepted.open(Decision::LongNumbers {
        table,
        column,
        more: longer.count(),
        hash: content.to_owned(),
    })
}

/// What the record says about the tables.
pub(crate) fn structure(tables: &[Table]) -> Vec<SavedTable> {
    let id_of = |name: &str| {
        tables
            .iter()
            .find(|table| table.name == name)
            .map(|table| table.id)
    };
    let one = |table: &Table| {
        let ids = |places: &[usize]| -> Vec<ColumnId> {
            let columns = places.iter().filter_map(|place| table.columns.get(*place));
            columns.map(|column| column.id).collect()
        };
        let columns = table.columns.iter().map(|column| SavedColumn {
            column: column.id,
            name: column.name.clone(),
            kind: column.kind,
            stored: stored(column.kind, column.digits),
            required: column.required,
        });
        let references = table.references.iter().filter_map(|reference| {
            Some(SavedReference {
                columns: ids(&reference.columns),
                to: id_of(&reference.table)?,
            })
        });
        SavedTable {
            table: table.id,
            name: table.name.clone(),
            columns: columns.collect(),
            generated: table.generated.clone(),
            key: ids(&table.key),
            references: references.collect(),
        }
    };
    tables.iter().map(one).collect()
}
