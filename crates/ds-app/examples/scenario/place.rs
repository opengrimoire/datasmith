//! Looks at the finished databases, as a developer does it with another program.

use crate::Outcome;
use ds_postgres::testing::Database;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use std::path::PathBuf;

/// Broken relations and damage in a SQLite file.
const FAULTS_OF_FILE: &str = "SELECT 'a relation of ' || \"table\" FROM pragma_foreign_key_check \
    UNION ALL SELECT integrity_check FROM pragma_integrity_check WHERE integrity_check <> 'ok'";
const RELATIONS_OF_FILE: &str = "SELECT DISTINCT m.name || ' to ' || f.\"table\" \
    FROM sqlite_schema m, pragma_foreign_key_list(m.name) f WHERE m.type = 'table' ORDER BY 1";
/// Constraints that the server did not check.
const FAULTS_OF_SERVER: &str = "SELECT conname::text FROM pg_catalog.pg_constraint \
    WHERE connamespace = 'public'::regnamespace AND NOT convalidated";
const RELATIONS_OF_SERVER: &str = "SELECT s.relname || ' to ' || t.relname \
    FROM pg_catalog.pg_constraint c JOIN pg_catalog.pg_class s ON s.oid = c.conrelid \
    JOIN pg_catalog.pg_class t ON t.oid = c.confrelid \
    WHERE c.contype = 'f' AND c.connamespace = 'public'::regnamespace ORDER BY 1";

/// Where the tables of the company go.
pub enum Place {
    /// A SQLite file.
    File(PathBuf),
    /// A schema of a Postgres server.
    Server(Box<Database>),
}

impl Place {
    /// The first column of an answer. `@` before a table says that it is one of the project.
    pub fn texts(&self, sql: &str) -> Outcome<Vec<String>> {
        match self {
            Self::File(path) => file(path, &sql.replace('@', "")),
            Self::Server(database) => Ok(database.texts(&sql.replace('@', "public."))),
        }
    }

    /// The rows of a table, each as one text.
    pub fn rows(&self, table: &str) -> Outcome<Vec<String>> {
        let sql = match self {
            Self::File(_) => {
                let cells = format!(
                    "SELECT group_concat('coalesce(CAST(\"' || name || '\" AS TEXT), '''')', ' || ''|'' || ') \
                     FROM pragma_table_info('{table}')"
                );
                format!("SELECT {} FROM @{table}", self.texts(&cells)?.concat())
            }
            Self::Server(_) => format!("SELECT to_jsonb(one)::text FROM @{table} one"),
        };
        self.texts(&sql)
    }

    /// What the form of a server says about it.
    pub fn form(&self) -> Option<Value> {
        let Self::Server(database) = self else {
            return None;
        };
        let server = &database.server;
        Some(json!({
            "host": server.host, "port": server.port, "database": server.database, "schema": server.schema,
            "user": server.user, "protection": "off", "authority": null, "password": database.password.reveal(),
        }))
    }

    /// What breaks a rule of the database.
    pub fn faults(&self) -> Outcome<Vec<String>> {
        self.texts(match self {
            Self::File(_) => FAULTS_OF_FILE,
            Self::Server(_) => FAULTS_OF_SERVER,
        })
    }

    /// Each relation, as "orders to client".
    pub fn relations(&self) -> Outcome<Vec<String>> {
        self.texts(match self {
            Self::File(_) => RELATIONS_OF_FILE,
            Self::Server(_) => RELATIONS_OF_SERVER,
        })
    }
}

fn file(path: &PathBuf, sql: &str) -> Outcome<Vec<String>> {
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    runtime.block_on(async {
        let options = SqliteConnectOptions::new().filename(path).read_only(true);
        let mut connection = options.connect().await?;
        let query = sqlx::query_scalar(AssertSqlSafe(sql.to_owned()));
        let texts = query.fetch_all(&mut connection).await?;
        connection.close().await?;
        Ok(texts)
    })
}
