//! A finished table on its way out: every value as an exact text, in the order of the rows.
//!
//! Decimals have all decimals of their column, days are `2026-01-31`, times are `13:05:00`, and both together are
//! `2026-01-31T13:05:00`.

use crate::column::array;
use crate::pages::{POSITION, column, count};
use crate::rows::UNSAID;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;
use duckdb::arrow::array::{Array, StringArray};
use duckdb::params;

/// The most rows of one query. It is the size of a row group of the engine.
const RANGE: usize = 122_880;
/// The most cells of one query, because the engine keeps its whole answer in memory.
const CELLS: usize = 2_000_000;
/// Rows that the engine reads together.
const VECTOR: usize = 2_048;

/// The rows of one query for a number of columns.
fn range(columns: usize) -> usize {
    let rows = CELLS / columns.max(1) / VECTOR * VECTOR;
    rows.clamp(VECTOR, RANGE)
}

/// Gives the rows of a finished table one after the other. Empty cells are `None`.
///
/// # Errors
///
/// When the engine fails, the work was stopped, or `see` returns an error.
pub fn texts<E: From<EngineError>>(
    work: &Work,
    table: &str,
    columns: &[ColumnType],
    mut see: impl FnMut(&[Option<&str>]) -> Result<(), E>,
) -> Result<(), E> {
    read(work, table, columns, false, |cells, _| see(cells))
}

/// The same as [`texts`], with a text for each row that says which of its cells are empty although the file does not say
/// that there is no value. It has the places of their columns, each between two commas, such as `,0,12,`.
///
/// # Errors
///
/// When the engine fails, the work was stopped, or `see` returns an error.
pub fn marked<E: From<EngineError>>(
    work: &Work,
    table: &str,
    columns: &[ColumnType],
    see: impl FnMut(&[Option<&str>], Option<&str>) -> Result<(), E>,
) -> Result<(), E> {
    read(work, table, columns, true, see)
}

fn read<E: From<EngineError>>(
    work: &Work,
    table: &str,
    columns: &[ColumnType],
    with_marks: bool,
    mut see: impl FnMut(&[Option<&str>], Option<&str>) -> Result<(), E>,
) -> Result<(), E> {
    let rows = count(work.connection(), table)?;
    let mut cells: Vec<String> = columns
        .iter()
        .enumerate()
        .map(|(index, kind)| {
            let text = format!("CAST({} AS VARCHAR)", quote::name(&column(index)));
            // The engine writes a space where the recipe and the databases have a letter.
            if *kind == ColumnType::DateTime {
                format!("replace({text}, ' ', 'T')")
            } else {
                text
            }
        })
        .collect();
    if with_marks {
        cells.push(format!(
            "',' || array_to_string({UNSAID}, ',') || ',' AS {UNSAID}"
        ));
    }
    let sql = format!(
        "SELECT {} FROM {} WHERE {POSITION} >= ? AND {POSITION} < ? ORDER BY {POSITION}",
        cells.join(", "),
        quote::name(table)
    );
    let mut read = work.connection().prepare(&sql).map_err(EngineError::from)?;
    let mut seen = 0_u64;
    work.expect(rows);
    let range = range(columns.len());
    for start in (0..rows).step_by(range) {
        let end = start.saturating_add(range as u64);
        let batches = read.query_arrow(params![start, end]);
        for batch in batches.map_err(EngineError::from)? {
            work.check()?;
            let arrays: Vec<&StringArray> = (0..cells.len())
                .map(|place| array(&batch, place))
                .collect::<Result<_, _>>()?;
            for row in 0..batch.num_rows() {
                let mut cells: Vec<Option<&str>> = arrays
                    .iter()
                    .map(|texts| texts.is_valid(row).then(|| texts.value(row)))
                    .collect();
                let marks = if with_marks {
                    cells.pop().flatten()
                } else {
                    None
                };
                see(&cells, marks)?;
                seen += 1;
            }
            work.advance(batch.num_rows() as u64);
        }
    }
    // A stopped query ends early without an error.
    work.check()?;
    if seen == rows {
        Ok(())
    } else {
        Err(EngineError::Query.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{CELLS, RANGE, VECTOR, range};

    #[test]
    fn a_wide_table_goes_out_in_smaller_parts() {
        assert_eq!(range(0), RANGE);
        assert_eq!(range(12), RANGE);
        assert!(range(200) * 200 <= CELLS && range(200).is_multiple_of(VECTOR));
        assert_eq!(range(4_000), VECTOR);
    }
}
