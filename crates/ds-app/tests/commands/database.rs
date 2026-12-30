//! A database as the source of a project.

use crate::suggestions::suggested;
use crate::{add_all, app, call, has_nothing_new, number, run, saving, settled, start};
use ds_app::{App, DestinationProblem, Problem};
use serde_json::{Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};

/// Nothing in the names or in the few values says that a task belongs to a person.
const SCHEMA: &str = "
    CREATE TABLE staff (nr INTEGER PRIMARY KEY, called TEXT, photo BLOB);
    CREATE TABLE tasks (code TEXT PRIMARY KEY, who INTEGER REFERENCES staff(nr), what TEXT);
    CREATE TABLE drafts (id INTEGER PRIMARY KEY, body TEXT);
    CREATE VIEW busy AS SELECT called FROM staff JOIN tasks ON who = nr;
    INSERT INTO staff VALUES (7, 'Planted Ana', randomblob(500)), (3, 'Total', NULL), (12, 'Eva', NULL);
    INSERT INTO tasks VALUES
        ('T-1', 7, 'Paint'), ('T-2', 7, 'Clean'), ('T-3', 3, 'Paint'), ('T-4', 12, 'Move'), ('T-5', NULL, 'Wait');
";

fn database(home: &Path, sql: &str) -> PathBuf {
    let place = home.join("office.db");
    File::create(&place).unwrap();
    run(&place, sql);
    place
}

fn open(home: &Path, place: &Path) -> (App, Value) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Work" }));
    call(&app, "read_files", json!({ "paths": [place] }));
    let project = settled(&app);
    let draft = &project["drafts"][0]["id"];
    let draft = call(&app, "draft", json!({ "draft": draft }));
    (app, draft)
}

fn relations(project: &Value) -> Vec<&Value> {
    let proposals = project["proposals"].as_array().unwrap().iter();
    proposals
        .filter(|known| known["what"]["type"] == "relation")
        .collect()
}

#[test]
fn a_database_says_what_is_not_read() {
    let home = tempfile::tempdir().unwrap();
    let place = database(home.path(), SCHEMA);
    let (_app, draft) = open(home.path(), &place);
    assert_eq!(draft["problem"], Value::Null);
    assert_eq!(draft["format"], json!({ "type": "database" }));
    let tables = draft["tables"].as_array().unwrap().iter();
    let tables: Vec<_> = tables
        .map(|table| (&table["sheet"], &table["count"]))
        .collect();
    assert_eq!(
        json!(tables),
        json!([["staff", 3], ["tasks", 5]]),
        "a row with the word total is a row"
    );
    let mut left = draft["leftOut"].as_array().unwrap().clone();
    left.sort_by_key(|part| part["table"].to_string());
    assert_eq!(
        json!(left),
        json!([
            { "table": "busy", "column": null, "why": "view" },
            { "table": "drafts", "column": null, "why": "empty" },
            { "table": "staff", "column": "photo", "why": "content" },
        ])
    );
}

#[test]
fn the_keys_and_the_relations_of_a_database_are_proposed() {
    let home = tempfile::tempdir().unwrap();
    let place = database(home.path(), SCHEMA);
    let (app, _) = open(home.path(), &place);
    add_all(&app);
    let project = suggested(&app);
    let found = relations(&project);
    assert_eq!(found.len(), 1, "{}", project["proposals"]);
    assert_eq!(found[0]["certain"], true, "{}", found[0]);
    let input = json!({
        "revision": project["status"]["revision"],
        "proposals": [found[0]["number"]],
    });
    call(&app, "accept_proposals", input);
    settled(&app);
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["decision"], Value::Null, "{after}");
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let saved = home.path().join("work.sqlite");
    let joined = "SELECT count(*) FROM tasks JOIN staff ON who = nr";
    assert_eq!(number(&saved, joined), 4);
    let declared = "SELECT count(*) FROM pragma_foreign_key_list('tasks')";
    assert_eq!(number(&saved, declared), 1);
    let key = "SELECT count(*) FROM pragma_table_info('staff') WHERE name = 'nr' AND pk = 1";
    assert_eq!(number(&saved, key), 1);
    // The project has no value of the database.
    let data = home.path().join("data");
    assert_eq!(crate::files_with(&data, "Planted"), [""; 0]);
}

#[test]
fn a_declared_relation_with_exceptions_is_a_question() {
    let home = tempfile::tempdir().unwrap();
    let place = database(home.path(), SCHEMA);
    run(
        &place,
        "PRAGMA foreign_keys = OFF; INSERT INTO tasks VALUES ('T-6', 99, 'Lost');",
    );
    let (app, _) = open(home.path(), &place);
    add_all(&app);
    let project = suggested(&app);
    let found = relations(&project);
    assert_eq!(found.len(), 1, "{}", project["proposals"]);
    assert_eq!(found[0]["certain"], false, "{}", found[0]);
}

#[test]
fn a_change_that_is_only_in_the_log_of_the_database_is_seen() {
    let home = tempfile::tempdir().unwrap();
    let place = database(home.path(), SCHEMA);
    run(&place, "PRAGMA journal_mode = WAL");
    let (app, _) = open(home.path(), &place);
    add_all(&app);
    let saved = home.path().join("work.sqlite");
    let count = "SELECT count(*) FROM tasks";
    let again = || {
        saving(&app);
        start(&app, false);
        saving(&app)
    };
    let first = again();
    assert_eq!(first["runs"][0]["outcome"], "saved", "{first}");
    assert!(has_nothing_new(&again()));

    let runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = { runtime }.build().unwrap();
    // The other program stays open, so nobody moves its new row from the log to the file.
    let other = runtime.block_on(async {
        use sqlx::ConnectOptions;
        let options = sqlx::sqlite::SqliteConnectOptions::new().filename(&place);
        let mut other = options.connect().await.unwrap();
        sqlx::raw_sql("INSERT INTO tasks VALUES ('T-7', 3, 'Sweep')")
            .execute(&mut other)
            .await
            .unwrap();
        other
    });
    let next = again();
    assert_eq!(next["runs"][0]["outcome"], "saved", "{next}");
    assert_eq!(number(&saved, count), 6);
    runtime.block_on(async move {
        use sqlx::Connection;
        other.close().await.unwrap();
    });
}

#[test]
fn the_database_of_the_source_is_never_the_destination() {
    let home = tempfile::tempdir().unwrap();
    let place = database(home.path(), SCHEMA);
    let (app, _) = open(home.path(), &place);
    add_all(&app);
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    let before = std::fs::read(&place).unwrap();
    start(&app, false);
    let after = saving(&app);
    let is_source = Problem::Destination {
        why: DestinationProblem::IsSource,
    };
    assert_eq!(after["problem"], json!(is_source), "{after}");
    assert_eq!(std::fs::read(&place).unwrap(), before);
}

#[test]
fn declared_keys_count_only_when_the_rows_agree() {
    let home = tempfile::tempdir().unwrap();
    // SQLite permits a key of texts without a value.
    let place = database(
        home.path(),
        "
        CREATE TABLE openings (room INTEGER, day TEXT, note TEXT, PRIMARY KEY (day, room));
        CREATE TABLE visits (nr INTEGER PRIMARY KEY, place INTEGER, moment TEXT,
            FOREIGN KEY (moment, place) REFERENCES openings);
        CREATE TABLE loose (code TEXT PRIMARY KEY, note TEXT);
        INSERT INTO openings VALUES
            (1, '2026-03-01', 'a'), (2, '2026-03-01', 'b'), (1, '2026-03-02', 'a'), (2, '2026-03-02', 'b');
        INSERT INTO visits VALUES (1, 1, '2026-03-01'), (2, 1, '2026-03-02'), (3, 2, '2026-03-02');
        INSERT INTO loose VALUES (NULL, 'x'), (NULL, 'x'), ('L-1', 'y');
        ",
    );
    let (app, _) = open(home.path(), &place);
    add_all(&app);
    let project = suggested(&app);
    let found = relations(&project);
    assert_eq!(found.len(), 1, "{}", project["proposals"]);
    assert_eq!(found[0]["certain"], true, "{}", found[0]);
    let keys = saving(&app)["tables"].clone();
    let columns = |place: usize| keys[place]["key"]["columns"].as_array().map_or(0, Vec::len);
    let mut tables = project["tables"].as_array().unwrap().iter();
    let place = tables.position(|table| {
        table["name"]
            .as_str()
            .unwrap()
            .eq_ignore_ascii_case("openings")
    });
    assert_eq!(columns(place.unwrap()), 2, "{keys}");
    let mut tables = project["tables"].as_array().unwrap().iter();
    let place = tables.position(|table| {
        table["name"]
            .as_str()
            .unwrap()
            .eq_ignore_ascii_case("loose")
    });
    assert_eq!(columns(place.unwrap()), 0, "{keys}");
}

#[test]
fn a_project_with_the_name_of_its_database_gets_another_file() {
    let home = tempfile::tempdir().unwrap();
    let place = home.path().join("work.sqlite");
    File::create(&place).unwrap();
    run(&place, SCHEMA);
    let (app, _) = open(home.path(), &place);
    add_all(&app);
    let other = home.path().join("work_2.sqlite");
    assert_eq!(saving(&app)["place"], json!(other));
}
