//! The next run, when a file has the same columns and says something else.

use crate::folder::{book, sheet};
use crate::lookup::{CITIES, last_step, with_cities};
use crate::steps::{accepted, filter, id, tried};
use crate::{
    add_all, app, call, has_nothing_new, named, number, saving, say, settled, start, write,
};
use ds_app::App;
use ds_lab::write::sheet::{Cell, Sheet};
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

    write(home.path(), "sales.csv", &sales("South", plain));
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

/// The sales with one more column.
fn with_email(region: &str) -> String {
    let text = sales(region, plain);
    let mut lines = text.lines();
    let header = lines.next().unwrap();
    let rows = lines.zip(1..);
    let rows: String = rows
        .map(|(line, row)| format!("{line};{region}{row}@example.org\n"))
        .collect();
    format!("{header};Email\n{rows}")
}

fn area(project: &Value) -> &Value {
    &project["sources"][0]["areas"][0]
}

/// Reads the file again with columns that a person wants, and adds what the draft proposes.
fn read_with(app: &App, project: &Value, headers: &[&str]) -> Value {
    let wanted = json!({ "area": area(project)["id"], "headers": headers });
    let input = json!({ "source": project["sources"][0]["id"], "wanted": wanted });
    add_again(app, input)
}

fn add_again(app: &App, input: Value) -> Value {
    let id = call(app, "read_again", input);
    settled(app);
    let draft = call(app, "draft", json!({ "draft": id }));
    let input = json!({ "draft": id, "tables": draft["proposed"], "column": null });
    call(app, "add_draft", input);
    settled(app)
}

fn columns(project: &Value) -> Vec<(Value, String)> {
    let columns = project["tables"][0]["columns"].as_array().unwrap().iter();
    columns
        .map(|column| {
            let name = column["name"].as_str().unwrap().to_owned();
            (column["id"].clone(), name)
        })
        .collect()
}

#[test]
fn a_new_column_does_not_stop_a_save_and_enters_when_a_person_wants_it() {
    let home = tempfile::tempdir().unwrap();
    let (app, before, database) = project(home.path(), &sales("North", plain));
    assert_eq!(area(&before)["newColumns"], json!([]));
    let region = &before["tables"][0]["columns"][1]["id"];
    let rename = json!({
        "type": "renameColumn", "table": before["tables"][0]["id"], "column": region, "name": "Zone",
    });
    crate::change(&app, &rename);
    assert!(is_saved(&save(&app)));

    write(home.path(), "sales.csv", &with_email("South"));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let project = settled(&app);
    assert_eq!(area(&project)["newColumns"], json!(["Email"]));
    assert_eq!(columns(&project).len(), 4);

    let old = columns(&project);
    let project = read_with(&app, &project, &["Email"]);
    let new = columns(&project);
    assert_eq!(new[..4], old);
    assert_eq!(new[4].1, "Email");
    assert_eq!(area(&project)["newColumns"], json!([]));
    assert!(is_saved(&save(&app)));
    let sql = "select count(*) from sales where email like '%@example.org' and zone = 'South'";
    assert_eq!(number(&database, sql), 10);
}

#[test]
fn a_column_that_nobody_wants_stays_outside_until_a_person_asks_for_it() {
    let home = tempfile::tempdir().unwrap();
    let (app, project, _) = project(home.path(), &sales("North", plain));
    assert!(is_saved(&save(&app)));
    write(home.path(), "sales.csv", &with_email("South"));
    assert!(is_saved(&save(&app)));

    let never = json!({
        "type": "ignoreColumns", "area": area(&project)["id"], "headers": ["Email"],
    });
    let project = crate::change(&app, &never);
    assert_eq!(area(&project)["newColumns"], json!([]));
    assert_eq!(area(&project)["ignored"], json!(["Email"]));
    let project = call(&app, "undo", json!({}));
    assert_eq!(area(&project)["newColumns"], json!(["Email"]));
    settled(&app);
    crate::change(&app, &never);

    // The same file read again does not bring it back.
    let source = json!({ "source": project["sources"][0]["id"] });
    let project = add_again(&app, source);
    assert_eq!(columns(&project).len(), 4);
    assert_eq!(area(&project)["ignored"], json!(["Email"]));

    let project = read_with(&app, &project, &["Email"]);
    assert_eq!(columns(&project)[4].1, "Email");
    assert_eq!(area(&project)["ignored"], json!([]));
}

#[test]
fn a_new_sheet_is_a_question_one_time_and_its_table_can_enter() {
    let home = tempfile::tempdir().unwrap();
    let rows = [("Ana", 1.5), ("Luis", 2.25), ("Eva", 3.0), ("Olga", 4.0)];
    let hidden = |rows: &[(&str, f64)]| Sheet {
        hidden: true,
        ..sheet("Old", rows)
    };
    let write = |sheets: Vec<Sheet>| book(home.path(), "sales.xlsx", sheets);
    write(vec![sheet("Orders", &rows), Sheet::new("Sheet2", vec![])]);
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Sales" }));
    let file = home.path().join("sales.xlsx");
    call(&app, "read_files", json!({ "paths": [file] }));
    add_all(&app);
    assert!(is_saved(&save(&app)));

    // Nobody sees something in an empty sheet, and a hidden one says that nobody has to.
    write(vec![
        sheet("Orders", &rows[1..]),
        Sheet::new("Sheet2", vec![]),
        Sheet::new("Sheet3", vec![vec![Cell::text(" ")]]),
        hidden(&rows),
    ]);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");

    let notes = Sheet::new("Notes", vec![vec![Cell::text("Closed")]]);
    write(vec![sheet("Orders", &rows), notes.clone()]);
    let asked = save(&app);
    assert_eq!(asked["decision"]["type"], "moreSheets", "{asked}");
    assert_eq!(asked["decision"]["names"], json!(["Notes"]));
    let after = say(&app, &asked, "accept");
    assert!(is_saved(&after), "{after}");

    write(vec![sheet("Orders", &rows[..3]), notes.clone()]);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");

    write(vec![
        sheet("Orders", &rows),
        notes,
        sheet("Payments", &rows),
    ]);
    let asked = save(&app);
    assert_eq!(asked["decision"]["names"], json!(["Payments"]), "{asked}");
    let source = &settled(&app)["sources"][0]["id"];
    call(
        &app,
        "read_again",
        json!({ "source": source, "wanted": null }),
    );
    let draft = &settled(&app)["drafts"][0]["id"];
    let view = call(&app, "draft", json!({ "draft": draft }));
    // What the project does not have only enters when a person takes it.
    let mut tables = view["proposed"].as_array().unwrap().clone();
    assert_eq!(tables.len(), 1, "{view}");
    tables.push(json!({ "table": 1, "name": "Payments", "into": null }));
    call(
        &app,
        "add_draft",
        json!({ "draft": draft, "tables": tables }),
    );
    let project = settled(&app);
    assert_eq!(project["tables"].as_array().unwrap().len(), 2, "{project}");
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
}

#[test]
fn a_run_says_when_the_columns_came_in_another_order_or_writing() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, database) = project(home.path(), &sales("North", plain));
    let said = |after: &Value| after["runs"][0]["otherForm"].clone();
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(said(&after), json!([]));

    let swap = |text: &str| -> String {
        let lines = text.lines().map(|line| {
            let cells: Vec<&str> = line.split(';').collect();
            format!("{};{};{};{}\n", cells[3], cells[0], cells[1], cells[2])
        });
        lines.collect()
    };
    let moved = swap(&sales("South", plain));
    write(home.path(), "sales.csv", &moved);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(said(&after), json!(["sales"]));
    let south = "SELECT count(*) FROM sales WHERE region = 'South' AND amount > 0";
    assert_eq!(number(&database, south), 10);

    // It is the known form now, also with one more column.
    let more = moved.replace('\n', ";x\n").replacen(";x", ";Notes", 1);
    write(home.path(), "sales.csv", &more);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(said(&after), json!([]));

    write(home.path(), "sales.csv", &more.replace("Region", "REGION "));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(said(&after), json!(["sales"]));
}

/// The headers have two words in the project.
fn with_long_headers(region: &str) -> String {
    let text = sales(region, plain);
    text.replacen(
        "Order;Region;Day;Amount",
        "Order ID;Region;Order day;Unit price",
        1,
    )
}

#[test]
fn headers_in_the_writing_of_another_program_ask_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, database) = project(home.path(), &with_long_headers("North"));
    assert!(is_saved(&save(&app)));

    let south = with_long_headers("South");
    for headers in [
        "order_id;region;order_day;unit_price",
        "OrderID;Region;OrderDay;UnitPrice",
    ] {
        let text = south.replacen("Order ID;Region;Order day;Unit price", headers, 1);
        write(home.path(), "sales.csv", &text);
        let after = save(&app);
        assert!(is_saved(&after), "{after}");
        assert_eq!(after["runs"][0]["otherForm"], json!(["sales"]));
        let project = settled(&app);
        assert_eq!(area(&project)["newColumns"], json!([]));
        let rows = "SELECT count(*) FROM sales WHERE region = 'South' AND unit_price > 0";
        assert_eq!(number(&database, rows), 10);
    }

    // Read again, they are still the same columns.
    let before = columns(&settled(&app));
    let after = read_with(&app, &settled(&app), &[]);
    assert_eq!(columns(&after), before);
}
