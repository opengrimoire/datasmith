//! A finished table for a file: how far its values go, and the table as a Parquet file.

use crate::pages::{POSITION, column, count};
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;
use std::path::PathBuf;

/// The name of the file of a table while the engine writes it. It is in the folder of the working data, because the
/// engine cannot write in another one.
const FILE: &str = "table.parquet";
/// Letters that need two units of UTF-16.
const WIDE: &str = "[^\\x{10000}-\\x{10FFFF}]";
/// A text with this number of letters has at most the double of units, which is less than a cell of a spreadsheet takes.
const SHORT: u32 = 16_383;

/// How far the values of a column go, as texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    /// Units of UTF-16 of the longest one. For a short text this can be the number of its letters.
    pub longest: u64,
    /// The lowest number or day. Texts have none.
    pub low: Option<String>,
    /// The highest number or day. Texts have none.
    pub high: Option<String>,
}

/// Looks at all columns of a finished table.
///
/// # Errors
///
/// When the engine fails, or the work was stopped.
pub fn extents(
    work: &Work,
    table: &str,
    columns: &[ColumnType],
) -> Result<Vec<Extent>, EngineError> {
    if columns.is_empty() {
        return Ok(Vec::new());
    }
    let cells = columns.iter().enumerate().map(|(index, kind)| {
        let name = quote::name(&column(index));
        let text = format!("CAST({name} AS VARCHAR)");
        let (low, high) = match kind {
            ColumnType::Raw | ColumnType::Text | ColumnType::Boolean => {
                ("NULL".to_owned(), "NULL".to_owned())
            }
            _ => (format!("min({name})"), format!("max({name})")),
        };
        format!(
            "CAST(coalesce(max(length({text}) + CASE WHEN length({text}) <= {SHORT} THEN 0 \
             ELSE length(regexp_replace({text}, {}, '', 'g')) END), 0) AS UBIGINT), \
             CAST({low} AS VARCHAR), CAST({high} AS VARCHAR)",
            quote::text(WIDE)
        )
    });
    let cells: Vec<String> = cells.collect();
    let sql = format!("SELECT {} FROM {}", cells.join(", "), quote::name(table));
    let found = work.connection().query_row(&sql, [], |row| {
        let extents = (0..columns.len()).map(|place| {
            Ok(Extent {
                longest: row.get(place * 3)?,
                low: row.get(place * 3 + 1)?,
                high: row.get(place * 3 + 2)?,
            })
        });
        extents.collect::<Result<Vec<_>, duckdb::Error>>()
    })?;
    work.check()?;
    Ok(found)
}

/// Writes a finished table as a Parquet file in the folder of the working data, and gives its path. `columns` has the
/// names of its columns. `generated` is the name of a column with the number of each row, which goes first.
///
/// # Errors
///
/// When the engine fails, the work was stopped, or the file does not have all rows.
pub fn parquet(
    work: &Work,
    table: &str,
    columns: &[&str],
    generated: Option<&str>,
) -> Result<PathBuf, EngineError> {
    let rows = count(work.connection(), table)?;
    work.expect(rows);
    let number = generated.map(|name| format!("{POSITION} + 1 AS {}", quote::name(name)));
    let cells = columns.iter().enumerate().map(|(index, name)| {
        let cell = quote::name(&column(index));
        format!("{cell} AS {}", quote::name(name))
    });
    let cells: Vec<String> = number.into_iter().chain(cells).collect();
    let path = work.folder().join(FILE);
    let file = quote::text(&path.to_string_lossy());
    // The engine keeps the order of the rows of a table.
    let sql = format!(
        "COPY (SELECT {} FROM {}) TO {file} (FORMAT parquet)",
        cells.join(", "),
        quote::name(table)
    );
    work.connection().execute_batch(&sql)?;
    work.check()?;
    let sql = format!("SELECT count(*) FROM read_parquet({file})");
    let written: u64 = work.connection().query_row(&sql, [], |row| row.get(0))?;
    if written != rows {
        return Err(EngineError::Storage);
    }
    work.advance(rows);
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::{Extent, extents, parquet};
    use crate::quote;
    use crate::work::tests::Temporary;
    use ds_recipe::check::ColumnType;

    fn table(values: &str) -> Temporary {
        let test = Temporary::new();
        let sql = format!("CREATE TABLE t AS SELECT * FROM (VALUES {values}) v(position, c0, c1)");
        test.get().connection().execute_batch(&sql).unwrap();
        test
    }

    #[test]
    fn a_column_says_how_far_its_values_go() {
        let work = table(
            "(0, 'Peña', DATE '1850-01-01'), (1, repeat('😀', 16384), DATE '2026-05-01'), (2, NULL, NULL)",
        );
        let kinds = [ColumnType::Text, ColumnType::Date];
        let expected = [
            Extent {
                longest: 32_768,
                low: None,
                high: None,
            },
            Extent {
                longest: 10,
                low: Some("1850-01-01".to_owned()),
                high: Some("2026-05-01".to_owned()),
            },
        ];
        assert_eq!(extents(work.get(), "t", &kinds).unwrap(), expected);
    }

    #[test]
    fn a_parquet_file_has_the_names_the_order_and_the_kinds() {
        let work = table("(0, 'b', 1.50::DECIMAL(38, 2)), (1, NULL, NULL), (2, 'a', -3)");
        let path = parquet(work.get(), "t", &["na\"me", "order_"], Some("id")).unwrap();
        let sql = format!(
            "SELECT string_agg(concat_ws('|', id, \"na\"\"me\", order_), ';') || typeof(any_value(order_)) \
             FROM read_parquet({})",
            quote::text(&path.to_string_lossy())
        );
        let text: String = work
            .get()
            .connection()
            .query_row(&sql, [], |row| row.get(0))
            .unwrap();
        assert_eq!(text, "1|b|1.50;2;3|a|-3.00DECIMAL(38,2)");
        std::fs::remove_file(path).unwrap();
    }
}
