//! How a connection starts, and what must be true before it is used.

use crate::error::{PostgresError, Refusal, refusal};
use crate::session::{Access, Session, Stop, wait};
use ds_recipe::place::{Protection, Server};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use sqlx::{ConnectOptions, Row};
use std::fmt::{self, Debug, Formatter};
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a server can take to answer.
const PATIENCE: Duration = Duration::from_secs(15);
/// The oldest version that works, as the server says it.
const OLDEST: i32 = 140_000;
/// The longest name of Postgres, in bytes.
const LONGEST_NAME: usize = 63;
/// The largest file with certificates.
const LARGEST_AUTHORITY: u64 = 1 << 20;
/// Settings of the shell that `sqlx` reads and that nothing can take back.
const SETTINGS: [&str; 5] = [
    "PGHOSTADDR",
    "PGOPTIONS",
    "PGSSLROOTCERT",
    "PGSSLCERT",
    "PGSSLKEY",
];

/// The password of a user of a server.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    /// Takes the text of a password.
    #[must_use]
    pub const fn new(text: String) -> Self {
        Self(text)
    }

    /// The text, for the place that keeps it.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

/// It never says the password.
impl Debug for Password {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password")
    }
}

/// What a connection is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Only to read.
    Source,
    /// To save tables.
    Destination,
}

/// Connects, and looks if the server can do what it is for. Then the first statement can come.
///
/// # Errors
///
/// When the server cannot be used, with the reason, or when the work was stopped.
pub fn connect(
    server: &Server,
    password: &Password,
    purpose: Purpose,
    stop: Stop,
) -> Result<Session, PostgresError> {
    connect_within(server, password, purpose, stop, PATIENCE)
}

fn connect_within(
    server: &Server,
    password: &Password,
    purpose: Purpose,
    stop: Stop,
    patience: Duration,
) -> Result<Session, PostgresError> {
    let options = options(server, password, |name| std::env::var_os(name).is_some())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| PostgresError::Other(None))?;
    let is_socket = server.host.starts_with('/');
    let start = async {
        if !is_socket {
            let place = (server.host.as_str(), server.port);
            let found = tokio::net::lookup_host(place).await;
            let mut found = found.map_err(|_| Refusal::NoComputer)?;
            found.next().ok_or(Refusal::NoComputer)?;
        }
        options.connect().await.map_err(|error| refusal(&error))
    };
    let start = async {
        let started = tokio::time::timeout(patience, start).await;
        started.unwrap_or(Err(Refusal::NoAnswer))
    };
    let connection = match wait(&runtime, &stop, start) {
        Ok(connection) => connection,
        Err(error) => {
            // The search for a name cannot be stopped, and it can take longer than the patience of a person.
            runtime.shutdown_background();
            return Err(error);
        }
    };
    // A server can also become silent after the greeting.
    let end = Instant::now() + patience;
    let is_stopped = Arc::clone(&stop);
    let either: Stop = Arc::new(move || is_stopped() || Instant::now() >= end);
    let late = |error| match error {
        PostgresError::Stopped if !stop() => Refusal::NoAnswer.into(),
        error => error,
    };
    let mut session = Session::new(runtime, connection, either).map_err(late)?;
    match examine(&mut session, server, purpose) {
        Ok(()) => {
            session.listens_to(stop);
            Ok(session)
        }
        Err(error) => {
            session.close();
            Err(late(error))
        }
    }
}

/// The options of `sqlx`, with nothing from the shell or from the file with the passwords of other programs.
fn options(
    server: &Server,
    password: &Password,
    is_set: impl Fn(&str) -> bool,
) -> Result<PgConnectOptions, Refusal> {
    let names = [&server.database, &server.schema, &server.user];
    let is_name = |name: &&String| {
        !name.is_empty() && name.len() <= LONGEST_NAME && !name.chars().any(char::is_control)
    };
    let is_socket = server.host.starts_with('/') && !server.host.contains(char::is_control);
    let is_host = is_socket || ServerName::try_from(server.host.as_str()).is_ok();
    if !names.iter().all(is_name) || !is_host || server.port == 0 {
        return Err(Refusal::Name);
    }
    if SETTINGS.into_iter().any(is_set) {
        return Err(Refusal::Environment);
    }
    let options = PgConnectOptions::new_without_pgpass()
        .host(&server.host)
        .port(server.port)
        .username(&server.user)
        .password(password.reveal())
        .database(&server.database)
        .application_name("datasmith")
        .statement_cache_capacity(0)
        .disable_statement_logging();
    Ok(match &server.protection {
        Protection::Checked { authority: None } => options.ssl_mode(PgSslMode::VerifyFull),
        Protection::Checked {
            authority: Some(file),
        } => {
            let is_small = fs::metadata(file).is_ok_and(|file| file.len() <= LARGEST_AUTHORITY);
            let content = is_small.then(|| fs::read(file).ok()).flatten();
            let content = content.filter(|content| is_certificate(content));
            let content = content.ok_or(Refusal::AuthorityFile)?;
            options
                .ssl_mode(PgSslMode::VerifyFull)
                .ssl_root_cert_from_pem(content)
        }
        Protection::Unchecked {} => options.ssl_mode(PgSslMode::Require),
        Protection::Off {} => options.ssl_mode(PgSslMode::Disable),
    })
}

/// Whether a file has certificates that TLS can use.
fn is_certificate(content: &[u8]) -> bool {
    let mut store = rustls::RootCertStore::empty();
    let mut all = CertificateDer::pem_slice_iter(content);
    all.all(|one| one.is_ok_and(|one| store.add(one).is_ok())) && !store.is_empty()
}

/// Looks at the version and at the rights before any long work.
fn examine(session: &mut Session, server: &Server, purpose: Purpose) -> Result<(), PostgresError> {
    let version = session.rows("SELECT current_setting('server_version_num')::int4", &[])?;
    let version: i32 = one(&version, 0)?;
    if version < OLDEST {
        return Err(Refusal::TooOld.into());
    }
    session.begin(Access::Read)?;
    let sql = "SELECT current_setting('server_encoding') = 'UTF8', pg_catalog.pg_is_in_recovery(), \
        pg_catalog.has_database_privilege(pg_catalog.current_database(), 'TEMPORARY'), \
        pg_catalog.has_database_privilege(pg_catalog.current_database(), 'CREATE'), \
        s.oid IS NOT NULL, \
        coalesce(pg_catalog.has_schema_privilege(s.oid, 'USAGE'), false), \
        coalesce(pg_catalog.has_schema_privilege(s.oid, 'CREATE'), false) \
        FROM (SELECT 1) one LEFT JOIN pg_catalog.pg_namespace s ON s.nspname = $1";
    let rows = session.rows(sql, &[&server.schema])?;
    session.roll_back()?;
    let is = |place: usize| one::<bool>(&rows, place);
    let (has_schema, can_use, can_create) = (is(4)?, is(5)?, is(6)?);
    let saves = purpose == Purpose::Destination;
    let refusal = if !is(0)? {
        Refusal::Encoding
    } else if saves && is(1)? {
        Refusal::ReadOnly
    } else if saves && !is(2)? {
        Refusal::NoTemporaryRight
    } else if !has_schema && !saves {
        Refusal::NoSchema
    } else if has_schema && !can_use {
        Refusal::NoSchemaRight
    } else if saves && !(can_create || (!has_schema && is(3)?)) {
        Refusal::NoCreateRight
    } else {
        return Ok(());
    };
    Err(refusal.into())
}

fn one<'a, T>(rows: &'a [sqlx::postgres::PgRow], place: usize) -> Result<T, PostgresError>
where
    T: sqlx::Decode<'a, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>,
{
    let row = rows.first().ok_or(PostgresError::Other(None))?;
    Ok(row.try_get(place)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::never;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::channel;

    fn server(protection: Protection) -> Server {
        Server {
            host: "db.example.org".to_owned(),
            port: 5432,
            database: "shop".to_owned(),
            schema: "public".to_owned(),
            user: "reports".to_owned(),
            protection,
        }
    }

    #[test]
    fn a_server_that_becomes_silent_after_the_greeting_is_not_waited_for() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let place = Server {
            host: "127.0.0.1".to_owned(),
            port: listener.local_addr().unwrap().port(),
            ..server(Protection::Off {})
        };
        let (done, end) = channel::<()>();
        let silent = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            assert!(stream.read(&mut [0; 512]).unwrap() > 0);
            // The password is right, and the server is ready.
            stream
                .write_all(b"R\0\0\0\x08\0\0\0\0Z\0\0\0\x05I")
                .unwrap();
            // The connection stays open until the test ends.
            let _ = end.recv();
        });
        let patience = Duration::from_millis(400);
        let purpose = Purpose::Source;
        let answer = connect_within(&place, &Password::default(), purpose, never(), patience);
        let why = answer.err();
        assert!(
            matches!(why, Some(PostgresError::Refused(Refusal::NoAnswer))),
            "{why:?}"
        );
        drop(done);
        silent.join().unwrap();
    }

    #[test]
    fn a_connection_never_gets_weaker_than_the_choice() {
        let mode = |protection| {
            let options = options(&server(protection), &Password::default(), |_| false);
            options.unwrap().get_ssl_mode()
        };
        let checked = mode(Protection::Checked { authority: None });
        assert!(matches!(checked, PgSslMode::VerifyFull));
        assert!(matches!(mode(Protection::Unchecked {}), PgSslMode::Require));
        assert!(matches!(mode(Protection::Off {}), PgSslMode::Disable));
    }

    #[test]
    fn settings_of_the_shell_do_not_change_a_connection_in_silence() {
        let password = Password::new("planted".to_owned());
        let place = server(Protection::Off {});
        let refused = options(&place, &password, |name| name == "PGOPTIONS");
        assert_eq!(refused.unwrap_err(), Refusal::Environment);
        assert_eq!(format!("{password:?}"), "Password");
    }

    #[test]
    fn a_name_that_no_name_can_be_does_not_reach_the_server() {
        let refused = |change: fn(&mut Server)| {
            let mut place = server(Protection::Off {});
            change(&mut place);
            options(&place, &Password::default(), |_| false).unwrap_err()
        };
        assert_eq!(refused(|place| place.schema.clear()), Refusal::Name);
        assert_eq!(refused(|place| place.port = 0), Refusal::Name);
        assert_eq!(
            refused(|place| place.user = "a\0b".to_owned()),
            Refusal::Name
        );
        assert_eq!(
            refused(|place| place.database = "ñ".repeat(32)),
            Refusal::Name
        );
    }

    #[test]
    fn a_file_that_is_no_certificate_is_not_the_authority() {
        let file = std::env::temp_dir().join("datasmith-there-is-no-such-file.pem");
        let place = server(Protection::Checked {
            authority: Some(file),
        });
        let refused = options(&place, &Password::default(), |_| false);
        assert_eq!(refused.unwrap_err(), Refusal::AuthorityFile);
        assert!(!is_certificate(b""));
        assert!(!is_certificate(
            b"-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----"
        ));
    }
}
