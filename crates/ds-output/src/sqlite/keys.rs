//! The keys that a database has already.

use super::place::{resolve, shared};
use super::rows::{Open, add};
use super::schema::quoted;
use crate::OutputError;
use ds_recipe::check::ColumnType;
use sqlx::Row;
use sqlx::sqlite::{SqliteArguments, SqliteRow};
use std::path::Path;

/// Rows that are in memory at the same time.
const PAGE: usize = 2_000;

/// The names of SQLite for the number of a row. A column with one of them hides it.
const NUMBERS: [&str; 3] = ["rowid", "_rowid_", "oid"];

/// Gives the values of some columns for each row of a table, as exact texts and in the order of the rows. A value that
/// the database keeps in another way than its type is empty.
///
/// The answer is false when the database does not have the table with these columns.
///
/// # Errors
///
/// When the database cannot be read, another program works with it, or `see` returns an error.
pub fn keys<E: From<OutputError>>(
    place: &Path,
    table: &str,
    columns: &[(&str, ColumnType)],
    mut see: impl FnMut(&[Option<&str>]) -> Result<(), E>,
) -> Result<bool, E> {
    let mut open = Open::new(&shared(&resolve(place)?))?;
    // All pages see the same rows.
    open.say("BEGIN")?;
    let there = there(&mut open, table)?;
    if !columns
        .iter()
        .all(|(name, _)| there.iter().any(|known| known == name))
    {
        return Ok(false);
    }
    let cells = columns.iter().map(|(name, kind)| exact(name, *kind));
    let cells: Vec<String> = cells.collect();
    pages(&mut open, table, number(&there)?, &cells, |row| {
        let cells = (1..=columns.len()).map(|place| row.try_get::<Option<&str>, _>(place));
        let cells = cells.collect::<Result<Vec<_>, _>>();
        see(&cells.map_err(OutputError::from)?)
    })?;
    Ok(true)
}

/// The columns of a table. A table that is not there has none.
pub(super) fn there(open: &mut Open, table: &str) -> Result<Vec<String>, OutputError> {
    let mut name = SqliteArguments::default();
    add(&mut name, table.to_owned())?;
    open.texts(
        "SELECT name FROM pragma_table_info(?, 'main')".to_owned(),
        name,
    )
}

/// The name for the number of a row that no column hides.
pub(super) fn number(columns: &[String]) -> Result<&'static str, OutputError> {
    let is_free = |number: &&str| {
        let mut columns = columns.iter();
        !columns.any(|known| known.eq_ignore_ascii_case(number))
    };
    NUMBERS.into_iter().find(is_free).ok_or(OutputError::Write)
}

/// Gives all rows of a table in the order of their numbers. The number is the first value, and `cells` come after it.
pub(super) fn pages<E: From<OutputError>>(
    open: &mut Open,
    table: &str,
    number: &str,
    cells: &[String],
    mut see: impl FnMut(&SqliteRow) -> Result<(), E>,
) -> Result<(), E> {
    let sql = format!(
        "SELECT {number}, {} FROM main.{} WHERE {number} > ? ORDER BY {number} LIMIT {PAGE}",
        cells.join(", "),
        quoted(table)
    );
    // The numbers of a table can start below zero, so the first page has another condition.
    let first = sql.replacen("> ?", ">= ?", 1);
    let mut from = (first, i64::MIN);
    loop {
        let mut last = SqliteArguments::default();
        add(&mut last, from.1)?;
        let rows = open.rows(from.0, last)?;
        for row in &rows {
            see(row)?;
        }
        match rows.last() {
            Some(row) if rows.len() == PAGE => {
                from = (sql.clone(), row.try_get(0).map_err(OutputError::from)?);
            }
            _ => return Ok(()),
        }
    }
}

/// The exact text of a value, as the writer got it.
fn exact(name: &str, kind: ColumnType) -> String {
    let name = quoted(name);
    match kind {
        ColumnType::Boolean => format!("CASE {name} WHEN 1 THEN 'true' WHEN 0 THEN 'false' END"),
        // A number with more decimals than its type is another number.
        ColumnType::Decimal { scale } => format!(
            "CASE typeof({name}) WHEN 'text' THEN {name} WHEN 'blob' THEN NULL ELSE \
             CASE WHEN CAST(printf('%.{scale}f', {name}) AS REAL) = {name} \
             THEN printf('%.{scale}f', {name}) END END"
        ),
        _ => format!("CASE typeof({name}) WHEN 'blob' THEN NULL ELSE CAST({name} AS TEXT) END"),
    }
}
