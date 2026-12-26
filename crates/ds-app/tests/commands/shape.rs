//! Steps that give a table other rows, through the commands.

use crate::steps::{accepted, filter, heads, id, in_english, input, refused, texts, tried, view};
use crate::{
    add_all, balances, call, change, named, number, page, repair, saving, settled, start, write,
};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

const MONTHS: &str = "Product;Kind;January;February;March;April\n\
    Salt;Food;1,50;2,00;3,10;\n\
    Bread;Food;4,00;;5,25;\n\
    Honey;Food;;;;\n\
    Soap;Home;7,00;8,00;9,00;\n";

const NAMES: [&str; 4] = ["January", "February", "March", "April"];

fn months(home: &Path) -> (App, Value) {
    let app = crate::app(home);
    let file = write(home, "sales.csv", MONTHS);
    call(&app, "create_project", json!({ "name": "Sales" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    (app, project)
}

pub(crate) fn unpivot(project: &Value, names: &[&str], leave_out: bool) -> Value {
    let columns: Vec<Value> = names.iter().map(|name| id(project, name)).collect();
    json!({
        "type": "unpivot", "columns": columns, "label": "Month", "value": "Sales",
        "leaveOut": leave_out,
    })
}

/// The last step of a kind.
fn step<'a>(project: &'a Value, kind: &str) -> &'a Value {
    let steps = project["tables"][0]["steps"].as_array().unwrap();
    let mut steps = steps.iter().rev();
    steps.find(|step| step["action"]["type"] == kind).unwrap()
}

fn all() -> Value {
    json!({ "type": "all" })
}

#[test]
fn columns_become_rows_that_are_seen_first() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let to = unpivot(&project, &NAMES, false);
    let seen = tried(&app, &project, &Value::Null, &to);
    let trial = view(&seen, false);
    let known: Vec<(String, Option<String>)> = heads(&app, &seen, &trial);
    let new = Some("new".to_owned());
    assert_eq!(
        known,
        [
            ("Product".to_owned(), None),
            ("Kind".to_owned(), None),
            ("Month".to_owned(), new.clone()),
            ("Sales".to_owned(), new),
        ]
    );
    // The form still needs the columns that are rows now.
    let usable = call(&app, "trial_columns", json!({ "number": trial["number"] }));
    let usable: Vec<&Value> = usable.as_array().unwrap().iter().collect();
    let usable: Vec<&str> = usable
        .iter()
        .map(|head| head["name"].as_str().unwrap())
        .collect();
    assert_eq!(usable, [&["Product", "Kind"], &NAMES[..]].concat());
    let sales = texts(&app, &seen, &trial, "Sales");
    assert_eq!(sales.len(), 16);
    assert_eq!(sales[..5], ["1.5", "2", "3.1", "-", "4"]);
    assert_eq!(seen["trial"]["count"]["rows"], 16);
    assert_eq!(seen["trial"]["count"]["saved"], 4);
    // The table itself did not change.
    assert_eq!(texts(&app, &seen, &all(), "January").len(), 4);

    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    assert_eq!(done["questions"], 0, "{}", table["steps"]);
    balances(&table["count"]);
    assert_eq!(table["count"]["rows"], 16);
    // The month without any value has the type of the others.
    let kind = &named(&table["columns"], "Sales")["kind"];
    assert_eq!(*kind, json!({ "type": "decimal", "scale": 2 }));
    let step = step(&done, "unpivot");
    let action = json!({ "type": "unpivot", "label": "Month", "value": "Sales" });
    assert_eq!(step["action"], action);
    assert_eq!(step["names"], json!(NAMES));
    assert_eq!(texts(&app, &done, &all(), "Month")[..4], NAMES);
}

#[test]
fn rows_before_the_step_are_there_and_a_row_without_values_is_counted() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    // The rows of a try that had all cells do not stay.
    let all_cells = unpivot(&project, &NAMES, false);
    let project = tried(&app, &project, &Value::Null, &all_cells);
    let rows = view(&project, false);
    assert_eq!(texts(&app, &project, &rows, "Product").len(), 16);
    let to = unpivot(&project, &NAMES, true);
    let asked = input(&project, &Value::Null, &to);
    let started = call(&app, "try_step", asked);
    let first = page(
        &app,
        &started,
        &started["tables"][0],
        &view(&started, false),
    );
    assert_eq!(first["total"], 8);
    let seen = tried(&app, &project, &Value::Null, &to);
    let gone = json!({ "removed": 1, "setAside": 0 });
    assert_eq!(seen["trial"]["gone"], gone);
    let rows = view(&seen, false);
    assert_eq!(texts(&app, &seen, &rows, "Product").len(), 8);
    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    balances(&table["count"]);
    assert_eq!(table["count"]["rows"], 8);
    assert_eq!(table["count"]["saved"], 3);
    assert_eq!(table["count"]["removed"], 1);
    let step = step(&done, "unpivot");
    assert_eq!(step["took"], 1);
    // The row that went away is a row of the table before the step.
    let taken = json!({ "type": "taken", "by": { "type": "step", "step": step["id"] } });
    assert_eq!(texts(&app, &done, &taken, "Product"), ["Honey"]);
    // The rows after an earlier step still have a column for each month.
    let first = &table["steps"][0]["id"];
    let earlier = json!({ "type": "after", "step": first });
    assert_eq!(texts(&app, &done, &earlier, "January").len(), 4);
    let after = json!({ "type": "after", "step": step["id"] });
    assert_eq!(texts(&app, &done, &after, "Month").len(), 8);
}

#[test]
fn the_step_opens_again_and_later_steps_work_on_its_rows() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let to = unpivot(&project, &NAMES, false);
    let done = accepted(&app, &tried(&app, &project, &Value::Null, &to));
    let long = step(&done, "unpivot")["id"].clone();
    let place = json!({ "table": done["tables"][0]["id"], "step": long });
    assert_eq!(call(&app, "step", in_english(&place)), to);

    let march = json!([{ "type": "oneOf", "column": id(&done, "Month"), "values": ["March"] }]);
    let seen = tried(&app, &done, &Value::Null, &filter(true, false, &march));
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 12, "setAside": 0 })
    );
    let done = accepted(&app, &seen);
    assert_eq!(
        texts(&app, &done, &all(), "Sales"),
        ["3.1", "5.25", "-", "9"]
    );
    assert_eq!(done["tables"][0]["count"]["saved"], 4);
    assert_eq!(step(&done, "filter")["took"], 12);

    // Without April the filter still works.
    let to = unpivot(&project, &NAMES[..3], true);
    let seen = tried(&app, &done, &long, &to);
    let done = accepted(&app, &seen);
    let known: Vec<String> = heads(&app, &done, &all())
        .into_iter()
        .map(|head| head.0)
        .collect();
    assert_eq!(known, ["Product", "Kind", "Month", "Sales", "April"]);
    assert_eq!(texts(&app, &done, &all(), "Sales"), ["3.1", "5.25", "9"]);
    assert_eq!(done["questions"], 0, "{done}");
}

#[test]
fn a_cell_is_repaired_only_in_the_rows_that_its_column_comes_from() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let to = unpivot(&project, &NAMES, false);
    let done = accepted(&app, &tried(&app, &project, &Value::Null, &to));
    let table = &done["tables"][0];
    page(&app, &done, table, &all());
    let cell = |column: &str| {
        json!({
            "revision": done["status"]["revision"], "table": table["id"], "view": all(),
            "row": 0, "column": id(&done, column),
        })
    };
    for column in ["Product", "Sales"] {
        let refused = app.call("cell", cell(column));
        assert_eq!(refused.unwrap_err(), Problem::MadeByStep, "{column}");
    }
    // The step made this column from names, so a rule for them comes after the step.
    repair(&app, &done, &cell("Month"), "Jan");
    let repaired = settled(&app);
    assert_eq!(repaired["questions"], 0, "{repaired}");
    let known = texts(&app, &repaired, &all(), "Month");
    assert_eq!(known[..5], ["Jan", "February", "March", "April", "Jan"]);
    // The rows before the step can be repaired.
    let before = &repaired["tables"][0]["steps"][3]["id"];
    let before = json!({ "type": "after", "step": before });
    page(&app, &repaired, table, &before);
    let cell = json!({
        "revision": repaired["status"]["revision"], "table": table["id"], "view": before,
        "row": 0, "column": id(&project, "January"),
    });
    repair(&app, &repaired, &cell, "2,5");
    let repaired = settled(&app);
    let sales = texts(&app, &repaired, &all(), "Sales");
    assert_eq!(sales[..3], ["2.5", "2", "3.1"]);
    balances(&repaired["tables"][0]["count"]);
}

#[test]
fn a_step_without_columns_or_with_a_used_name_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let nothing = unpivot(&project, &[], false);
    assert_eq!(refused(&app, &project, &nothing), Problem::BadValue);
    let mut taken = unpivot(&project, &NAMES, false);
    taken["label"] = "Kind".into();
    assert_eq!(refused(&app, &project, &taken), Problem::NameTaken);
    taken["label"] = "Sales".into();
    assert_eq!(refused(&app, &project, &taken), Problem::NameTaken);
    // Texts and numbers do not fit into one column.
    let mixed = unpivot(&project, &["Kind", "January"], false);
    assert_eq!(refused(&app, &project, &mixed), Problem::DoesNotFit);
    let unchanged = input(&project, &Value::Null, &nothing);
    assert_eq!(unchanged["revision"], settled(&app)["status"]["revision"]);
}

#[test]
fn the_database_has_the_rows_of_the_step() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let to = unpivot(&project, &NAMES, true);
    accepted(&app, &tried(&app, &project, &Value::Null, &to));
    let ready = saving(&app);
    let place = home.path().join("sales.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    assert_eq!(ready["decision"], Value::Null, "{ready}");
    start(&app, false);
    let done = saving(&app);
    assert_eq!(done["decision"], Value::Null, "{done}");
    assert_eq!(number(&place, "SELECT count(*) FROM sales"), 8);
    let honey = "SELECT count(*) FROM sales WHERE product = 'Honey'";
    assert_eq!(number(&place, honey), 0);
}

#[test]
fn an_undone_step_gives_the_old_rows_back() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let to = unpivot(&project, &NAMES, false);
    let done = accepted(&app, &tried(&app, &project, &Value::Null, &to));
    let long = &step(&done, "unpivot")["id"];
    let off = json!({
        "type": "setOff", "table": done["tables"][0]["id"], "step": long, "off": true,
    });
    change(&app, &off);
    let off = settled(&app);
    assert_eq!(texts(&app, &off, &all(), "January").len(), 4);
    assert_eq!(off["tables"][0]["count"]["rows"], 4);
    call(&app, "undo", json!({}));
    let back = settled(&app);
    assert_eq!(texts(&app, &back, &all(), "Sales").len(), 16);
}

#[test]
fn a_column_that_a_step_made_and_another_took_is_still_there_to_look_at() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let copy = json!({ "type": "copy", "column": id(&project, "January"), "name": "Start" });
    let copied = accepted(&app, &tried(&app, &project, &Value::Null, &copy));
    let start = id(&copied, "Start");
    let to = unpivot(&copied, &["January", "Start"], false);
    let done = accepted(&app, &tried(&app, &copied, &Value::Null, &to));
    let columns = done["tables"][0]["columns"].as_array().unwrap();
    assert!(columns.iter().all(|column| column["id"] != start));
    let table = &done["tables"][0]["id"];
    let detail = call(&app, "column", json!({ "table": table, "column": start }));
    assert_eq!(detail["name"], "Start");
    assert_eq!(detail["kind"], json!({ "type": "decimal", "scale": 2 }));
}

pub(crate) fn group(
    project: &Value,
    columns: &[&str],
    figures: &[(&str, Option<&str>, &str)],
) -> Value {
    let columns: Vec<Value> = columns.iter().map(|name| id(project, name)).collect();
    let figures: Vec<Value> = figures
        .iter()
        .map(|(what, column, name)| {
            let column = column.map(|column| id(project, column));
            json!({ "what": what, "column": column, "name": name })
        })
        .collect();
    json!({ "type": "group", "columns": columns, "figures": figures })
}

#[test]
fn rows_become_one_for_each_group() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let figures = [
        ("count", None, "Products"),
        ("sum", Some("January"), "Total"),
        ("average", Some("January"), "Average"),
        ("largest", Some("March"), "Best"),
        ("first", Some("Product"), "First product"),
    ];
    let to = group(&project, &["Kind"], &figures);
    let seen = tried(&app, &project, &Value::Null, &to);
    let trial = view(&seen, false);
    let new = Some("new".to_owned());
    let known = heads(&app, &seen, &trial);
    assert_eq!(known[0], ("Kind".to_owned(), None));
    assert_eq!(known[1], ("Products".to_owned(), new.clone()));
    assert_eq!(known[5], ("First product".to_owned(), new));
    assert_eq!(texts(&app, &seen, &trial, "Total"), ["5.5", "7"]);
    // Every row of the file is a part of a new row, so none of them is one itself.
    let count = &seen["trial"]["count"];
    assert_eq!((&count["saved"], &count["joined"]), (&json!(0), &json!(4)));
    assert_eq!(count["rows"], 2);

    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    assert_eq!(done["questions"], 0, "{}", table["steps"]);
    balances(&table["count"]);
    assert_eq!(table["count"]["joined"], 4);
    assert_eq!(texts(&app, &done, &all(), "Average"), ["2.75", "7"]);
    assert_eq!(
        texts(&app, &done, &all(), "First product"),
        ["Salt", "Soap"]
    );
    let kinds: Vec<&Value> = figures
        .iter()
        .map(|(_, _, name)| &named(&table["columns"], name)["kind"]["type"])
        .collect();
    assert_eq!(kinds, ["integer", "decimal", "decimal", "decimal", "text"]);
    let step = step(&done, "group");
    assert_eq!(step["names"], json!(["Kind"]));
    // The form opens with what the person wrote.
    let place = json!({ "table": table["id"], "step": step["id"] });
    assert_eq!(call(&app, "step", in_english(&place)), to);

    let place = home.path().join("sales.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    let ready = saving(&app);
    assert_eq!(ready["decision"], Value::Null, "{ready}");
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    assert_eq!(number(&place, "SELECT count(*) FROM sales"), 2);
    let sum = "SELECT count(*) FROM sales WHERE products = 3 AND average = 2.75";
    assert_eq!(number(&place, sum), 1);
}

#[test]
fn a_group_needs_columns_and_figures_that_work() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = months(home.path());
    let count = [("count", None, "Rows")];
    let refused = |to: &Value| refused(&app, &project, to);
    assert!(matches!(
        refused(&group(&project, &[], &count)),
        Problem::BadValue
    ));
    assert!(matches!(
        refused(&group(&project, &["Kind"], &[])),
        Problem::BadValue
    ));
    let same = [("count", None, "Kind")];
    assert!(matches!(
        refused(&group(&project, &["Kind"], &same)),
        Problem::NameTaken
    ));
    let text = [("sum", Some("Product"), "Sum")];
    assert!(matches!(
        refused(&group(&project, &["Kind"], &text)),
        Problem::DoesNotFit
    ));
}

const SALES: &str = "Shop;Month;Seller;Amount\n\
    North;February;Ana;1,50\n\
    North;January;Eva;2,00\n\
    South;January;Ana;3,10\n\
    South;March;Ana;4,00\n\
    South;January;Luis;0,40\n";

fn sales(home: &Path) -> (App, Value) {
    let app = crate::app(home);
    let file = write(home, "sales.csv", SALES);
    call(&app, "create_project", json!({ "name": "Sales" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    (app, project)
}

fn pivot(project: &Value, columns: &[&str], months: &[&str], several: Option<&str>) -> Value {
    let columns: Vec<Value> = columns.iter().map(|name| id(project, name)).collect();
    let to: Vec<Value> = months
        .iter()
        .map(|month| json!({ "text": month, "name": format!("in {month}") }))
        .collect();
    json!({
        "type": "pivot", "columns": columns, "label": id(project, "Month"),
        "value": id(project, "Amount"), "to": to, "several": several,
    })
}

/// The different values of a column, when they are ready.
fn values(app: &App, project: &Value, step: &Value, column: &Value) -> Value {
    let table = &project["tables"][0]["id"];
    listed(
        app,
        "values",
        &json!({ "table": table, "step": step, "column": column }),
    )
}

/// Asks for something about the values of a column until it is ready.
pub(crate) fn listed(app: &App, command: &str, place: &Value) -> Value {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let found = call(app, command, place.clone());
        if found["ready"] == true {
            return found;
        }
        assert!(Instant::now() < end, "{command} is not ready");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn values_become_columns() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = sales(home.path());
    let found = values(&app, &project, &Value::Null, &id(&project, "Month"));
    let months = ["February", "January", "March"];
    assert_eq!(
        found,
        json!({ "ready": true, "values": months, "more": false })
    );
    let found = values(&app, &project, &Value::Null, &id(&project, "Amount"));
    assert_eq!(found["values"], json!(["0.4", "1.5", "2", "3.1", "4"]));

    // Two sellers sold in the same month, and the person did not say what the cell shows.
    let to = pivot(&project, &["Shop"], &months, None);
    let asked = call(&app, "try_step", input(&project, &Value::Null, &to));
    assert_eq!(asked["trial"]["problem"], Value::Null);
    let asked = settled(&app);
    let trial = &asked["trial"];
    let several = json!({ "code": "several", "step": trial["problem"]["step"], "rows": 2 });
    assert_eq!(trial["problem"], several, "{trial}");

    let to = pivot(&project, &["Shop"], &months, Some("sum"));
    let seen = tried(&app, &project, &Value::Null, &to);
    let trial = view(&seen, false);
    let names: Vec<String> = heads(&app, &seen, &trial)
        .into_iter()
        .map(|head| head.0)
        .collect();
    assert_eq!(names, ["Shop", "in February", "in January", "in March"]);
    assert_eq!(texts(&app, &seen, &trial, "in January"), ["2", "3.5"]);
    assert_eq!(texts(&app, &seen, &trial, "in March"), ["-", "4"]);

    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    assert_eq!(done["questions"], 0, "{}", table["steps"]);
    balances(&table["count"]);
    assert_eq!(table["count"]["joined"], 5);
    assert_eq!(table["count"]["rows"], 2);
    let step = step(&done, "pivot");
    assert_eq!(step["names"], json!(["Shop", "Month", "Amount"]));
    let place = json!({ "table": table["id"], "step": step["id"] });
    assert_eq!(call(&app, "step", in_english(&place)), to);
    // The form of the step still offers the values before it.
    let found = values(&app, &done, &step["id"], &id(&project, "Month"));
    assert_eq!(found["values"], json!(months));

    let place = home.path().join("sales.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    let sum = "SELECT count(*) FROM sales WHERE in_january = 3.5 AND in_march = 4";
    assert_eq!(number(&place, sum), 1);
}

#[test]
fn a_value_without_a_column_waits_and_a_new_repetition_stops_the_run() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = sales(home.path());
    // With the seller, no cell has two values.
    let to = pivot(
        &project,
        &["Shop", "Seller"],
        &["January", "February"],
        None,
    );
    let seen = tried(&app, &project, &Value::Null, &to);
    assert_eq!(seen["trial"]["gone"]["setAside"], 1);
    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    balances(&table["count"]);
    assert_eq!(table["count"]["setAside"], 1);
    let step = step(&done, "pivot")["id"].clone();
    let taken = json!({ "type": "taken", "by": { "type": "step", "step": step } });
    let rows = page(&app, &done, table, &taken);
    assert_eq!(rows["total"], 1, "{rows}");

    let place = home.path().join("sales.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");
    write(
        home.path(),
        "sales.csv",
        &format!("{SALES}North;January;Eva;9,00\n"),
    );
    start(&app, false);
    let stopped = saving(&app);
    let decision = &stopped["decision"];
    assert_eq!(decision["type"], "several", "{stopped}");
    assert_eq!(decision["rows"], 2);
    assert_eq!(number(&place, "SELECT count(*) FROM sales"), 4);
}

#[test]
fn new_columns_need_values_names_and_other_columns() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = sales(home.path());
    let refused = |to: &Value| refused(&app, &project, to);
    let shop = ["Shop"];
    assert!(matches!(
        refused(&pivot(&project, &[], &["January"], None)),
        Problem::BadValue
    ));
    assert!(matches!(
        refused(&pivot(&project, &shop, &[], None)),
        Problem::BadValue
    ));
    let mut same = pivot(&project, &shop, &["January"], None);
    same["to"][0]["name"] = json!("Shop");
    assert!(matches!(refused(&same), Problem::NameTaken));
    let sum = pivot(&project, &shop, &["January"], Some("sum"));
    let mut text = sum.clone();
    text["value"] = id(&project, "Seller");
    assert!(matches!(refused(&text), Problem::DoesNotFit));
    let mut twice = sum;
    twice["to"] = json!([
        { "text": "January", "name": "a" },
        { "text": "January", "name": "b" },
    ]);
    assert!(matches!(refused(&twice), Problem::BadValue));
}
