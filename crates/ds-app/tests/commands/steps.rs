//! Steps that a person tries, accepts and changes, through the commands.

use crate::{
    add_all, app, balances, call, change, named, number, page, saving, settled, start, write,
};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::path::Path;

const PEOPLE: &str = "Order;Region;Person;City;Price\n\
    P-0001;North;Ana  Ruiz;Lima;1,50\n\
    P-0002;;Luis Mora Paz;lima;2,50\n\
    P-0003;South; Eva Sanz;Cusco;3,50\n\
    P-0004;;Olga;Cusco;4,50\n";

/// A project with one table of people.
pub(crate) fn people(home: &Path) -> (App, Value) {
    let app = app(home);
    let file = write(home, "people.csv", PEOPLE);
    call(&app, "create_project", json!({ "name": "People" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    (app, project)
}

pub(crate) fn id(project: &Value, column: &str) -> Value {
    named(&project["tables"][0]["columns"], column)["id"].clone()
}

pub(crate) fn input(project: &Value, step: &Value, to: &Value) -> Value {
    json!({
        "revision": project["status"]["revision"], "table": project["tables"][0]["id"], "step": step, "to": to,
    })
}

/// Tries a step, and waits until everything about it is known.
pub(crate) fn tried(app: &App, project: &Value, step: &Value, to: &Value) -> Value {
    call(app, "try_step", input(project, step, to));
    let project = settled(app);
    let trial = &project["trial"];
    assert_eq!(trial["problem"], Value::Null, "{trial}");
    assert_eq!(trial["ready"], true, "{trial}");
    balances(&trial["count"]);
    project
}

pub(crate) fn accepted(app: &App, project: &Value) -> Value {
    let number = &project["trial"]["number"];
    call(app, "accept_trial", json!({ "number": number }));
    let project = settled(app);
    assert_eq!(project["trial"], Value::Null);
    project
}

pub(crate) fn refused(app: &App, project: &Value, to: &Value) -> Problem {
    let refused = app.call("try_step", input(project, &Value::Null, to));
    refused.unwrap_err()
}

/// The names of the columns of a view, with what the trial does with them.
pub(crate) fn heads(app: &App, project: &Value, view: &Value) -> Vec<(String, Option<String>)> {
    let input = json!({ "table": project["tables"][0]["id"], "view": view });
    let heads = call(app, "columns", input);
    let head = |head: &Value| {
        let change = head["change"].as_str().map(str::to_owned);
        (head["name"].as_str().unwrap().to_owned(), change)
    };
    heads.as_array().unwrap().iter().map(head).collect()
}

pub(crate) fn view(project: &Value, touched: bool) -> Value {
    json!({ "type": "trial", "number": project["trial"]["number"], "touched": touched })
}

/// The texts of one column of a view. A cell without a text is "-".
pub(crate) fn texts(app: &App, project: &Value, view: &Value, column: &str) -> Vec<String> {
    let place = heads(app, project, view);
    let place = place.iter().position(|(name, _)| name == column).unwrap();
    let page = page(app, project, &project["tables"][0], view);
    let text = |row: &Value| {
        row["cells"][place]["text"]
            .as_str()
            .unwrap_or("-")
            .to_owned()
    };
    page["rows"].as_array().unwrap().iter().map(text).collect()
}

fn cut(project: &Value, names: &[&str]) -> Value {
    json!({ "type": "cut", "column": id(project, "Person"), "at": "space", "from": "start", "names": names })
}

#[test]
fn a_cut_is_seen_first_and_then_gives_the_same_columns() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let all = json!({ "type": "all" });
    let before = heads(&app, &project, &all);

    let seen = tried(
        &app,
        &project,
        &Value::Null,
        &cut(&project, &["First", "Last"]),
    );
    // Nothing is decided yet.
    assert_eq!(seen["status"]["revision"], project["status"]["revision"]);
    assert_eq!(heads(&app, &seen, &all), before);
    let trial = view(&seen, false);
    let new: Vec<_> = heads(&app, &seen, &trial);
    let new = new
        .iter()
        .filter(|(_, change)| change.as_deref() == Some("new"));
    assert_eq!(new.count(), 2);
    let first = texts(&app, &seen, &trial, "First");
    let last = texts(&app, &seen, &trial, "Last");
    assert_eq!(seen["trial"]["made"].as_array().unwrap().len(), 2);
    let made = seen["trial"]["made"].clone();

    let done = accepted(&app, &seen);
    assert_eq!(texts(&app, &done, &all, "First"), first);
    assert_eq!(texts(&app, &done, &all, "Last"), last);
    assert_eq!(first, ["Ana", "Luis", "Eva", "Olga"]);
    assert_eq!(last, ["Ruiz", "Mora Paz", "Sanz", "-"]);
    assert_eq!(made[0]["id"], id(&done, "First"));
    assert_eq!(made[1]["id"], id(&done, "Last"));
    let column = json!({ "table": done["tables"][0]["id"], "column": id(&done, "First") });
    assert_ne!(call(&app, "column", column.clone())["shown"], Value::Null);

    // The evidence of the new columns is also there after the app was closed.
    let key = done["key"].clone();
    call(&app, "close_project", json!({}));
    drop(app);
    let app = crate::app(home.path());
    call(&app, "open_project", json!({ "key": key }));
    let next = settled(&app);
    assert_ne!(call(&app, "column", column)["shown"], Value::Null);
    assert_eq!(texts(&app, &next, &all, "First"), first);
}

#[test]
fn a_changed_cut_keeps_its_columns_and_what_a_person_chose_for_them() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let seen = tried(
        &app,
        &project,
        &Value::Null,
        &cut(&project, &["First", "Last"]),
    );
    let done = accepted(&app, &seen);
    let table = done["tables"][0]["id"].clone();
    let steps = done["tables"][0]["steps"].as_array().unwrap();
    let step = steps.iter().find(|step| step["action"]["type"] == "cut");
    let step = step.unwrap()["id"].clone();
    let place = json!({ "table": table, "step": step });
    let mut written = call(&app, "step", in_english(&place));
    assert_eq!(written, cut(&done, &["First", "Last"]));

    let first = id(&done, "First");
    written["names"] = json!(["Given", "Last", "More"]);
    let seen = tried(&app, &done, &step, &written);
    let done = accepted(&app, &seen);
    assert_eq!(id(&done, "Given"), first);
    let all = json!({ "type": "all" });
    assert_eq!(texts(&app, &done, &all, "More"), ["-", "Paz", "-", "-"]);
    assert_eq!(
        call(&app, "step", in_english(&place))["names"],
        written["names"]
    );

    call(&app, "undo", json!({}));
    let back = settled(&app);
    assert_eq!(id(&back, "First"), first);
    assert_eq!(texts(&app, &back, &all, "Last")[1], "Mora Paz");
}

#[test]
fn cells_that_a_step_changes_show_what_they_were() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let to = json!({ "type": "fill", "columns": [id(&project, "Region")] });
    let seen = tried(&app, &project, &Value::Null, &to);
    let region = id(&seen, "Region");
    assert_eq!(
        seen["trial"]["changed"],
        json!([{ "column": region, "cells": 2 }])
    );
    let touched = view(&seen, true);
    assert_eq!(texts(&app, &seen, &touched, "Region"), ["North", "South"]);
    assert_eq!(texts(&app, &seen, &touched, "Order"), ["P-0002", "P-0004"]);
    let page = page(&app, &seen, &seen["tables"][0], &view(&seen, false));
    let place = heads(&app, &seen, &view(&seen, false));
    let place = place.iter().position(|(name, _)| name == "Region").unwrap();
    let before = |row: usize| page["rows"][row]["cells"][place]["before"].clone();
    assert_eq!(before(0), Value::Null);
    assert_eq!(before(1)["state"], "blank");

    let clean = json!({
        "type": "clean", "columns": [id(&seen, "City")], "spaces": true, "accents": false, "case": "upper",
    });
    let seen = tried(&app, &seen, &Value::Null, &clean);
    assert_eq!(seen["trial"]["changed"][0]["cells"], 4);
    let done = accepted(&app, &seen);
    let all = json!({ "type": "all" });
    assert_eq!(
        texts(&app, &done, &all, "City"),
        ["LIMA", "LIMA", "CUSCO", "CUSCO"]
    );
    // The first trial was never a decision.
    assert_eq!(texts(&app, &done, &all, "Region")[1], "-");
}

#[test]
fn a_joined_and_a_removed_column_are_saved() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let columns = [id(&project, "City"), id(&project, "Region")];
    let join = json!({ "type": "join", "columns": columns, "between": "dash", "name": "Place" });
    let seen = tried(&app, &project, &Value::Null, &join);
    let joined = accepted(&app, &seen);
    let gone = json!({ "type": "remove", "columns": [id(&joined, "Person")] });
    let seen = tried(&app, &joined, &Value::Null, &gone);
    let head = ("Person".to_owned(), Some("gone".to_owned()));
    assert!(heads(&app, &seen, &view(&seen, false)).contains(&head));
    assert_eq!(texts(&app, &seen, &view(&seen, false), "Person")[3], "Olga");
    let done = accepted(&app, &seen);
    assert_eq!(done["questions"], 0, "{done}");

    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let place = home.path().join("people.sqlite");
    let sql = "SELECT count(*) FROM people WHERE place = 'Lima-North'";
    assert_eq!(number(&place, sql), 1);
    let sql = "SELECT count(*) FROM pragma_table_info('people') WHERE name = 'person'";
    assert_eq!(number(&place, sql), 0);
}

#[test]
fn a_step_that_cannot_work_is_refused_and_nothing_changes() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let taken = cut(&project, &["City", "Last"]);
    assert_eq!(refused(&app, &project, &taken), Problem::NameTaken);
    let nothing = json!({ "type": "remove", "columns": [] });
    assert_eq!(refused(&app, &project, &nothing), Problem::DoesNotFit);
    let unknown = json!({ "type": "fill", "columns": ["c9999"] });
    assert_eq!(refused(&app, &project, &unknown), Problem::DoesNotFit);
    assert_eq!(settled(&app)["trial"], Value::Null);

    // An answer about an old trial, and a decision in between.
    let seen = tried(
        &app,
        &project,
        &Value::Null,
        &cut(&project, &["First", "Last"]),
    );
    let old = seen["trial"]["number"].clone();
    let seen = tried(&app, &seen, &Value::Null, &cut(&project, &["A", "B"]));
    let stale = app.call("accept_trial", json!({ "number": old }));
    assert_eq!(stale.unwrap_err(), Problem::Stale);
    let rename =
        json!({ "type": "renameTable", "table": seen["tables"][0]["id"], "name": "Clients" });
    change(&app, &rename);
    let after = settled(&app);
    assert_eq!(after["trial"], Value::Null);
    let steps = |project: &Value| project["tables"][0]["steps"].as_array().unwrap().len();
    assert_eq!(steps(&after), steps(&project));
}

#[test]
fn a_moved_step_works_at_its_new_place_or_stays() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let seen = tried(
        &app,
        &project,
        &Value::Null,
        &cut(&project, &["First", "Last"]),
    );
    let done = accepted(&app, &seen);
    let gone = json!({ "type": "remove", "columns": [id(&done, "Last")] });
    let seen = tried(&app, &done, &Value::Null, &gone);
    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    let steps = table["steps"].as_array().unwrap();
    let last = steps.last().unwrap();
    assert_eq!(last["action"]["type"], "remove");
    let revision = &done["status"]["revision"];
    let to = |to: usize| {
        let change =
            json!({ "type": "moveStep", "table": table["id"], "step": last["id"], "to": to });
        json!({ "revision": revision, "change": change })
    };
    // The column does not exist yet at the start.
    assert_eq!(app.call("change", to(0)).unwrap_err(), Problem::DoesNotFit);
    assert_eq!(settled(&app)["tables"][0]["steps"], table["steps"]);
    let place = steps
        .iter()
        .position(|step| step["action"]["type"] == "cut");
    call(&app, "change", to(place.unwrap() + 1));
    let moved = settled(&app);
    let moved = &moved["tables"][0]["steps"][place.unwrap() + 1];
    assert_eq!(moved["id"], last["id"]);
}

#[test]
fn a_step_without_its_column_still_names_it_and_a_changed_value_gives_the_width() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let project = tried(
        &app,
        &project,
        &Value::Null,
        &cut(&project, &["First", "Rest"]),
    );
    let project = accepted(&app, &project);
    let copy = json!({ "type": "copy", "column": id(&project, "Rest"), "name": "Family" });
    let project = tried(&app, &project, &Value::Null, &copy);
    let project = accepted(&app, &project);
    let table = &project["tables"][0];
    let steps = table["steps"].as_array().unwrap();
    let cut = steps.iter().find(|step| step["action"]["type"] == "cut");
    let off =
        json!({ "type": "setOff", "table": table["id"], "step": cut.unwrap()["id"], "off": true });
    change(&app, &off);
    let project = settled(&app);
    let steps = project["tables"][0]["steps"].as_array().unwrap();
    let copy = steps.iter().find(|step| step["action"]["type"] == "copy");
    let copy = copy.unwrap();
    assert_eq!(copy["broken"], "noColumn", "{copy}");
    assert_eq!(copy["names"], json!(["Rest"]), "{copy}");

    let replace = json!({
        "type": "replace", "column": id(&project, "City"),
        "pairs": [{ "from": "Cusco", "stored": null, "to": "Cusco de los Andes" }],
    });
    let project = tried(&app, &project, &Value::Null, &replace);
    let project = accepted(&app, &project);
    let city = named(&project["tables"][0]["columns"], "City");
    assert_eq!(city["longest"], 18, "{city}");
}

pub(crate) fn filter(keep: bool, any: bool, conditions: &Value) -> Value {
    json!({ "type": "filter", "keep": keep, "any": any, "conditions": conditions })
}

/// What a trial does with each row of the table.
pub(crate) fn ends(app: &App, project: &Value) -> Vec<Value> {
    let page = page(app, project, &project["tables"][0], &view(project, false));
    let rows = page["rows"].as_array().unwrap().iter();
    rows.map(|row| row["goes"].clone()).collect()
}

#[test]
fn rows_that_a_condition_takes_are_seen_first() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let price = id(&project, "Price");
    let region = id(&project, "Region");
    let limit = json!([{ "type": "atLeast", "column": price, "limit": "2.5" }]);
    let seen = tried(&app, &project, &Value::Null, &filter(true, false, &limit));
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 1, "setAside": 0 })
    );
    let stays = Value::Null;
    let removed = json!("removed");
    assert_eq!(
        ends(&app, &seen),
        [removed.clone(), stays.clone(), stays.clone(), stays.clone()]
    );
    assert_eq!(texts(&app, &seen, &view(&seen, true), "Order"), ["P-0001"]);

    // Any of the conditions is enough, and the rows that fit go.
    let two = json!([
        { "type": "empty", "column": region },
        { "type": "oneOf", "column": price, "values": ["3.50"] },
    ]);
    let seen = tried(&app, &seen, &Value::Null, &filter(false, true, &two));
    assert_eq!(
        ends(&app, &seen),
        [stays, removed.clone(), removed.clone(), removed]
    );
    let done = accepted(&app, &seen);
    let all = json!({ "type": "all" });
    assert_eq!(texts(&app, &done, &all, "Order"), ["P-0001"]);
    assert_eq!(done["tables"][0]["count"]["removed"], 3);

    // The form opens with the values as the app writes them.
    let steps = done["tables"][0]["steps"].as_array().unwrap();
    let step = steps.last().unwrap();
    assert_eq!(step["took"], 3);
    assert_eq!(step["names"].as_array().unwrap().len(), 2);
    let place = json!({ "table": done["tables"][0]["id"], "step": step["id"] });
    let mut written = call(&app, "step", in_english(&place));
    assert_eq!(written["any"], true);
    assert_eq!(written["conditions"][1]["values"], json!(["3.5"]));
    written["conditions"].as_array_mut().unwrap().remove(0);
    let seen = tried(&app, &done, &step["id"], &written);
    // Rows that the step took before are there again.
    assert_eq!(ends(&app, &seen).len(), 4);
    let done = accepted(&app, &seen);
    assert_eq!(done["tables"][0]["count"]["removed"], 1);
}

#[test]
fn a_condition_with_a_value_of_another_type_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let price = id(&project, "Price");
    let person = id(&project, "Person");
    for condition in [
        json!({ "type": "atLeast", "column": price, "limit": "2,5" }),
        json!({ "type": "atLeast", "column": price, "limit": "" }),
        json!({ "type": "atMost", "column": price, "limit": "2.505" }),
        json!({ "type": "oneOf", "column": price, "values": [] }),
        json!({ "type": "contains", "column": person, "text": " " }),
    ] {
        let to = filter(true, false, &json!([condition]));
        assert_eq!(refused(&app, &project, &to), Problem::BadValue, "{to}");
    }
    let order = json!([{ "type": "atLeast", "column": person, "limit": "a" }]);
    let to = filter(true, false, &order);
    assert_eq!(refused(&app, &project, &to), Problem::DoesNotFit);
    let none = filter(true, false, &json!([]));
    assert_eq!(refused(&app, &project, &none), Problem::BadValue);
}

#[test]
fn another_type_stops_a_condition_and_not_the_table() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let price = id(&project, "Price");
    let limit = json!([{ "type": "oneOf", "column": price, "values": ["2.5"] }]);
    let seen = tried(&app, &project, &Value::Null, &filter(true, false, &limit));
    let done = accepted(&app, &seen);
    assert_eq!(done["tables"][0]["count"]["saved"], 1);
    let to = json!({
        "type": "setType", "table": done["tables"][0]["id"], "column": price,
        "to": { "type": "integer", "mark": "comma", "unit": null }, "misfits": "empty", "settles": false,
    });
    change(&app, &to);
    let now = settled(&app);
    let table = &now["tables"][0];
    assert_eq!(table["problem"], Value::Null);
    assert_eq!(table["count"]["rows"], 4);
    let steps = table["steps"].as_array().unwrap();
    assert_eq!(steps.last().unwrap()["broken"], "value");
    assert_eq!(now["questions"], 1);
}

#[test]
fn a_page_is_complete_only_when_it_says_which_rows_go() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let person = id(&project, "Person");
    // The interface asks for the rows at once, and never again after a complete page.
    for number in 0..10 {
        let value =
            json!([{ "type": "notOneOf", "column": person, "values": [number.to_string()] }]);
        let seen = call(
            &app,
            "try_step",
            input(&project, &Value::Null, &filter(false, false, &value)),
        );
        assert_eq!(ends(&app, &seen), vec![json!("removed"); 4]);
    }
}

fn duplicates(columns: &[Value], keep: &Value) -> Value {
    json!({ "type": "duplicates", "all": columns.is_empty(), "columns": columns, "keep": keep })
}

#[test]
fn rows_that_say_the_same_are_seen_first() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let (city, price) = (id(&project, "City"), id(&project, "Price"));
    let (stays, removed) = (Value::Null, json!("removed"));
    let first = json!({ "type": "first" });

    // Nothing is equal in every column.
    let seen = tried(&app, &project, &Value::Null, &duplicates(&[], &first));
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 0, "setAside": 0 })
    );

    let largest = json!({ "type": "largest", "column": price });
    let to = duplicates(std::slice::from_ref(&city), &largest);
    let seen = tried(&app, &seen, &Value::Null, &to);
    assert_eq!(
        ends(&app, &seen),
        [stays.clone(), stays.clone(), removed, stays]
    );
    assert_eq!(texts(&app, &seen, &view(&seen, true), "Order"), ["P-0003"]);
    let done = accepted(&app, &seen);
    let steps = done["tables"][0]["steps"].as_array().unwrap();
    let step = steps.last().unwrap();
    assert_eq!(step["took"], 1);
    assert_eq!(step["names"], json!(["City", "Price"]));
    let place = json!({ "table": done["tables"][0]["id"], "step": step["id"] });
    assert_eq!(call(&app, "step", in_english(&place)), to);

    // No column is not the same as every column.
    let none = json!({ "type": "duplicates", "all": false, "columns": [], "keep": first });
    assert_eq!(refused(&app, &done, &none), Problem::BadValue);
    let by_itself = duplicates(&[price], &largest);
    assert_eq!(refused(&app, &done, &by_itself), Problem::DoesNotFit);
}

#[test]
fn rows_without_a_clear_winner_wait_and_can_be_seen() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let price = id(&project, "Price");
    let region = id(&project, "Region");
    // Two rows of the same region with the same price, and other people.
    let fill = json!({ "type": "fill", "columns": [region] });
    let seen = tried(&app, &project, &Value::Null, &fill);
    let filled = accepted(&app, &seen);
    let pairs = json!([{ "from": "2,50", "stored": null, "to": "1,50" }]);
    let replace = json!({ "type": "replace", "column": price, "pairs": pairs });
    let seen = tried(&app, &filled, &Value::Null, &replace);
    let same = accepted(&app, &seen);
    let smallest = json!({ "type": "smallest", "column": price });
    let to = duplicates(&[region], &smallest);
    let seen = tried(&app, &same, &Value::Null, &to);
    assert_eq!(
        ends(&app, &seen),
        [
            json!("setAside"),
            json!("setAside"),
            Value::Null,
            json!("removed")
        ]
    );
    let done = accepted(&app, &seen);
    let count = &done["tables"][0]["count"];
    assert_eq!(
        (&count["removed"], &count["setAside"]),
        (&json!(1), &json!(2))
    );
    let steps = done["tables"][0]["steps"].as_array().unwrap();
    let step = steps.last().unwrap();
    assert_eq!(step["took"], 1);
    let by = json!({ "type": "tie", "step": step["id"] });
    let view = json!({ "type": "taken", "by": by });
    assert_eq!(texts(&app, &done, &view, "Order"), ["P-0001", "P-0002"]);
}

#[test]
fn the_rows_of_one_table_go_below_another() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = people(home.path());
    let text = "Order;Region;Person;City;Price;Paid\n\
        Q-0001;North;Rosa;Lima;1.000,50;yes\nQ-0002;;Juan;Lima;7,50;no\nQ-0003;South;Ines;Cusco;8,50;yes\n";
    let file = write(home.path(), "april.csv", text);
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let (people, april) = (&project["tables"][0], &project["tables"][1]);
    let region = json!({ "type": "fill", "columns": [named(&april["columns"], "Region")["id"]] });
    let revision = &project["status"]["revision"];
    let to = json!({ "revision": revision, "table": april["id"], "step": null, "to": region });
    call(&app, "try_step", to);
    let project = accepted(&app, &settled(&app));
    let fill = project["tables"][1]["steps"].as_array().unwrap().last();
    let fill = fill.unwrap()["id"].clone();

    let unions = call(&app, "unions", json!({ "table": people["id"] }));
    assert_eq!(unions["ready"], true);
    let other = &unions["tables"][0];
    assert_eq!(other["other"]["table"], april["id"], "{unions}");
    assert_eq!(other["other"]["new"], json!(["Paid"]));
    assert_eq!(other["other"]["gone"], json!([]));
    assert_eq!(other["steps"], json!([fill]));

    let unite = |project: &Value, table: &Value, into: &Value| {
        let revision = &project["status"]["revision"];
        let input = json!({ "revision": revision, "table": table, "into": into });
        app.call("unite", input)
    };
    let itself = unite(&project, &people["id"], &people["id"]);
    assert_eq!(itself.unwrap_err(), Problem::DoesNotFit);
    unite(&project, &april["id"], &people["id"]).unwrap();
    let old = unite(&project, &april["id"], &people["id"]);
    assert_eq!(old.unwrap_err(), Problem::Stale);

    let project = settled(&app);
    let tables = project["tables"].as_array().unwrap();
    let [table] = &tables[..] else {
        panic!("{project}");
    };
    balances(&table["count"]);
    assert_eq!(table["count"]["saved"], 7, "{table}");
    let view = json!({ "type": "all" });
    let prices = texts(&app, &project, &view, "Price");
    assert_eq!(prices[4..], ["1000.5", "7.5", "8.5"], "{prices:?}");
    let paid = texts(&app, &project, &view, "Paid");
    assert_eq!(paid[..4], ["-", "-", "-", "-"]);

    call(&app, "undo", json!({}));
    let project = settled(&app);
    assert_eq!(project["tables"].as_array().unwrap().len(), 2);
    assert_eq!(project["tables"][1]["count"]["saved"], 3);
}

/// The place of a step, with English words for a formula.
pub(crate) fn in_english(place: &Value) -> Value {
    let mut place = place.clone();
    place["language"] = json!("en");
    place
}
