//! A real server for tests. `scripts/postgres.ts` starts it and says where it is.

use crate::{Password, Purpose, connect, never};
use ds_recipe::place::{Protection, Server};
use sqlx::Row;
use std::env::{self, VarError};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

/// The name of the settings without their last word.
const SETTINGS: &str = "DATASMITH_TEST_POSTGRES";
/// The user that can do everything.
const OWNER: &str = "postgres";
/// The port in the name of the socket: the one of the server inside its container.
const SOCKET_PORT: u16 = 5432;

static NEXT: AtomicU32 = AtomicU32::new(1);

/// A new database without tables, that no other test uses.
pub struct Database {
    /// Where it is. The user can do everything.
    pub server: Server,
    /// The password of the user.
    pub password: Password,
    /// The certificate of the authority of the server.
    pub authority: PathBuf,
    /// The folder with the socket of the server.
    pub socket: PathBuf,
}

fn setting(name: &str) -> Option<String> {
    match env::var(format!("{SETTINGS}_{name}")) {
        Ok(value) => Some(value),
        Err(VarError::NotPresent) => None,
        Err(VarError::NotUnicode(_)) => panic!("{SETTINGS}_{name} is not a text"),
    }
}

impl Database {
    /// Makes a database, or says that the test does nothing when no server is there.
    ///
    /// # Panics
    ///
    /// When the server is there and does not work.
    #[must_use]
    pub fn new() -> Option<Self> {
        Self::make(false)
    }

    /// The same through the socket in the file system, for a program that has no network.
    ///
    /// # Panics
    ///
    /// When the server is there and does not work.
    #[must_use]
    pub fn by_socket() -> Option<Self> {
        Self::make(true)
    }

    fn make(is_by_socket: bool) -> Option<Self> {
        let Some(port) = setting("PORT") else {
            eprintln!("skipped: no server of Postgres, see scripts/postgres.ts");
            return None;
        };
        let needed = |name| setting(name).unwrap_or_else(|| panic!("{SETTINGS}_{name} is missing"));
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("test_{}_{number}", std::process::id());
        let socket = needed("SOCKET");
        let (host, port) = if is_by_socket {
            (socket.clone(), SOCKET_PORT)
        } else {
            ("127.0.0.1".to_owned(), port.parse().unwrap())
        };
        let mut database = Self {
            server: Server {
                host,
                port,
                database: OWNER.to_owned(),
                schema: "public".to_owned(),
                user: OWNER.to_owned(),
                protection: Protection::Off {},
            },
            password: Password::new(needed("PASSWORD")),
            authority: PathBuf::from(needed("AUTHORITY")),
            socket: PathBuf::from(socket),
        };
        database.run(&format!("CREATE DATABASE {name} TEMPLATE template0"));
        database.server.database = name;
        Some(database)
    }

    /// Runs statements as the owner, in a connection of their own.
    ///
    /// # Panics
    ///
    /// When the server refuses one.
    pub fn run(&self, sql: &str) {
        let mut session = connect(&self.server, &self.password, Purpose::Source, never()).unwrap();
        session.run("SET lock_timeout = '10s'").unwrap();
        session.run(sql).unwrap();
        session.close();
    }

    /// The first column of an answer, which must be texts. A value that is not there is `NULL`.
    ///
    /// # Panics
    ///
    /// When the server refuses it.
    #[must_use]
    pub fn texts(&self, sql: &str) -> Vec<String> {
        let mut session = connect(&self.server, &self.password, Purpose::Source, never()).unwrap();
        let rows = session.rows(sql, &[]).unwrap();
        session.close();
        let text = |row: &sqlx::postgres::PgRow| row.get::<Option<String>, _>(0);
        let texts = rows.iter().map(text);
        texts
            .map(|text| text.unwrap_or_else(|| "NULL".to_owned()))
            .collect()
    }

    /// Makes a user without rights, and gives the same place with this user.
    ///
    /// # Panics
    ///
    /// When the server refuses it.
    #[must_use]
    pub fn person(&self, password: &str) -> Server {
        let user = format!("{}_person", self.server.database);
        self.run(&format!("CREATE ROLE {user} LOGIN PASSWORD '{password}'"));
        Server {
            user,
            ..self.server.clone()
        }
    }
}
