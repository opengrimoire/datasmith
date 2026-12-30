//! Saving a project into its database, through the commands.

use crate::{
    add_all, app, balances, call, change, files_with, named, number, page, repair, run, saving,
    settled, start, step_of, write,
};
use ds_app::{App, DestinationProblem, Problem};
use serde_json::{Value, json};
use std::path::PathBuf;

/// A project with these files, where each table has the columns that it got from its file.
fn project(app: &App, files: &[PathBuf]) -> Value {
    call(app, "create_project", json!({ "name": "Orders of 2026" }));
    call(app, "read_files", json!({ "paths": files }));
    let project = add_all(app);
    assert_eq!(project["questions"], 0, "{project}");
    project
}

fn orders(rows: u32) -> String {
    let row = |row: u32| format!("P-{row:04};Planted{row};{row},50\n");
    let rows: String = (1..=rows).map(row).collect();
    format!("Order;Customer;Price\n{rows}")
}

#[test]
fn a_project_is_saved_beside_its_file_and_is_the_same_the_next_day() {
    let home = tempfile::tempdir().unwrap();
    let first = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    let key = project(&first, &[file])["key"].clone();
    let place = home.path().join("orders_of_2026.sqlite");

    let before = saving(&first);
    assert_eq!(before["place"], json!(place));
    assert_eq!(before["chosen"], false);
    assert_eq!(before["ready"], true, "{before}");
    assert_eq!(before["runs"], json!([]));
    let table = &before["tables"][0];
    assert_eq!(table["chosen"], false);
    assert_eq!(table["repeated"], 0);
    assert_eq!(table["key"]["type"], "columns");
    assert_eq!(table["key"]["columns"].as_array().unwrap().len(), 1);

    start(&first, false);
    let after = saving(&first);
    assert_eq!(after["problem"], Value::Null);
    assert_eq!(after["decision"], Value::Null);
    assert_eq!(after["chosen"], true);
    assert_eq!(after["tables"][0]["chosen"], true);
    assert_eq!(after["tables"][0]["key"], table["key"]);
    let run = &after["runs"][0];
    assert_eq!(run["outcome"], "saved");
    // The record has the real place, without links and short names of folders, as a person writes it.
    let real = place.canonicalize().unwrap();
    let real = real.to_string_lossy();
    let shown = run["destination"].as_str().unwrap();
    assert_eq!(shown, real.strip_prefix(r"\\?\").unwrap_or(&real));
    assert_eq!(run["tables"][0]["count"]["saved"], 40);
    let name = settled(&first)["tables"][0]["name"].clone();
    assert_eq!(run["tables"][0]["name"], name);
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 40);
    assert_eq!(
        number(&place, "SELECT count(*) FROM pragma_integrity_check"),
        1
    );

    // One undo takes the key and the destination back together.
    let undone = call(&first, "undo", json!({}));
    assert_eq!(undone["canRedo"], true);
    call(&first, "redo", json!({}));
    settled(&first);
    call(&first, "close_project", json!({}));
    drop(first);

    let second = app(home.path());
    call(&second, "open_project", json!({ "key": key }));
    let next = saving(&second);
    assert_eq!(next["place"], after["place"]);
    assert_eq!(next["tables"], after["tables"]);
    assert_eq!(next["runs"], after["runs"]);

    // The records and the recipe have no value of the file, and also no name of a person.
    let data = home.path().join("data");
    assert_eq!(files_with(&data, "Planted"), [""; 0]);
    assert_eq!(files_with(&data, "P-0001"), [""; 0]);
}

#[test]
fn a_decision_during_a_run_does_not_stop_it() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(4000));
    let project = project(&app, &[file]);
    saving(&app);
    start(&app, false);
    let table = project["tables"][0]["id"].clone();
    for name in ["A", "B", "C"] {
        change(
            &app,
            &json!({ "type": "renameTable", "table": table, "name": name }),
        );
    }
    let after = saving(&app);
    assert_eq!(after["runs"].as_array().unwrap().len(), 1);
    assert_eq!(after["runs"][0]["outcome"], "saved");
    assert_eq!(after["runs"][0]["tables"][0]["count"]["saved"], 4000);
    // The run used the decisions of its start.
    let place = home.path().join("orders_of_2026.sqlite");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 4000);
    assert_eq!(settled(&app)["tables"][0]["name"], "C");
}

#[test]
fn another_place_chosen_during_a_run_gets_no_question_about_the_old_one() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(4000));
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    start(&app, false);
    saving(&app);

    // The database at the usual place belongs to the first project now.
    project(&app, &[file]);
    saving(&app);
    start(&app, false);
    let other = home.path().join("other.sqlite");
    call(&app, "save_to", json!({ "path": other }));
    let after = saving(&app);
    assert_eq!(after["decision"], Value::Null, "{after}");
    assert_eq!(after["problem"], Value::Null, "{after}");
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");
}

#[test]
fn leaving_stops_a_run_and_nothing_of_it_stays() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(20_000));
    let project = project(&app, &[file]);
    saving(&app);
    assert!(!app.is_saving());
    start(&app, false);
    assert!(app.is_saving());
    app.close().unwrap();
    assert!(!app.is_saving());
    let files = files_with(home.path(), "SQLite format 3");
    assert_eq!(files, Vec::<String>::new());
    // The project opens again as it was.
    call(&app, "open_project", json!({ "key": project["key"] }));
    assert_eq!(settled(&app)["tables"][0]["name"], "orders");
    // A run that did not begin yet has no record.
    let runs = saving(&app)["runs"].clone();
    let outcomes = runs.as_array().unwrap().iter().map(|run| &run["outcome"]);
    assert!(outcomes.eq(["cancelled"]) || runs == json!([]), "{runs}");
}

#[test]
fn a_database_of_somebody_else_is_only_replaced_after_an_answer() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    start(&app, false);
    saving(&app);

    // The same database for another project.
    let place = home.path().join("orders_of_2026.sqlite");
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    let old = std::fs::read(&place).unwrap();
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(
        asked["decision"],
        json!({ "type": "destination", "changed": false, "othersStay": false })
    );
    assert_eq!(asked["runs"][0]["outcome"], "needsDecision");
    assert_eq!(asked["runs"][0]["cause"], "destination");
    assert_eq!(std::fs::read(&place).unwrap(), old);

    start(&app, true);
    let saved = saving(&app);
    assert_eq!(saved["decision"], Value::Null);
    assert_eq!(saved["runs"][0]["outcome"], "saved");
    // Nothing waits for an answer now.
    let revision = settled(&app)["status"]["revision"].clone();
    let input = json!({ "revision": revision, "answer": { "number": asked["asked"], "say": "accept" }, "number": "Number", "language": "en" });
    assert_eq!(app.call("save", input), Err(Problem::Stale));

    // A source file is never the destination, and a text is not a database.
    call(&app, "save_to", json!({ "path": file }));
    start(&app, false);
    let refused = saving(&app);
    let why = |why: DestinationProblem| json!({ "code": "destination", "why": why });
    assert_eq!(refused["problem"], why(DestinationProblem::IsSource));
    let text = write(home.path(), "notes.db", "Only a text, and long enough.");
    call(&app, "save_to", json!({ "path": text }));
    start(&app, false);
    let refused = saving(&app);
    assert_eq!(refused["problem"], why(DestinationProblem::NotADatabase));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), orders(40));
}

#[test]
fn rows_without_a_key_get_a_number_and_repeated_keys_are_a_question() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let same = format!("Colour;Size\n{}", "red;small\nblue;small\n".repeat(20));
    let file = write(home.path(), "colours.csv", &same);
    let project = project(&app, &[file]);
    let table = &project["tables"][0];
    let before = saving(&app);
    assert_eq!(
        before["tables"][0]["key"],
        json!({ "type": "generated", "name": null })
    );
    assert_eq!(before["ready"], true);

    // A person can choose a column that does not name each row.
    let colour = &table["columns"][0]["id"];
    let key = json!({ "type": "columns", "columns": [colour] });
    change(
        &app,
        &json!({ "type": "setKey", "table": table["id"], "key": key }),
    );
    let counted = saving(&app);
    assert_eq!(counted["tables"][0]["repeated"], 38);
    // The rows with the same key stand together, in the order of the first one.
    let project = settled(&app);
    let same = page(&app, &project, table, &json!({ "type": "sameKey" }));
    let rows = same["rows"].as_array().unwrap();
    let first = |row: &Value| row["cells"][0]["text"].clone();
    assert_eq!(rows.len(), 40);
    assert!(rows[..20].iter().all(|row| first(row) == "red"));
    assert!(rows[20..].iter().all(|row| first(row) == "blue"));
    start(&app, false);
    let asked = saving(&app);
    let question = json!({ "type": "key", "table": table["id"], "rows": 38 });
    assert_eq!(asked["decision"], question);

    let key = json!({ "type": "generated", "name": "Number" });
    change(
        &app,
        &json!({ "type": "setKey", "table": table["id"], "key": key }),
    );
    let ready = saving(&app);
    assert_eq!(ready["decision"], Value::Null);
    let project = settled(&app);
    let none = page(&app, &project, table, &json!({ "type": "sameKey" }));
    assert_eq!(none["rows"], json!([]));
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    let place = home.path().join("orders_of_2026.sqlite");
    let sql = "SELECT count(DISTINCT number) FROM colours WHERE number BETWEEN 1 AND 40";
    assert_eq!(number(&place, sql), 40);
}

#[test]
fn a_file_that_changed_on_disk_is_read_again_by_the_run() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    write(home.path(), "orders.csv", &orders(50));
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["tables"][0]["count"]["saved"], 50);
    assert_eq!(settled(&app)["tables"][0]["count"]["saved"], 50);

    // Far fewer rows are a question, and the answer is for this content only.
    write(home.path(), "orders.csv", &orders(10));
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(asked["decision"]["type"], "fewRows");
    assert_eq!(asked["decision"]["now"], 10);
    let place = home.path().join("orders_of_2026.sqlite");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 50);
    start(&app, true);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved");
    assert_eq!(number(&place, "SELECT count(*) FROM orders"), 10);
}

#[test]
fn the_examples_are_saved_in_the_documents() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("documents")).unwrap();
    let app = app(home.path());
    call(&app, "example", json!({ "name": "Shop", "language": "en" }));
    settled(&app);
    let view = call(&app, "saving", json!({}));
    let place = home.path().join("documents").join("shop.sqlite");
    assert_eq!(view["place"], json!(place));
    assert_eq!(view["ready"], false);
}

#[test]
fn a_repair_is_saved_and_its_texts_stay_in_the_private_file() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    let project = project(&app, &[file]);
    let table = &project["tables"][0];
    let customer = &table["columns"][1]["id"];
    let cell =
        json!({ "table": table["id"], "view": { "type": "all" }, "row": 6, "column": customer });
    repair(&app, &project, &cell, "Repaired person");
    settled(&app);
    saving(&app);
    start(&app, false);
    let saved = saving(&app);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    let place = home.path().join("orders_of_2026.sqlite");
    let count = |name: &str| {
        let sql = format!("SELECT count(*) FROM orders WHERE customer = '{name}'");
        number(&place, &sql)
    };
    assert_eq!((count("Planted7"), count("Repaired person")), (0, 1));

    let data = home.path().join("data");
    assert_eq!(files_with(&data, "Planted7"), ["private.json"]);
    assert_eq!(files_with(&data, "Repaired person"), ["private.json"]);
    assert_eq!(files_with(&data, "Planted8"), [""; 0]);
}

#[test]
fn an_example_is_corrected_and_saved_and_is_the_same_the_next_day() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join("documents")).unwrap();
    let first = app(home.path());
    call(
        &first,
        "example",
        json!({ "name": "Shop", "language": "en" }),
    );
    let project = add_all(&first);
    assert_eq!(project["questions"], 2);
    let table = named(&project["tables"], "sales").clone();
    let quantity = &named(&table["columns"], "Quantity")["id"];
    let set_aside = table["count"]["setAside"].as_u64().unwrap();

    // The run does not start with an open question.
    saving(&first);
    start(&first, false);
    let asked = saving(&first);
    assert_eq!(
        asked["decision"],
        json!({ "type": "questions", "count": 2 })
    );
    let place = PathBuf::from(asked["place"].as_str().unwrap());
    assert!(!place.exists());

    // One correction, and the other rows wait for a person.
    let step = step_of(&table, quantity, "setType")["id"].clone();
    let view = json!({ "type": "taken", "by": { "type": "step", "step": step } });
    let project = settled(&first);
    assert_eq!(page(&first, &project, &table, &view)["total"], 2);
    let cell = json!({ "table": table["id"], "view": view, "row": 0, "column": quantity });
    repair(&first, &project, &cell, "6");
    for table in settled(&first)["tables"].as_array().unwrap() {
        for step in table["steps"].as_array().unwrap() {
            if step["open"] == true {
                let accept = json!({ "type": "accept", "table": table["id"], "step": step["id"] });
                change(&first, &accept);
            }
        }
    }
    let project = settled(&first);
    assert_eq!(project["questions"], 0);
    let count = &named(&project["tables"], "sales")["count"];
    balances(count);
    assert!(count["setAside"].as_u64().unwrap() < set_aside);

    saving(&first);
    start(&first, false);
    let saved = saving(&first);
    assert_eq!(saved["runs"][0]["outcome"], "saved", "{saved}");
    assert_eq!(
        json!(number(&place, "SELECT count(*) FROM sales")),
        count["saved"]
    );
    assert_eq!(number(&place, "SELECT count(*) FROM customers"), 24);

    let before = settled(&first);
    call(&first, "close_project", json!({}));
    drop(first);
    let second = app(home.path());
    call(&second, "open_project", json!({ "key": before["key"] }));
    let after = settled(&second);
    for part in ["sources", "tables", "questions"] {
        assert_eq!(after[part], before[part], "{part}");
    }
    let view = saving(&second);
    for part in ["place", "tables", "runs"] {
        assert_eq!(view[part], saved[part], "{part}");
    }
}

#[test]
fn seeing_a_file_that_changed_is_not_the_same_as_accepting_it() {
    let home = tempfile::tempdir().unwrap();
    let file = write(home.path(), "orders of 2026.csv", &orders(40));
    let app = crate::app(home.path());
    project(&app, std::slice::from_ref(&file));
    saving(&app);
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");

    // The file has more rows below the table, and the person chooses it again and looks at it.
    let more = format!("{};;\nSource: till;;\n", orders(40));
    let other = write(home.path(), "new.csv", &more);
    let source = settled(&app)["sources"][0]["id"].clone();
    call(
        &app,
        "place_source",
        json!({ "source": source, "path": other }),
    );
    saving(&app);
    start(&app, false);
    let asked = saving(&app);
    assert_eq!(asked["decision"]["type"], "rowsOutside", "{asked}");
    assert_eq!(asked["decision"]["before"], 0);

    // An answer about another question changes nothing.
    let revision = settled(&app)["status"]["revision"].clone();
    let input = json!({ "revision": revision, "answer": { "number": 999, "say": "accept" }, "number": "Number", "language": "en" });
    assert_eq!(app.call("save", input), Err(Problem::Stale));
    start(&app, true);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");
    // What was saved is accepted.
    saving(&app);
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "nothingNew");
}

#[test]
fn a_chosen_way_stays_after_a_save_and_says_what_changed() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    let table = project(&app, &[file])["tables"][0]["id"].clone();
    assert_eq!(saving(&app)["way"], "replace");
    change(&app, &json!({ "type": "setWay", "way": "add" }));
    assert!(saving(&app)["ready"].as_bool().unwrap());
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["way"], "add", "{after}");
    assert_eq!(after["runs"][0]["outcome"], "saved");
    // The database was not there, so nothing in it changed.
    assert_eq!(after["runs"][0]["tables"][0]["changed"], Value::Null);

    // The next month has two new rows, and one that is not like before.
    let next = orders(42).replace("Planted7;", "Planted;");
    write(home.path(), "orders.csv", &next);
    start(&app, false);
    let asked = saving(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "otherValues", "{asked}");
    assert_eq!([&decision["table"], &decision["rows"]], [&table, &json!(1)]);
    let example = &decision["examples"][0];
    assert_eq!(example["key"][0]["value"], "P-0007");
    assert_eq!(
        [&example["database"], &example["files"]],
        ["Planted7", "Planted"]
    );
    change(
        &app,
        &json!({ "type": "setOthers", "table": table, "choice": "update" }),
    );
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["decision"], Value::Null);
    let run = &after["runs"][0];
    let expected = json!({ "inserted": 2, "updated": 1, "there": 39, "kept": 0, "total": 42 });
    assert_eq!(run["tables"][0]["changed"], expected, "{run}");
    let place = home.path().join("orders_of_2026.sqlite");
    let sql = "SELECT count(*) FROM orders WHERE customer = 'Planted'";
    assert_eq!(number(&place, sql), 1);
}

#[test]
fn a_view_of_somebody_else_that_would_break_is_shown_with_its_name() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(40));
    let project = project(&app, &[file]);
    saving(&app);
    start(&app, false);
    saving(&app);
    let place = home.path().join("orders_of_2026.sqlite");
    run(&place, "CREATE VIEW totals AS SELECT customer FROM orders");

    let rename = json!({ "type": "renameColumn", "table": project["tables"][0]["id"], "column": project["tables"][0]["columns"][1]["id"], "name": "Client" });
    change(&app, &rename);
    saving(&app);
    start(&app, false);
    let asked = saving(&app);
    let expected = json!({ "type": "destination", "changed": true, "othersStay": true });
    assert_eq!(asked["decision"], expected);
    start(&app, true);
    let asked = saving(&app);
    let things = json!([{ "kind": "view", "name": "totals", "isLost": false }]);
    assert_eq!(
        asked["decision"],
        json!({ "type": "others", "things": things })
    );

    // The question is about this place only.
    let other = home.path().join("other.sqlite");
    let moved = call(&app, "save_to", json!({ "path": other }));
    assert_eq!(moved["decision"], Value::Null);
}

#[test]
fn how_a_database_keeps_its_rows_is_shown_for_each_table() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "orders.csv", &orders(4));
    let project = project(&app, &[file]);
    let table = project["tables"][0]["id"].clone();
    let before = saving(&app)["tables"][0].clone();
    assert_eq!(before["joins"], json!(false));
    assert_eq!([&before["others"], &before["blanks"]], [&json!(null); 2]);

    change(&app, &json!({ "type": "setWay", "way": "update" }));
    change(
        &app,
        &json!({ "type": "setOthers", "table": table, "choice": "keep" }),
    );
    change(
        &app,
        &json!({ "type": "setBlanks", "table": table, "choice": "empty" }),
    );
    let after = saving(&app);
    assert_eq!(after["way"], "update");
    assert_eq!(after["tables"][0]["others"], "keep");
    assert_eq!(after["tables"][0]["blanks"], "empty");
}
