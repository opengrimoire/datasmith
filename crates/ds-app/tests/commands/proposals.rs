//! What a person can decide about the tables of the database.

use crate::folder::{book, sheet};
use crate::suggestions::suggested;
use crate::{add_all, app, balances, call, named, number, saving, settled, start, write};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::Path;

/// Orders that repeat the name and the city of each client. `odd` is a row that says another city.
fn orders(odd: Option<usize>) -> String {
    let mut text = "Order,Client code,Client name,City,Product,Units\n".to_owned();
    for row in 0..120 {
        let client = row * 7 % 12;
        let city = if odd == Some(row) {
            "Quito"
        } else {
            ["Puebla", "Lima", "Cusco"][client % 3]
        };
        let product = row * 5 % 9;
        let units = row * 13 % 40 + 1;
        writeln!(
            text,
            "A-{row:03},C-{client:02},Person {client},{city},P-{product:02},{units}"
        )
        .unwrap();
    }
    text
}

const PRODUCTS: &str = "Product,Description\nP-00,Chair\nP-01,Table\nP-02,Bench\nP-03,Lamp\n\
    P-04,Shelf\nP-05,Rug\nP-06,Mirror\nP-07,Desk\nP-08,Sofa\n";

fn open(home: &Path, files: &[(&str, &str)]) -> (App, Value) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Shop" }));
    for (name, text) in files {
        let file = write(home, name, text);
        call(&app, "read_files", json!({ "paths": [file] }));
        add_all(&app);
    }
    let project = suggested(&app);
    (app, project)
}

fn proposals(project: &Value) -> &Vec<Value> {
    project["proposals"].as_array().unwrap()
}

fn proposal<'a>(project: &'a Value, kind: &str) -> &'a Value {
    let mut all = proposals(project).iter();
    all.find(|known| known["what"]["type"] == kind).unwrap()
}

fn decide(app: &App, command: &str, project: &Value, numbers: &[&Value]) -> Value {
    let input = json!({ "revision": project["status"]["revision"], "proposals": numbers });
    call(app, command, input);
    suggested(app)
}

fn name(project: &Value, table: &Value) -> String {
    let mut tables = project["tables"].as_array().unwrap().iter();
    let table = tables.find(|known| known["id"] == *table).unwrap();
    table["name"].as_str().unwrap().to_owned()
}

#[test]
fn one_wide_file_becomes_a_related_database() {
    let home = tempfile::tempdir().unwrap();
    let orders = orders(None);
    let files = [("orders.csv", orders.as_str()), ("products.csv", PRODUCTS)];
    let (app, project) = open(home.path(), &files);
    let split = proposal(&project, "split");
    assert_eq!(split["what"]["name"], "Client");
    assert_eq!(split["what"]["things"], 12);
    assert_eq!(split["what"]["rows"], 120);
    assert_eq!(split["what"]["columns"].as_array().unwrap().len(), 2);
    let relation = proposal(&project, "relation");
    assert_eq!(name(&project, &relation["what"]["to"]), "products");
    assert_eq!(relation["what"]["different"], 9);
    assert!(proposals(&project).iter().all(|one| one["certain"] == true));
    assert_eq!(proposals(&project).len(), 2);

    // Both go together, and one undo takes them back.
    let both = [&split["number"], &relation["number"]];
    let after = decide(&app, "accept_proposals", &project, &both);
    assert_eq!(proposals(&after).len(), 0);
    assert_eq!(after["tables"].as_array().unwrap().len(), 3);
    let relations = named(&after["tables"], "orders")["relations"].clone();
    assert_eq!(relations.as_array().unwrap().len(), 2);
    call(&app, "undo", json!({}));
    let back = suggested(&app);
    assert_eq!(back["tables"].as_array().unwrap().len(), 2);
    assert_eq!(proposals(&back).len(), 2);
    call(&app, "redo", json!({}));
    suggested(&app);

    let place = home.path().join("shop.sqlite");
    saving(&app);
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(
        saved["runs"][0]["outcome"], "saved",
        "{}",
        saved["decision"]
    );
    for table in saved["runs"][0]["tables"].as_array().unwrap() {
        balances(&table["count"]);
    }
    let rows = |table: &str| number(&place, &format!("SELECT count(*) FROM {table}"));
    assert_eq!(
        (rows("orders"), rows("client"), rows("products")),
        (120, 12, 9)
    );
    let related = "SELECT count(*) FROM orders JOIN client USING (client_code) \
        JOIN products USING (product)";
    assert_eq!(number(&place, related), 120);
}

#[test]
fn a_proposal_with_exceptions_goes_alone_and_then_asks() {
    let home = tempfile::tempdir().unwrap();
    let orders = orders(Some(50));
    let files = [("orders.csv", orders.as_str()), ("products.csv", PRODUCTS)];
    let (app, project) = open(home.path(), &files);
    let split = proposal(&project, "split");
    assert_eq!(
        (&split["what"]["conflicts"], &split["certain"]),
        (&json!(1), &json!(false))
    );
    let relation = proposal(&project, "relation");
    let both = json!({
        "revision": project["status"]["revision"],
        "proposals": [split["number"], relation["number"]],
    });
    assert_eq!(
        app.call("accept_proposals", both).unwrap_err(),
        Problem::Request
    );

    let after = decide(&app, "accept_proposals", &project, &[&split["number"]]);
    // The other one is about the same thing, so it keeps its number.
    assert_eq!(proposals(&after), &vec![relation.clone()]);
    let place = home.path().join("shop.sqlite");
    saving(&app);
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(asked["decision"]["type"], "conflicts", "{asked}");
}

#[test]
fn a_thing_of_a_thing_comes_first() {
    let mut visits = "Visit,Pet ID,Pet,Owner no,Owner,Owner phone,Fee\n".to_owned();
    for n in 0..90 {
        let pet = n * 7 % 24;
        let owner = pet % 14;
        let changed = if n == 40 { 900 } else { 100 };
        visits.push_str(&format!(
            "V-{n:03},P{pet:02},Pet{},{},Name{},55 1234 {},{}\n",
            "abcdefghijklmnopqrstuvwxyz".chars().nth(pet).unwrap(),
            300 + owner,
            "abcdefghijklmnopqrstuvwxyz".chars().nth(owner).unwrap(),
            changed + owner,
            n * 13 % 37,
        ));
    }
    let home = tempfile::tempdir().unwrap();
    let (app, project) = open(home.path(), &[("visits.csv", visits.as_str())]);
    let things = |project: &Value| -> Vec<(Value, Value)> {
        let all = proposals(project).iter();
        all.map(|one| (one["what"]["things"].clone(), one["certain"].clone()))
            .collect()
    };
    // The owners have a phone that does not agree. The pets would take the number of the owner away, and hide it.
    assert_eq!(things(&project), [(json!(14), json!(false))]);
    let owners = proposal(&project, "split");
    let after = decide(&app, "accept_proposals", &project, &[&owners["number"]]);
    assert_eq!(things(&after), [(json!(24), json!(true))]);
}

#[test]
fn a_refused_proposal_does_not_come_back() {
    let home = tempfile::tempdir().unwrap();
    let orders = orders(None);
    let files = [("orders.csv", orders.as_str()), ("products.csv", PRODUCTS)];
    let (app, project) = open(home.path(), &files);
    let all: Vec<&Value> = proposals(&project)
        .iter()
        .map(|one| &one["number"])
        .collect();
    let after = decide(&app, "refuse_proposals", &project, &all);
    let still = |project: &Value, kind: &str| {
        let mut all = proposals(project).iter();
        all.any(|one| one["what"]["type"] == kind && one["what"]["things"] == 12)
    };
    assert!(!still(&after, "split"));
    assert!(
        proposals(&after)
            .iter()
            .all(|one| one["what"]["type"] != "relation")
    );
    assert_eq!(after["tables"], project["tables"]);
    call(&app, "undo", json!({}));
    assert!(still(&suggested(&app), "split"));

    // An answer about an older project does not count.
    let old = json!({ "revision": project["status"]["revision"], "proposals": all });
    assert_eq!(
        app.call("refuse_proposals", old).unwrap_err(),
        Problem::Stale
    );
}

#[test]
fn tables_with_the_same_columns_are_one_question() {
    let home = tempfile::tempdir().unwrap();
    let branch = |name: &str, first: u32| {
        let rows: Vec<(String, f64)> = (first..first + 30)
            .map(|row| (format!("T-{row:03}"), f64::from(row) * 3.5))
            .collect();
        let rows: Vec<(&str, f64)> = rows
            .iter()
            .map(|(name, amount)| (&name[..], *amount))
            .collect();
        sheet(name, &rows)
    };
    let sheets = vec![branch("North", 0), branch("South", 100)];
    book(home.path(), "branches.xlsx", sheets);
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Shop" }));
    let paths = [home.path().join("branches.xlsx")];
    call(&app, "read_files", json!({ "paths": paths }));
    add_all(&app);
    let project = suggested(&app);
    assert_eq!(project["tables"].as_array().unwrap().len(), 2);
    let same = proposal(&project, "same");
    assert_eq!(
        (proposals(&project).len(), &same["certain"]),
        (1, &json!(false))
    );
    let into = name(&project, &same["what"]["into"]);

    // Two branches can stay apart.
    let apart = decide(&app, "refuse_proposals", &project, &[&same["number"]]);
    let mut left = proposals(&apart).iter();
    assert!(left.all(|one| one["what"]["type"] != "same"));
    call(&app, "undo", json!({}));
    let project = suggested(&app);
    let same = proposal(&project, "same");
    let after = decide(&app, "accept_proposals", &project, &[&same["number"]]);
    assert_eq!(proposals(&after).len(), 0);
    let tables = after["tables"].as_array().unwrap();
    assert_eq!((tables.len(), &tables[0]["name"]), (1, &json!(into)));
    assert_eq!(tables[0]["count"]["rows"], 60);
}

#[test]
fn a_table_with_its_own_steps_is_not_joined() {
    let home = tempfile::tempdir().unwrap();
    let rows = |first: &str| {
        [
            (first.to_owned(), 10.5),
            (format!("{first}B"), 20.5),
            (format!("{first}C"), 30.5),
        ]
    };
    let (north, south) = (rows("N"), rows("S"));
    let part = |name: &str, rows: &[(String, f64)]| {
        let rows: Vec<(&str, f64)> = rows
            .iter()
            .map(|(name, amount)| (&name[..], *amount))
            .collect();
        sheet(name, &rows)
    };
    book(
        home.path(),
        "branches.xlsx",
        vec![part("North", &north), part("South", &south)],
    );
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Shop" }));
    call(
        &app,
        "read_files",
        json!({ "paths": [home.path().join("branches.xlsx")] }),
    );
    add_all(&app);
    let project = suggested(&app);
    let same = &proposal(&project, "same")["what"];
    let tables = project["tables"].as_array().unwrap();
    let table = tables
        .iter()
        .find(|table| table["id"] == same["table"])
        .unwrap();
    let to = json!({
        "type": "fill", "columns": [table["columns"][0]["id"]],
    });
    let input = json!({
        "revision": project["status"]["revision"], "table": table["id"], "step": null, "to": to,
    });
    let trial = call(&app, "try_step", input)["trial"]["number"].clone();
    settled(&app);
    call(&app, "accept_trial", json!({ "number": trial }));
    let after = suggested(&app);
    let mut left = proposals(&after).iter();
    assert!(left.all(|one| one["what"]["type"] != "same"));
}
