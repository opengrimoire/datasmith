//! Rows as bytes, the same ones for a row of the files and for a row that a database has. Two rows with the same bytes
//! have the same values, also when the files write them in another way.

use super::keys::{number, pages, there};
use super::place::{resolve, shared};
use super::rows::{Open, boolean, parsed};
use super::schema::{Kept, quoted};
use crate::OutputError;
use crate::table::Table;
use ds_recipe::ids::ColumnId;
use sqlx::sqlite::{SqliteArguments, SqliteRow};
use sqlx::{Row, TypeInfo, ValueRef};
use std::path::Path;

/// The first byte of a value says what it is.
const EMPTY: u8 = 0;
const INTEGER: u8 = 1;
const REAL: u8 = 2;
const TEXT: u8 = 3;
const BYTES: u8 = 4;
/// The first whole number that a binary number of 64 bits cannot tell from the next one.
const WHOLE: f64 = 9_007_199_254_740_992.0;

/// Writes the rows of one table of the files as bytes.
pub struct Prints {
    /// `None` for a column that is not in the bytes.
    kept: Vec<Option<Kept>>,
    row: Vec<u8>,
}

impl Prints {
    /// Prepares the columns of a table. The ones of `without` are not in the bytes.
    #[must_use]
    pub fn new(table: &Table, without: &[ColumnId]) -> Self {
        let kept = table.columns.iter();
        let kept = kept.map(|column| (!without.contains(&column.id)).then(|| Kept::of(column)));
        Self {
            kept: kept.collect(),
            row: Vec::new(),
        }
    }

    /// The bytes of a row, whose values are exact texts.
    ///
    /// # Errors
    ///
    /// When a value does not fit its column.
    pub fn row(&mut self, cells: &[Option<&str>]) -> Result<&[u8], OutputError> {
        if cells.len() != self.kept.len() {
            return Err(OutputError::Value);
        }
        self.row.clear();
        for (cell, kept) in cells.iter().zip(&self.kept) {
            let Some(kept) = kept else { continue };
            match (cell, kept) {
                (None, _) => self.row.push(EMPTY),
                (Some(text), Kept::Text) => long(&mut self.row, TEXT, text.as_bytes()),
                (Some(text), Kept::Integer) => integer(&mut self.row, parsed(text)?),
                (Some(text), Kept::Real) => real(&mut self.row, parsed(text)?),
                (Some(text), Kept::Boolean) => integer(&mut self.row, boolean(text)?),
            }
        }
        Ok(&self.row)
    }
}

fn integer(row: &mut Vec<u8>, value: i64) {
    row.push(INTEGER);
    row.extend(value.to_le_bytes());
}

/// SQLite keeps a whole number of a decimal column as an integer.
fn real(row: &mut Vec<u8>, value: f64) {
    // Up to here, all whole numbers are exact. This also makes one zero of the two.
    if value.fract() == 0.0 && value.abs() < WHOLE {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "it is a small whole number"
        )]
        return integer(row, value as i64);
    }
    row.push(REAL);
    row.extend(value.to_bits().to_le_bytes());
}

/// The length keeps ("ab", "c") and ("a", "bc") apart.
fn long(row: &mut Vec<u8>, kind: u8, value: &[u8]) {
    row.push(kind);
    row.extend((value.len() as u64).to_le_bytes());
    row.extend(value);
}

/// Reads the rows that a database has, before [`super::Staged::begin`] opens its transaction. It does not lock the
/// database, but the transaction only starts if nobody changed it in the meantime.
pub struct Before {
    pub(super) open: Open,
    pub(super) version: u64,
}

impl Before {
    /// Opens the database.
    ///
    /// # Errors
    ///
    /// When it cannot be opened, or another program works with it.
    pub fn new(place: &Path) -> Result<Self, OutputError> {
        let mut open = Open::new(&shared(&resolve(place)?))?;
        let version = version(&mut open)?;
        Ok(Self { open, version })
    }

    /// The highest number above zero in a column of a table. It is zero when there is none, also without the column.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn highest(&mut self, table: &str, column: &str) -> Result<i64, OutputError> {
        let known = there(&mut self.open, table)?;
        if !known.iter().any(|name| name == column) {
            return Ok(0);
        }
        let column = quoted(column);
        let sql = format!(
            "SELECT max(coalesce(max({column}), 0), 0) FROM main.{} WHERE typeof({column}) = 'integer'",
            quoted(table)
        );
        let [highest] = self.open.numbers(sql, SqliteArguments::default())?;
        i64::try_from(highest).map_err(|_| OutputError::Value)
    }

    /// Gives the bytes of each row of a table, with the number of the row and in the order of the numbers. The columns
    /// of `without` are not in the bytes.
    ///
    /// # Errors
    ///
    /// When the database does not have the table with its columns, it cannot be read, or `see` returns an error.
    pub fn rows<E: From<OutputError>>(
        &mut self,
        table: &Table,
        without: &[ColumnId],
        mut see: impl FnMut(i64, &[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        let known = there(&mut self.open, &table.name)?;
        let own = table.columns.iter();
        let names = own.clone().map(|column| &column.name);
        let mut wanted = names.chain(&table.generated);
        if !wanted.all(|name| known.contains(name)) {
            return Err(OutputError::Changed.into());
        }
        let by = number(&known)?;
        // The generated number is the key, so it has the same order.
        let given = table.generated.as_ref();
        let given = given.map_or_else(|| by.to_owned(), |name| quoted(name));
        let cells: Vec<String> = std::iter::once(given)
            .chain(
                own.filter(|column| !without.contains(&column.id))
                    .map(|column| quoted(&column.name)),
            )
            .collect();
        let mut bytes = Vec::new();
        pages(&mut self.open, &table.name, by, &cells, |row| {
            // Somebody can also change a column so that it has something else than numbers.
            let number: i64 = row.try_get(1).map_err(|_| OutputError::Changed)?;
            bytes.clear();
            for place in 2..=cells.len() {
                value(row, place, &mut bytes)?;
            }
            see(number, &bytes)
        })
    }
}

/// A number that changes when another connection changes the database.
pub(super) fn version(open: &mut Open) -> Result<u64, OutputError> {
    let sql = "PRAGMA main.data_version".to_owned();
    let [version] = open.numbers(sql, SqliteArguments::default())?;
    Ok(version)
}

/// Adds a value as the database keeps it, which can be another kind than the one of the column.
fn value(row: &SqliteRow, place: usize, bytes: &mut Vec<u8>) -> Result<(), OutputError> {
    let raw = row.try_get_raw(place)?;
    if raw.is_null() {
        bytes.push(EMPTY);
        return Ok(());
    }
    match raw.type_info().name() {
        "INTEGER" => integer(bytes, row.try_get_unchecked(place)?),
        "REAL" => real(bytes, row.try_get_unchecked(place)?),
        "TEXT" => {
            let text: &str = row.try_get_unchecked(place)?;
            long(bytes, TEXT, text.as_bytes());
        }
        "BLOB" => long(bytes, BYTES, row.try_get_unchecked(place)?),
        _ => return Err(OutputError::Write),
    }
    Ok(())
}
