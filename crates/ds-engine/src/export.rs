//! A finished table on its way out: every value as an exact text, in the order of the rows.
//!
//! Decimals have all decimals of their column, days are `2026-01-31`, times are `13:05:00`, and both together are
//! `2026-01-31T13:05:00`.

use crate::column::array;
use crate::copied::PERSON;
use crate::kept::exact;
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
    read(work, table, columns, Extra::Nothing, |cells, _| see(cells))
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
    read(work, table, columns, Extra::Marks, see)
}

/// The same as [`texts`], with the person of each row from a table of [`crate::who::people`].
///
/// # Errors
///
/// When the engine fails, the work was stopped, or `see` returns an error.
pub fn with_people<E: From<EngineError>>(
    work: &Work,
    (table, people): (&str, &str),
    columns: &[ColumnType],
    see: impl FnMut(&[Option<&str>], Option<&str>) -> Result<(), E>,
) -> Result<(), E> {
    read(work, table, columns, Extra::People(people), see)
}

/// Some rows of a final table as exact texts, from its beginning to its end with the same distance between them.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn sample(
    work: &Work,
    table: &str,
    columns: &[ColumnType],
    rows: u64,
) -> Result<Vec<Vec<Option<String>>>, EngineError> {
    let cells = columns.iter().enumerate();
    let cells = cells.map(|(index, kind)| exact(&quote::name(&column(index)), *kind));
    let cells: Vec<String> = cells.collect();
    if cells.is_empty() || rows == 0 {
        return Ok(Vec::new());
    }
    let step = count(work.connection(), table)?.div_ceil(rows).max(1);
    let sql = format!(
        "SELECT {} FROM {} WHERE {POSITION} % $1 = 0 ORDER BY {POSITION}",
        cells.join(", "),
        quote::name(table)
    );
    let mut read = work.connection().prepare(&sql)?;
    let rows = read.query_map(params![step], |row| {
        (0..cells.len()).map(|place| row.get(place)).collect()
    })?;
    let rows = rows.collect::<Result<_, _>>()?;
    work.check()?;
    Ok(rows)
}

/// What a row has beside its cells.
#[derive(Clone, Copy)]
enum Extra<'a> {
    Nothing,
    Marks,
    People(&'a str),
}

fn read<E: From<EngineError>>(
    work: &Work,
    table: &str,
    columns: &[ColumnType],
    extra: Extra<'_>,
    mut see: impl FnMut(&[Option<&str>], Option<&str>) -> Result<(), E>,
) -> Result<(), E> {
    let rows = count(work.connection(), table)?;
    let mut cells: Vec<String> = columns
        .iter()
        .enumerate()
        .map(|(index, kind)| exact(&quote::name(&column(index)), *kind))
        .collect();
    let range_of = format!("{POSITION} >= $1 AND {POSITION} < $2");
    let mut from = quote::name(table);
    match extra {
        Extra::Nothing => {}
        Extra::Marks => cells.push(format!(
            "',' || array_to_string({UNSAID}, ',') || ',' AS {UNSAID}"
        )),
        Extra::People(people) => {
            let who = quote::name(&column(0));
            from.push_str(&format!(
                " JOIN (SELECT {POSITION}, {who} AS {PERSON} FROM {} WHERE {range_of}) USING ({POSITION})",
                quote::name(people)
            ));
            cells.push(PERSON.to_owned());
        }
    }
    let sql = format!(
        "SELECT {} FROM {from} WHERE {range_of} ORDER BY {POSITION}",
        cells.join(", ")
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
                let beside = match extra {
                    Extra::Nothing => None,
                    Extra::Marks | Extra::People(_) => cells.pop().flatten(),
                };
                see(&cells, beside)?;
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
