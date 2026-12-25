//! The path of a person through the commands: files, decisions, rows, and the same project the next day.

#![allow(
    clippy::unwrap_used,
    reason = "a missing part of an answer is a failed test"
)]

use ds_app::{App, Folders, Problem};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

/// More than any work of these tests needs, also on a slow computer.
const PATIENCE: Duration = Duration::from_secs(120);

fn app(home: &Path) -> App {
    App::new(Folders {
        data: home.join("data"),
        cache: home.join("cache"),
        documents: home.to_path_buf(),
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

fn change(app: &App, project: &Value, change: &Value) -> Value {
    let input = json!({ "revision": project["status"]["revision"], "change": change });
    call(app, "change", input);
    settled(app)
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

fn balances(table: &Value) {
    let count = &table["count"];
    let part = |name: &str| count[name].as_u64().unwrap();
    let parts = part("saved") + part("joined") + part("setAside") + part("removed");
    assert_eq!(part("read"), parts, "{count}");
}

fn named<'a>(items: &'a Value, name: &str) -> &'a Value {
    let mut items = items.as_array().unwrap().iter();
    items.find(|item| item["name"] == name).unwrap()
}

fn step_of<'a>(table: &'a Value, column: &Value, kind: &str) -> &'a Value {
    let mut steps = table["steps"].as_array().unwrap().iter();
    let is_it = |step: &&Value| step["action"]["type"] == kind && step["columns"][0] == *column;
    steps.find(is_it).unwrap()
}

#[test]
fn from_an_empty_home_to_a_corrected_table() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    assert_eq!(call(&app, "projects", json!({})), json!([]));
    assert_eq!(app.call("project", json!({})), Err(Problem::NothingOpen));

    call(&app, "example", json!({ "name": "Shop", "language": "en" }));
    let drafts = settled(&app);
    assert_eq!(drafts["drafts"].as_array().unwrap().len(), 2);
    let sales = call(&app, "draft", json!({ "draft": 1 }));
    assert_eq!(sales["tables"][0]["header"], json!([3, 3]));
    let raw = json!({ "draft": 1, "sheet": null, "from": 1 });
    assert_eq!(call(&app, "raw_rows", raw.clone()), Value::Null);
    settled(&app);
    let rows = call(&app, "raw_rows", raw);
    assert_eq!(
        rows[0]["cells"][0],
        "Corner Shop: sales of the first quarter"
    );

    let project = add_all(&app);
    assert_eq!(project["drafts"], json!([]));
    let table = named(&project["tables"], "sales");
    balances(table);
    assert_eq!(table["count"]["read"], 161);
    let quantity = named(&table["columns"], "Quantity");
    assert_eq!(quantity["kind"]["type"], "integer", "{quantity}");
    assert_eq!(quantity["strip"]["doesNotFit"], 2);

    // The rows of one reason, with what the step saw.
    let step = step_of(table, &quantity["id"], "setType");
    assert_eq!(step["took"], 2);
    let view = json!({ "type": "taken", "by": { "type": "step", "step": step["id"] } });
    let taken = page(&app, &project, table, &view);
    assert_eq!(taken["total"], 2);
    let text = taken["rows"][0]["cells"][4]["text"].as_str().unwrap();
    assert!(text.ends_with(" pcs"), "{text}");

    // The person sees what a text becomes before it replaces a cell.
    for (text, state) in [("6", "value"), ("6 pcs", "misfit"), (" ", "blank")] {
        let input = json!({ "table": table["id"], "column": quantity["id"], "text": text });
        assert_eq!(call(&app, "try_text", input)["state"], state);
    }

    // A repair changes every equal cell, and the row comes back.
    let before = table["count"]["saved"].as_u64().unwrap();
    call(
        &app,
        "repair",
        json!({
            "revision": project["status"]["revision"], "table": table["id"], "view": view,
            "row": 0, "column": quantity["id"], "to": "6",
        }),
    );
    let project = settled(&app);
    let table = named(&project["tables"], "sales");
    balances(table);
    assert!(table["count"]["saved"].as_u64().unwrap() > before);

    // One change of a type, and back.
    let to_text = json!({
        "type": "setType", "table": table["id"], "column": quantity["id"],
        "to": { "type": "text" }, "misfits": "setAside",
    });
    let old = project["status"]["revision"].clone();
    let changed = change(&app, &project, &to_text);
    let as_text = named(&changed["tables"], "sales");
    balances(as_text);
    assert_eq!(
        named(&as_text["columns"], "Quantity")["kind"]["type"],
        "text"
    );
    let stale = json!({ "revision": old, "change": to_text });
    assert_eq!(app.call("change", stale), Err(Problem::Stale));
    call(&app, "undo", json!({}));
    let project = settled(&app);
    assert_eq!(project["canRedo"], true);
    let table = named(&project["tables"], "sales").clone();
    let all = page(&app, &project, &table, &json!({ "type": "all" }));
    assert_eq!(all["total"], table["count"]["saved"]);

    // The next day everything is the same, without the drafts.
    let key = project["key"].clone();
    call(&app, "close_project", json!({}));
    drop(app);
    let app = self::app(home.path());
    // A damaged file with working data starts again, because it only has what the files and the decisions give.
    let working = home.path().join("cache/projects");
    let working = working.join(key.as_str().unwrap()).join("work.duckdb");
    std::fs::write(working, "damaged").unwrap();
    assert_eq!(call(&app, "projects", json!({}))[0]["name"], "Shop");
    call(&app, "open_project", json!({ "key": key }));
    let again = settled(&app);
    assert_eq!(again["tables"], project["tables"]);
    assert_eq!(again["sources"], project["sources"]);
    let table = named(&again["tables"], "sales");
    assert_eq!(page(&app, &again, table, &json!({ "type": "all" })), all);
}

#[test]
fn a_decision_during_the_work_and_a_stop_leave_a_good_state() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "example", json!({ "name": "Shop", "language": "es" }));
    let project = add_all(&app);
    let table = named(&project["tables"], "ventas").clone();
    let mut now = project;
    // Each decision comes while the tables of the one before are prepared.
    for name in ["A", "B", "C", "D"] {
        let change = json!({ "type": "renameTable", "table": table["id"], "name": name });
        let input = json!({ "revision": now["status"]["revision"], "change": change });
        now = call(&app, "change", input);
    }
    let last = settled(&app);
    balances(named(&last["tables"], "D"));

    call(&app, "prepare", json!({}));
    call(&app, "stop", json!({}));
    let stopped = settled(&app);
    let is_known = [Value::Null, json!({ "code": "stopped" })].contains(&stopped["problem"]);
    assert!(is_known, "{}", stopped["problem"]);
    call(&app, "prepare", json!({}));
    let done = settled(&app);
    assert_eq!(done["problem"], Value::Null);
    balances(named(&done["tables"], "D"));
}

#[test]
fn a_bad_file_and_a_busy_project_have_an_answer() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Empty" }));
    let missing = home.path().join("missing.csv");
    call(&app, "read_files", json!({ "paths": [missing] }));
    let project = settled(&app);
    assert_eq!(project["drafts"][0]["problem"]["code"], "file");
    call(&app, "drop_draft", json!({ "draft": 1 }));
    assert_eq!(settled(&app)["drafts"], json!([]));

    let other = self::app(home.path());
    let key = project["key"].clone();
    let open = other.call("open_project", json!({ "key": key }));
    assert_eq!(open, Err(Problem::InUse));
    let deleted = app.call("delete_project", json!({ "key": key }));
    assert_eq!(deleted, Err(Problem::InUse));
    call(&app, "close_project", json!({}));
    call(&other, "open_project", json!({ "key": key }));
}

fn write(home: &Path, name: &str, text: &str) -> std::path::PathBuf {
    let path = home.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// Rows of orders with dates that prove their order when the day is after the 12th.
fn orders(first_day: u32, rows: u32) -> String {
    let row = |row: u32| {
        let (number, day) = (first_day * 100 + row, first_day + row % 10);
        format!("{number:05};{day:02}/03/2026;{row},50;Shelf \"{row}\"\n")
    };
    let rows: String = (0..rows).map(row).collect();
    format!("Order;Date;Price;Product\n{rows}")
}

#[test]
fn a_second_file_with_the_same_columns_goes_below_the_first() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Orders" }));
    let march = write(home.path(), "march.csv", &orders(11, 30));
    call(&app, "read_files", json!({ "paths": [march] }));
    let project = add_all(&app);
    let table = named(&project["tables"], "march").clone();

    // The evidence of a column, and the other ways to read it.
    let date = &named(&table["columns"], "Date")["id"];
    let input = json!({ "table": table["id"], "column": date });
    let column = call(&app, "column", input.clone());
    assert_eq!(column["typeStep"]["to"]["type"], "date");
    let evidence = &column["shown"]["evidence"];
    assert_eq!(evidence, &json!({ "type": "dayFirst", "rows": 24 }));
    let choices = column["shown"]["choices"].as_array().unwrap();
    assert_eq!(choices.len(), 7);
    assert!(choices.contains(&column["typeStep"]["to"]), "{column}");

    // The same file again, and then one of the next days.
    let copy = write(home.path(), "copy.csv", &orders(11, 30));
    let april = write(home.path(), "april.csv", &orders(18, 20));
    call(&app, "read_files", json!({ "paths": [copy, april] }));
    settled(&app);
    let copy = call(&app, "draft", json!({ "draft": 2 }));
    assert_eq!(copy["already"], "march");
    call(&app, "drop_draft", json!({ "draft": 2 }));
    let april = call(&app, "draft", json!({ "draft": 3 }));
    assert_eq!(april["already"], Value::Null);
    assert_eq!(april["proposed"][0]["into"], table["id"]);
    let project = add_all(&app);
    let table = named(&project["tables"], "march");
    assert_eq!(project["tables"].as_array().unwrap().len(), 1);
    assert_eq!(table["count"]["read"], 50);
    balances(table);
    let column = call(&app, "column", input);
    assert_eq!(column["shown"]["values"], 50);
    assert_eq!(column["shown"]["evidence"]["rows"], 44);

    // A copy has complete texts, with quotes where another program needs them.
    let cells = json!({
        "revision": project["status"]["revision"], "table": table["id"],
        "view": { "type": "all" }, "row": 0, "rows": 2, "column": 2, "columns": 9,
    });
    let text = call(&app, "copy_cells", json!({ "cells": cells, "names": true }));
    assert_eq!(
        text,
        "Price\tProduct\n0.5\t\"Shelf \"\"0\"\"\"\n1.5\t\"Shelf \"\"1\"\"\"\n"
    );
}

#[test]
fn a_file_in_another_reading_keeps_the_decisions_and_an_undo_brings_the_old_one() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Orders" }));
    let text = format!("Report of March;;;\n{}", orders(11, 30));
    let file = write(home.path(), "march.csv", &text);
    call(&app, "read_files", json!({ "paths": [file] }));
    let first = add_all(&app);
    let table = named(&first["tables"], "march").clone();
    assert_eq!(first["sources"][0]["areas"][0]["start"], 2);
    let price = &named(&table["columns"], "Price")["id"];
    let rename = json!({ "type": "renameTable", "table": table["id"], "name": "orders" });
    let project = change(&app, &first, &rename);
    let before = named(&project["tables"], "orders").clone();

    let source = json!({ "source": project["sources"][0]["id"] });
    let draft = call(&app, "read_again", source.clone());
    assert_eq!(call(&app, "read_again", source), draft);
    settled(&app);
    let view = call(&app, "draft", json!({ "draft": draft }));
    assert_eq!(view["again"], project["sources"][0]["id"]);
    assert_eq!(view["already"], Value::Null);
    assert_eq!(view["tables"][0]["header"], json!([2, 2]));

    // The first order is no order, a person says. The place stays when the letters change.
    let start = json!({ "type": "start", "sheet": null, "start": { "row": 3, "headerRows": 0 } });
    call(
        &app,
        "change_draft",
        json!({ "draft": draft, "change": start }),
    );
    let letters = json!({ "type": "text", "encoding": "windows1252", "separator": ";" });
    call(
        &app,
        "change_draft",
        json!({ "draft": draft, "change": letters }),
    );
    let project = add_all(&app);
    let table = named(&project["tables"], "orders");
    assert_eq!(project["tables"].as_array().unwrap().len(), 1);
    assert_eq!(table["count"]["read"], 30);
    let ids = |table: &Value| -> Vec<Value> {
        let columns = table["columns"].as_array().unwrap().iter();
        columns.map(|column| column["id"].clone()).collect()
    };
    assert_eq!(ids(table), ids(&before));
    assert_eq!(step_of(table, price, "setType")["took"], 0);
    balances(table);

    call(&app, "undo", json!({}));
    let project = settled(&app);
    assert_eq!(project["sources"], first["sources"]);
    assert_eq!(named(&project["tables"], "orders"), &before);
    page(&app, &project, &before, &json!({ "type": "all" }));
}
