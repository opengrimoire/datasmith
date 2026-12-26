//! What a person can clean next.

use crate::shape::listed;
use crate::steps::{accepted, id, tried};
use crate::{PATIENCE, add_all, app, call, change, page, saving, settled, start, write};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::fmt::Write;
use std::path::Path;
use std::time::{Duration, Instant};

const SPACES: &str = "Name;City
Ana  Ruiz;Lima
Luis\u{a0}Mora;Lima
Eva Sanz;Cusco
";

const EMPTY: &str = "Name;Notes;City
Ana;;Lima
Luis;;Lima
Eva;;Cusco
";

const PERIODS: &str = "Producto;Enero;Febrero;Marzo
Mesa;10;20;30
Silla;11;21;31
Banco;12;22;32
";

const FILL: &str = "Region;Seller;Goal
North;Ana;10
;Luis;11
;Eva;12
South;Olga;13
;Iris;14
;Hugo;15
";

const SPELLINGS: &str = "Order;Supplier
A-1;Papelería Águila
A-2;Papelería Águila
A-3;PAPELERIA AGUILA
A-4;Norte Distribuidora
A-5;Distribuidora Norte
A-6;Distribuidora Norte
A-7;Papelería Águila
A-8;Norte Distribuidora
A-9;Papelería Águila
";

const COPIES: &str = "Name;City
Ana;Lima
Luis;Lima
Ana;Lima
Eva;Cusco
Olga;Cusco
";

const VERSIONS: &str = "Customer ID;Name;City;Updated
CU01;Ana;Lima;2026-01-31
CU01;Ana;Cusco;2026-03-15
CU02;Luis;Lima;2026-02-20
CU03;Eva;Lima;2026-02-21
CU04;Olga;Cusco;2026-02-22
";

/// Waits until nothing else can come, also what nobody waits for.
pub(crate) fn suggested(app: &App) -> Value {
    let start = Instant::now();
    loop {
        settled(app);
        if call(app, "status", json!({}))["suggests"] == false {
            return settled(app);
        }
        assert!(start.elapsed() < PATIENCE, "the search does not end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open(home: &Path, text: &str) -> (App, Value) {
    let app = app(home);
    let file = write(home, "table.csv", text);
    call(&app, "create_project", json!({ "name": "Table" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    add_all(&app);
    let project = suggested(&app);
    (app, project)
}

fn suggestions(project: &Value) -> &Value {
    &project["tables"][0]["suggestions"]
}

fn refuse(project: &Value, suggestion: &Value) -> Value {
    let columns = match &suggestion["column"] {
        Value::Null => match &suggestion["columns"] {
            Value::Null => json!([]),
            columns => columns.clone(),
        },
        column => json!([column]),
    };
    json!({
        "type": "refuse",
        "table": project["tables"][0]["id"],
        "suggestion": suggestion["type"],
        "columns": columns,
    })
}

/// The step that the form shows first.
fn step(app: &App, project: &Value, suggestion: &Value) -> Value {
    let columns = &suggestion["columns"];
    match suggestion["type"].as_str().unwrap() {
        "spaces" => {
            json!({ "type": "clean", "columns": columns, "spaces": true, "accents": false, "case": null })
        }
        "empty" => json!({ "type": "remove", "columns": columns }),
        "periods" => json!({
            "type": "unpivot", "columns": columns, "label": "Month", "value": "Sales", "leaveOut": false,
        }),
        "fill" => json!({ "type": "fill", "columns": columns }),
        "copies" => {
            json!({ "type": "duplicates", "all": true, "columns": [], "keep": { "type": "first" } })
        }
        "repeated" => json!({
            "type": "duplicates", "all": false, "columns": columns,
            "keep": { "type": "largest", "column": suggestion["date"] },
        }),
        "spellings" => {
            let column = &suggestion["column"];
            let place = json!({ "table": project["tables"][0]["id"], "column": column });
            let found = listed(app, "spellings", &place);
            let mut pairs = Vec::new();
            for group in found["groups"].as_array().unwrap() {
                if group["suggested"] == false {
                    continue;
                }
                for other in group["others"].as_array().unwrap() {
                    if other["alike"] != "letters" {
                        pairs.push(
                            json!({ "from": other["text"], "stored": null, "to": group["main"] }),
                        );
                    }
                }
            }
            json!({ "type": "replace", "column": column, "pairs": pairs })
        }
        other => panic!("{other}"),
    }
}

/// Each kind goes the same way: it is found, its step does what it says, and then nobody suggests it again.
fn goes_with_its_step(text: &str, expected: impl Fn(&Value) -> Value) {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = open(home.path(), text);
    let expected = json!([expected(&project)]);
    assert_eq!(suggestions(&project), &expected);
    let suggestion = &expected[0];

    // The form shows the preview, and accepts it.
    let to = step(&app, &project, suggestion);
    let project = accepted(&app, &tried(&app, &project, &Value::Null, &to));
    assert_ne!(project["tables"][0]["steps"], json!([]));
    assert_eq!(suggestions(&suggested(&app)), &json!([]));
    call(&app, "undo", json!({}));
    let project = suggested(&app);
    assert_eq!(suggestions(&project), &expected);

    // A refusal takes it away for ever, and only undo brings it back.
    let refusal = refuse(&project, suggestion);
    assert_eq!(suggestions(&change(&app, &refusal)), &json!([]));
    call(&app, "undo", json!({}));
    assert_eq!(suggestions(&suggested(&app)), &expected);
    change(&app, &refusal);
    call(&app, "close_project", json!({}));
    call(&app, "open_project", json!({ "key": project["key"] }));
    assert_eq!(suggestions(&suggested(&app)), &json!([]));
}

#[test]
fn spaces_are_suggested() {
    goes_with_its_step(
        SPACES,
        |project| json!({ "type": "spaces", "columns": [id(project, "Name")], "cells": 2 }),
    );
}

#[test]
fn columns_without_values_are_suggested() {
    goes_with_its_step(
        EMPTY,
        |project| json!({ "type": "empty", "columns": [id(project, "Notes")] }),
    );
}

#[test]
fn months_as_columns_are_suggested() {
    goes_with_its_step(PERIODS, |project| {
        let months = ["Enero", "Febrero", "Marzo"].map(|name| id(project, name));
        json!({ "type": "periods", "columns": months })
    });
}

#[test]
fn groups_of_rows_are_suggested() {
    goes_with_its_step(
        FILL,
        |project| json!({ "type": "fill", "columns": [id(project, "Region")], "cells": 4 }),
    );
}

#[test]
fn names_with_several_spellings_are_suggested() {
    goes_with_its_step(
        SPELLINGS,
        |project| json!({ "type": "spellings", "column": id(project, "Supplier"), "names": 2 }),
    );
}

#[test]
fn equal_rows_are_suggested() {
    goes_with_its_step(COPIES, |_| json!({ "type": "copies", "rows": 1 }));
}

#[test]
fn versions_of_the_same_thing_are_suggested() {
    goes_with_its_step(VERSIONS, |project| {
        json!({
            "type": "repeated",
            "columns": [id(project, "Customer ID")],
            "rows": 1,
            "date": id(project, "Updated"),
        })
    });
}

#[test]
fn a_column_that_something_needs_is_not_suggested() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = open(home.path(), EMPTY);
    let column = id(&project, "Notes");
    let table = &project["tables"][0]["id"];
    let key = json!({ "type": "columns", "columns": [column] });
    change(
        &app,
        &json!({ "type": "setKey", "table": table, "key": key }),
    );
    assert_eq!(suggestions(&suggested(&app)), &json!([]));
}

#[test]
fn sales_of_the_same_customer_are_not_versions() {
    let home = tempfile::tempdir().unwrap();
    let sales = VERSIONS.replace("Updated", "Sold on");
    let (_app, project) = open(home.path(), &sales);
    assert_eq!(suggestions(&project), &json!([]));
}

#[test]
fn a_person_never_waits_for_suggestions() {
    let home = tempfile::tempdir().unwrap();
    let mut text = "Order;Supplier;Amount;Updated\n".to_owned();
    for row in 0..60_000 {
        let supplier = row * 7919 % 15_000;
        writeln!(
            text,
            "A-{row};Supplier number {supplier};{};2026-01-{:02}",
            row % 900,
            row % 28 + 1
        )
        .unwrap();
    }
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &text);
    call(&app, "create_project", json!({ "name": "Orders" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let table = &project["tables"][0];
    // The rows of a view and a run come while the search still has work.
    let filtered = json!({ "type": "after", "step": table["steps"][0]["id"] });
    assert_eq!(call(&app, "status", json!({}))["suggests"], true);
    assert_eq!(call(&app, "status", json!({}))["work"], Value::Null);
    page(&app, &project, table, &filtered);
    saving(&app);
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");
    suggested(&app);

    // Closing does not wait for the search.
    let refusal =
        json!({ "type": "refuse", "table": table["id"], "suggestion": "copies", "columns": [] });
    let rename = json!({ "type": "renameTable", "table": table["id"], "name": "Purchases" });
    change(&app, &rename);
    change(&app, &refusal);
    settled(&app);
    let before = Instant::now();
    call(&app, "close_project", json!({}));
    assert!(before.elapsed() < Duration::from_secs(2));
    let again = app.call("status", json!({}));
    assert_eq!(again.unwrap_err(), Problem::NothingOpen);
}

#[test]
fn missing_words_and_totals_are_already_steps() {
    let home = tempfile::tempdir().unwrap();
    let text = "Product;Units\nTable;10\nChair;N/A\nBench;12\nStool;5\nTotal;27\n";
    let (app, project) = open(home.path(), text);
    assert_eq!(suggestions(&project), &json!([]));
    let table = &project["tables"][0];
    // The word is a step that a person can open, and its cells are the missing ones.
    let steps = table["steps"].as_array().unwrap();
    assert!(steps.iter().any(|step| step["action"]["type"] == "missing"));
    let units = id(&project, "Units");
    let cells = json!({ "type": "cells", "column": units, "kind": "missing" });
    assert_eq!(
        page(&app, &project, table, &cells)["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // The total is a row that a person can see.
    let taken = &table["taken"][0];
    assert_eq!(taken["rows"], 1);
    let view = json!({ "type": "taken", "by": taken["by"] });
    assert_eq!(
        page(&app, &project, table, &view)["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
