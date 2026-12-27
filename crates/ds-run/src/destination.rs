//! What the place of a run has now, and what the last run left there.

use crate::error::RunError;
use crate::prepare::Snapshot;
use crate::save::{Decision, Finished, Target};
use ds_output::sqlite::{Found, stored};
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
    Ok(runs.find(|run| run.outcome == Outcome::Saved && run.destination == place))
}

/// Asks before a database goes away that is not the result of the last run.
pub(crate) fn asks_to_replace(
    found: &Found,
    last: Option<&Record>,
    target: Target<'_>,
) -> Option<Decision> {
    let Found::Database(mark) = found else {
        return None;
    };
    let is_known = last.is_some_and(|last| last.mark.as_deref() == Some(mark.as_str()));
    let is_accepted = target.accepted.database.as_deref() == Some(mark.as_str());
    (!is_known && !is_accepted).then(|| Decision::Destination {
        mark: mark.as_str().to_owned(),
        changed: last.is_some(),
    })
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
