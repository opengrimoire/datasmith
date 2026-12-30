//! What a real server answers, and what a person learns from it.
#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use ds_postgres::testing::Database;
use ds_postgres::{Access, Password, PostgresError, Purpose, Refusal, Session, connect, never};
use ds_recipe::place::{Protection, Server};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn refused(server: &Server, password: &Password, purpose: Purpose) -> Refusal {
    match connect(server, password, purpose, never()) {
        Ok(_) => panic!("the server can be used"),
        Err(PostgresError::Refused(why)) => why,
        Err(error) => panic!("another error: {error:?}"),
    }
}

fn to_save(database: &Database, server: &Server) -> Result<Session, PostgresError> {
    connect(server, &database.password, Purpose::Destination, never())
}

/// A program that is not Postgres, which gives one answer to the first question.
fn stranger(answer: &'static [u8]) -> Server {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0; 64]);
        let _ = stream.write_all(answer);
    });
    Server {
        host: "127.0.0.1".to_owned(),
        port,
        database: "shop".to_owned(),
        schema: "public".to_owned(),
        user: "reports".to_owned(),
        protection: Protection::Checked { authority: None },
    }
}

#[test]
fn something_that_is_not_postgres_is_named() {
    let password = Password::default();
    let why = |answer| refused(&stranger(answer), &password, Purpose::Source);
    assert_eq!(why(b"N"), Refusal::NoTls);
    assert_eq!(
        why(b"HTTP/1.1 400 Bad Request\r\n\r\n"),
        Refusal::NotPostgres
    );
    assert_eq!(why(b""), Refusal::NotPostgres);
    let closed = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut place = stranger(b"");
    place.port = closed.local_addr().unwrap().port();
    drop(closed);
    assert_eq!(
        refused(&place, &password, Purpose::Source),
        Refusal::NoServer
    );
    place.host = "there-is-no-such-computer.invalid".to_owned();
    assert_eq!(
        refused(&place, &password, Purpose::Source),
        Refusal::NoComputer
    );
}

#[test]
fn the_certificate_is_checked_unless_the_person_says_no() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut place = Server {
        host: "localhost".to_owned(),
        ..database.server.clone()
    };
    let why = |place: &Server| refused(place, &database.password, Purpose::Destination);
    place.protection = Protection::Checked { authority: None };
    assert_eq!(why(&place), Refusal::Authority);
    place.protection = Protection::Checked {
        authority: Some(database.authority.clone()),
    };
    to_save(&database, &place).unwrap().close();
    place.host = "127.0.0.1".to_owned();
    assert_eq!(why(&place), Refusal::OtherComputer);
    place.protection = Protection::Unchecked {};
    let mut session = to_save(&database, &place).unwrap();
    let sql = "SELECT ssl FROM pg_catalog.pg_stat_ssl WHERE pid = pg_catalog.pg_backend_pid()";
    let rows = session.rows(sql, &[]).unwrap();
    assert!(sqlx::Row::get::<bool, _>(&rows[0], 0));
}

#[test]
fn a_socket_of_this_computer_works_too() {
    let Some(database) = Database::new() else {
        return;
    };
    let place = Server {
        host: database.socket.to_str().unwrap().to_owned(),
        port: 5432,
        ..database.server.clone()
    };
    to_save(&database, &place).unwrap().close();
}

#[test]
fn a_wrong_login_or_database_is_named() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut place = database.server.clone();
    let wrong = Password::new("planted-5512".to_owned());
    assert_eq!(refused(&place, &wrong, Purpose::Source), Refusal::Login);
    place.database = "there_is_none".to_owned();
    let why = refused(&place, &database.password, Purpose::Source);
    assert_eq!(why, Refusal::NoDatabase);
}

#[test]
fn a_missing_right_is_named_before_the_work() {
    let Some(database) = Database::new() else {
        return;
    };
    let password = Password::new("reports".to_owned());
    let mut person = database.person(password.reveal());
    let name = &database.server.database;
    let user = person.user.clone();
    let why = |place: &Server, purpose| refused(place, &password, purpose);
    assert_eq!(why(&person, Purpose::Destination), Refusal::NoCreateRight);
    connect(&person, &password, Purpose::Source, never()).unwrap();

    database.run(&format!("GRANT CREATE ON SCHEMA public TO {user}"));
    connect(&person, &password, Purpose::Destination, never()).unwrap();
    database.run(&format!("REVOKE TEMPORARY ON DATABASE {name} FROM PUBLIC"));
    assert_eq!(
        why(&person, Purpose::Destination),
        Refusal::NoTemporaryRight
    );
    database.run(&format!("GRANT TEMPORARY ON DATABASE {name} TO PUBLIC"));

    person.schema = "reports".to_owned();
    assert_eq!(why(&person, Purpose::Source), Refusal::NoSchema);
    assert_eq!(why(&person, Purpose::Destination), Refusal::NoCreateRight);
    database.run("CREATE SCHEMA reports");
    assert_eq!(why(&person, Purpose::Source), Refusal::NoSchemaRight);
    database.run(&format!(
        "DROP SCHEMA reports; GRANT CREATE ON DATABASE {name} TO {user}"
    ));
    connect(&person, &password, Purpose::Destination, never()).unwrap();
}

#[test]
fn texts_that_are_not_unicode_are_refused() {
    let Some(database) = Database::new() else {
        return;
    };
    let name = format!("{}_old", database.server.database);
    database.run(&format!(
        "CREATE DATABASE {name} TEMPLATE template0 ENCODING 'LATIN1' LOCALE 'C'"
    ));
    let place = Server {
        database: name,
        ..database.server.clone()
    };
    let why = refused(&place, &database.password, Purpose::Source);
    assert_eq!(why, Refusal::Encoding);
}

#[test]
fn settings_of_the_user_do_not_change_what_a_statement_means() {
    let Some(database) = Database::new() else {
        return;
    };
    let user = &database.server.user;
    let name = &database.server.database;
    for setting in [
        "standard_conforming_strings = off",
        "statement_timeout = 200",
        "search_path = other",
        "DateStyle = 'SQL, DMY'",
        "default_transaction_read_only = on",
    ] {
        database.run(&format!(
            "SET default_transaction_read_only = off; ALTER ROLE {user} IN DATABASE {name} SET {setting}"
        ));
    }
    let mut session = to_save(&database, &database.server).unwrap();
    session.begin(Access::Write).unwrap();
    session
        .run("CREATE TABLE public.t (day date); INSERT INTO public.t VALUES ('2026-03-04')")
        .unwrap();
    session.run("SELECT pg_catalog.pg_sleep(0.4)").unwrap();
    let rows = session
        .rows(r"SELECT day::text || 'a\b' FROM public.t", &[])
        .unwrap();
    assert_eq!(sqlx::Row::get::<String, _>(&rows[0], 0), r"2026-03-04a\b");
    session.roll_back().unwrap();
    session.close();
}

#[test]
fn a_long_statement_stops_when_the_person_says_so() {
    let Some(database) = Database::new() else {
        return;
    };
    let stops = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&stops);
    let stop = Arc::new(move || stop.load(Ordering::Relaxed));
    let mut session = connect(&database.server, &database.password, Purpose::Source, stop).unwrap();
    let start = Instant::now();
    stops.store(true, Ordering::Relaxed);
    let answer = session.run("SELECT pg_catalog.pg_sleep(30)");
    assert_eq!(answer, Err(PostgresError::Stopped));
    assert!(start.elapsed() < Duration::from_secs(5));
    // Nobody knows what the server says next, so nothing else is asked.
    assert_eq!(session.run("SELECT 1"), Err(PostgresError::Lost));
}

#[test]
fn an_error_never_says_a_value() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut session = to_save(&database, &database.server).unwrap();
    session.run("CREATE TABLE public.t (code integer)").unwrap();
    let error = session.rows(
        "INSERT INTO public.t VALUES ($1::integer)",
        &["planted-8841"],
    );
    let error = error.err().unwrap();
    assert_eq!(error, PostgresError::Value);
    assert!(!format!("{error} {error:?}").contains("planted"));
    // The connection still works after an error of the server.
    session.run("SELECT 1").unwrap();
}

#[test]
fn an_answer_without_an_end_does_not_fill_the_memory() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut session = to_save(&database, &database.server).unwrap();
    let endless = "SELECT repeat('x', 1000000) FROM generate_series(1, 1000000)";

    let answer = session.rows(endless, &[]);

    assert!(matches!(answer, Err(PostgresError::TooLarge)));
    assert!(matches!(
        session.rows("SELECT 1", &[]),
        Err(PostgresError::Lost)
    ));
}
