//! The working data of a project: one connection, and a way to stop what it does.

use crate::pages::POSITION;
use crate::{EngineError, Resources, open, quote};
use duckdb::{Connection, InterruptHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The start of the name of a table that is not complete.
const UNFINISHED: &str = "unfinished_";
/// Facts about the working tables, such as the columns that a file had.
const NOTES: &str = "notes";

/// The open working data.
pub struct Work {
    connection: Connection,
    folder: PathBuf,
    threads: usize,
    signal: Arc<Signal>,
}

/// What the thread that works and the one that watches it share.
#[derive(Default)]
struct Signal {
    stopped: AtomicBool,
    all: AtomicU64,
    done: AtomicU64,
}

impl Work {
    /// Opens the working data and removes the tables that an earlier run did not finish.
    ///
    /// # Errors
    ///
    /// As [`open`].
    pub fn open(folder: &Path, file: &str, resources: Resources) -> Result<Self, EngineError> {
        let connection = open(folder, file, resources)?;
        let work = Self {
            connection,
            folder: folder.to_path_buf(),
            threads: resources.threads.max(1),
            signal: Arc::default(),
        };
        work.connection.execute_batch(&format!(
            "CREATE TABLE IF NOT EXISTS {NOTES} (name VARCHAR PRIMARY KEY, content VARCHAR NOT NULL)"
        ))?;
        for table in work.tables()? {
            if table.starts_with(UNFINISHED) {
                work.remove(&table)?;
            }
        }
        Ok(work)
    }

    /// Another connection to the same data, with its own stop and its own progress. A page can then be read while a
    /// job works, and a stop only reaches the job that it was meant for.
    ///
    /// # Errors
    ///
    /// When the engine cannot give one.
    pub fn another(&self) -> Result<Self, EngineError> {
        Ok(Self {
            connection: self.connection.try_clone()?,
            folder: self.folder.clone(),
            threads: self.threads,
            signal: Arc::default(),
        })
    }

    /// Another connection for a thread that does a part of the same job. A stop of the job reaches it at the next
    /// [`Work::check`].
    ///
    /// # Errors
    ///
    /// When the engine cannot give one.
    pub fn helper(&self) -> Result<Self, EngineError> {
        Ok(Self {
            connection: self.connection.try_clone()?,
            folder: self.folder.clone(),
            threads: self.threads,
            signal: Arc::clone(&self.signal),
        })
    }

    /// The connection, for the modules of this crate and for pages.
    #[must_use]
    pub const fn connection(&self) -> &Connection {
        &self.connection
    }

    /// The folder of the working data. A job can keep a file there that is as private as the data.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The threads that a job can use.
    #[must_use]
    pub const fn threads(&self) -> usize {
        self.threads
    }

    /// Something that another thread can use to stop the work.
    #[must_use]
    pub fn stopper(&self) -> Stopper {
        Stopper {
            handle: self.connection.interrupt_handle(),
            signal: Arc::clone(&self.signal),
        }
    }

    /// Says how many cells the next work converts.
    pub(crate) fn expect(&self, all: u64) {
        self.signal.done.store(0, Ordering::Relaxed);
        self.signal.all.store(all, Ordering::Relaxed);
    }

    /// Says that some cells are converted.
    pub(crate) fn advance(&self, cells: u64) {
        self.signal.done.fetch_add(cells, Ordering::Relaxed);
    }

    /// Fails when somebody stopped the work. Long work asks this between its parts.
    ///
    /// # Errors
    ///
    /// Only then.
    pub fn check(&self) -> Result<(), EngineError> {
        if self.signal.stopped.load(Ordering::Acquire) {
            Err(EngineError::Interrupted)
        } else {
            Ok(())
        }
    }

    /// The names of all working tables.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn tables(&self) -> Result<Vec<String>, EngineError> {
        let mut statement = self
            .connection
            .prepare(&format!("SELECT table_name FROM duckdb_tables() WHERE table_name <> '{NOTES}' ORDER BY table_name"))?;
        let names = statement.query_map([], |row| row.get(0))?;
        Ok(names.collect::<Result<_, _>>()?)
    }

    /// True when a table is there and complete.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn has(&self, table: &str) -> Result<bool, EngineError> {
        let sql = "SELECT count(*) > 0 FROM duckdb_tables() WHERE table_name = ?";
        Ok(self.connection.query_row(sql, [table], |row| row.get(0))?)
    }

    /// Removes a table.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn remove(&self, table: &str) -> Result<(), EngineError> {
        let sql = format!("DROP TABLE IF EXISTS {}", quote::name(table));
        Ok(self.connection.execute_batch(&sql)?)
    }

    /// Reads a note that was written with the working data.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn note(&self, name: &str) -> Result<Option<String>, EngineError> {
        let sql = format!("SELECT content FROM {NOTES} WHERE name = ?");
        let mut read = self.connection.prepare(&sql)?;
        let mut found = read.query([name])?;
        Ok(found.next()?.map(|row| row.get(0)).transpose()?)
    }

    /// Writes a note, in place of an earlier one with this name.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn write_note(&self, name: &str, content: &str) -> Result<(), EngineError> {
        let sql = format!("INSERT OR REPLACE INTO {NOTES} VALUES (?, ?)");
        self.connection.execute(&sql, [name, content])?;
        Ok(())
    }

    /// Gives a complete table its name. Until this moment, nobody can take it for a good one.
    ///
    /// Tables are put side by side by their place on the disk, so this proves that the place of each row is its
    /// position, and that no row is missing.
    pub(crate) fn keep(&self, table: &str, rows: u64) -> Result<(), EngineError> {
        let old = quote::name(&unfinished(table));
        let (all, wrong): (u64, u64) = self.connection.query_row(
            &format!(
                "SELECT count(*), count(*) FILTER (WHERE {POSITION} IS DISTINCT FROM rowid) FROM {old}"
            ),
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if (all, wrong) != (rows, 0) {
            self.remove(&unfinished(table))?;
            return Err(EngineError::Query);
        }
        let new = quote::name(table);
        Ok(self.connection.execute_batch(&format!(
            "BEGIN; DROP TABLE IF EXISTS {new}; ALTER TABLE {old} RENAME TO {new}; COMMIT;"
        ))?)
    }
}

/// The name of a table until it is complete.
pub(crate) fn unfinished(table: &str) -> String {
    format!("{UNFINISHED}{table}")
}

/// Stops the work from another thread, and says how far it is.
#[derive(Clone)]
pub struct Stopper {
    handle: Arc<InterruptHandle>,
    signal: Arc<Signal>,
}

impl Stopper {
    /// Stops the running query, and the work that would come after it.
    pub fn stop(&self) {
        self.signal.stopped.store(true, Ordering::Release);
        self.handle.interrupt();
    }

    /// Whether the work must stop, for something that waits outside of the engine.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.signal.stopped.load(Ordering::Acquire)
    }

    /// Cells that are converted or rows that are given, and all of them in the present step. It is zero of zero when there are none.
    #[must_use]
    pub fn progress(&self) -> (u64, u64) {
        let all = self.signal.all.load(Ordering::Relaxed);
        (self.signal.done.load(Ordering::Relaxed).min(all), all)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::Work;
    use crate::{EngineError, Resources};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Working data in its own folder, which goes away with it.
    pub(crate) struct Temporary {
        pub(crate) work: Option<Work>,
        folder: std::path::PathBuf,
    }

    impl Temporary {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("datasmith-work-{}-{number}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            let mut new = Self { work: None, folder };
            new.open();
            new
        }

        pub(crate) fn open(&mut self) {
            self.work = None;
            let resources = Resources {
                memory_mb: 256,
                threads: 3,
                disk_mb: 256,
            };
            self.work = Some(Work::open(&self.folder, "work.duckdb", resources).unwrap());
        }

        pub(crate) fn get(&self) -> &Work {
            self.work.as_ref().unwrap()
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            self.work = None;
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn a_table_that_was_not_finished_is_gone_after_a_restart() {
        let mut data = Temporary::new();
        let sql = "CREATE TABLE unfinished_a (b INTEGER); CREATE TABLE c (b INTEGER)";
        data.get().connection().execute_batch(sql).unwrap();
        data.open();
        assert_eq!(data.get().tables().unwrap(), ["c"]);
        data.get().write_note("c", "one").unwrap();
        data.get().write_note("c", "two").unwrap();
        data.open();
        assert_eq!(data.get().note("c").unwrap().as_deref(), Some("two"));
        assert_eq!(data.get().note("d").unwrap(), None);
        assert!(data.get().has("c").unwrap() && !data.get().has("a").unwrap());
    }

    #[test]
    fn a_stop_only_reaches_its_own_connection() {
        let data = Temporary::new();
        let sql = "CREATE TABLE a (b INTEGER)";
        data.get().connection().execute_batch(sql).unwrap();
        let job = data.get().another().unwrap();
        job.stopper().stop();
        assert_eq!(job.check(), Err(EngineError::Interrupted));
        assert_eq!(data.get().check(), Ok(()));
        let next = data.get().another().unwrap();
        assert_eq!((next.check(), next.has("a")), (Ok(()), Ok(true)));
    }
}
