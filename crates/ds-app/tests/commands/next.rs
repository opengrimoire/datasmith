//! The next run, when a file has the same columns and says something else.

use crate::lookup::{CITIES, last_step, with_cities};
use crate::steps::{accepted, filter, id, tried};
use crate::{
    add_all, app, call, has_nothing_new, named, number, saving, say, settled, start, write,
};
use ds_app::App;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Ten sales with a date that `day` writes, in a region.
fn sales(region: &str, day: impl Fn(u32) -> String) -> String {
    let line = |row: u32| format!("{region}-{row};{region};{};{row},50\n", day(row));
    let lines: String = (1..=10).map(line).collect();
    format!("Order;Region;Day;Amount\n{lines}")
}

fn plain(row: u32) -> String {
    format!("{:02}/01/2026", row + 12)
}

/// Words that are no date for the first rows.
fn soon(rows: u32) -> impl Fn(u32) -> String {
    move |row| {
        if row <= rows {
            format!("soon {row}")
        } else {
            plain(row)
        }
    }
}

/// A project with one file, and the place of its database.
fn project(home: &Path, text: &str) -> (App, Value, PathBuf) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Sales" }));
    let file = write(home, "sales.csv", text);
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    (app, project, home.join("sales.sqlite"))
}

fn save(app: &App) -> Value {
    saving(app);
    start(app, false);
    saving(app)
}

fn is_saved(after: &Value) -> bool {
    after["decision"] == Value::Null && after["runs"][0]["outcome"] == "saved"
}

#[test]
fn more_values_that_do_not_fit_are_a_question_only_one_time() {
    let home = tempfile::tempdir().unwrap();
    let (app, project, database) = project(home.path(), &sales("North", plain));
    assert!(is_saved(&save(&app)));

    // One value is counted, and nobody is asked.
    write(home.path(), "sales.csv", &sales("North", soon(1)));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(number(&database, "select count(*) from sales"), 9);

    write(home.path(), "sales.csv", &sales("North", soon(4)));
    let after = save(&app);
    let decision = &after["decision"];
    assert_eq!(decision["type"], "noFit", "{after}");
    assert_eq!(decision["area"], project["sources"][0]["areas"][0]["id"]);
    assert_eq!(decision["before"], json!({ "rows": 1, "of": 10 }));
    assert_eq!(decision["now"], json!({ "rows": 4, "of": 10 }));
    assert_eq!(decision["examples"], json!(["soon 1", "soon 2", "soon 3"]));
    // The database did not change.
    assert_eq!(number(&database, "select count(*) from sales"), 9);

    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{after}");
    assert_eq!(number(&database, "select count(*) from sales"), 6);
    assert!(has_nothing_new(&save(&app)));
    // The answer is the new normal.
    write(home.path(), "sales.csv", &sales("South", soon(4)));
    assert!(is_saved(&save(&app)));
}

#[test]
fn a_filter_that_takes_nearly_everything_is_a_question() {
    let home = tempfile::tempdir().unwrap();
    let (app, project, database) = project(home.path(), &sales("North", plain));
    let one = json!([{ "type": "oneOf", "column": id(&project, "Region"), "values": ["North"] }]);
    let project = tried(&app, &project, &Value::Null, &filter(true, false, &one));
    accepted(&app, &project);
    assert!(is_saved(&save(&app)));

    write(home.path(), "sales.csv", &sales("NORTH", plain));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "fewSaved", "{after}");
    let decision = &after["decision"];
    assert_eq!(decision["before"], json!({ "rows": 10, "of": 10 }));
    assert_eq!(decision["now"], json!({ "rows": 0, "of": 10 }));
    assert_eq!(number(&database, "select count(*) from sales"), 10);

    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{after}");
    assert_eq!(number(&database, "select count(*) from sales"), 0);
}

#[test]
fn a_bad_file_is_not_hidden_by_the_other_ones_of_its_folder() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let folder = home.path().join("Months");
    std::fs::create_dir_all(&folder).unwrap();
    for month in 1..=12 {
        let text = sales(&format!("M{month}"), plain);
        write(&folder, &format!("{month:02}.csv"), &text);
    }
    call(&app, "create_project", json!({ "name": "Sales" }));
    call(&app, "read_files", json!({ "paths": [folder] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    assert!(is_saved(&save(&app)));

    // Four of 130 rows are few, and four of ten are not.
    write(&folder, "13.csv", &sales("M13", soon(4)));
    let after = save(&app);
    let decision = &after["decision"];
    assert_eq!(decision["type"], "inFolder", "{after}");
    assert_eq!(decision["name"], "13.csv");
    assert_eq!(decision["isNew"], true);
    assert_eq!(decision["why"]["type"], "noFit");
    assert_eq!(decision["why"]["now"], json!({ "rows": 4, "of": 10 }));

    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{after}");
    assert!(has_nothing_new(&save(&app)));
    // A good file with the usual rows is no question.
    write(&folder, "14.csv", &sales("M14", plain));
    assert!(is_saved(&save(&app)));
}

#[test]
fn a_change_of_the_other_table_of_a_step_is_a_question() {
    let home = tempfile::tempdir().unwrap();
    let cities = CITIES.replace("Quito", "Cusco").replace("Bogota", "lima");
    let (app, project) = with_cities(home.path(), &cities);
    let there = |column: &str| named(&project["tables"][1]["columns"], column)["id"].clone();
    let lookup = json!({
        "type": "lookup", "table": project["tables"][1]["id"],
        "pairs": [{ "own": id(&project, "City"), "other": there("Town") }],
        "take": [{ "column": there("Country"), "name": "Country" }],
    });
    let project = accepted(&app, &tried(&app, &project, &Value::Null, &lookup));
    assert_eq!(last_step(&project)["action"]["type"], "lookup");
    assert!(is_saved(&save(&app)));

    write(home.path(), "cities.csv", &cities.replace("Cusco", "CUSCO"));
    let after = save(&app);
    let decision = &after["decision"];
    assert_eq!(decision["type"], "noFit", "{after}");
    assert_eq!(decision["area"], Value::Null);
    assert_eq!(decision["table"], project["tables"][0]["id"]);
    assert_eq!(decision["step"], last_step(&project)["id"]);
    assert_eq!(decision["now"], json!({ "rows": 2, "of": 4 }));
    assert_eq!(decision["examples"], json!([]));

    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{after}");
    assert!(has_nothing_new(&save(&app)));
}

#[test]
fn a_new_value_that_has_no_column_is_a_question() {
    let home = tempfile::tempdir().unwrap();
    let month = |name: &str| {
        let line = |shop: u32| format!("S-{shop};{name};{shop},50\n");
        (1..=4).map(line).collect::<String>()
    };
    let text = format!("Shop;Month;Amount\n{}{}", month("Jan"), month("Feb"));
    let (app, project, database) = project(home.path(), &text);
    let to = json!([{ "text": "Jan", "name": "January" }, { "text": "Feb", "name": "February" }]);
    let pivot = json!({
        "type": "pivot", "columns": [id(&project, "Shop")], "label": id(&project, "Month"),
        "value": id(&project, "Amount"), "to": to, "several": null,
    });
    accepted(&app, &tried(&app, &project, &Value::Null, &pivot));
    assert!(is_saved(&save(&app)));

    write(home.path(), "sales.csv", &format!("{text}{}", month("Mar")));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    assert_eq!(after["decision"]["now"], json!({ "rows": 4, "of": 12 }));
    assert_eq!(number(&database, "select count(*) from sales"), 4);
    assert!(is_saved(&say(&app, &after, "accept")));
    settled(&app);
}

#[test]
fn the_same_files_again_change_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, project, database) = project(home.path(), &sales("North", plain));
    assert!(is_saved(&save(&app)));
    let first = std::fs::read(&database).unwrap();

    // The same content is the same file, also when somebody wrote it again.
    write(home.path(), "sales.csv", &sales("North", plain));
    let after = save(&app);
    assert!(has_nothing_new(&after), "{after}");
    assert_eq!(after["runs"][1]["outcome"], "saved");
    assert_eq!(std::fs::read(&database).unwrap(), first);

    // The run after it still knows how well the last file fitted.
    write(home.path(), "sales.csv", &sales("North", soon(4)));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    write(home.path(), "sales.csv", &sales("North", plain));
    assert!(has_nothing_new(&save(&app)));

    // Another decision gives other tables.
    let one = json!([{ "type": "atLeast", "column": id(&project, "Amount"), "limit": "5" }]);
    let project = tried(
        &app,
        &settled(&app),
        &Value::Null,
        &filter(true, false, &one),
    );
    accepted(&app, &project);
    assert!(is_saved(&save(&app)));
    assert_eq!(number(&database, "select count(*) from sales"), 6);
    assert!(has_nothing_new(&save(&app)));

    // A database that is gone is written again.
    std::fs::remove_file(&database).unwrap();
    assert!(is_saved(&save(&app)));
    assert_eq!(number(&database, "select count(*) from sales"), 6);
}
