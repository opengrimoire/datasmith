//! Saving a project into its database, through the commands.

#![allow(
    clippy::unwrap_used,
    reason = "a missing part of an answer is a failed test"
)]

use ds_app::{App, DestinationProblem, Folders, Problem};
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// More than any work of these tests needs, also on a slow computer.
const PATIENCE: Duration = Duration::from_secs(120);

fn app(home: &Path) -> App {
    App::new(Folders {
        data: home.join("data"),
        cache: home.join("cache"),
        documents: home.join("documents"),
    })
}

fn call(app: &App, name: &str, input: Value) -> Value {
    app.call(name, input)
        .unwrap_or_else(|problem| panic!("{name}: {problem:?}"))
}

/// Waits until nothing more comes, and gives the project.
fn settled(app: &App) -> Value {
    let start = Instant::now();
    while call(app, "status", json!({}))["busy"] == true {
        assert!(start.elapsed() < PATIENCE, "the work does not end");
        std::thread::sleep(Duration::from_millis(5));
    }
    call(app, "project", json!({}))
}

/// Waits until the keys are known and no run works.
fn saving(app: &App) -> Value {
    call(app, "saving", json!({}));
    settled(app);
    call(app, "saving", json!({}))
}

/// A project with these files, where each table has the columns that it got from its file.
fn project(app: &App, files: &[PathBuf]) -> Value {
    call(app, "create_project", json!({ "name": "Orders of 2026" }));
    call(app, "read_files", json!({ "paths": files }));
    for draft in settled(app)["drafts"].as_array().unwrap() {
        let view = call(app, "draft", json!({ "draft": draft["id"] }));
        let input = json!({ "draft": draft["id"], "tables": view["proposed"] });
        call(app, "add_draft", input);
    }
    let project = settled(app);
    assert_eq!(project["questions"], 0, "{project}");
    project
}

fn change(app: &App, change: &Value) -> Value {
    let revision = call(app, "project", json!({}))["status"]["revision"].clone();
    let input = json!({ "revision": revision, "change": change });
    call(app, "change", input)
}

fn start(app: &App, accept: bool) -> Value {
    let revision = call(app, "project", json!({}))["status"]["revision"].clone();
    let input = json!({ "revision": revision, "accept": accept, "number": "Number" });
    call(app, "save", input)
}

fn write(home: &Path, name: &str, text: &str) -> PathBuf {
    let path = home.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn orders(rows: u32) -> String {
    let row = |row: u32| format!("P-{row:04};Planted{row};{row},50\n");
    let rows: String = (1..=rows).map(row).collect();
    format!("Order;Customer;Price\n{rows}")
}

/// The answer to a question with one number.
fn number(place: &Path, sql: &str) -> i64 {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = SqliteConnectOptions::new().filename(place).read_only(true);
        let mut connection = options.connect().await.unwrap();
        let sql = AssertSqlSafe(sql.to_owned());
        let found = sqlx::query_scalar(sql).fetch_one(&mut connection).await;
        connection.close().await.unwrap();
        found.unwrap()
    })
}

/// The files below a folder that have a text.
fn files_with(folder: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_with(&path, text));
        } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(text) {
            found.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    found
}

#[test]
fn a_project_is_saved_beside_its_file_and_is_the_same_the_next_day() {
    let home = tempfile::tempdir().unwrap();
    let first = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    let key = project(&first, &[file])["key"].clone();
    let place = home.path().join("orders_of_2026.sqlite");

    let before = saving(&first);
    assert_eq!(before["place"], json!(place));
    assert_eq!(before["chosen"], false);
    assert_eq!(before["ready"], true, "{before}");
    assert_eq!(before["runs"], json!([]));
    let table = &before["tables"][0];
    assert_eq!(table["chosen"], false);
    assert_eq!(table["repeated"], 0);
    assert_eq!(table["key"]["type"], "columns");
    assert_eq!(table["key"]["columns"].as_array().unwrap().len(), 1);

    start(&first, false);
    let after = saving(&first);
    assert_eq!(after["problem"], Value::Null);
    assert_eq!(after["decision"], Value::Null);
    assert_eq!(after["chosen"], true);
    assert_eq!(after["tables"][0]["chosen"], true);
    assert_eq!(after["tables"][0]["key"], table["key"]);
    let run = &after["runs"][0];
    assert_eq!(run["outcome"], "saved");
    assert_eq!(run["destination"], json!(place));
    assert_eq!(run["tables"][0]["count"]["saved"], 40);
    let name = settled(&first)["tables"][0]["name"].clone();
    assert_eq!(run["tables"][0]["name"], name);
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 40);
    assert_eq!(
        number(&place, "SELECT count(*) FROM pragma_integrity_check"),
        1
    );

    // One undo takes the key and the destination back together.
    let undone = call(&first, "undo", json!({}));
    assert_eq!(undone["canRedo"], true);
    call(&first, "redo", json!({}));
    settled(&first);
    call(&first, "close_project", json!({}));
    drop(first);

    let second = app(home.path());
    call(&second, "open_project", json!({ "key": key }));
    let next = saving(&second);
    assert_eq!(next["place"], after["place"]);
    assert_eq!(next["tables"], after["tables"]);
    assert_eq!(next["runs"], after["runs"]);

    // The records and the recipe have no value of the file, and also no name of a person.
    let data = home.path().join("data");
    assert_eq!(files_with(&data, "Planted"), [""; 0]);
    assert_eq!(files_with(&data, "P-0001"), [""; 0]);
}

#[test]
fn a_decision_during_a_run_does_not_stop_it() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(4000));
    let project = project(&app, &[file]);
    saving(&app);
    start(&app, false);
    let table = project["tables"][0]["id"].clone();
    for name in ["A", "B", "C"] {
        change(
            &app,
            &json!({ "type": "renameTable", "table": table, "name": name }),
        );
    }
    let after = saving(&app);
    assert_eq!(after["runs"].as_array().unwrap().len(), 1);
    assert_eq!(after["runs"][0]["outcome"], "saved");
    assert_eq!(after["runs"][0]["tables"][0]["count"]["saved"], 4000);
    // The run used the decisions of its start.
    let place = home.path().join("orders_of_2026.sqlite");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 4000);
    assert_eq!(settled(&app)["tables"][0]["name"], "C");
}

#[test]
fn a_database_of_somebody_else_is_only_replaced_after_an_answer() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    start(&app, false);
    saving(&app);

    // The same database for another project.
    let place = home.path().join("orders_of_2026.sqlite");
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    let old = std::fs::read(&place).unwrap();
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(
        asked["decision"],
        json!({ "type": "destination", "changed": false })
    );
    assert_eq!(asked["runs"][0]["outcome"], "needsDecision");
    assert_eq!(asked["runs"][0]["cause"], "destination");
    assert_eq!(std::fs::read(&place).unwrap(), old);

    start(&app, true);
    let saved = saving(&app);
    assert_eq!(saved["decision"], Value::Null);
    assert_eq!(saved["runs"][0]["outcome"], "saved");
    // Nothing waits for an answer now.
    let revision = settled(&app)["status"]["revision"].clone();
    let input = json!({ "revision": revision, "accept": true, "number": "Number" });
    assert_eq!(app.call("save", input), Err(Problem::Stale));

    // A source file is never the destination, and a text is not a database.
    call(&app, "save_to", json!({ "path": file }));
    start(&app, false);
    let refused = saving(&app);
    let why = |why: DestinationProblem| json!({ "code": "destination", "why": why });
    assert_eq!(refused["problem"], why(DestinationProblem::IsSource));
    let text = write(home.path(), "notes.db", "Only a text, and long enough.");
    call(&app, "save_to", json!({ "path": text }));
    start(&app, false);
    let refused = saving(&app);
    assert_eq!(refused["problem"], why(DestinationProblem::NotADatabase));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), orders(40));
}

#[test]
fn rows_without_a_key_get_a_number_and_repeated_keys_are_a_question() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let same = format!("Colour;Size\n{}", "red;small\nblue;small\n".repeat(20));
    let file = write(home.path(), "colours.csv", &same);
    let project = project(&app, &[file]);
    let table = &project["tables"][0];
    let before = saving(&app);
    assert_eq!(
        before["tables"][0]["key"],
        json!({ "type": "generated", "name": null })
    );
    assert_eq!(before["ready"], true);

    // A person can choose a column that does not name each row.
    let colour = &table["columns"][0]["id"];
    let key = json!({ "type": "columns", "columns": [colour] });
    change(
        &app,
        &json!({ "type": "setKey", "table": table["id"], "key": key }),
    );
    let counted = saving(&app);
    assert_eq!(counted["tables"][0]["repeated"], 38);
    start(&app, false);
    let asked = saving(&app);
    let question = json!({ "type": "key", "table": table["id"], "rows": 38 });
    assert_eq!(asked["decision"], question);

    let key = json!({ "type": "generated", "name": "Number" });
    change(
        &app,
        &json!({ "type": "setKey", "table": table["id"], "key": key }),
    );
    let ready = saving(&app);
    assert_eq!(ready["decision"], Value::Null);
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    let place = home.path().join("orders_of_2026.sqlite");
    let sql = "SELECT count(DISTINCT number) FROM colours WHERE number BETWEEN 1 AND 40";
    assert_eq!(number(&place, sql), 40);
}

#[test]
fn a_file_that_changed_on_disk_is_read_again_by_the_run() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    write(home.path(), "orders.csv", &orders(50));
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["tables"][0]["count"]["saved"], 50);
    assert_eq!(settled(&app)["tables"][0]["count"]["saved"], 50);

    // Far fewer rows are a question, and the answer is for this content only.
    write(home.path(), "orders.csv", &orders(10));
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(asked["decision"]["type"], "fewRows");
    assert_eq!(asked["decision"]["now"], 10);
    let place = home.path().join("orders_of_2026.sqlite");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 50);
    start(&app, true);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 10);
}

#[test]
fn the_examples_are_saved_in_the_documents() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("documents")).unwrap();
    let app = app(home.path());
    call(&app, "example", json!({ "name": "Shop", "language": "en" }));
    settled(&app);
    let view = call(&app, "saving", json!({}));
    let place = home.path().join("documents").join("shop.sqlite");
    assert_eq!(view["place"], json!(place));
    assert_eq!(view["ready"], false);
}

#[test]
fn a_repair_is_saved_and_its_texts_stay_in_the_private_file() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    let project = project(&app, &[file]);
    let table = &project["tables"][0];
    call(
        &app,
        "repair",
        json!({
            "revision": project["status"]["revision"], "table": table["id"], "view": { "type": "all" },
            "row": 6, "column": table["columns"][1]["id"], "to": "Repaired person",
        }),
    );
    settled(&app);
    saving(&app);
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    let place = home.path().join("orders_of_2026.sqlite");
    let count = |name: &str| {
        let sql = format!("SELECT count(*) FROM orders WHERE customer = '{name}'");
        number(&place, &sql)
    };
    assert_eq!((count("Planted7"), count("Repaired person")), (0, 1));

    let data = home.path().join("data");
    assert_eq!(files_with(&data, "Planted7"), ["private.json"]);
    assert_eq!(files_with(&data, "Repaired person"), ["private.json"]);
    assert_eq!(files_with(&data, "Planted8"), [""; 0]);
}
