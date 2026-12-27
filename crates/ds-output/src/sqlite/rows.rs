//! A connection, and the rows that go into one table.

use super::runtime;
use super::schema::{Kept, indexes, quoted};
use crate::OutputError;
use crate::table::Table;
use sqlx::sqlite::{SqliteArguments, SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{Arguments, AssertSqlSafe, ConnectOptions, Connection, Row};
use tokio::runtime::Runtime;

/// Values of one statement. SQLite accepts 32,766.
const MOST_VALUES: usize = 30_000;
/// Rows of one statement.
const MOST_ROWS: usize = 500;
/// Bytes of texts that wait in memory.
const MOST_BYTES: usize = 1 << 20;

/// Errors of SQLite can have values, so only their number is used.
impl From<sqlx::Error> for OutputError {
    fn from(error: sqlx::Error) -> Self {
        match (code(&error), error) {
            (Some(5 | 6), _) => Self::InUse,
            (Some(3 | 8 | 14), _) => Self::Denied,
            (Some(13), _) => Self::Full,
            // Too long, a constraint, or another type.
            (Some(18..=20), _) => Self::Value,
            (Some(26), _) => Self::NotADatabase,
            (_, sqlx::Error::Io(error)) => error.into(),
            _ => Self::Write,
        }
    }
}

/// The number of an error of SQLite.
fn code(error: &sqlx::Error) -> Option<i32> {
    let code = error.as_database_error()?.code()?.parse::<i32>().ok()?;
    // The higher bits have details.
    Some(code & 0xff)
}

/// A connection that closes completely before it goes away. Windows does not remove a file that is open.
pub(super) struct Open {
    connection: Option<SqliteConnection>,
    pub(super) runtime: Runtime,
}

impl Open {
    pub(super) fn new(options: &SqliteConnectOptions) -> Result<Self, OutputError> {
        let runtime = runtime()?;
        let connection = runtime.block_on(options.connect())?;
        Ok(Self {
            connection: Some(connection),
            runtime,
        })
    }

    /// Runs a statement and gives the number of rows that it changed. The names inside are quoted by
    /// [`super::schema`], and values are arguments.
    pub(super) fn run(
        &mut self,
        sql: String,
        arguments: SqliteArguments,
    ) -> Result<u64, OutputError> {
        let connection = self.connection.as_mut().ok_or(OutputError::Write)?;
        let query = sqlx::query_with(AssertSqlSafe(sql), arguments);
        let done = self.runtime.block_on(query.execute(connection))?;
        Ok(done.rows_affected())
    }

    /// Runs a statement without values.
    pub(super) fn say(&mut self, sql: &str) -> Result<(), OutputError> {
        self.run(sql.to_owned(), SqliteArguments::default())?;
        Ok(())
    }

    /// Runs a statement without values, and gives false when SQLite does not understand it or a rule of the database is
    /// against it. Everything else that can go wrong is an error.
    pub(super) fn accepts(&mut self, sql: &str) -> Result<bool, OutputError> {
        let connection = self.connection.as_mut().ok_or(OutputError::Write)?;
        let query = sqlx::query(AssertSqlSafe(sql.to_owned()));
        match self.runtime.block_on(query.execute(connection)) {
            Ok(_) => Ok(true),
            Err(error) if matches!(code(&error), Some(1 | 19)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn rows(
        &mut self,
        sql: String,
        arguments: SqliteArguments,
    ) -> Result<Vec<SqliteRow>, OutputError> {
        let connection = self.connection.as_mut().ok_or(OutputError::Write)?;
        let query = sqlx::query_with(AssertSqlSafe(sql), arguments);
        Ok(self.runtime.block_on(query.fetch_all(connection))?)
    }

    /// The first column of all rows.
    pub(super) fn texts(
        &mut self,
        sql: String,
        arguments: SqliteArguments,
    ) -> Result<Vec<String>, OutputError> {
        let rows = self.rows(sql, arguments)?;
        let texts = rows.iter().map(|row| row.try_get(0));
        Ok(texts.collect::<Result<_, _>>()?)
    }

    /// The numbers of the first row.
    pub(super) fn numbers<const N: usize>(
        &mut self,
        sql: String,
        arguments: SqliteArguments,
    ) -> Result<[u64; N], OutputError> {
        let rows = self.rows(sql, arguments)?;
        let row = rows.first().ok_or(OutputError::Write)?;
        let mut numbers = [0; N];
        for (place, number) in numbers.iter_mut().enumerate() {
            let found: i64 = row.try_get(place)?;
            *number = u64::try_from(found).map_err(|_| OutputError::Write)?;
        }
        Ok(numbers)
    }

    pub(super) fn close(&mut self) -> Result<(), OutputError> {
        match self.connection.take() {
            Some(connection) => Ok(self.runtime.block_on(connection.close())?),
            None => Ok(()),
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // After a normal end there is nothing to close. In the other case SQLite takes back what is not complete.
        let _ = self.close();
    }
}

/// Takes the rows of one table.
pub struct TableWriter<'a> {
    open: &'a mut Open,
    /// The tables that are complete, with their rows.
    complete: &'a mut Vec<(String, u64)>,
    name: String,
    indexes: Vec<String>,
    with_number: bool,
    with_marks: bool,
    kept: Vec<Kept>,
    /// The place of the values of one row in the statement.
    row: String,
    /// Rows of a complete statement.
    most: usize,
    waiting: SqliteArguments,
    rows: usize,
    bytes: usize,
    written: u64,
}

impl<'a> TableWriter<'a> {
    /// Takes the rows of a table that is there and has the columns of `table`.
    pub(super) fn new(
        open: &'a mut Open,
        complete: &'a mut Vec<(String, u64)>,
        table: &Table,
        staged: Option<String>,
    ) -> Result<Self, OutputError> {
        let with_marks = staged.is_some();
        let with_number = table.generated.is_some();
        let width = table.columns.len() + usize::from(with_number) + usize::from(with_marks);
        if width == 0 {
            return Err(OutputError::Write);
        }
        Ok(Self {
            open,
            complete,
            indexes: if with_marks {
                Vec::new()
            } else {
                indexes(table)
            },
            name: staged.unwrap_or_else(|| table.name.clone()),
            with_number,
            with_marks,
            kept: table.columns.iter().map(Kept::of).collect(),
            row: format!("({})", vec!["?"; width].join(", ")),
            most: (MOST_VALUES / width).clamp(1, MOST_ROWS),
            waiting: SqliteArguments::default(),
            rows: 0,
            bytes: 0,
            written: 0,
        })
    }

    /// Adds a row. Each value is an exact text, or nothing for an empty cell. `unsaid` has the places of the empty
    /// cells about which the files say nothing, such as `,0,12,`. Only a database that keeps its rows uses it.
    ///
    /// # Errors
    ///
    /// When a value does not fit its column, or the disk is full.
    pub fn row(&mut self, cells: &[Option<&str>], unsaid: Option<&str>) -> Result<(), OutputError> {
        let number = i64::try_from(self.written + 1).map_err(|_| OutputError::Value)?;
        self.numbered(number, cells, unsaid)
    }

    /// The same as [`Self::row`], with the number that the row gets when its table has generated ones.
    ///
    /// # Errors
    ///
    /// As [`Self::row`].
    pub fn numbered(
        &mut self,
        number: i64,
        cells: &[Option<&str>],
        unsaid: Option<&str>,
    ) -> Result<(), OutputError> {
        if cells.len() != self.kept.len() {
            return Err(OutputError::Value);
        }
        self.written += 1;
        if self.with_number {
            add(&mut self.waiting, number)?;
        }
        for (cell, kept) in cells.iter().zip(&self.kept) {
            let Some(text) = cell else {
                add(&mut self.waiting, None::<i64>)?;
                continue;
            };
            match kept {
                Kept::Text => {
                    self.bytes += text.len();
                    add(&mut self.waiting, (*text).to_owned())?;
                }
                Kept::Integer => add(&mut self.waiting, parsed::<i64>(text)?)?,
                Kept::Real => add(&mut self.waiting, parsed::<f64>(text)?)?,
                Kept::Boolean => add(&mut self.waiting, boolean(text)?)?,
            }
        }
        if self.with_marks {
            self.bytes += unsaid.map_or(0, str::len);
            add(&mut self.waiting, unsaid.map(str::to_owned))?;
        }
        self.rows += 1;
        if self.rows >= self.most || self.bytes >= MOST_BYTES {
            self.write()?;
        }
        Ok(())
    }

    fn write(&mut self) -> Result<(), OutputError> {
        if self.rows == 0 {
            return Ok(());
        }
        let rows = vec![self.row.as_str(); self.rows].join(", ");
        let sql = format!("INSERT INTO {} VALUES {rows}", quoted(&self.name));
        self.rows = 0;
        self.bytes = 0;
        let values = std::mem::take(&mut self.waiting);
        self.open.run(sql, values)?;
        Ok(())
    }

    /// Writes the last rows, and gives the number of all.
    ///
    /// # Errors
    ///
    /// When a value does not fit its column, or the disk is full.
    pub fn finish(mut self) -> Result<u64, OutputError> {
        self.write()?;
        // An index over complete rows is faster than one that grows with each row.
        for index in &self.indexes {
            self.open.say(index)?;
        }
        self.complete.push((self.name, self.written));
        Ok(self.written)
    }
}

pub(super) fn parsed<T: std::str::FromStr>(text: &str) -> Result<T, OutputError> {
    text.parse().map_err(|_| OutputError::Value)
}

pub(super) fn boolean(text: &str) -> Result<i64, OutputError> {
    match text {
        "true" => Ok(1),
        "false" => Ok(0),
        _ => Err(OutputError::Value),
    }
}

pub(super) fn add<'t, T>(values: &mut SqliteArguments, value: T) -> Result<(), OutputError>
where
    T: sqlx::Encode<'t, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    values.add(value).map_err(|_| OutputError::Value)
}
