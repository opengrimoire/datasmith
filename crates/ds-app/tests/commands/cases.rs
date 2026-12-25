//! Every messy file with a known answer, from the file to the database, through the commands of the app.

use crate::{app, balances, call, change, files_with, number, saving, settled, start};
use ds_app::App;
use ds_lab::case::Case;
use ds_lab::{SEED, cases};
use ds_output::names::names;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The file with the texts of the steps. Only the person who made the project can read it.
const PRIVATE: &str = "private.json";

/// Cases that run at the same time.
const AT_ONCE: usize = 3;

/// Accepts what the app proposes for a file, also about its rows, and says if the file has a table.
fn add(app: &App, draft: &Value) -> bool {
    let draft = &draft["id"];
    let view = call(app, "draft", json!({ "draft": draft }));
    if view["problem"] != Value::Null {
        call(app, "drop_draft", json!({ "draft": draft }));
        return false;
    }
    let sheets = view["tables"].as_array().unwrap();
    for (place, table) in sheets.iter().enumerate() {
        for doubt in table["open"].as_array().unwrap() {
            let choice = match doubt.as_str().unwrap() {
                "hiddenRows" => &table["choices"]["hiddenRows"],
                "doubtfulTotals" => &table["choices"]["doubtfulTotals"],
                "singleCells" => &table["choices"]["singleCells"],
                _ => &json!("keep"),
            };
            let answer =
                json!({ "type": "answer", "table": place, "doubt": doubt, "choice": choice });
            call(
                app,
                "change_draft",
                json!({ "draft": draft, "change": answer }),
            );
            settled(app);
        }
    }
    let view = call(app, "draft", json!({ "draft": draft }));
    let input = json!({ "draft": draft, "tables": view["proposed"] });
    call(app, "add_draft", input);
    settled(app);
    true
}

/// Accepts the guesses that are still open, and gives a number to rows without a good key.
fn answer(app: &App) {
    for table in settled(app)["tables"].as_array().unwrap() {
        for step in table["steps"].as_array().unwrap() {
            if step["open"] == true {
                let accept = json!({ "type": "accept", "table": table["id"], "step": step["id"] });
                change(app, &accept);
            }
        }
    }
    assert_eq!(settled(app)["questions"], 0);
}

/// Saves the files of a case, and gives the place of the database. Nothing when no file has a table.
fn save(app: &App, id: &str, files: &[PathBuf]) -> Option<PathBuf> {
    call(app, "create_project", json!({ "name": "Case" }));
    call(app, "read_files", json!({ "paths": files }));
    let drafts = settled(app)["drafts"].clone();
    let added = drafts.as_array().unwrap().iter();
    if added.filter(|draft| add(app, draft)).count() == 0 {
        return None;
    }
    answer(app);
    let project = settled(app);
    for table in project["tables"].as_array().unwrap() {
        assert_eq!(table["problem"], Value::Null, "{id}");
        balances(&table["count"]);
    }

    let view = saving(app);
    assert_eq!(view["ready"], true, "{id}: {view}");
    start(app, false);
    let view = saving(app);
    assert_eq!(view["decision"], Value::Null, "{id}");
    assert_eq!(view["problem"], Value::Null, "{id}");
    let place = PathBuf::from(view["place"].as_str().unwrap());
    let run = &view["runs"][0];
    assert_eq!(run["outcome"], "saved", "{id}");
    let saved = run["tables"].as_array().unwrap();
    let named = saved.iter().map(|table| table["name"].as_str().unwrap());
    let names = names(named, "table_1");
    let shown = project["tables"].as_array().unwrap();
    assert_eq!(saved.len(), shown.len(), "{id}");
    for ((table, name), shown) in saved.iter().zip(names).zip(shown) {
        balances(&table["count"]);
        assert_eq!(table["count"], shown["count"], "{id}");
        let rows = number(&place, &format!("SELECT count(*) FROM \"{name}\""));
        assert_eq!(json!(rows), table["count"]["rows"], "{id}");
    }
    Some(place)
}

fn has(file: &Path, text: &str) -> bool {
    String::from_utf8_lossy(&std::fs::read(file).unwrap()).contains(text)
}

/// Saves a case and looks for its values. It gives how many of them are in the database.
fn proves(case: &Case) -> usize {
    let (truth, home) = (&case.truth, tempfile::tempdir().unwrap());
    let folder = home.path().join("cases");
    case.save(&folder).unwrap();
    let files = folder.join(&truth.id).join("files");
    let files: Vec<PathBuf> = truth.files.iter().map(|name| files.join(name)).collect();
    let app = app(home.path());
    let place = save(&app, &truth.id, &files);
    assert_eq!(place.is_none(), truth.refusal.is_some(), "{}", truth.id);
    let Some(place) = place else { return 0 };

    // What the app keeps for itself and the list of projects have no value of the files.
    let (data, projects) = (home.path().join("data"), call(&app, "projects", json!({})));
    for value in &truth.canaries {
        let found = files_with(&data, value);
        assert!(found.iter().all(|name| name == PRIVATE), "{}", truth.id);
        assert!(!projects.to_string().contains(value), "{}", truth.id);
    }
    let found = truth.canaries.iter().filter(|value| has(&place, value));
    found.count()
}

#[test]
fn every_row_of_every_case_has_a_place_and_no_value_leaves_the_database() {
    let cases = cases::all(SEED);
    let found: usize = std::thread::scope(|scope| {
        let work = |start| {
            let cases = cases.iter().skip(start).step_by(AT_ONCE);
            scope.spawn(move || cases.map(proves).sum::<usize>())
        };
        let started: Vec<_> = (0..AT_ONCE).map(work).collect();
        started.into_iter().map(|work| work.join().unwrap()).sum()
    });
    // A search that never finds anything proves nothing.
    let planted: usize = cases.iter().map(|case| case.truth.canaries.len()).sum();
    assert!(
        found * 2 > planted,
        "{found} of {planted} are in a database"
    );
}
