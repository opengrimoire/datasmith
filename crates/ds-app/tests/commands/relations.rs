//! Tables that refer to each other, through the commands.

use crate::steps::{id, texts};
use crate::{add_all, app, balances, call, change, named, number, saving, settled, start, write};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const ORDERS: &str = "Order,Client,Amount\n\
    A-101,C-1,10.50\nA-102,C-2,20.25\nA-103,C-9,30.75\nA-104,C-1,40.50\nA-105,C-8,50.25\n";
const CLIENTS: &str = "Code,Name\nC-1,Ana Ruiz\nC-2,Beto Sosa\nC-3,Eva Luna\n";

/// Orders and clients, without a relation. The clients have their key.
pub(crate) fn shop(home: &Path) -> (App, Value) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Shop" }));
    for (name, text) in [("orders.csv", ORDERS), ("clients.csv", CLIENTS)] {
        let file = write(home, name, text);
        call(&app, "read_files", json!({ "paths": [file] }));
        add_all(&app);
    }
    let project = settled(&app);
    let key = json!({
        "type": "setKey", "table": clients(&project)["id"],
        "key": { "type": "columns", "columns": [column(clients(&project), "Code")] },
    });
    change(&app, &key);
    let project = settled(&app);
    (app, project)
}

fn orders(project: &Value) -> &Value {
    named(&project["tables"], "orders")
}

fn clients(project: &Value) -> &Value {
    named(&project["tables"], "clients")
}

pub(crate) fn column(table: &Value, name: &str) -> Value {
    named(&table["columns"], name)["id"].clone()
}

fn relate(project: &Value) -> Value {
    json!({
        "type": "relate", "table": orders(project)["id"], "columns": [id(project, "Client")],
        "to": clients(project)["id"], "key": [column(clients(project), "Code")],
    })
}

/// What the rows of a table are known by.
fn named_key(saving: &Value, table: &Value) -> Value {
    let mut tables = saving["tables"].as_array().unwrap().iter();
    let found = tables.find(|known| known["table"] == table["id"]);
    found.unwrap().clone()
}

fn choose(relation: &Value, choice: &str) -> Value {
    json!({ "type": "setWithoutPartner", "relation": relation["id"], "choice": choice })
}

fn refused(app: &App, edit: &Value) -> Problem {
    let project = app.call("project", json!({})).unwrap();
    let revision = &project["status"]["revision"];
    let input = json!({ "revision": revision, "change": edit });
    app.call("change", input).unwrap_err()
}

#[test]
fn a_relation_shows_the_rows_that_refer_to_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = shop(home.path());
    assert_eq!(orders(&project)["relations"], json!([]));
    change(&app, &relate(&project));
    let project = settled(&app);
    let relation = &orders(&project)["relations"][0];
    assert_eq!(relation["to"], clients(&project)["id"]);
    assert_eq!(relation["columns"], json!([id(&project, "Client")]));
    assert_eq!(relation["withoutPartner"], Value::Null);
    assert_eq!(relation["choices"], json!(["setAside", "empty", "add"]));
    assert_eq!(relation["alone"], 2);
    let count = &orders(&project)["count"];
    balances(count);
    assert_eq!(
        (&count["saved"], &count["setAside"]),
        (&json!(3), &json!(2))
    );
    let by = json!({ "type": "noPartner", "relation": relation["id"] });
    let taken = json!({ "type": "taken", "by": by });
    assert_eq!(texts(&app, &project, &taken, "Order"), ["A-103", "A-105"]);
    let all = json!({ "type": "all" });
    let stay = ["A-101", "A-102", "A-104"];
    assert_eq!(texts(&app, &project, &all, "Order"), stay);

    change(&app, &choose(relation, "add"));
    let project = settled(&app);
    assert_eq!(orders(&project)["count"]["saved"], 5);
    assert_eq!(texts(&app, &project, &taken, "Client"), ["C-9", "C-8"]);
    let count = &clients(&project)["count"];
    assert_eq!((&count["rows"], &count["added"]), (&json!(5), &json!(2)));
    balances(count);

    change(&app, &choose(relation, "empty"));
    let project = settled(&app);
    assert_eq!(clients(&project)["count"]["added"], 0);
    assert_eq!(orders(&project)["count"]["saved"], 5);

    let gone = json!({ "type": "unrelate", "relation": relation["id"] });
    change(&app, &gone);
    let project = settled(&app);
    assert_eq!(orders(&project)["relations"], json!([]));
    call(&app, "undo", json!({}));
    let project = settled(&app);
    assert_eq!(orders(&project)["relations"][0]["withoutPartner"], "empty");
}

#[test]
fn a_relation_that_cannot_work_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = shop(home.path());
    // Numbers cannot be the codes of the clients.
    let mut wrong = relate(&project);
    wrong["columns"] = json!([id(&project, "Amount")]);
    refused(&app, &wrong);
    // The refused change left nothing behind.
    assert_eq!(settled(&app)["tables"], project["tables"]);
    // The key of a row can only be there.
    let key = json!({
        "type": "setKey", "table": orders(&project)["id"],
        "key": { "type": "columns", "columns": [id(&project, "Client"), id(&project, "Order")] },
    });
    change(&app, &key);
    let project = settled(&app);
    change(&app, &relate(&project));
    let project = settled(&app);
    let relation = orders(&project)["relations"][0].clone();
    assert_eq!(relation["choices"], json!(["setAside", "add"]));
    refused(&app, &choose(&relation, "empty"));
    // Two tables cannot wait for each other.
    let back = json!({
        "type": "relate", "table": clients(&project)["id"],
        "columns": [column(clients(&project), "Code")], "to": orders(&project)["id"],
        "key": [id(&project, "Order")],
    });
    refused(&app, &back);
    let same = settled(&app);
    assert_eq!(same["tables"], project["tables"]);
}

#[test]
fn a_run_asks_about_the_rows_that_refer_to_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = shop(home.path());
    change(&app, &relate(&project));
    let project = settled(&app);
    let relation = orders(&project)["relations"][0].clone();
    let place = home.path().join("shop.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    let asked = saving(&app);
    let decision = json!({
        "type": "noPartner", "table": orders(&project)["id"], "relation": relation["id"],
        "rows": 2, "examples": ["C-9", "C-8"],
    });
    assert_eq!(asked["decision"], decision);
    assert_eq!(asked["runs"][0]["outcome"], "needsDecision");

    change(&app, &choose(&relation, "add"));
    settled(&app);
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved");
    let tables = &after["runs"][0]["tables"];
    assert_eq!(named(tables, "clients")["count"]["added"], 2);
    let lost = "SELECT count(*) FROM pragma_foreign_key_check";
    assert_eq!(crate::number(&place, lost), 0);
    let clients = "SELECT count(*) FROM clients WHERE name IS NULL AND code IN ('C-8', 'C-9')";
    assert_eq!(crate::number(&place, clients), 2);
}

#[test]
fn a_relation_by_hand_also_makes_a_text_of_a_number() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Club" }));
    let members = "Member no,Name\n101,Ana\n102,Luis\n103,Eva\n";
    let fees = "Fee,Person,Total\nF-1,101,10.50\nF-2,103,20.25\nF-3,101,30.75\n";
    for (name, text) in [("members.csv", members), ("fees.csv", fees)] {
        let file = write(home.path(), name, text);
        call(&app, "read_files", json!({ "paths": [file] }));
        add_all(&app);
    }
    let project = settled(&app);
    let table = |project: &Value, name: &str| named(&project["tables"], name).clone();
    let (members, fees) = (table(&project, "members"), table(&project, "fees"));
    let kind = |table: &Value, name: &str| named(&table["columns"], name)["kind"]["type"].clone();
    assert_eq!(kind(&members, "Member no"), "raw");
    assert_eq!(kind(&fees, "Person"), "integer");
    // The relation also decides what names each member.
    let relate = json!({
        "type": "relate", "table": fees["id"], "columns": [column(&fees, "Person")],
        "to": members["id"], "key": [column(&members, "Member no")],
    });
    change(&app, &relate);
    let fees = table(&settled(&app), "fees");
    let known = &named_key(&saving(&app), &members);
    assert_eq!(known["key"]["columns"], relate["key"]);
    assert_eq!(known["chosen"], true);
    assert_eq!(kind(&fees, "Person"), "text");
    assert_eq!(fees["relations"][0]["broken"], false);
}

#[test]
fn the_screen_knows_the_rows_that_only_the_database_has() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = shop(home.path());
    let key = json!({
        "type": "setKey", "table": orders(&project)["id"],
        "key": { "type": "columns", "columns": [column(orders(&project), "Order")] },
    });
    change(&app, &key);
    change(&app, &relate(&settled(&app)));
    let relation = orders(&settled(&app))["relations"][0].clone();
    change(&app, &choose(&relation, "setAside"));
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let place = PathBuf::from(after["place"].as_str().unwrap());
    let by_hand = "INSERT INTO clients VALUES ('C-9', 'Leo Paz') RETURNING 1";
    assert_eq!(number(&place, by_hand), 1);

    change(&app, &json!({ "type": "setWay", "way": "add" }));
    let project = settled(&app);
    assert_eq!(orders(&project)["relations"][0]["alone"], 1);
    assert_eq!(orders(&project)["count"]["saved"], 4);
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let found = "SELECT count(*) FROM orders JOIN clients ON client = code";
    assert_eq!(number(&place, found), 4);
    // The run showed the same rows, and nothing changed for the screen.
    assert_eq!(orders(&settled(&app))["count"]["saved"], 4);

    // Without the rows of the database, only the files count.
    change(&app, &json!({ "type": "setWay", "way": "replace" }));
    assert_eq!(orders(&settled(&app))["relations"][0]["alone"], 2);
}
