//! One connection and its transaction.

use crate::error::PostgresError;
use sqlx::postgres::{PgArguments, PgConnection, PgCopyIn, PgRow};
use sqlx::{Arguments, AssertSqlSafe, Connection, Row};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

/// About how many bytes of a long answer are in the memory at a time.
const PART: usize = 4 * 1024 * 1024;
/// How many bytes of a long answer are in the memory at most, when the longest row is known.
pub(crate) const MOST_BYTES: usize = 64 * 1024 * 1024;
/// How many bytes an answer has at most that is not read in parts. A stranger's server could send one without an end.
const MOST_ANSWER: usize = 256 * 1024 * 1024;
/// How many rows of a long answer are in the memory at most.
const MOST_ROWS: usize = 10_000;
/// How often a statement that takes long looks if it must stop.
const BEAT: Duration = Duration::from_millis(100);
/// How long the end of a connection can take.
const FAREWELL: Duration = Duration::from_secs(2);
/// What every connection has, also when the server or the user has other settings. Names always say their schema, no
/// policy hides rows in silence, and nothing ends long work.
const SETTINGS: &str = "SET search_path = ''; SET row_security = off; SET standard_conforming_strings = on; \
    SET statement_timeout = 0; SET idle_in_transaction_session_timeout = 0; SET IntervalStyle = 'postgres'";
/// Lets the server see that this program is gone also during a long statement. Not each system can do it.
const WATCH: &str = "SET client_connection_check_interval = '5s'";

/// Says if the work must stop.
pub type Stop = Arc<dyn Fn() -> bool + Send + Sync>;

/// Work that nobody stops.
#[must_use]
pub fn never() -> Stop {
    Arc::new(|| false)
}

/// What a transaction can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// It reads, and everything that it reads is from one moment.
    Read,
    /// It also writes.
    Write,
}

/// A connection. Without the end of its transaction, the server keeps nothing of it.
pub struct Session {
    connection: PgConnection,
    /// Whether an answer did not arrive to its end. Then nobody knows what comes next, and nothing else is asked.
    is_broken: bool,
    stop: Stop,
    runtime: Runtime,
}

impl Session {
    /// Starts to use a connection.
    pub(crate) fn new(
        runtime: Runtime,
        connection: PgConnection,
        stop: Stop,
    ) -> Result<Self, PostgresError> {
        let mut session = Self {
            connection,
            is_broken: false,
            stop,
            runtime,
        };
        session.run(SETTINGS)?;
        match session.run(WATCH) {
            Ok(()) | Err(PostgresError::Value | PostgresError::Other(_)) => Ok(session),
            Err(error) => Err(error),
        }
    }

    /// Runs statements without an answer.
    ///
    /// # Errors
    ///
    /// When the server refuses one, or the connection ended.
    pub fn run(&mut self, sql: &str) -> Result<(), PostgresError> {
        let sql = AssertSqlSafe(sql.to_owned());
        self.ask(async |connection| {
            let done = sqlx::raw_sql(sql).execute(connection).await;
            done.map(|_| ())
        })
    }

    /// Reads the rows of an answer that is small. The values are texts, and the statement says their types.
    ///
    /// # Errors
    ///
    /// When the server refuses it, the connection ended, or the answer is not small.
    pub fn rows(&mut self, sql: &str, values: &[&str]) -> Result<Vec<PgRow>, PostgresError> {
        let mut arguments = PgArguments::default();
        for value in values {
            let added = arguments.add(*value);
            added.map_err(|_| PostgresError::Value)?;
        }
        let sql = AssertSqlSafe(sql.to_owned());
        let mut bytes = 0;
        let answer = self.ask(async |connection| {
            let statement = sqlx::query_with(sql, arguments).persistent(false);
            let rows = statement.try_map(|row: PgRow| {
                bytes += (0..row.len()).map(|cell| length(&row, cell)).sum::<usize>();
                if bytes > MOST_ANSWER {
                    return Err(sqlx::Error::WorkerCrashed);
                }
                Ok(row)
            });
            rows.fetch_all(connection).await
        });
        if bytes > MOST_ANSWER {
            // The rest of the answer is still on its way, so nothing else can be asked here.
            self.is_broken = true;
            return Err(PostgresError::TooLarge);
        }
        answer
    }

    /// Starts a transaction.
    ///
    /// # Errors
    ///
    /// When the server refuses it, or the connection ended.
    pub fn begin(&mut self, access: Access) -> Result<(), PostgresError> {
        self.run(match access {
            Access::Read => "BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY",
            Access::Write => "BEGIN TRANSACTION ISOLATION LEVEL READ COMMITTED READ WRITE",
        })
    }

    /// Runs a statement that changes rows, and says how many.
    pub(crate) fn change(&mut self, sql: &str) -> Result<u64, PostgresError> {
        let sql = AssertSqlSafe(sql.to_owned());
        let done = self.ask(async |connection| {
            let statement = sqlx::query(sql).persistent(false);
            statement.execute(connection).await
        })?;
        Ok(done.rows_affected())
    }

    /// Makes a transaction final.
    ///
    /// # Errors
    ///
    /// When the server refuses it, and then nothing stays. After [`PostgresError::Lost`] and
    /// [`PostgresError::Stopped`], nobody knows if it stays, and [`crate::was_saved`] can tell.
    pub fn commit(&mut self) -> Result<(), PostgresError> {
        self.run("COMMIT")
    }

    /// Gives each row of an answer that can be long to `see`, and only holds some of them at a time. It needs a
    /// transaction. All values are texts.
    ///
    /// # Errors
    ///
    /// When the server refuses it, the connection ended, or `see` returns an error.
    pub(crate) fn each<E: From<PostgresError>>(
        &mut self,
        sql: &str,
        see: impl FnMut(&PgRow) -> Result<(), E>,
    ) -> Result<(), E> {
        self.parts(sql, (100, MOST_ROWS), see)
    }

    /// As [`Session::each`], for rows that others wrote. No row has more bytes than `widest`, so a part never takes
    /// more memory than expected.
    pub(crate) fn each_of<E: From<PostgresError>>(
        &mut self,
        sql: &str,
        widest: usize,
        see: impl FnMut(&PgRow) -> Result<(), E>,
    ) -> Result<(), E> {
        let fits = |bytes: usize| (bytes / widest.max(1)).clamp(1, MOST_ROWS);
        self.parts(sql, (fits(PART), fits(MOST_BYTES)), see)
    }

    fn parts<E: From<PostgresError>>(
        &mut self,
        sql: &str,
        (first, highest): (usize, usize),
        mut see: impl FnMut(&PgRow) -> Result<(), E>,
    ) -> Result<(), E> {
        self.run(&format!("DECLARE long_answer NO SCROLL CURSOR FOR {sql}"))?;
        let mut most = first;
        loop {
            let rows = self.rows(&format!("FETCH {most} FROM long_answer"), &[])?;
            let mut bytes: usize = 0;
            for row in &rows {
                bytes += (0..row.len()).map(|cell| length(row, cell)).sum::<usize>();
                see(row)?;
            }
            if rows.len() < most {
                break;
            }
            let fits = most.saturating_mul(PART) / bytes.max(1);
            most = fits.clamp(1, most * 4).min(highest);
        }
        Ok(self.run("CLOSE long_answer")?)
    }

    /// Starts to send rows to a table.
    pub(crate) fn copy(&mut self, sql: &str) -> Result<Copy<'_>, PostgresError> {
        if self.is_broken {
            return Err(PostgresError::Lost);
        }
        let Self {
            connection,
            is_broken,
            stop,
            runtime,
        } = self;
        *is_broken = true;
        let copy = match wait(runtime, stop, connection.copy_in_raw(sql)) {
            Ok(copy) => copy,
            Err(error) => {
                *is_broken = matches!(error, PostgresError::Stopped | PostgresError::Lost);
                return Err(error);
            }
        };
        Ok(Copy {
            copy,
            is_broken,
            stop,
            runtime,
        })
    }

    /// Ends a transaction, and nothing of it stays.
    ///
    /// # Errors
    ///
    /// When the connection ended. Then nothing stays either.
    pub fn roll_back(&mut self) -> Result<(), PostgresError> {
        self.run("ROLLBACK")
    }

    /// Says goodbye to the server. A connection that is only dropped ends too, but the server notes it as a problem.
    pub fn close(self) {
        if self.is_broken {
            return;
        }
        let Self {
            connection,
            runtime,
            ..
        } = self;
        // The work is done, so an error here changes nothing.
        let _ =
            runtime.block_on(async { tokio::time::timeout(FAREWELL, connection.close()).await });
    }

    /// Changes who can stop the work.
    pub(crate) fn listens_to(&mut self, stop: Stop) {
        self.stop = stop;
    }

    /// Asks something and waits for the complete answer.
    fn ask<T>(
        &mut self,
        question: impl AsyncFnOnce(&mut PgConnection) -> Result<T, sqlx::Error>,
    ) -> Result<T, PostgresError> {
        if self.is_broken {
            return Err(PostgresError::Lost);
        }
        self.is_broken = true;
        let answer = question(&mut self.connection);
        let answer = wait(&self.runtime, &self.stop, answer);
        self.is_broken = matches!(answer, Err(PostgresError::Stopped | PostgresError::Lost));
        answer
    }
}

fn length(row: &PgRow, cell: usize) -> usize {
    let value = row.try_get_raw(cell).ok();
    value
        .and_then(|value| value.as_bytes().ok().map(<[u8]>::len))
        .unwrap_or(0)
}

/// Rows on their way to a table. Without [`Self::finish`], the connection cannot be used anymore.
pub(crate) struct Copy<'a> {
    copy: PgCopyIn<&'a mut PgConnection>,
    is_broken: &'a mut bool,
    stop: &'a Stop,
    runtime: &'a Runtime,
}

impl Copy<'_> {
    /// Sends some bytes.
    pub(crate) fn send(&mut self, bytes: &[u8]) -> Result<(), PostgresError> {
        let sent = self.copy.send(bytes);
        wait(self.runtime, self.stop, async { sent.await.map(|_| ()) })
    }

    /// Ends the rows, and says how many the server has.
    pub(crate) fn finish(self) -> Result<u64, PostgresError> {
        let rows = wait(self.runtime, self.stop, self.copy.finish());
        *self.is_broken = matches!(rows, Err(PostgresError::Stopped | PostgresError::Lost));
        rows
    }
}

/// Waits for an answer, and looks from time to time if the work must stop.
pub(crate) fn wait<T, E>(
    runtime: &Runtime,
    stop: &Stop,
    answer: impl Future<Output = Result<T, E>>,
) -> Result<T, PostgresError>
where
    PostgresError: From<E>,
{
    runtime.block_on(async {
        let mut answer = pin!(answer);
        loop {
            match tokio::time::timeout(BEAT, answer.as_mut()).await {
                Ok(answer) => return Ok(answer?),
                Err(_) if stop() => return Err(PostgresError::Stopped),
                Err(_) => {}
            }
        }
    })
}
