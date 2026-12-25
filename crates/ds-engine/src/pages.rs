//! Pages of a working table, for the screen.

use crate::{EngineError, quote};
use duckdb::{Connection, params};
use std::ops::Range;

/// The column with the position of a row, from 0 and without gaps. It gives every table a fixed order.
pub const POSITION: &str = "position";

/// The most rows, columns and characters of one cell that a page returns.
pub const LIMITS: Limits = Limits {
    rows: 1000,
    columns: 100,
    characters: 300,
};

/// Limits of a page, so that one request cannot fill the memory of the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Rows of one page.
    pub rows: u64,
    /// Columns of one page.
    pub columns: usize,
    /// Characters of one cell. The rest is cut.
    pub characters: u32,
}

/// The name of a data column in the working data. The names of a file stay outside of the engine.
#[must_use]
pub fn column(index: usize) -> String {
    format!("c{index}")
}

/// Counts the rows of a working table.
///
/// # Errors
///
/// When the table does not exist or the engine fails.
pub fn count(connection: &Connection, table: &str) -> Result<u64, EngineError> {
    let sql = format!("SELECT count(*) FROM {}", quote::name(table));
    Ok(connection.query_row(&sql, [], |row| row.get(0))?)
}

/// Reads the cells of some rows and columns, column by column. An empty cell is `None`.
///
/// Ranges beyond the limits are cut, and rows beyond the end do not appear.
///
/// # Errors
///
/// When the table or a column does not exist, or the engine fails.
pub fn page(
    connection: &Connection,
    table: &str,
    rows: Range<u64>,
    columns: Range<usize>,
) -> Result<Vec<Vec<Option<String>>>, EngineError> {
    let columns = columns.start
        ..columns
            .end
            .min(columns.start.saturating_add(LIMITS.columns));
    let end = rows.end.min(rows.start.saturating_add(LIMITS.rows));
    if columns.is_empty() || rows.start >= end {
        return Ok(vec![Vec::new(); columns.len()]);
    }
    let cells: Vec<String> = columns
        .clone()
        .map(|index| {
            format!(
                "left(CAST({} AS VARCHAR), {})",
                quote::name(&column(index)),
                LIMITS.characters
            )
        })
        .collect();
    let position = quote::name(POSITION);
    let sql = format!(
        "SELECT {} FROM {} WHERE {position} >= ? AND {position} < ? ORDER BY {position}",
        cells.join(", "),
        quote::name(table),
    );
    let mut statement = connection.prepare(&sql)?;
    let mut found = statement.query(params![rows.start, end])?;
    let mut page = vec![Vec::new(); columns.len()];
    while let Some(row) = found.next()? {
        for (index, cells) in page.iter_mut().enumerate() {
            cells.push(row.get(index)?);
        }
    }
    Ok(page)
}

#[cfg(test)]
mod tests {
    use super::{LIMITS, count, page};
    use duckdb::Connection;

    fn table() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE \"a\"\"b\" AS SELECT 2999 - i AS position, 'row ' || (2999 - i) AS c0,
                 CASE WHEN i % 2 = 0 THEN NULL ELSE repeat('ñ', 400) END AS c1 FROM range(3000) t(i)",
            )
            .unwrap();
        connection
    }

    #[test]
    fn a_page_has_the_order_of_the_file() {
        let connection = table();
        assert_eq!(count(&connection, "a\"b").unwrap(), 3000);
        let cells = page(&connection, "a\"b", 1500..1503, 0..1).unwrap();
        let expected = ["row 1500", "row 1501", "row 1502"].map(|text| Some(text.to_owned()));
        assert_eq!(cells, [expected]);
    }

    #[test]
    fn a_page_has_limits() {
        let connection = table();
        let cells = page(&connection, "a\"b", 0..u64::MAX, 0..2).unwrap();
        assert_eq!(cells[0].len() as u64, LIMITS.rows);
        let longest = cells[1].iter().flatten().map(|text| text.chars().count());
        assert_eq!(longest.max(), Some(LIMITS.characters as usize));
        assert!(cells[1].iter().any(Option::is_none));
        assert_eq!(page(&connection, "a\"b", 9000..9100, 0..1).unwrap(), [[]]);
    }
}
