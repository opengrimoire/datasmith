//! JSON as the source of a project.

use crate::suggestions::suggested;
use crate::{
    add_all, app, call, change, has_nothing_new, number, saving, say, settled, start, write,
};
use ds_app::App;
use serde_json::{Value, json};
use std::path::PathBuf;

/// Orders with lists inside. Nothing names an order.
pub(crate) const JANUARY: &str = r#"[
    {"day": "2026-01-03", "client": {"name": "Planted Ana", "city": "Colima"}, "total": 1.50,
     "lines": [{"what": "Paint", "count": 2}, {"what": "Brush", "count": 1}], "tags": ["new", "paid"]},
    {"day": "2026-01-03", "client": {"name": "Luis", "city": "Tepic"}, "total": 20,
     "lines": [{"what": "Paint", "count": 2}], "tags": []},
    {"day": "2026-01-09", "client": {"name": "Eva", "city": null}, "total": 1e2,
     "lines": [{"what": "Rope", "count": 7}], "tags": ["new"]}
]"#;

/// The same positions as in January, with other rows.
const FEBRUARY: &str = r#"[
    {"day": "2026-02-01", "client": {"name": "Rita", "city": "Colima"}, "total": 9.25,
     "lines": [{"what": "Nails", "count": 40}], "tags": ["paid"]},
    {"day": "2026-02-02", "client": {"name": "Leo", "city": "Tepic"}, "total": 8,
     "lines": [{"what": "Glue", "count": 3}, {"what": "Rope", "count": 1}], "tags": ["new"]},
    {"day": "2026-02-05", "client": {"name": "Olga", "city": "Colima"}, "total": 5.5,
     "lines": [{"what": "Saw", "count": 1}], "tags": ["new"]}
]"#;

/// Orders that have a name of their own.
const NAMED: &str = r#"{"orders": [
    {"id": "P-1", "client": "Ana", "lines": [{"what": "Paint", "count": 2}, {"what": "Brush", "count": 1}]},
    {"id": "P-2", "client": "Luis", "lines": [{"what": "Paint", "count": 4}]},
    {"id": "P-3", "client": "Eva", "lines": [{"what": "Rope", "count": 7}]}
]}"#;

/// Adds the tables of a file and accepts what the file says about them.
pub(crate) fn accepted(home: &std::path::Path, text: &str) -> (App, PathBuf, Value) {
    let place = write(home, "orders.json", text);
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Shop" }));
    call(&app, "read_files", json!({ "paths": [place] }));
    settled(&app);
    add_all(&app);
    accept_certain(&app);
    let project = suggested(&app);
    (app, place, project)
}

fn accept_certain(app: &App) {
    loop {
        let project = suggested(app);
        let proposals = project["proposals"].as_array().unwrap().iter();
        let certain: Vec<&Value> = proposals
            .filter(|known| known["certain"] == true)
            .map(|known| &known["number"])
            .collect();
        if certain.is_empty() {
            return;
        }
        let input = json!({ "revision": project["status"]["revision"], "proposals": certain });
        call(app, "accept_proposals", input);
    }
}

fn names(project: &Value) -> Vec<&str> {
    let tables = project["tables"].as_array().unwrap().iter();
    tables
        .map(|table| table["name"].as_str().unwrap())
        .collect()
}

#[test]
fn lists_become_related_tables() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, project) = accepted(home.path(), JANUARY);
    assert_eq!(names(&project), ["orders", "lines", "tags"]);
    assert_eq!(project["sources"][0]["format"], json!({ "type": "json" }));
    let relations = project["tables"].as_array().unwrap().iter();
    let relations: Vec<usize> = relations
        .map(|table| table["relations"].as_array().unwrap().len())
        .collect();
    assert_eq!(relations, [0, 1, 1]);
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
}

fn save(app: &App) -> Value {
    saving(app);
    start(app, false);
    saving(app)
}

#[test]
fn rows_of_a_list_keep_their_parent_and_their_order() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, project) = accepted(home.path(), NAMED);
    assert_eq!(names(&project), ["orders", "orders.lines"]);
    let after = save(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let place = home.path().join("shop.sqlite");
    let first = "SELECT count(*) FROM orders_lines WHERE orders_id = 'P-1'
        AND (place, what, count) IN ((1, 'Paint', 2), (2, 'Brush', 1))";
    assert_eq!(number(&place, first), 2);
    let joined = "SELECT count(*) FROM orders_lines JOIN orders ON id = orders_id";
    assert_eq!(number(&place, joined), 4);
    assert!(has_nothing_new(&save(&app)));
}

#[test]
fn equal_places_of_two_files_are_different_rows() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, _) = accepted(home.path(), JANUARY);
    let february = write(home.path(), "february.json", FEBRUARY);
    call(&app, "read_files", json!({ "paths": [february] }));
    settled(&app);
    add_all(&app);
    let project = suggested(&app);
    assert_eq!(names(&project), ["orders", "lines", "tags"]);
    let after = save(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let place = home.path().join("shop.sqlite");
    let count = |sql: &str| number(&place, sql);
    assert_eq!(count("SELECT count(DISTINCT id) FROM orders"), 6);
    let of = |name: &str| {
        let lines = "FROM lines JOIN orders ON orders.id = lines.orders_id";
        count(&format!(
            "SELECT sum(count) {lines} WHERE client_name = '{name}'"
        ))
    };
    assert_eq!((of("Planted Ana"), of("Rita"), of("Leo")), (3, 40, 4));
}

#[test]
fn a_position_cannot_say_which_row_of_the_database_changes() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, _) = accepted(home.path(), JANUARY);
    save(&app);
    change(&app, &json!({ "type": "setWay", "way": "update" }));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "needsKey", "{after}");
}

#[test]
fn a_next_file_can_leave_out_a_key_or_a_list() {
    let home = tempfile::tempdir().unwrap();
    let (app, place, _) = accepted(home.path(), NAMED);
    save(&app);
    let next = r#"{"orders": [
        {"id": "P-4", "lines": []}, {"id": "P-5"}, {"id": "P-6", "lines": []}
    ]}"#;
    std::fs::write(&place, next).unwrap();
    call(&app, "prepare", json!({}));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noColumns", "{after}");
    assert_eq!(after["decision"]["canMiss"], true, "{after}");
    let after = say(&app, &after, "accept");
    assert_eq!(after["decision"]["type"], "fewRows", "{after}");
    assert_eq!(after["decision"]["now"], 0, "{after}");
    let after = say(&app, &after, "accept");
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let place = home.path().join("shop.sqlite");
    let empty = "SELECT count(*) FROM orders WHERE client IS NULL";
    assert_eq!(number(&place, empty), 3);
    assert_eq!(number(&place, "SELECT count(*) FROM orders_lines"), 0);
}
