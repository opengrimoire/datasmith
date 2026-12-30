//! The commands of the app, as the interface calls them.

#![allow(
    clippy::unwrap_used,
    reason = "a missing part of an answer is a failed test"
)]

mod cases;
mod database;
mod files;
mod folder;
mod formulas;
mod helper;
mod json;
mod local_api;
mod looks;
mod lookup;
mod meaning;
mod months;
mod next;
mod orders;
mod path;
mod pipeline;
mod proposals;
mod protecting;
mod relations;
mod requests;
mod rules;
mod runner;
mod same;
mod saving;
mod schedule;
mod server;
mod shape;
mod spellings;
mod split;
mod steps;
mod suggestions;

use ds_app::{App, Folders};
use ds_project::schedule::Memory;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// More than any work of these tests needs, also on a slow computer.
const PATIENCE: Duration = Duration::from_secs(120);

/// An app whose schedules never reach the system of the computer.
fn app(home: &Path) -> App {
    let folders = Folders {
        data: home.join("data"),
        cache: home.join("cache"),
        documents: home.join("documents"),
    };
    App::new(folders).with_scheduler(Arc::new(Memory::default()))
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

/// Makes a decision about the present project, and does not wait for its rows.
fn change(app: &App, change: &Value) -> Value {
    let revision = call(app, "project", json!({}))["status"]["revision"].clone();
    let input = json!({ "revision": revision, "change": change });
    call(app, "change", input)
}

/// Starts to save, and can accept what the last run asked. The next call of `saving` waits for the end.
fn start(app: &App, accept: bool) -> Value {
    let revision = call(app, "project", json!({}))["status"]["revision"].clone();
    let asked = call(app, "saving", json!({}))["asked"].clone();
    let input = json!({
        "revision": revision,
        "answer": (accept && !asked.is_null()).then(|| json!({ "number": asked, "say": "accept" })),
        "number": "Number", "language": "en",
    });
    call(app, "save", input)
}

/// The last run found the files and the decisions of the one that saved.
fn has_nothing_new(after: &Value) -> bool {
    after["decision"] == Value::Null && after["runs"][0]["outcome"] == "nothingNew"
}

/// Starts to save with an answer to the last question.
fn say(app: &App, asked: &Value, say: &str) -> Value {
    let revision = call(app, "project", json!({}))["status"]["revision"].clone();
    let answer = json!({ "number": asked["asked"], "say": say });
    let input =
        json!({ "revision": revision, "answer": answer, "number": "Number", "language": "en" });
    call(app, "save", input);
    saving(app)
}

/// Puts the proposed tables of all files into the project.
fn add_all(app: &App) -> Value {
    let project = settled(app);
    for draft in project["drafts"].as_array().unwrap() {
        let view = call(app, "draft", json!({ "draft": draft["id"] }));
        assert_eq!(view["problem"], Value::Null);
        let input = json!({ "draft": draft["id"], "tables": view["proposed"] });
        call(app, "add_draft", input);
    }
    settled(app)
}

/// Answers what waits for a person: each guess is right, and a step that does not work goes away.
fn accept_open(app: &App, project: &Value) {
    for table in project["tables"].as_array().unwrap() {
        for step in table["steps"].as_array().unwrap() {
            let kind = if step["broken"].is_null() {
                "accept"
            } else {
                "removeStep"
            };
            if kind == "accept" && step["open"] != true {
                continue;
            }
            let revision = call(app, "project", json!({}))["status"]["revision"].clone();
            let answer = json!({ "type": kind, "table": table["id"], "step": step["id"] });
            // An answer before can take this step away too.
            let _ = app.call("change", json!({ "revision": revision, "change": answer }));
        }
    }
    settled(app);
}

/// Each row that was read has one place.
fn balances(count: &Value) {
    let part = |name: &str| count[name].as_u64().unwrap();
    let parts = part("saved") + part("joined") + part("setAside") + part("removed");
    assert_eq!(part("read"), parts, "{count}");
}

fn named<'a>(items: &'a Value, name: &str) -> &'a Value {
    let mut items = items.as_array().unwrap().iter();
    items.find(|item| item["name"] == name).unwrap()
}

/// Opens a cell as the editor does, and changes it.
fn repair(app: &App, project: &Value, cell: &Value, to: &str) {
    let mut input = cell.clone();
    input["revision"] = project["status"]["revision"].clone();
    let opened = call(app, "cell", input.clone());
    input["from"] = opened["from"].clone();
    input["stored"] = opened["stored"].clone();
    input["to"] = to.into();
    call(app, "repair", input);
}

fn step_of<'a>(table: &'a Value, column: &Value, kind: &str) -> &'a Value {
    let mut steps = table["steps"].as_array().unwrap().iter();
    let is_it = |step: &&Value| step["action"]["type"] == kind && step["columns"][0] == *column;
    steps.find(is_it).unwrap()
}

fn write(home: &Path, name: &str, text: &str) -> PathBuf {
    let path = home.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// The answer to a question with one number.
fn number(place: &Path, sql: &str) -> i64 {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = SqliteConnectOptions::new().filename(place);
        let mut connection = options.connect().await.unwrap();
        let sql = AssertSqlSafe(sql.to_owned());
        let found = sqlx::query_scalar(sql).fetch_one(&mut connection).await;
        connection.close().await.unwrap();
        found.unwrap()
    })
}

/// Changes a database as another program does it.
fn run(place: &Path, sql: &str) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = SqliteConnectOptions::new().filename(place);
        let mut connection = options.connect().await.unwrap();
        let sql = AssertSqlSafe(sql.to_owned());
        sqlx::raw_sql(sql).execute(&mut connection).await.unwrap();
        connection.close().await.unwrap();
    });
}

/// The files below a folder that have a text. Windows does not let anybody read the empty file that locks a project,
/// and also not the working data of an open project, so a test closes the project before it looks there.
fn files_with(folder: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_with(&path, text));
        } else if path.metadata().unwrap().len() > 0
            && String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(text)
        {
            found.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    found
}

/// The first rows of a view, all columns.
fn page(app: &App, project: &Value, table: &Value, view: &Value) -> Value {
    let input = json!({
        "revision": project["status"]["revision"], "table": table["id"], "view": view,
        "row": 0, "rows": 200, "column": 0, "columns": 20,
    });
    let start = Instant::now();
    loop {
        let page = call(app, "table_page", input.clone());
        if page["settled"] == true {
            return page;
        }
        assert!(start.elapsed() < PATIENCE, "the rows do not come");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_licenses_of_an_installed_app_are_shown_and_another_program_has_none() {
    let home = tempfile::tempdir().unwrap();
    let alone = call(&app(home.path()), "licenses", json!({}));
    assert_eq!(alone["text"], Value::Null, "{alone}");
    let file = home.path().join("licenses.txt");
    std::fs::write(&file, "Apache License").unwrap();
    let installed = app(home.path()).with_licenses(file);
    let view = call(&installed, "licenses", json!({}));
    assert_eq!(view["text"], "Apache License", "{view}");
}
