//! The keys that a database has already.

use super::place::{resolve, shared};
use super::rows::{Open, add};
use super::schema::quoted;
use crate::OutputError;
use ds_recipe::check::ColumnType;
use sqlx::Row;
use sqlx::sqlite::SqliteArguments;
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
    let mut name = SqliteArguments::default();
    add(&mut name, table.to_owned())?;
    let there = open.texts(
        "SELECT name FROM pragma_table_info(?, 'main')".to_owned(),
        name,
    )?;
    if !columns
        .iter()
        .all(|(name, _)| there.iter().any(|known| known == name))
    {
        return Ok(false);
    }
    let is_free = |number: &&&str| !there.iter().any(|known| known.eq_ignore_ascii_case(number));
    let number = NUMBERS.iter().find(is_free).ok_or(OutputError::Write)?;
    let cells = columns.iter().map(|(name, kind)| exact(name, *kind));
    let sql = format!(
        "SELECT {number}, {} FROM main.{} WHERE {number} > ? ORDER BY {number} LIMIT {PAGE}",
        cells.collect::<Vec<_>>().join(", "),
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
            let cells = (1..=columns.len()).map(|place| row.try_get::<Option<&str>, _>(place));
            let cells = cells.collect::<Result<Vec<_>, _>>();
            see(&cells.map_err(OutputError::from)?)?;
        }
        match rows.last() {
            Some(row) if rows.len() == PAGE => {
                from = (sql.clone(), row.try_get(0).map_err(OutputError::from)?);
            }
            _ => return Ok(true),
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
