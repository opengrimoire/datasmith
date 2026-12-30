//! The next file of a table that has one column for each month.

use crate::shape::unpivot;
use crate::steps::{accepted, tried};
use crate::{add_all, app, call, has_nothing_new, number, saving, say, settled, start, write};
use ds_app::App;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Three products with a column for each month. An amount says its month, to find it later.
fn sales(months: &[&str], amount: impl Fn(usize, usize) -> String) -> String {
    let line = |(row, name): (usize, &&str)| {
        let cells: String = (0..months.len())
            .map(|month| format!(";{}", amount(row, month)))
            .collect();
        format!("{name}{cells}\n")
    };
    let rows: String = ["Salt", "Bread", "Honey"]
        .iter()
        .enumerate()
        .map(line)
        .collect();
    format!("Product;{}\n{rows}", months.join(";"))
}

fn plain(row: usize, month: usize) -> String {
    format!("{}{row},50", month + 1)
}

/// A project that turns the months of a file into rows, saved one time.
pub(crate) fn project(home: &Path, months: &[&str]) -> (App, PathBuf) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Sales" }));
    let file = write(home, "sales.csv", &sales(months, plain));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let to = unpivot(&project, months, false);
    let project = tried(&app, &project, &Value::Null, &to);
    accepted(&app, &project);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    (app, home.join("sales.sqlite"))
}

fn save(app: &App) -> Value {
    saving(app);
    start(app, false);
    saving(app)
}

fn is_saved(after: &Value) -> bool {
    after["decision"] == Value::Null && after["runs"][0]["outcome"] == "saved"
}

fn count(database: &Path, month: &str) -> i64 {
    let sql = format!("select count(*) from sales where month = '{month}'");
    number(database, &sql)
}

#[test]
fn a_new_month_becomes_rows_like_the_others() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path(), &["January", "February"]);
    assert_eq!(number(&database, "select count(*) from sales"), 6);

    let text = sales(&["January", "February", "March"], plain);
    write(home.path(), "sales.csv", &text);
    let after = save(&app);
    let decision = &after["decision"];
    assert_eq!(decision["type"], "newColumns", "{after}");
    assert_eq!(decision["columns"], json!(["March"]));
    assert_eq!(decision["beside"], "February");
    assert_eq!(decision["examples"].as_array().unwrap().len(), 3);
    assert_eq!(count(&database, "March"), 0);

    let after = say(&app, &after, "yes");
    assert!(is_saved(&after), "{after}");
    assert_eq!(count(&database, "March"), 3);
    // Its values are numbers, like the ones of the other months.
    let sql = "select cast(sum(sales) * 10 as integer) from sales where month = 'March'";
    assert_eq!(number(&database, sql), 945);
    assert!(has_nothing_new(&save(&app)));

    // One undo takes the answer back.
    call(&app, "undo", json!({}));
    settled(&app);
    assert_eq!(save(&app)["decision"]["type"], "newColumns");
}

#[test]
fn a_month_between_others_stays_between_them() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path(), &["January", "March"]);
    let text = sales(
        &["December", "January", "February", "March", "April"],
        plain,
    );
    write(home.path(), "sales.csv", &text);
    let after = save(&app);
    let new = json!(["December", "February", "April"]);
    assert_eq!(after["decision"]["columns"], new, "{after}");
    let after = say(&app, &after, "yes");
    assert!(is_saved(&after), "{after}");

    let project = settled(&app);
    let steps = project["tables"][0]["steps"].as_array().unwrap();
    let step = steps
        .iter()
        .find(|step| step["action"]["type"] == "unpivot");
    let names = json!(["December", "January", "February", "March", "April"]);
    assert_eq!(step.unwrap()["names"], names);
    assert_eq!(number(&database, "select count(*) from sales"), 15);
}

#[test]
fn a_column_that_nobody_needs_is_a_question_only_one_time() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path(), &["January", "February"]);
    let with_note = |row: usize, month: usize| {
        if month == 2 {
            format!("note {row}")
        } else {
            plain(row, month)
        }
    };
    let text = sales(&["January", "February", "Notes"], with_note);
    write(home.path(), "sales.csv", &text);
    let after = save(&app);
    assert_eq!(after["decision"]["columns"], json!(["Notes"]), "{after}");
    let after = say(&app, &after, "no");
    assert!(is_saved(&after), "{after}");
    assert_eq!(number(&database, "select count(*) from sales"), 6);

    // Another kind of column is another question.
    let other = |row: usize, month: usize| {
        if month == 2 {
            format!("other {row}")
        } else {
            plain(row, month)
        }
    };
    let text = sales(&["January", "February", "Notes", "March"], other);
    write(home.path(), "sales.csv", &text);
    let after = save(&app);
    assert_eq!(after["decision"]["columns"], json!(["March"]), "{after}");
}

#[test]
fn a_new_column_without_values_loses_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path(), &["January", "February"]);
    let empty = |row: usize, month: usize| {
        if month == 2 {
            String::new()
        } else {
            plain(row, month)
        }
    };
    let text = sales(&["January", "February", "March"], empty);
    write(home.path(), "sales.csv", &text);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(number(&database, "select count(*) from sales"), 6);
}

#[test]
fn months_that_roll_are_never_the_same_column() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path(), &["January", "February", "March"]);
    let roll = |months: &[&str]| {
        write(home.path(), "sales.csv", &sales(months, plain));
        save(&app)
    };
    let after = roll(&["February", "March", "April"]);
    let decision = &after["decision"];
    assert_eq!(decision["type"], "noColumns", "{after}");
    assert_eq!(decision["columns"], json!(["January"]));
    assert_eq!(decision["same"], Value::Null);
    assert_eq!(decision["canMiss"], true);

    let after = say(&app, &after, "accept");
    assert_eq!(after["decision"]["columns"], json!(["April"]), "{after}");
    let after = say(&app, &after, "yes");
    assert!(is_saved(&after), "{after}");
    assert_eq!(count(&database, "January"), 0);
    assert_eq!(count(&database, "April"), 3);

    // That January is not there is no news now.
    assert!(has_nothing_new(&save(&app)));
    let after = roll(&["March", "April", "May"]);
    assert_eq!(after["decision"]["columns"], json!(["February"]), "{after}");
}

#[test]
fn a_column_that_the_rows_need_cannot_be_missing() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path(), &["January", "February"]);
    let text = sales(&["January", "February"], plain).replace("Product;", "January 2;");
    write(home.path(), "sales.csv", &text);
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noColumns", "{after}");
    assert_eq!(after["decision"]["canMiss"], false);
}

#[test]
fn a_file_of_a_folder_can_have_one_month_more() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("Regions");
    std::fs::create_dir_all(&folder).unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Sales" }));
    let months = ["January", "February"];
    let note = |row: usize, month: usize| {
        if month == 2 {
            format!("note {row}")
        } else {
            plain(row, month)
        }
    };
    write(&folder, "east.csv", &sales(&months, plain));
    let of_north = |row, month| format!("1{}", plain(row, month));
    write(&folder, "north.csv", &sales(&months, of_north));
    let with_notes = ["January", "February", "Notes"];
    write(&folder, "south.csv", &sales(&with_notes, note));
    call(&app, "read_files", json!({ "paths": [folder] }));
    let project = add_all(&app);
    let to = unpivot(&project, &months, false);
    let project = tried(&app, &project, &Value::Null, &to);
    accepted(&app, &project);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(after["runs"][0]["tables"][0]["count"]["rows"], 18);

    // The person saw the notes when the folder was added.
    let of_upper = |row, month| format!("2{}", note(row, month));
    write(&folder, "upper.csv", &sales(&with_notes, of_upper));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(after["runs"][0]["tables"][0]["count"]["rows"], 24);

    write(
        &folder,
        "west.csv",
        &sales(&["January", "February", "March"], plain),
    );
    let after = save(&app);
    let decision = &after["decision"];
    assert_eq!(decision["type"], "inFolder", "{after}");
    assert_eq!(decision["name"], "west.csv");
    assert_eq!(decision["why"]["type"], "newColumns");
    assert_eq!(decision["why"]["columns"], json!(["March"]));
    let after = say(&app, &after, "yes");
    assert!(is_saved(&after), "{after}");
    // The other files have no March, so they give no rows for it.
    assert_eq!(after["runs"][0]["tables"][0]["count"]["rows"], 33);
    assert!(has_nothing_new(&save(&app)));
}
