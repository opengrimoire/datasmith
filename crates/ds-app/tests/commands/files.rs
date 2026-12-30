//! Saving the tables of a project as files, through the commands.

use crate::{add_all, app, call, change, has_nothing_new, number, saving, settled, start, write};
use ds_app::{App, DestinationProblem, Problem};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const ORDERS: &str =
    "Order;Customer;Price\nP-01;=Ana;1,50\nP-02;Luis;-2,25\nP-03;Eva;3,00\nP-04;Rosa;4,75\n";

/// A project with the orders that makes this kind of files.
fn project(app: &App, home: &Path, kind: &str) {
    let file = write(home, "orders.csv", ORDERS);
    call(app, "create_project", json!({ "name": "Orders of 2026" }));
    call(app, "read_files", json!({ "paths": [file] }));
    add_all(app);
    makes(app, kind);
}

fn makes(app: &App, kind: &str) {
    change(app, &json!({ "type": "setDestination", "kind": kind }));
}

fn saved(app: &App) -> Value {
    saving(app);
    start(app, false);
    let after = saving(app);
    assert_eq!(after["problem"], Value::Null, "{after}");
    assert_eq!(after["decision"], Value::Null, "{after}");
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    after
}

#[test]
fn a_project_is_saved_as_text_files_in_a_folder() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    project(&app, home.path(), "csv");
    let before = saving(&app);
    let place = home.path().join("orders_of_2026");
    assert_eq!(before["kind"], "csv");
    assert_eq!(before["place"], json!(place));

    let after = saved(&app);
    let table = &after["runs"][0]["tables"][0];
    assert_eq!(after["runs"][0]["kind"], "csv");
    assert_eq!(table["guarded"], 1);
    assert_eq!(table["count"]["saved"], 4);
    let text = fs::read_to_string(place.join("orders.csv")).unwrap();
    assert!(text.contains("P-01,'=Ana,1.50\r\n"), "{text}");
    assert!(text.contains("P-02,Luis,-2.25\r\n"), "{text}");

    start(&app, false);
    assert!(has_nothing_new(&saving(&app)));
}

#[test]
fn a_workbook_gives_the_same_values_when_it_is_read_again() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    project(&app, home.path(), "excel");
    let after = saved(&app);
    let place = home.path().join("orders_of_2026.xlsx");
    assert_eq!(after["runs"][0]["tables"][0]["guarded"], 0);
    assert_eq!(after["runs"][0]["tables"][0]["asText"], json!([]));

    call(&app, "create_project", json!({ "name": "Again" }));
    call(&app, "read_files", json!({ "paths": [place] }));
    add_all(&app);
    saved(&app);
    let again = home.path().join("again.sqlite");
    assert_eq!(number(&again, "SELECT count(*) FROM orders_of_2026"), 4);
    let sql = "SELECT CAST(round(sum(price) * 100) AS INTEGER) FROM orders_of_2026";
    assert_eq!(number(&again, sql), 700);
    let sql = "SELECT count(*) FROM orders_of_2026 WHERE customer = '=Ana'";
    assert_eq!(number(&again, sql), 1);
}

#[test]
fn another_kind_keeps_the_folder_and_the_name_that_a_person_chose() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    project(&app, home.path(), "sqlite");
    let folder = home.path().join("results");
    fs::create_dir(&folder).unwrap();
    let chosen = json!({ "path": folder.join("march.sqlite") });
    call(&app, "save_to", chosen);
    saved(&app);
    for (kind, name) in [
        ("parquet", "march"),
        ("excel", "march.xlsx"),
        ("sqlite", "march.sqlite"),
    ] {
        makes(&app, kind);
        let view = saving(&app);
        assert_eq!(view["place"], json!(folder.join(name)), "{kind}");
        assert_eq!(view["kind"], kind);
    }
    makes(&app, "parquet");
    saved(&app);
    assert!(folder.join("march").join("orders.parquet").is_file());
    assert!(folder.join("march.sqlite").is_file());
    // An undo gives the kind back, and with it the place.
    call(&app, "undo", json!({}));
    settled(&app);
    assert_eq!(saving(&app)["kind"], "sqlite");
}

#[test]
fn a_file_that_nobody_expects_in_the_folder_is_a_question() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    project(&app, home.path(), "csv");
    let place = home.path().join("orders_of_2026");
    fs::create_dir(&place).unwrap();
    fs::write(place.join("notes.txt"), "mine").unwrap();
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["decision"]["type"], "strangeFile", "{after}");
    assert_eq!(after["decision"]["name"], "notes.txt");
    assert_eq!(fs::read_dir(&place).unwrap().count(), 1);
}

#[test]
fn the_folder_of_the_files_cannot_have_a_source() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    project(&app, home.path(), "csv");
    saving(&app);
    call(&app, "save_to", json!({ "path": home.path() }));
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    let problem = Problem::Destination {
        why: DestinationProblem::IsSource,
    };
    assert_eq!(after["problem"], json!(problem), "{after}");
    let source = fs::read_to_string(home.path().join("orders.csv")).unwrap();
    assert_eq!(source, ORDERS);
}
