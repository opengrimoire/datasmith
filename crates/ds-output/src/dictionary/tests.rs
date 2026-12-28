use super::{Changed, Dictionary, NAMES, STARTS, Written};
use crate::OutputError;
use crate::table::{Table, tables};
use ds_recipe::check::check;
use ds_recipe::copies::Method;
use ds_recipe::formula::Language;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::Recipe;
use serde_json::{Value, json};
use std::fs;

/// A recipe with sales of two files, whose cities became a table of their own.
fn recipe() -> Recipe {
    let recipe = json!({
        "format": 1, "id": "d0000000000000001", "name": "Sales <2026>", "nextId": 100,
        "sources": [
            { "id": "s1", "name": "north.xlsx", "format": { "type": "book" }, "areas": [
                { "id": "a2", "sheet": "May", "headerRows": 1, "columns": [
                    { "id": "c3", "header": "Folio No." }, { "id": "c4", "header": "City" }, { "id": "c5", "header": "Zone" }
                ] }
            ] },
            { "id": "s6", "name": "south.xlsx", "format": { "type": "book" }, "folder": true, "areas": [
                { "id": "a7", "sheet": "May", "headerRows": 0, "file": "c11", "columns": [
                    { "id": "c8", "header": "Column 1" }, { "id": "c9", "header": "Column 2" }
                ] }
            ] }
        ],
        "tables": [
            { "id": "t20", "name": "Sales",
              "input": { "type": "areas", "areas": ["a2", "a7"], "columns": [
                  { "id": "c21", "name": "Folio", "from": ["c3", "c8"] },
                  { "id": "c22", "name": "City", "from": ["c4", "c9"] },
                  { "id": "c23", "name": "Zone", "from": ["c5"] },
                  { "id": "c24", "name": "File", "from": ["c11"] }
              ] },
              "steps": [
                  { "id": "p30", "action": { "type": "copy", "column": "c21", "to": { "id": "c25", "name": "Again" } } },
                  { "id": "p31", "action": { "type": "split", "into": "t40", "key": ["c22"], "columns": ["c23"] } }
              ],
              "key": { "type": "columns", "columns": ["c21"] },
              "notes": [
                  { "text": "One row for each <b>ticket</b>." },
                  { "column": "c21", "text": "The number on the ticket." }
              ] },
            { "id": "t40", "name": "Cities", "input": { "type": "split", "table": "t20", "step": "p31" }, "steps": [],
              "key": { "type": "columns", "columns": ["c22"] } }
        ],
        "relations": [{ "id": "r50", "from": "t20", "columns": ["c22"], "to": "t40" }]
    });
    serde_json::from_value(recipe).unwrap()
}

/// Describes the tables of a recipe with `describe`.
fn with(recipe: &Recipe, describe: impl Fn(&[Table], &Written<'_>) -> Dictionary) -> Dictionary {
    let checked = check(recipe).unwrap();
    let described = tables(recipe, |id| checked.tables.get(&id), |_, _| 0);
    let stored = |_: TableId, column: ColumnId| (column == ColumnId(21)).then(|| "TEXT".to_owned());
    let guarded = |table: TableId| if table == TableId(20) { 3 } else { 0 };
    let written = Written {
        stored: &stored,
        guarded: &guarded,
    };
    describe(&described, &written)
}

fn dictionary(recipe: &Recipe) -> Dictionary {
    with(recipe, |tables, written| {
        Dictionary::new(recipe, tables, written)
    })
}

#[test]
fn a_protected_copy_says_what_happened_and_nothing_of_its_origin() {
    let recipe = recipe();
    let copy = with(&recipe, |tables, written| {
        Dictionary::of_copy(&recipe, tables, written, &|_, column| {
            (column == ColumnId(21)).then_some(Changed::By(Method::Token {}))
        })
    });
    let text = copy.json().unwrap();
    let all: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(all["protected"], true);
    let columns = all["tables"][0]["columns"].as_array().unwrap();
    assert_eq!(columns[0]["changed"], json!({ "type": "token" }));
    assert!(columns[1].get("changed").is_none());
    for text in [
        text,
        copy.page(Language::English),
        copy.page(Language::Spanish),
    ] {
        // The files, their headers, and what a person wrote about the tables stay in the project.
        for origin in [
            "north.xlsx",
            "south.xlsx",
            "Folio No.",
            "Column 1",
            "ticket",
        ] {
            assert!(!text.contains(origin), "{origin}");
        }
    }
}

#[test]
fn a_program_finds_every_table_column_and_origin() {
    let all: Value = serde_json::from_str(&dictionary(&recipe()).json().unwrap()).unwrap();
    assert_eq!(all["name"], "Sales <2026>");
    let [sales, cities] = [&all["tables"][0], &all["tables"][1]];
    assert_eq!(sales["key"], json!(["folio"]));
    assert_eq!(sales["guarded"], 3);
    assert_eq!(
        sales["references"],
        json!([{ "columns": ["city"], "table": "cities", "key": ["city"] }])
    );
    assert_eq!(
        sales["columns"][0],
        json!({
            "name": "folio", "title": "Folio", "meaning": "The number on the ticket.", "type": "text",
            "stored": "TEXT", "required": true,
            "from": [
                { "type": "file", "source": "north.xlsx", "sheet": "May", "header": "Folio No." },
                { "type": "file", "source": "south.xlsx", "sheet": "May", "column": 1 }
            ]
        })
    );
    let columns = sales["columns"].as_array().unwrap();
    let from = |name: &str| {
        let column = columns.iter().find(|column| column["name"] == name);
        column.unwrap()["from"].clone()
    };
    assert_eq!(from("again"), json!([{ "type": "step", "step": "copy" }]));
    assert_eq!(
        from("file"),
        json!([{ "type": "fileName", "source": "south.xlsx" }])
    );
    // The column moved to this table, and still says its file.
    assert_eq!(
        cities["from"],
        json!([{ "type": "table", "table": "Sales" }])
    );
    let zone = &cities["columns"][1];
    assert_eq!(zone["name"], "zone");
    assert_eq!(zone["from"][0]["header"], "Zone");
}

#[test]
fn the_page_shows_names_as_texts_and_loads_nothing() {
    let dictionary = dictionary(&recipe());
    for (language, code) in [(Language::English, "en"), (Language::Spanish, "es")] {
        let page = dictionary.page(language);
        assert!(page.contains(&format!("<html lang=\"{code}\">")));
        assert!(page.contains("Sales &lt;2026&gt;"));
        assert!(page.contains("One row for each &lt;b&gt;ticket&lt;/b&gt;."));
        assert!(page.contains("<a href=\"#cities\">"));
        for no in ["<b>", "<script", "http:", "https:", "src=\""] {
            assert!(!page.contains(no), "{no}");
        }
    }
}

#[test]
fn it_is_beside_a_file_and_inside_a_folder() {
    let folder = tempfile::tempdir().unwrap();
    let dictionary = dictionary(&recipe());
    let database = folder.path().join("sales.sqlite");
    fs::write(&database, "rows").unwrap();
    let name = dictionary.write(&database, Language::English).unwrap();
    assert_eq!(name, "sales.sqlite.dictionary.html");
    let json = fs::read_to_string(folder.path().join("sales.sqlite.dictionary.json")).unwrap();
    assert!(json.starts_with(STARTS[1]));

    let inside = folder.path().join("tables");
    fs::create_dir(&inside).unwrap();
    let name = dictionary.write(&inside, Language::English).unwrap();
    assert_eq!(name, NAMES[0]);
    // The next one takes its place, also in another language.
    dictionary.write(&inside, Language::Spanish).unwrap();
    let page = fs::read_to_string(inside.join(NAMES[0])).unwrap();
    assert!(page.contains("Diccionario de"));
}

#[test]
fn it_never_replaces_a_file_of_a_person() {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join(NAMES[1]);
    fs::write(&own, "{\"mine\": true}").unwrap();
    let result = dictionary(&recipe()).write(folder.path(), Language::English);
    assert_eq!(result, Err(OutputError::Occupied));
    assert_eq!(fs::read_to_string(&own).unwrap(), "{\"mine\": true}");
    // Not even the other file is there.
    assert!(!folder.path().join(NAMES[0]).exists());
}
