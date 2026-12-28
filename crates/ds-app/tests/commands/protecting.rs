//! Protected copies, through the commands.

use crate::{add_all, app, call, files_with, named, number, saving, settled, start, write};
use ds_app::{App, Problem};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// People of the test file.
const PEOPLE: u32 = 40;

/// A file with one row for each person. Everybody has another date of birth, and ten people live in each city.
fn patients() -> String {
    let row = |person: u32| {
        let city = ["Lugano", "Bergen", "Porto", "Gante"][person as usize % 4];
        format!(
            "PT-{person:04},Planted{person} Person,planted{person}@example.org,{city},{}-{:02}-{:02},{}\n",
            1950 + person,
            1 + person % 12,
            1 + person % 28,
            100 + person * 7 % 90,
        )
    };
    let rows: String = (1..=PEOPLE).map(row).collect();
    format!("Patient,Name,Email,City,Birth date,Weight\n{rows}")
}

/// A project with the patients.
fn clinic(app: &App, home: &Path) -> PathBuf {
    let file = write(home, "patients.csv", &patients());
    call(app, "create_project", json!({ "name": "Clinic" }));
    call(app, "read_files", json!({ "paths": [&file] }));
    add_all(app);
    settled(app);
    file
}

/// The screen, when the app has looked at the rows with the present decisions.
fn looked(app: &App) -> Value {
    call(app, "protection", json!({ "copy": null }));
    settled(app);
    let view = call(app, "protection", json!({ "copy": null }));
    assert_eq!(view["waits"], false, "{view}");
    assert_eq!(view["problem"], Value::Null, "{view}");
    view
}

fn add(app: &App, name: &str, receiver: &str) -> Value {
    let revision = looked(app)["revision"].clone();
    let input = json!({
        "revision": revision, "name": name, "receiver": receiver, "language": "en",
    });
    call(app, "add_copy", input);
    looked(app)
}

fn change(app: &App, change: &Value) -> Result<Value, Problem> {
    let view = looked(app);
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "change": change,
    });
    app.call("change_copy", input)
}

/// Accepts all that the rows seem to say.
fn confirm(app: &App) -> Value {
    let view = looked(app);
    let tables = view["tables"].as_array().unwrap();
    let people: Vec<Value> = tables
        .iter()
        .map(|table| json!({ "table": table["id"], "who": table["guess"] }))
        .collect();
    let columns: Vec<Value> = tables
        .iter()
        .flat_map(|table| {
            let columns = table["columns"].as_array().unwrap();
            columns.iter().map(|column| {
                json!({
                    "table": table["id"], "column": column["id"],
                    "class": column["guess"]["class"], "identifier": column["guess"]["identifier"],
                })
            })
        })
        .collect();
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"],
        "people": people, "columns": columns, "links": [],
    });
    call(app, "confirm", input);
    looked(app)
}

fn method(app: &App, column: &str, method: &Value) -> Result<Value, Problem> {
    let view = looked(app);
    let table = &view["tables"][0];
    let column = &named(&table["columns"], column)["id"];
    let columns = json!([{ "table": table["id"], "column": column, "method": method }]);
    change(app, &json!({ "type": "methods", "columns": columns }))
}

/// Starts to save and waits for the end.
fn save(app: &App) -> Value {
    let view = looked(app);
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "language": "en",
    });
    call(app, "save_copy", input);
    settled(app);
    looked(app)
}

fn place(view: &Value) -> PathBuf {
    PathBuf::from(view["copy"]["place"].as_str().unwrap())
}

fn texts(place: &Path, column: &str) -> BTreeSet<String> {
    let sql = format!("SELECT group_concat({column}, ' ') FROM patients");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let text: String = runtime.block_on(async {
        use sqlx::ConnectOptions;
        let options = sqlx::sqlite::SqliteConnectOptions::new().filename(place);
        let mut connection = options.connect().await.unwrap();
        let sql = sqlx::AssertSqlSafe(sql);
        sqlx::query_scalar(sql)
            .fetch_one(&mut connection)
            .await
            .unwrap()
    });
    text.split(' ').map(ToOwned::to_owned).collect()
}

#[test]
fn a_person_confirms_the_guesses_and_saves_a_copy_without_any_original() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());

    // Without a copy, the screen already shows what the rows say.
    let view = looked(&app);
    assert_eq!(view["copies"], json!([]));
    assert_eq!(view["copy"], Value::Null);
    let table = &view["tables"][0];
    assert_eq!(table["rows"], PEOPLE);
    assert_eq!(table["guess"]["type"], "column", "{table}");
    assert_eq!(table["who"], Value::Null);
    let email = named(&table["columns"], "Email");
    assert_eq!(email["guess"]["class"], "identifies");
    assert_eq!(email["guess"]["identifier"], "email");
    assert_eq!(email["guess"]["method"]["type"], "token");
    assert_eq!(email["about"], Value::Null);
    assert!(email["before"].as_str().unwrap().contains("@example.org"));

    // A new copy has nothing, because nobody confirmed a column.
    let view = add(&app, "For the university", "organization");
    assert_eq!(view["copy"]["group"], 5);
    assert_eq!(
        view["copy"]["key"],
        json!({ "type": "kept", "copies": 0, "shared": [] })
    );
    assert_eq!(view["remains"]["blocks"][0]["type"], "noColumns", "{view}");

    let view = confirm(&app);
    assert_eq!(view["remains"]["blocks"], json!([]), "{view}");
    assert_eq!(view["remains"]["people"], PEOPLE);
    let email = named(&view["tables"][0]["columns"], "Email");
    assert_eq!(email["about"]["class"], "identifies");
    assert_eq!(email["method"]["type"], "token");
    assert_ne!(email["before"], email["after"]);
    let birth = named(&view["tables"][0]["columns"], "Birth date");
    assert_eq!(birth["method"], json!({ "type": "period", "to": "year" }));

    let view = save(&app);
    assert_eq!(view["end"], json!({ "type": "saved" }), "{view}");
    assert_eq!(view["copy"]["key"]["copies"], 1);
    assert_eq!(view["copy"]["accepted"], true);
    let run = &view["runs"][0];
    assert_eq!(run["outcome"], "saved");
    assert_eq!(run["dictionary"]["type"], "written");
    assert_eq!(run["report"]["type"], "written");
    let place = place(&view);
    assert_eq!(
        number(&place, "SELECT count(*) FROM patients"),
        i64::from(PEOPLE)
    );
    // The file of the person and the working data are the only places with originals.
    let mut found = files_with(home.path(), "Planted7");
    found.retain(|file| !file.starts_with("work.duckdb"));
    assert_eq!(found, ["patients.csv"]);
    // The project itself has its own runs.
    assert_eq!(saving(&app)["runs"], json!([]));

    // The same decisions make the same copy, and the key knows about both.
    let view = save(&app);
    assert_eq!(view["end"], json!({ "type": "saved" }), "{view}");
    assert_eq!(view["copy"]["key"]["copies"], 2);
}

#[test]
fn a_copy_only_takes_what_fits() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    let view = add(&app, "One", "team");
    // Nobody confirmed the column.
    let keep = json!({ "type": "keep" });
    assert_eq!(method(&app, "Email", &keep), Err(Problem::Request));
    confirm(&app);
    let range = json!({ "type": "range", "size": "10", "least": null, "most": null });
    assert_eq!(method(&app, "Email", &range), Err(Problem::Request));
    method(&app, "Weight", &range).unwrap();
    let revision = &view["revision"];
    let again = json!({
        "revision": looked(&app)["revision"], "name": " one ", "receiver": "team", "language": "en",
    });
    assert_eq!(app.call("add_copy", again), Err(Problem::NameTaken));
    let old = json!({ "revision": revision, "copy": view["copy"]["id"] });
    assert_eq!(app.call("drop_copy", old), Err(Problem::Stale));
    let small = json!({ "type": "group", "group": 1 });
    assert_eq!(change(&app, &small), Err(Problem::Request));
    let everybody = json!({ "type": "receiver", "receiver": "everybody" });
    change(&app, &everybody).unwrap();
    assert_eq!(looked(&app)["copy"]["group"], 20);
    // A kept identifier stops the save.
    method(&app, "Email", &keep).unwrap();
    let view = looked(&app);
    assert_eq!(view["remains"]["blocks"][0]["type"], "leftover", "{view}");
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "language": "en",
    });
    assert_eq!(app.call("save_copy", input), Err(Problem::Request));
}

#[test]
fn a_search_offers_a_copy_with_nobody_in_a_small_group() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    add(&app, "One", "organization");
    let view = confirm(&app);
    assert_eq!(view["remains"]["alone"], PEOPLE, "{view}");
    assert_eq!(view["remains"]["better"], Value::Null);
    let of = json!({ "revision": view["revision"], "copy": view["copy"]["id"] });
    let view = call(&app, "search_better", of);
    assert_eq!(view["searches"], true);
    // The present result stays while the app searches.
    assert_eq!(view["remains"]["alone"], PEOPLE);
    let view = looked(&app);
    assert_eq!(view["searches"], false);
    let whole = &view["remains"]["better"]["whole"];
    assert!(!whole["changes"].as_array().unwrap().is_empty(), "{view}");
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "nearly": false,
    });
    call(&app, "accept_better", input);
    let view = looked(&app);
    assert_eq!(view["remains"]["few"], 0, "{view}");
}

#[test]
fn copies_match_only_with_the_same_key() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    let one = add(&app, "One", "team")["copy"]["id"].clone();
    confirm(&app);
    let first = texts(&place(&save(&app)), "email");
    assert_eq!(first.len(), PEOPLE as usize);

    add(&app, "Two", "team");
    confirm(&app);
    let saved = save(&app);
    let second = texts(&place(&saved), "email");
    assert_eq!(first.intersection(&second).count(), 0);

    let same = json!({ "type": "key", "key": { "type": "same", "copy": one } });
    change(&app, &same).unwrap();
    let view = looked(&app);
    assert_eq!(
        view["copy"]["key"],
        json!({ "type": "kept", "copies": 1, "shared": ["One"] })
    );
    let view = save(&app);
    assert_eq!(texts(&place(&view), "email"), first);
    assert_eq!(view["copy"]["key"]["copies"], 2);

    // A key for one time makes other codes each time.
    change(&app, &json!({ "type": "key", "key": { "type": "once" } })).unwrap();
    let third = texts(&place(&save(&app)), "email");
    let fourth = texts(&place(&save(&app)), "email");
    assert_eq!(third.intersection(&fourth).count(), 0);
    assert_eq!(third.intersection(&first).count(), 0);
}

#[test]
fn a_copy_without_its_key_says_so_and_gets_a_new_one() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    add(&app, "One", "team");
    confirm(&app);
    fs::remove_dir_all(home.path().join("data/keys")).unwrap();
    // Another decision looks again.
    change(&app, &json!({ "type": "group", "group": 3 })).unwrap();
    let view = looked(&app);
    assert_eq!(view["copy"]["key"], json!({ "type": "missing" }));
    assert_eq!(view["remains"], Value::Null);
    change(&app, &json!({ "type": "key", "key": { "type": "new" } })).unwrap();
    let view = looked(&app);
    assert_eq!(view["copy"]["key"]["type"], "kept");
    assert_eq!(view["remains"]["people"], PEOPLE);
}

#[test]
fn a_copy_never_goes_to_the_original_or_to_another_copy() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = clinic(&app, home.path());
    add(&app, "Clinic", "team");
    let view = confirm(&app);
    // The project has the first name, so the copy with the same name gets another one.
    assert_ne!(json!(place(&view)), saving(&app)["place"]);
    let to = |path: &Path| {
        let input = json!({ "copy": looked(&app)["copy"]["id"], "path": path });
        call(&app, "copy_to", input);
        save(&app)
    };
    let free = PathBuf::from(saving(&app)["place"].as_str().unwrap());
    // The project was never saved, so it looks for another place.
    assert_eq!(to(&free)["end"], json!({ "type": "saved" }));
    assert_ne!(saving(&app)["place"], json!(free));
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let original = PathBuf::from(after["place"].as_str().unwrap());
    let before = fs::read(&original).unwrap();
    assert_eq!(to(&original)["end"], json!({ "type": "original" }));
    assert_eq!(fs::read(&original).unwrap(), before);
    let before = fs::read(&file).unwrap();
    assert_eq!(to(&file)["end"]["type"], "original");
    assert_eq!(fs::read(&file).unwrap(), before);
    let other = home.path().join("other.sqlite");
    assert_eq!(to(&other)["end"], json!({ "type": "saved" }));
    assert!(other.exists());
}
