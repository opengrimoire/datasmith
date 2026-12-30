//! Columns that come from another table, through the commands.

use crate::steps::{
    accepted, filter, heads, id, in_english, input, people, refused, texts, tried, view,
};
use crate::{add_all, balances, call, change, named, saving, settled, start, write};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) const CITIES: &str = "Town;Country;Founded\n\
    Lima;Peru;1535\n\
    Quito;Ecuador;1534\n\
    Bogota;Colombia;1538\n";

/// The people, with a second table of cities.
pub(crate) fn with_cities(home: &Path, cities: &str) -> (App, Value) {
    let (app, _) = people(home);
    let file = write(home, "cities.csv", cities);
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    (app, project)
}

pub(crate) fn there(project: &Value, column: &str) -> Value {
    named(&project["tables"][1]["columns"], column)["id"].clone()
}

fn lookup(project: &Value, take: &[(&str, &str)]) -> Value {
    let take = take
        .iter()
        .map(|(from, name)| json!({ "column": there(project, from), "name": name }));
    json!({
        "type": "lookup", "table": project["tables"][1]["id"],
        "pairs": [{ "own": id(project, "City"), "other": there(project, "Town") }],
        "take": take.collect::<Vec<_>>(),
    })
}

/// The last step of the first table.
pub(crate) fn last_step(project: &Value) -> &Value {
    let steps = project["tables"][0]["steps"].as_array().unwrap();
    steps.last().unwrap()
}

#[test]
fn columns_of_another_table_are_seen_first_and_then_stay() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = with_cities(home.path(), CITIES);
    let (people, cities) = (&project["tables"][0], &project["tables"][1]);
    assert_eq!(people["reads"], json!([cities["id"]]));

    let to = lookup(&project, &[("Country", "Country"), ("Founded", "Since")]);
    let seen = tried(&app, &project, &Value::Null, &to);
    let alone = json!({ "withoutValue": 0, "withoutPartner": 3 });
    assert_eq!(seen["trial"]["alone"], alone);
    let trial = view(&seen, false);
    let new = heads(&app, &seen, &trial);
    let new: Vec<&str> = new
        .iter()
        .filter(|(_, change)| change.as_deref() == Some("new"))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(new, ["Country", "Since"]);
    assert_eq!(texts(&app, &seen, &trial, "Since"), ["1535", "-", "-", "-"]);
    let without = texts(&app, &seen, &view(&seen, true), "City");
    assert_eq!(without, ["lima", "Cusco", "Cusco"]);

    let done = accepted(&app, &seen);
    let all = json!({ "type": "all" });
    assert_eq!(texts(&app, &done, &all, "Country"), ["Peru", "-", "-", "-"]);
    let step = last_step(&done).clone();
    assert_eq!(step["alone"], alone);
    let action = json!({
        "type": "lookup", "table": cities["id"], "from": cities["name"], "to": ["Country", "Since"],
    });
    assert_eq!(step["action"], action);
    let rows = json!({ "type": "alone", "step": step["id"] });
    assert_eq!(texts(&app, &done, &rows, "Order").len(), 3);
    let kind = &named(&done["tables"][0]["columns"], "Since")["kind"];
    assert_eq!(kind["type"], "integer");
    // The other table would look in itself.
    assert_eq!(done["tables"][1]["reads"], json!([]));

    // The step opens as it was written, and can bring other columns.
    let place = json!({ "table": done["tables"][0]["id"], "step": step["id"] });
    let opened = call(&app, "step", in_english(&place));
    assert_eq!(opened, to);
    let to = lookup(&done, &[("Founded", "Year")]);
    let seen = tried(&app, &done, &step["id"], &to);
    let done = accepted(&app, &seen);
    assert_eq!(texts(&app, &done, &all, "Year"), ["1535", "-", "-", "-"]);

    // Without the step, its columns are gone.
    let edit = json!({
        "type": "removeStep", "table": done["tables"][0]["id"], "step": step["id"],
    });
    change(&app, &edit);
    let done = settled(&app);
    let names = heads(&app, &done, &all);
    assert!(names.iter().all(|(name, _)| name != "Year"), "{names:?}");
}

#[test]
fn a_change_of_the_other_table_reaches_the_columns_that_came() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = with_cities(home.path(), CITIES);
    let to = lookup(&project, &[("Country", "Country")]);
    let done = accepted(&app, &tried(&app, &project, &Value::Null, &to));
    let countries = |project: &Value| texts(&app, project, &json!({ "type": "all" }), "Country");
    assert_eq!(countries(&done), ["Peru", "-", "-", "-"]);

    // A name of the first table changes nothing that comes from the other one.
    let rename = json!({
        "type": "renameColumn", "table": done["tables"][0]["id"], "column": id(&done, "Person"), "name": "Who",
    });
    change(&app, &rename);
    assert_eq!(countries(&settled(&app)), ["Peru", "-", "-", "-"]);

    let done = settled(&app);
    let country = there(&done, "Country");
    let step = json!({
        "type": "replace", "column": country, "pairs": [{ "from": "Peru", "stored": null, "to": "PE" }],
    });
    let revision = &done["status"]["revision"];
    let input = json!({
        "revision": revision, "table": done["tables"][1]["id"], "step": null, "to": step,
    });
    call(&app, "try_step", input);
    let done = accepted(&app, &settled(&app));
    assert_eq!(countries(&done), ["PE", "-", "-", "-"]);
    balances(&done["tables"][0]["count"]);

    // The evidence and the finished table are also there after the app was closed.
    let key = done["key"].clone();
    call(&app, "close_project", json!({}));
    drop(app);
    let app = crate::app(home.path());
    call(&app, "open_project", json!({ "key": key }));
    let next = settled(&app);
    let all = json!({ "type": "all" });
    assert_eq!(texts(&app, &next, &all, "Country"), ["PE", "-", "-", "-"]);
}

#[test]
fn another_table_that_is_read_again_gives_its_new_values() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = with_cities(home.path(), CITIES);
    let to = lookup(&project, &[("Country", "Country")]);
    let done = accepted(&app, &tried(&app, &project, &Value::Null, &to));
    let countries = |project: &Value| texts(&app, project, &json!({ "type": "all" }), "Country");
    assert_eq!(countries(&done), ["Peru", "-", "-", "-"]);

    write(
        home.path(),
        "cities.csv",
        &CITIES.replace("Peru", "Republic of Peru"),
    );
    let input = json!({ "source": done["sources"][1]["id"] });
    let draft = call(&app, "read_again", input);
    settled(&app);
    let read = call(&app, "draft", json!({ "draft": draft }));
    let input = json!({ "draft": draft, "tables": read["proposed"], "column": null });
    call(&app, "add_draft", input);
    let again = settled(&app);
    assert_eq!(countries(&again), ["Republic of Peru", "-", "-", "-"]);
}

#[test]
fn a_repeated_key_is_said_and_the_step_cannot_be_accepted() {
    let home = tempfile::tempdir().unwrap();
    let cities = format!("{CITIES}Lima;Ohio;1820\n");
    let (app, project) = with_cities(home.path(), &cities);
    let to = lookup(&project, &[("Country", "Country")]);
    call(&app, "try_step", input(&project, &Value::Null, &to));
    let seen = settled(&app);
    let trial = &seen["trial"];
    assert_eq!(trial["problem"]["code"], "not_unique", "{trial}");
    assert_eq!(trial["problem"]["rows"], 2);
    assert_eq!(trial["ready"], false);
    let number = json!({ "number": trial["number"] });
    let refusal = app.call("accept_trial", number.clone()).unwrap_err();
    assert_eq!(refusal, Problem::Stale);
    call(&app, "drop_trial", number);

    // The person takes one of the two away, and then the same step works.
    let founded = there(&seen, "Founded");
    let to_filter = filter(
        false,
        false,
        &json!([{ "type": "atLeast", "column": founded, "limit": "1800" }]),
    );
    let input = json!({
        "revision": seen["status"]["revision"], "table": seen["tables"][1]["id"], "step": null, "to": to_filter,
    });
    call(&app, "try_step", input);
    let done = accepted(&app, &settled(&app));
    let done = accepted(&app, &tried(&app, &done, &Value::Null, &to));

    // Later the filter goes away: the project says it, and a run asks and saves nothing.
    let filter = done["tables"][1]["steps"].as_array().unwrap().last();
    let filter = filter.unwrap()["id"].clone();
    let edit = json!({ "type": "removeStep", "table": done["tables"][1]["id"], "step": filter });
    change(&app, &edit);
    let shown = settled(&app);
    assert_eq!(
        shown["tables"][0]["problem"]["code"], "not_unique",
        "{shown}"
    );
    assert_eq!(shown["tables"][1]["problem"], Value::Null);
    let place = home.path().join("people.sqlite");
    call(&app, "save_to", json!({ "path": place }));
    saving(&app);
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(asked["decision"]["type"], "notUnique", "{asked}");
    assert_eq!(asked["decision"]["step"], last_step(&shown)["id"]);
    assert!(!place.exists());
}

#[test]
fn a_search_that_cannot_work_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = with_cities(home.path(), CITIES);
    let good = lookup(&project, &[("Country", "Country")]);
    let with = |part: &str, value: Value| {
        let mut changed = good.clone();
        changed[part] = value;
        refused(&app, &project, &changed)
    };
    assert_eq!(with("pairs", json!([])), Problem::BadValue);
    assert_eq!(with("take", json!([])), Problem::BadValue);
    let own = project["tables"][0]["id"].clone();
    let columns = json!([{ "own": id(&project, "City"), "other": id(&project, "Person") }]);
    assert_ne!(with("table", own), Problem::Internal);
    assert_ne!(with("pairs", columns), Problem::Internal);
    // A price never says the same as a name.
    let kinds = json!([{ "own": id(&project, "Price"), "other": there(&project, "Town") }]);
    assert_ne!(with("pairs", kinds), Problem::Internal);
    let name = json!([{ "column": there(&project, "Country"), "name": "Price" }]);
    assert_eq!(with("take", name), Problem::NameTaken);
    let after = call(&app, "project", json!({}));
    assert_eq!(after["status"]["revision"], project["status"]["revision"]);
    assert_eq!(after["trial"], Value::Null);
}
