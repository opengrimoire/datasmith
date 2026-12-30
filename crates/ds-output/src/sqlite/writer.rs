//! Writes the new file, checks it, and gives it the name of the destination.

use super::place::{self, Found, MAKER, Mark, look, resolve, sync, sync_folder};
use super::rows::{Open, TableWriter};
use super::schema::{create, quoted};
use crate::OutputError;
use crate::table::Table;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteLockingMode, SqliteSynchronous};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use std::path::{Path, PathBuf};
use tempfile::TempPath;

/// How to fill a file that nobody else sees. A failure removes it, so it needs no protection of its own.
pub(super) fn alone(file: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(file)
        .journal_mode(SqliteJournalMode::Off)
        .synchronous(SqliteSynchronous::Off)
        .locking_mode(SqliteLockingMode::Exclusive)
        // A table can come before the one that it refers to. The check at the end looks at all of them.
        .foreign_keys(false)
        .statement_cache_capacity(4)
        .disable_statement_logging()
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
    /// Starts a new database for this place, and remembers what is there now. `temporary` is a name of
    /// [`super::unfinished`].
    ///
    /// # Errors
    ///
    /// When [`look`] refuses the place, or the system does not allow to write there.
    pub fn new(place: &Path, temporary: &Path) -> Result<Self, OutputError> {
        let place = resolve(place)?;
        let before = look(&place)?;
        place::create(temporary, &place)?;
        let temporary = TempPath::try_from_path(temporary)?;
        let mut open = Open::new(&alone(&temporary))?;
        open.say("BEGIN")?;
        Ok(Self {
            open,
            temporary,
            place,
            before,
            written: Vec::new(),
        })
    }

    /// What is at the destination now.
    #[must_use]
    pub const fn before(&self) -> &Found {
        &self.before
    }

    /// Creates a table and takes its rows.
    ///
    /// # Errors
    ///
    /// When the table cannot be created.
    pub fn table(&mut self, table: &Table) -> Result<TableWriter<'_>, OutputError> {
        self.open.say(&create(table))?;
        TableWriter::new(&mut self.open, &mut self.written, table, None)
    }

    /// Completes the database, and reads it again to check it.
    ///
    /// # Errors
    ///
    /// When the disk is full, or the database does not have what was written.
    pub fn finish(mut self) -> Result<Ready, OutputError> {
        let number = getrandom::u32().map_err(|_| OutputError::Write)? >> 1;
        self.open.say("COMMIT")?;
        self.open.say(&format!("PRAGMA application_id = {MAKER}"))?;
        // Two databases with the same number of changes would have the same start without this.
        self.open.say(&format!("PRAGMA user_version = {number}"))?;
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
