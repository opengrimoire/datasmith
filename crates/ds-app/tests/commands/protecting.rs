//! Protected copies, through the commands.

use crate::{add_all, app, call, files_with, named, number, saving, settled, start, write};
use ds_app::{App, Problem};
use ds_postgres::testing::Database;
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
pub(crate) fn clinic(app: &App, home: &Path) -> PathBuf {
    let file = write(home, "patients.csv", &patients());
    call(app, "create_project", json!({ "name": "Clinic" }));
    call(app, "read_files", json!({ "paths": [&file] }));
    add_all(app);
    settled(app);
    file
}

/// The screen, when the app has looked at the rows with the present decisions.
pub(crate) fn looked(app: &App) -> Value {
    call(app, "protection", json!({ "copy": null }));
    settled(app);
    let view = call(app, "protection", json!({ "copy": null }));
    assert_eq!(view["waits"], false, "{view}");
    assert_eq!(view["problem"], Value::Null, "{view}");
    view
}

pub(crate) fn add(app: &App, name: &str, receiver: &str) -> Value {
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

/// Accepts all that the rows seem to say. A table without a sign of a person is about nobody.
pub(crate) fn confirm(app: &App) -> Value {
    let view = looked(app);
    let tables = view["tables"].as_array().unwrap().iter();
    let people = tables.map(|table| {
        let who = match &table["guess"] {
            Value::Null => json!({ "type": "nobody" }),
            who => who.clone(),
        };
        json!({ "table": table["id"], "who": who })
    });
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"],
        "people": people.collect::<Vec<_>>(), "columns": [], "links": [],
    });
    call(app, "confirm", input);
    // The answers change what the columns say.
    let view = looked(app);
    let columns: Vec<Value> = view["tables"]
        .as_array()
        .unwrap()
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
        "people": [], "columns": columns, "links": [],
    });
    call(app, "confirm", input);
    looked(app)
}

/// Says what a column of the first table is.
fn classify(app: &App, column: &str, class: &str) {
    let view = looked(app);
    let table = &view["tables"][0];
    let column = &named(&table["columns"], column)["id"];
    let columns =
        json!([{ "table": table["id"], "column": column, "class": class, "identifier": null }]);
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"],
        "people": [], "columns": columns, "links": [],
    });
    call(app, "confirm", input);
}

fn method(app: &App, column: &str, method: &Value) -> Result<Value, Problem> {
    let view = looked(app);
    let table = &view["tables"][0];
    let column = &named(&table["columns"], column)["id"];
    let columns = json!([{ "table": table["id"], "column": column, "method": method }]);
    change(app, &json!({ "type": "methods", "columns": columns }))
}

/// Starts to save and waits for the end.
pub(crate) fn save(app: &App) -> Value {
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
    // The project itself has its own runs.
    assert_eq!(saving(&app)["runs"], json!([]));

    // The same decisions make the same copy, and the key knows about both.
    let view = save(&app);
    assert_eq!(view["end"], json!({ "type": "saved" }), "{view}");
    assert_eq!(view["copy"]["key"]["copies"], 2);

    // The file of the person and the working data are the only places with originals.
    call(&app, "close_project", json!({}));
    let mut found = files_with(home.path(), "Planted7");
    found.retain(|file| !file.starts_with("work.duckdb"));
    assert_eq!(found, ["patients.csv"]);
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
    // An identifier only leaves as a whole secret value.
    let start = json!({ "type": "start", "letters": 2 });
    for way in [&keep, &json!({ "type": "exchange" }), &start] {
        assert_eq!(method(&app, "Email", way), Err(Problem::Request), "{way}");
    }
    let view = looked(&app);
    let ways = &named(&view["tables"][0]["columns"], "Email")["ways"];
    assert_eq!(*ways, json!(["token", "invented", "remove"]));
    // A column that is called a description stops the save when it has a part of an identifier inside.
    classify(&app, "Name", "describes");
    method(&app, "Name", &keep).unwrap();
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

/// Every text of a view with the path of its fields, so that a test can say where a value may stand.
fn walk(value: &Value, path: &str, found: &mut Vec<(String, String)>) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                walk(value, &format!("{path}/{name}"), found);
            }
        }
        Value::Array(values) => values.iter().for_each(|value| walk(value, path, found)),
        other => found.push((path.to_owned(), other.to_string())),
    }
}

#[test]
fn an_original_value_only_stands_beside_its_copy_on_the_screen() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    add(&app, "For the university", "organization");
    confirm(&app);
    // A name that stays has a part of the mail inside. That is a problem, and the problem does not repeat it.
    classify(&app, "Name", "describes");
    method(&app, "Name", &json!({ "type": "keep" })).unwrap();
    let blocked = looked(&app);
    assert_eq!(blocked["remains"]["blocks"][0]["type"], "leftover");
    method(&app, "Name", &json!({ "type": "token" })).unwrap();
    looked(&app);
    let saved = save(&app);
    assert_eq!(saved["end"], json!({ "type": "saved" }), "{saved}");

    let project = call(&app, "project", json!({}));
    for (view, can_show) in [
        (
            &blocked,
            &["/tables/columns/before", "/tables/columns/after"][..],
        ),
        (&saved, &["/tables/columns/before"][..]),
        (&project["status"], &[][..]),
    ] {
        let mut texts = Vec::new();
        walk(view, "", &mut texts);
        for (path, text) in texts {
            let is_original = text.to_lowercase().contains("planted");
            assert!(!is_original || can_show.contains(&path.as_str()), "{path}");
        }
    }
}

#[test]
fn leaving_stops_the_save_of_a_copy_and_nothing_of_it_stays() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    add(&app, "For the university", "organization");
    let view = confirm(&app);
    let place = place(&view);
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "language": "en",
    });
    call(&app, "save_copy", input);
    call(&app, "stop", json!({}));
    settled(&app);
    let view = looked(&app);
    // The stop can come before the first step or after the last one, but never leaves a part.
    let outcomes: Vec<&Value> = view["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|run| &run["outcome"])
        .collect();
    if outcomes.contains(&&json!("saved")) {
        assert_eq!(
            number(&place, "SELECT count(*) FROM patients"),
            i64::from(PEOPLE)
        );
    } else {
        assert!(!place.exists(), "{view}");
        assert!(
            outcomes
                .iter()
                .all(|outcome| **outcome == json!("cancelled")),
            "{view}"
        );
    }
    let saved = save(&app);
    assert_eq!(saved["end"], json!({ "type": "saved" }), "{saved}");
}

#[test]
fn a_copy_goes_to_a_server_that_the_person_chooses() {
    let Some(database) = Database::new() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    add(&app, "For the university", "organization");
    confirm(&app);
    change(&app, &json!({ "type": "kind", "kind": "postgres" })).unwrap();
    let view = looked(&app);
    assert_eq!(
        [&view["copy"]["place"], &view["copy"]["server"]],
        [&Value::Null; 2]
    );
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "language": "en",
    });
    assert_eq!(app.call("save_copy", input), Err(Problem::Request));

    let server = json!({
        "host": database.server.host, "port": database.server.port,
        "database": database.server.database, "schema": database.server.schema,
        "user": database.server.user, "protection": "off", "authority": null,
        "password": database.password.reveal(),
    });
    call(
        &app,
        "copy_to_server",
        json!({ "copy": view["copy"]["id"], "server": server }),
    );
    let view = save(&app);
    assert_eq!(view["end"], json!({ "type": "saved" }), "{view}");
    let rows = "SELECT concat_ws('|', patient, name, email, city) FROM public.patients";
    let rows = database.texts(rows);
    assert_eq!(rows.len(), PEOPLE as usize);
    assert!(
        rows.iter()
            .all(|row| !row.to_lowercase().contains("planted") && !row.contains("PT-"))
    );
    // The page and the report stand beside the project, and have nothing of the originals.
    assert_eq!(view["runs"][0]["report"]["type"], "written");
    call(&app, "close_project", json!({}));
    let mut found = files_with(home.path(), "Planted7");
    found.retain(|file| !file.starts_with("work.duckdb"));
    assert_eq!(found, ["patients.csv"]);
}

/// Reads a file or a folder, and adds its table. In a folder, the column "File" has the name of the file of each row.
fn read(app: &App, path: &Path) {
    call(app, "read_files", json!({ "paths": [path] }));
    let draft = &settled(app)["drafts"][0]["id"];
    let tables = &call(app, "draft", json!({ "draft": draft }))["proposed"];
    let column = path.is_dir().then_some("File");
    let input = json!({ "draft": draft, "tables": tables, "column": column });
    call(app, "add_draft", input);
    settled(app);
}

#[test]
fn a_column_that_says_when_a_moved_date_was_is_not_in_a_copy() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let folder = home.path().join("sales");
    fs::create_dir(&folder).unwrap();
    for month in 1..=6 {
        let row = |person: u32| {
            let day = 1 + (person * 7 + month) % 28;
            format!(
                "m{person}@example.org,2026-{month:02}-{day:02},{}\n",
                1 + person % 5
            )
        };
        let rows: String = (0..20).map(row).collect();
        let text = format!("Mail,Bought on,Units\n{rows}");
        write(&folder, &format!("sales-2026-{month:02}.csv"), &text);
    }
    call(&app, "create_project", json!({ "name": "Shop" }));
    read(&app, &folder);
    add(&app, "For the university", "organization");
    let view = confirm(&app);
    let columns = &view["tables"][0]["columns"];
    assert_eq!(
        named(columns, "Bought on")["method"]["type"],
        "moveDates",
        "{view}"
    );
    let file = named(columns, "File");
    assert_eq!(file["guess"]["reason"]["type"], "file");
    assert_eq!(file["method"]["type"], "remove");
    assert_eq!(view["remains"]["blocks"], json!([]), "{view}");

    // The name of a file has the month, so with it a moved date hides nothing.
    let view = method(&app, "File", &json!({ "type": "keep" })).unwrap();
    assert_eq!(view["problem"], Value::Null);
    let view = looked(&app);
    let block = &view["remains"]["blocks"][0];
    assert_eq!(block["type"], "telling", "{view}");
    assert_eq!(block["column"]["name"], "File");
    assert_eq!(block["date"]["name"], "Bought on");
}

#[test]
fn a_list_of_products_is_not_taken_for_people() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let rows: String = (1..=30)
        .map(|product| {
            let month = 1 + product % 3;
            format!("P-{product:03},Screw of {product} mm,{product}.50,2024-0{month}-15\n")
        })
        .collect();
    let text = format!("Product code,Description,List price,Listed on\n{rows}");
    let file = write(home.path(), "products.csv", &text);
    call(&app, "create_project", json!({ "name": "Shop" }));
    read(&app, &file);
    add(&app, "For the university", "organization");
    let view = looked(&app);
    let table = &view["tables"][0];
    assert_eq!(table["guess"], Value::Null, "{table}");
    let class = |view: &Value, column: &str| {
        named(&view["tables"][0]["columns"], column)["guess"]["class"].clone()
    };
    // Until a person says that the rows are about nobody, the careful guess stays.
    assert_eq!(class(&view, "Product code"), "identifies");
    assert_eq!(class(&view, "Listed on"), "describes");
    let view = confirm(&app);
    assert_eq!(view["tables"][0]["who"]["type"], "nobody");
    // A date that describes nobody stays as it is: a secret move for each row would only make it useless.
    for column in ["Product code", "Description", "List price", "Listed on"] {
        assert_eq!(class(&view, column), "other", "{column}");
    }
}

/// All files below a folder that have something in them.
pub(crate) fn below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(below(&path));
        } else if path.metadata().unwrap().len() > 0 {
            found.push(path);
        }
    }
    found
}

#[test]
fn the_key_of_a_copy_is_only_in_its_own_file() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    clinic(&app, home.path());
    add(&app, "One", "team");
    confirm(&app);
    save(&app);
    call(&app, "close_project", json!({}));

    let keys = below(&home.path().join("data/keys"));
    let [own] = keys.as_slice() else {
        panic!("{keys:?}")
    };
    // The file has the key and then the number of its copies.
    let key = fs::read(own).unwrap()[..32].to_vec();
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let files = below(home.path());
    // The project, its recipe, the record of the run, the working data and the copy are all here.
    for name in ["recipe.datasmith.json", "private.json", "work.duckdb"] {
        assert!(files.iter().any(|file| file.ends_with(name)), "{name}");
    }
    for file in files.iter().filter(|file| *file != own) {
        let content = fs::read(file).unwrap();
        let has = |part: &[u8]| content.windows(part.len()).any(|window| window == part);
        assert!(!has(&key), "{file:?}");
        assert!(!has(hex.as_bytes()), "{file:?}");
        assert!(!has(hex.to_uppercase().as_bytes()), "{file:?}");
    }
}
