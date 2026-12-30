//! The app and the program `datasmith` give the same database and the same protected copy.

use crate::pipeline::{datasmith, export, folder};
use crate::same::content;
use crate::{add_all, app, call, change, saving, settled, start, write};
use ds_app::App;
use ds_postgres::testing::Database;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// The folder inside the pipeline folder where the program writes, so that it never meets the files of the app.
const ALONE: &str = "alone";

/// Saves the database in the app, and gives its place.
fn save(app: &App) -> PathBuf {
    saving(app);
    start(app, false);
    let after = saving(app);
    assert_eq!(after["decision"], Value::Null, "{after}");
    let outcome = after["runs"][0]["outcome"].as_str().unwrap();
    assert!(["saved", "nothingNew"].contains(&outcome), "{after}");
    PathBuf::from(after["place"].as_str().unwrap())
}

/// Saves the protected copy in the app, and gives its place.
fn save_copy(app: &App) -> PathBuf {
    let view = crate::protecting::save(app);
    assert_eq!(view["problem"], Value::Null, "{view}");
    PathBuf::from(view["copy"]["place"].as_str().unwrap())
}

/// Makes the folder of the open project with its keys. Its settings then name other places for the database and
/// the copies, in the order of the settings.
fn alone(app: App, home: &Path) -> (App, Vec<PathBuf>) {
    let program = home.join("installed").join("datasmith");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(&program, "a program that only a test has").unwrap();
    let app = app.with_runner(program);
    let view = export(&app, home, None);
    assert_eq!(view["state"], "current", "{view}");
    let view = call(&app, "put_pipeline_secrets", json!({ "language": "en" }));
    assert_eq!(view["problem"], Value::Null, "{view}");

    let settings = folder(home).join("settings.toml");
    let text = fs::read_to_string(&settings).unwrap();
    let (mut section, mut lines, mut places) = (String::new(), Vec::new(), Vec::new());
    for line in text.lines() {
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']').replace('.', "_");
        }
        if line.starts_with("path = ") && !section.starts_with("sources") {
            lines.push(format!("path = \"{ALONE}/{section}.sqlite\""));
            places.push(folder(home).join(ALONE).join(format!("{section}.sqlite")));
        } else {
            lines.push(line.to_owned());
        }
    }
    fs::write(&settings, lines.join("\n")).unwrap();
    fs::create_dir(folder(home).join(ALONE)).unwrap();
    (app, places)
}

fn is_same(ours: &Path, theirs: &Path) {
    let (ours, theirs) = (content(ours), content(theirs));
    let mut lines = ours.lines().zip(theirs.lines());
    let differs = lines.position(|(ours, theirs)| ours != theirs);
    let count = (ours.lines().count(), theirs.lines().count());
    assert!(ours == theirs, "line {differs:?} of {count:?} lines");
    assert!(count.0 > 1, "the database has rows");
}

/// The app saves and the program runs, the first time and after each next state of the files. Both have the same
/// tables with the same rows each time.
fn gives_the_same(app: App, home: &Path, has_copy: bool, next: &[&[(&str, String)]]) {
    let ours = save(&app);
    let copy = has_copy.then(|| save_copy(&app));
    let (app, places) = alone(app, home);
    assert_eq!(places.len(), 1 + usize::from(has_copy));
    let compare = |ours: &Path, copy: Option<&Path>| {
        let (code, said) = datasmith(home, &["run", "--json"]);
        assert_eq!(code, 0, "{said}");
        is_same(ours, &places[0]);
        if let Some(copy) = copy {
            is_same(copy, &places[1]);
        }
    };
    compare(&ours, copy.as_deref());
    for files in next {
        for (name, text) in *files {
            write(home, name, text);
        }
        let ours = save(&app);
        let copy = has_copy.then(|| save_copy(&app));
        compare(&ours, copy.as_deref());
    }
}

#[test]
fn the_program_gives_the_same_database_for_steps_of_every_kind() {
    let home = tempfile::tempdir().unwrap();
    let app = crate::same::sales(home.path());
    gives_the_same(app, home.path(), false, &[]);
}

#[test]
fn the_program_gives_the_same_related_tables() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = crate::relations::shop(home.path());
    gives_the_same(app, home.path(), false, &[]);
}

#[test]
fn the_program_gives_the_same_tables_of_a_split() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = crate::split::customers(home.path());
    // Two rows say another city for the same customer. The last one counts, in the app and in the program.
    let step = &crate::split::split_of(&project)["id"];
    let table = &project["tables"][0]["id"];
    change(
        &app,
        &json!({ "type": "setConflicts", "table": table, "step": step, "choice": "last" }),
    );
    gives_the_same(app, home.path(), false, &[]);
}

#[test]
fn the_program_gives_the_same_rows_for_months_in_columns() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = crate::months::project(home.path(), &["January", "February"]);
    gives_the_same(app, home.path(), false, &[]);
}

#[test]
fn the_program_gives_the_same_tables_for_the_lists_of_a_json_file() {
    let home = tempfile::tempdir().unwrap();
    let (app, _, _) = crate::json::accepted(home.path(), crate::json::JANUARY);
    gives_the_same(app, home.path(), false, &[]);
}

/// Orders with a price. Some rows have another price than their number gives.
fn orders(rows: u32, other: &[u32]) -> String {
    let row = |row: u32| {
        let price = if other.contains(&row) { row + 500 } else { row };
        format!("P-{row:04};Customer {row};{price},50\n")
    };
    let rows: String = (1..=rows).map(row).collect();
    format!("Order;Customer;Price\n{rows}")
}

#[test]
fn the_program_updates_and_adds_the_same_rows_as_the_app() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40, &[]));
    call(&app, "create_project", json!({ "name": "Orders" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let table = &project["tables"][0];
    let columns = [crate::relations::column(table, "Order")];
    let key = json!({ "type": "columns", "columns": columns });
    change(
        &app,
        &json!({ "type": "setKey", "table": table["id"], "key": key }),
    );
    settled(&app);
    change(&app, &json!({ "type": "setWay", "way": "update" }));
    settled(&app);

    let second = [("orders.csv", orders(46, &[3, 17]))];
    let third = [("orders.csv", orders(50, &[3, 44]))];
    gives_the_same(app, home.path(), false, &[&second, &third]);
    let place = home.path().join("orders.sqlite");
    assert_eq!(crate::number(&place, "SELECT count(*) FROM orders"), 50);
}

#[test]
fn the_program_gives_the_same_protected_copy_with_the_key_of_the_app() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = crate::protecting::clinic(&app, home.path());
    crate::protecting::add(&app, "One", "team");
    crate::protecting::confirm(&app);

    let more = "PT-0041,Planted41 Person,planted41@example.org,Porto,1991-06-14,120\n";
    let more = format!("{}{more}", fs::read_to_string(&file).unwrap());
    let second = [("patients.csv", more)];
    gives_the_same(app, home.path(), true, &[&second]);
}

/// The columns of the tables and their rules, as the server describes them.
const SHAPE: [&str; 2] = [
    "SELECT concat_ws('|', table_name, column_name, data_type, is_nullable) \
     FROM information_schema.columns WHERE table_schema = 'public' ORDER BY 1",
    "SELECT concat_ws('|', conrelid::regclass::text, contype::text, pg_get_constraintdef(oid)) \
     FROM pg_constraint WHERE connamespace = 'public'::regnamespace ORDER BY 1",
];

#[test]
fn the_program_gives_the_same_tables_on_a_server() {
    let (Some(ours), Some(theirs)) = (Database::new(), Database::new()) else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = crate::server::project(home.path());
    let form = crate::server::form(&ours, Some(ours.password.reveal()));
    call(&app, "use_server", form);
    // A save starts only when the tables of the project are prepared.
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");

    // The folder gets the password from the app, and its settings name the other database of the same server.
    let (_app, places) = alone(app, home.path());
    assert!(places.is_empty());
    let settings = folder(home.path()).join("settings.toml");
    let text = fs::read_to_string(&settings).unwrap();
    let name = |database: &Database| format!("database = \"{}\"", database.server.database);
    assert_eq!(text.matches(&name(&ours)).count(), 1, "{text}");
    fs::write(&settings, text.replace(&name(&ours), &name(&theirs))).unwrap();

    let (code, said) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 0, "{said}");
    for sql in SHAPE.into_iter().chain([crate::server::ROWS]) {
        assert_eq!(ours.texts(sql), theirs.texts(sql), "{sql}");
    }
    assert_eq!(theirs.texts(crate::server::ROWS).len(), 3);
    assert!(!theirs.texts(SHAPE[1]).is_empty());
}

#[test]
fn a_month_with_many_more_people_alone_stops_with_code_3_and_the_old_copy_stays() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = crate::protecting::clinic(&app, home.path());
    crate::protecting::add(&app, "One", "organization");
    let view = crate::protecting::confirm(&app);
    let of = json!({ "revision": view["revision"], "copy": view["copy"]["id"] });
    call(&app, "search_better", of);
    let view = crate::protecting::looked(&app);
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "nearly": false,
    });
    call(&app, "accept_better", input);
    let view = crate::protecting::looked(&app);
    assert_eq!(view["remains"]["few"], 0, "{view}");
    save(&app);
    save_copy(&app);

    let (_app, places) = alone(app, home.path());
    let (code, said) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 0, "{said}");
    let (database, copy) = (content(&places[0]), content(&places[1]));

    // Each new person has a city that nobody shares.
    let stranger = |person: u32| {
        let year = 1951 + person;
        format!(
            "PT-9{person:03},Stranger{person} Person,stranger{person}@example.org,Town{person},{year}-03-04,150\n"
        )
    };
    let more: String = (0..30).map(stranger).collect();
    let all = format!("{}{more}", fs::read_to_string(&file).unwrap());
    write(home.path(), "patients.csv", &all);
    let (code, said) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 3, "{said}");
    let report: Value = serde_json::from_str(&said).unwrap();
    let states: Vec<&Value> = report["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| &part["state"])
        .collect();
    assert_eq!(states, ["saved", "refused"], "{said}");
    assert!(
        !said.contains("Stranger") && !said.contains("Town1"),
        "{said}"
    );
    // The database of the same run is new, and the copy is the one of the last good run.
    assert_ne!(content(&places[0]), database);
    assert_eq!(content(&places[1]), copy);
    let (code, _) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 3, "the same files are refused again");
    assert_eq!(content(&places[1]), copy);
}
