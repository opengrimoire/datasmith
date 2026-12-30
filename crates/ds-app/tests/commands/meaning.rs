//! What the tables and the columns mean, and the page that says it.

use crate::{add_all, app, call, change, saving, start, write};
use ds_app::App;
use serde_json::{Value, json};
use std::fs;

fn says(app: &App, column: &Value, text: &str) -> Value {
    let table = &call(app, "project", json!({}))["tables"][0]["id"];
    let meaning = json!({ "type": "setMeaning", "table": table, "column": column, "text": text });
    change(app, &meaning);
    call(app, "project", json!({}))["tables"][0].clone()
}

#[test]
fn the_page_beside_the_database_says_what_a_person_wrote() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let text = "Order;Customer;Price\nP-1;Planted;1,50\nP-2;Other;2,50\nP-3;Third;3,75\n";
    let file = write(home.path(), "orders.csv", text);
    call(&app, "create_project", json!({ "name": "Orders" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let price = project["tables"][0]["columns"][2]["id"].clone();

    says(&app, &Value::Null, "  One row for each order ");
    let table = says(&app, &price, "Without <b>taxes</b>");
    assert_eq!(table["meaning"], "One row for each order");
    assert_eq!(table["columns"][2]["meaning"], "Without <b>taxes</b>");
    assert_eq!(table["columns"][1]["meaning"], "");

    saving(&app);
    start(&app, false);
    let after = saving(&app);
    let written = &after["runs"][0]["dictionary"];
    assert_eq!(written["type"], "written", "{after}");
    assert_eq!(written["name"], "orders.sqlite.dictionary.html");
    let page = home.path().join("orders.sqlite.dictionary.html");
    let page = fs::read_to_string(page).unwrap();
    assert!(page.contains("One row for each order"));
    assert!(page.contains("Without &lt;b&gt;taxes&lt;/b&gt;"));
    assert!(!page.contains("Planted"));

    // An empty text removes it, and undo brings it back.
    assert_eq!(says(&app, &Value::Null, " ")["meaning"], "");
    call(&app, "undo", json!({}));
    let project = call(&app, "project", json!({}));
    assert_eq!(project["tables"][0]["meaning"], "One row for each order");
}
