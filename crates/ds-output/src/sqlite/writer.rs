//! Writes the new file, checks it, and gives it the name of the destination.

use super::place::{Found, MAKER, Mark, look, resolve, sync, sync_folder, temporary};
use super::schema::{Kept, create, indexes, quoted};
use crate::OutputError;
use crate::table::Table;
use sqlx::sqlite::{
    SqliteArguments, SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqliteLockingMode,
    SqliteSynchronous,
};
use sqlx::{Arguments, AssertSqlSafe, ConnectOptions, Connection};
use std::path::{Path, PathBuf};
use tempfile::TempPath;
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
        let code = error
            .as_database_error()
            .and_then(|error| error.code()?.parse::<i32>().ok())
            // The higher bits have details.
            .map(|code| code & 0xff);
        match (code, error) {
            (Some(5 | 6), _) => Self::InUse,
            (Some(3 | 8 | 14), _) => Self::Denied,
            (Some(13), _) => Self::Full,
            // Too long, a constraint, or another type.
            (Some(18..=20), _) => Self::Value,
            (_, sqlx::Error::Io(error)) => error.into(),
            _ => Self::Write,
        }
    }
}

/// A connection that closes completely before it goes away. Windows does not remove a file that is open.
struct Open {
    connection: Option<SqliteConnection>,
    runtime: Runtime,
}

impl Open {
    fn close(&mut self) -> Result<(), OutputError> {
        match self.connection.take() {
            Some(connection) => Ok(self.runtime.block_on(connection.close())?),
            None => Ok(()),
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // After a normal end there is nothing to close. In the other case the file is not used.
        let _ = self.close();
    }
}

/// A new database that is not at its place yet. Without [`Self::finish`], its file goes away.
pub struct Writer {
    // The order matters: the connection closes before the file is removed.
    open: Open,
    temporary: TempPath,
    place: PathBuf,
    before: Found,
    /// What was written: the name of each table and its rows.
    written: Vec<(String, u64)>,
}

impl Writer {
    /// Starts a new database for this place, and remembers what is there now.
    ///
    /// # Errors
    ///
    /// When [`look`] refuses the place, or the system does not allow to write there.
    pub fn new(place: &Path) -> Result<Self, OutputError> {
        let place = resolve(place)?;
        let before = look(&place)?;
        let temporary = TempPath::try_from_path(temporary(&place)?)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(|_| OutputError::Write)?;
        // Nobody else sees this file, and a failure removes it. So it needs no protection of its own.
        let options = SqliteConnectOptions::new()
            .filename(&temporary)
            .journal_mode(SqliteJournalMode::Off)
            .synchronous(SqliteSynchronous::Off)
            .locking_mode(SqliteLockingMode::Exclusive)
            // A table can come before the one that it refers to. The check at the end looks at all of them.
            .foreign_keys(false)
            .statement_cache_capacity(4)
            .disable_statement_logging();
        let connection = runtime.block_on(options.connect())?;
        let open = Open {
            connection: Some(connection),
            runtime,
        };
        let mut writer = Self {
            open,
            temporary,
            place,
            before,
            written: Vec::new(),
        };
        writer.run("BEGIN".to_owned(), SqliteArguments::default())?;
        Ok(writer)
    }

    /// What is at the destination now.
    #[must_use]
    pub const fn before(&self) -> &Found {
        &self.before
    }

    /// The unfinished file. After a crash, [`super::remove_temporary`] removes it.
    #[must_use]
    pub fn temporary(&self) -> &Path {
        &self.temporary
    }

    /// The names inside are quoted by [`super::schema`], and values are arguments.
    fn run(&mut self, sql: String, arguments: SqliteArguments) -> Result<(), OutputError> {
        let Open {
            connection,
            runtime,
        } = &mut self.open;
        let connection = connection.as_mut().ok_or(OutputError::Write)?;
        let query = sqlx::query_with(AssertSqlSafe(sql), arguments);
        runtime.block_on(query.execute(connection))?;
        Ok(())
    }

    /// Creates a table and takes its rows.
    ///
    /// # Errors
    ///
    /// When the table cannot be created.
    pub fn table<'a>(&'a mut self, table: &'a Table) -> Result<TableWriter<'a>, OutputError> {
        self.run(create(table), SqliteArguments::default())?;
        let width = table.columns.len() + usize::from(table.generated.is_some());
        if width == 0 {
            return Err(OutputError::Write);
        }
        Ok(TableWriter {
            writer: self,
            table,
            kept: table.columns.iter().map(Kept::of).collect(),
            row: format!("({})", vec!["?"; width].join(", ")),
            most: (MOST_VALUES / width).clamp(1, MOST_ROWS),
            waiting: SqliteArguments::default(),
            rows: 0,
            bytes: 0,
            written: 0,
        })
    }

    /// Completes the database, and reads it again to check it.
    ///
    /// # Errors
    ///
    /// When the disk is full, or the database does not have what was written.
    pub fn finish(mut self) -> Result<Ready, OutputError> {
        let number = getrandom::u32().map_err(|_| OutputError::Write)? >> 1;
        let none = SqliteArguments::default;
        self.run("COMMIT".to_owned(), none())?;
        self.run(format!("PRAGMA application_id = {MAKER}"), none())?;
        // Two databases with the same number of changes would have the same start without this.
        self.run(format!("PRAGMA user_version = {number}"), none())?;
        let Self {
            mut open,
            temporary,
            place,
            before,
            written,
        } = self;
        open.close()?;
        sync(&temporary)?;
        open.runtime.block_on(check(&temporary, &written))?;
        let Found::Database(mark) = look(&temporary)? else {
            return Err(OutputError::Write);
        };
        Ok(Ready {
            temporary,
            place,
            before,
            mark,
        })
    }
}

/// Reads all pages, keys, conditions and references of a new database, and counts its rows.
async fn check(path: &Path, written: &[(String, u64)]) -> Result<(), OutputError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(true)
        .disable_statement_logging();
    let mut connection = options.connect().await?;
    let found: String = sqlx::query_scalar("PRAGMA integrity_check(1)")
        .fetch_one(&mut connection)
        .await?;
    let lost = sqlx::query("PRAGMA foreign_key_check").fetch_optional(&mut connection);
    let has_lost = lost.await?.is_some();
    let mut is_good = found == "ok" && !has_lost;
    for (table, rows) in written {
        let sql = format!("SELECT count(*) FROM {}", quoted(table));
        let found: i64 = sqlx::query_scalar(AssertSqlSafe(sql))
            .fetch_one(&mut connection)
            .await?;
        is_good &= u64::try_from(found) == Ok(*rows);
    }
    connection.close().await?;
    if is_good {
        Ok(())
    } else {
        Err(OutputError::Write)
    }
}

/// Takes the rows of one table.
pub struct TableWriter<'a> {
    writer: &'a mut Writer,
    table: &'a Table,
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

impl TableWriter<'_> {
    /// Adds a row. Each value is an exact text, or nothing for an empty cell.
    ///
    /// # Errors
    ///
    /// When a value does not fit its column, or the disk is full.
    pub fn row(&mut self, cells: &[Option<&str>]) -> Result<(), OutputError> {
        if cells.len() != self.kept.len() {
            return Err(OutputError::Value);
        }
        self.written += 1;
        if self.table.generated.is_some() {
            let number = i64::try_from(self.written).map_err(|_| OutputError::Value)?;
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
                Kept::Boolean => match *text {
                    "true" => add(&mut self.waiting, 1_i64)?,
                    "false" => add(&mut self.waiting, 0_i64)?,
                    _ => return Err(OutputError::Value),
                },
            }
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
        let sql = format!("INSERT INTO {} VALUES {rows}", quoted(&self.table.name));
        self.rows = 0;
        self.bytes = 0;
        let values = std::mem::take(&mut self.waiting);
        self.writer.run(sql, values)
    }

    /// Writes the last rows, and gives the number of all.
    ///
    /// # Errors
    ///
    /// When a value does not fit its column, or the disk is full.
    pub fn finish(mut self) -> Result<u64, OutputError> {
        self.write()?;
        // An index over complete rows is faster than one that grows with each row.
        for index in indexes(self.table) {
            self.writer.run(index, SqliteArguments::default())?;
        }
        let name = self.table.name.clone();
        self.writer.written.push((name, self.written));
        Ok(self.written)
    }
}

fn parsed<T: std::str::FromStr>(text: &str) -> Result<T, OutputError> {
    text.parse().map_err(|_| OutputError::Value)
}

fn add<'t, T>(values: &mut SqliteArguments, value: T) -> Result<(), OutputError>
where
    T: sqlx::Encode<'t, sqlx::Sqlite> + sqlx::Type<sqlx::Sqlite>,
{
    values.add(value).map_err(|_| OutputError::Value)
}

/// A new database that is complete and correct, and waits to get its place.
pub struct Ready {
    temporary: TempPath,
    place: PathBuf,
    before: Found,
    mark: Mark,
}

impl Ready {
    /// The start of the new database, to know it again.
    #[must_use]
    pub const fn mark(&self) -> &Mark {
        &self.mark
    }

    /// Replaces the old database. Every program sees the old one or the new one, never a part.
    ///
    /// # Errors
    ///
    /// When somebody changed the old database in the meantime, or another program uses it. The old one is still there
    /// then.
    pub fn replace(self) -> Result<Mark, OutputError> {
        if look(&self.place)? != self.before {
            return Err(OutputError::Changed);
        }
        self.temporary.persist(&self.place).map_err(|error| {
            // Windows does not replace a file that a program has open.
            if cfg!(windows) && self.before != Found::Nothing {
                OutputError::InUse
            } else {
                error.error.into()
            }
        })?;
        sync_folder(&self.place);
        Ok(self.mark)
    }
}
