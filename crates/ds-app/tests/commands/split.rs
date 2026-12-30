//! Columns that move to a table of their own, through the commands.

use crate::steps::{id, texts};
use crate::{add_all, app, balances, call, change, named, number, saving, settled, start, write};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::path::Path;

/// One order says another city, and one has a city but no customer.
const ORDERS: &str = "Order,Customer,City,Amount\n\
    A-101,Ana Ruiz,Lima,10.50\n\
    A-102,Ana Ruiz,Lima,20.25\n\
    A-103,Beto Sosa,Cusco,30.75\n\
    A-104,Ana Ruiz,Quito,40.50\n\
    A-105,,Piura,50.25\n";

/// The project with a table of its own for the customers.
pub(crate) fn customers(home: &Path) -> (App, Value) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Orders" }));
    let file = write(home, "orders.csv", ORDERS);
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let split = json!({
        "type": "split", "table": project["tables"][0]["id"], "name": "Customers",
        "key": [id(&project, "Customer")], "columns": [id(&project, "City")],
    });
    change(&app, &split);
    let project = settled(&app);
    (app, project)
}

fn table<'a>(project: &'a Value, name: &str) -> &'a Value {
    named(&project["tables"], name)
}

/// The step of the orders that makes the other table.
pub(crate) fn split_of(project: &Value) -> &Value {
    let orders = project["tables"].as_array().unwrap().iter();
    let mut steps = orders.flat_map(|table| table["steps"].as_array().unwrap());
    steps
        .find(|step| step["action"]["type"] == "split")
        .unwrap()
}

fn taken(kind: &str, project: &Value) -> Value {
    json!({ "type": "taken", "by": { "type": kind, "step": split_of(project)["id"] } })
}

#[test]
fn a_table_of_its_own_shows_its_rows_and_the_ones_that_wait() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = customers(home.path());
    let orders = &project["tables"][0];
    balances(&orders["count"]);
    assert_eq!(orders["count"]["saved"], 3);
    assert_eq!(orders["count"]["setAside"], 2);
    let into = &split_of(&project)["action"]["into"];
    let part = table(&project, "Customers");
    assert_eq!(&part["id"], into);
    assert_eq!(part["count"]["rows"], 2);
    let names = part["columns"].as_array().unwrap().iter();
    let names: Vec<&Value> = names.map(|column| &column["name"]).collect();
    assert_eq!(names, ["Customer", "City"]);

    let aside = taken("step", &project);
    assert_eq!(texts(&app, &project, &aside, "Order"), ["A-104"]);
    let aside = taken("noKey", &project);
    assert_eq!(texts(&app, &project, &aside, "Order"), ["A-105"]);
}

#[test]
fn rows_that_say_something_else_wait_for_a_choice() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = customers(home.path());
    let place = home.path().join("orders.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    let step = split_of(&project)["id"].clone();
    let orders = project["tables"][0]["id"].clone();
    let asked = json!({
        "type": "conflicts", "table": orders, "step": step,
        "key": [id(&project, "Customer")], "rows": 1, "filled": 0,
    });
    assert_eq!(after["decision"], asked, "{after}");
    assert!(!place.exists());

    let choose = |choice: &str| json!({ "type": "setConflicts", "table": orders, "step": step, "choice": choice });
    change(&app, &choose("last"));
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["decision"], Value::Null, "{after}");
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 4);
    let ana = "SELECT count(*) FROM customers WHERE customer = 'Ana Ruiz' AND city = 'Quito'";
    assert_eq!(number(&place, ana), 1);

    // The same step cannot get an answer in a table that does not have it.
    let part = table(&project, "Customers")["id"].clone();
    let revision = call(&app, "project", json!({}))["status"]["revision"].clone();
    let wrong =
        json!({ "type": "setConflicts", "table": part, "step": step, "choice": "setAside" });
    let answer = app.call("change", json!({ "revision": revision, "change": wrong }));
    assert_eq!(answer.unwrap_err(), Problem::NotThere);
}

#[test]
fn removing_the_step_brings_the_columns_back() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = customers(home.path());
    let step = split_of(&project)["id"].clone();
    let remove = json!({ "type": "removeStep", "table": project["tables"][0]["id"], "step": step });
    change(&app, &remove);
    let project = settled(&app);
    assert_eq!(project["tables"].as_array().unwrap().len(), 1);
    assert_eq!(
        texts(&app, &project, &json!({ "type": "all" }), "City"),
        ["Lima", "Lima", "Cusco", "Quito", "Piura"]
    );
    call(&app, "undo", json!({}));
    let project = settled(&app);
    assert_eq!(table(&project, "Customers")["count"]["rows"], 2);
}

#[test]
fn a_moved_column_is_still_read_in_the_table_that_it_left() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = customers(home.path());
    let part = table(&project, "Customers")["id"].clone();
    let city = named(&table(&project, "Customers")["columns"], "City")["id"].clone();
    let words = json!({ "type": "setMissing", "table": part, "column": city, "words": ["Lima"] });
    change(&app, &words);
    let project = settled(&app);

    let column = json!({ "table": part, "column": city });
    let detail = call(&app, "column", column);
    assert_eq!(detail["home"], project["tables"][0]["id"], "{detail}");
    assert_eq!(detail["missingStep"]["words"], json!(["Lima"]));
    assert_eq!(detail["shown"]["values"], 5);
    let step = detail["missingStep"]["id"].clone();
    change(
        &app,
        &json!({ "type": "accept", "table": detail["home"], "step": step }),
    );

    let to = json!({ "type": "integer", "mark": "point", "unit": null });
    change(
        &app,
        &json!({
            "type": "setType", "table": part, "column": city, "to": to, "misfits": "setAside", "settles": true,
        }),
    );
    settled(&app);
    let read = |text: &str| {
        let input = json!({ "table": part, "column": city, "text": text });
        call(&app, "try_text", input)["state"].clone()
    };
    assert_eq!(
        (read("12"), read("Quito")),
        (json!("value"), json!("misfit"))
    );

    // Its rows stand for many rows of the file, so a repair needs the other table.
    let project = settled(&app);
    let cell = json!({
        "revision": project["status"]["revision"], "table": part, "view": { "type": "all" }, "row": 0, "column": city,
    });
    assert_eq!(app.call("cell", cell).unwrap_err(), Problem::MadeByStep);
}
