//! One connection and its transaction.

use crate::error::PostgresError;
use sqlx::postgres::{PgArguments, PgConnection, PgRow};
use sqlx::{Arguments, AssertSqlSafe, Connection};
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;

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
    /// When the server refuses it, or the connection ended.
    pub fn rows(&mut self, sql: &str, values: &[&str]) -> Result<Vec<PgRow>, PostgresError> {
        let mut arguments = PgArguments::default();
        for value in values {
            let added = arguments.add(*value);
            added.map_err(|_| PostgresError::Value)?;
        }
        let sql = AssertSqlSafe(sql.to_owned());
        self.ask(async |connection| {
            let statement = sqlx::query_with(sql, arguments).persistent(false);
            statement.fetch_all(connection).await
        })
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
