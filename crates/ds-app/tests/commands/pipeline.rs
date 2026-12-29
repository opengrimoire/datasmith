//! The folder that runs a project without the app, through the commands.

use crate::protecting::{add, below, clinic, confirm, save};
use crate::{add_all, app, call, change, saving, start, write};
use ds_app::App;
use ds_cli::job::Stop;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// What stands in the place of the program `datasmith`. An export only copies it.
const PROGRAM: &str = "a program that only a test has";

/// An app that finds the program `datasmith`.
pub(crate) fn app_with_program(home: &Path) -> App {
    let program = home.join("installed").join("datasmith");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(&program, PROGRAM).unwrap();
    app(home).with_runner(program)
}

fn orders(rows: u32, price: &str) -> String {
    let row = |row: u32| format!("P-{row:04};Customer {row};{row},50\n");
    let rows: String = (1..=rows).map(row).collect();
    format!("Order;Customer;{price}\n{rows}")
}

/// A project that reads a file of orders, saved one time by the app.
pub(crate) fn saved(app: &App, home: &Path) -> Value {
    let file = write(home, "orders.csv", &orders(40, "Price"));
    call(app, "create_project", json!({ "name": "Orders" }));
    call(app, "read_files", json!({ "paths": [file] }));
    let project = add_all(app);
    assert_eq!(project["questions"], 0, "{project}");
    saving(app);
    start(app, false);
    let after = saving(app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    project
}

pub(crate) fn folder(home: &Path) -> PathBuf {
    home.join("pipeline")
}

pub(crate) fn export(app: &App, home: &Path, keep: Option<&str>) -> Value {
    let input = json!({ "path": folder(home), "language": "en", "keep": keep });
    call(app, "export_pipeline", input)
}

fn shown(app: &App) -> Value {
    call(app, "pipeline", json!({ "language": "en" }))
}

/// Does a command of the terminal on the folder, and gives its exit code and what it wrote.
pub(crate) fn datasmith(home: &Path, words: &[&str]) -> (u8, String) {
    let place = [OsString::from("--folder"), folder(home).into()];
    let words = words.iter().map(OsString::from).chain(place);
    let mut out = Vec::new();
    let code = ds_cli::start(words, &Stop::default(), &mut out);
    (code, String::from_utf8(out).unwrap())
}

/// The file has another name for the price, and the folder asks about it.
fn asked(home: &Path) {
    write(home, "orders.csv", &orders(40, "Amount"));
    let (code, said) = datasmith(home, &["check"]);
    assert_eq!(code, 2, "{said}");
}

#[test]
fn a_project_without_a_folder_says_so() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    let view = shown(&app);
    assert_eq!(view["state"], "none", "{view}");
    assert_eq!(view["folder"], Value::Null);
    // Nothing says where to write.
    let input = json!({ "path": null, "language": "en", "keep": null });
    assert!(app.call("export_pipeline", input).is_err());
}

#[test]
fn a_folder_has_all_that_a_run_needs_and_the_run_works() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());

    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "current", "{view}");
    assert_eq!(view["problem"], Value::Null);
    assert_eq!(view["page"], "README.html");
    assert_eq!(view["secrets"], json!([]));
    assert_eq!(view["folder"], json!(folder(home.path())));
    let program = if cfg!(windows) {
        "datasmith.exe"
    } else {
        "datasmith"
    };
    for name in [
        program,
        "run.sh",
        "run.cmd",
        "README.html",
        "recipe.datasmith.json",
        "private.json",
        "pipeline.json",
        "settings.toml",
    ] {
        assert!(folder(home.path()).join(name).is_file(), "{name}");
    }
    let container = folder(home.path()).join("Containerfile");
    assert_eq!(container.is_file(), cfg!(target_os = "linux"));
    let copied = fs::read_to_string(folder(home.path()).join(program)).unwrap();
    assert_eq!(copied, PROGRAM);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in [program, "run.sh"] {
            let file = folder(home.path()).join(name).metadata().unwrap();
            assert_ne!(file.permissions().mode() & 0o100, 0, "{name}");
        }
    }
    let page = fs::read_to_string(folder(home.path()).join("README.html")).unwrap();
    assert!(page.contains("Orders"), "the page names the project");

    // The app is closed, and the folder goes on alone with one more order.
    call(&app, "close_project", json!({}));
    drop(app);
    let more = format!("{}P-0041;Customer 41;41,50\n", orders(40, "Price"));
    write(home.path(), "orders.csv", &more);
    let (code, said) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 0, "{said}");
    let place = home.path().join("orders.sqlite");
    assert_eq!(crate::number(&place, "SELECT count(*) FROM orders"), 41);
}

#[test]
fn the_key_of_a_copy_only_goes_into_the_folder_when_a_person_asks() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    clinic(&app, home.path());
    add(&app, "One", "team");
    confirm(&app);
    save(&app);

    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "current", "{view}");
    let [secret] = view["secrets"].as_array().unwrap().as_slice() else {
        panic!("{view}")
    };
    assert_eq!(secret["of"], "copy");
    assert_eq!(secret["name"], "One");
    assert_eq!(secret["isKey"], true);
    assert_eq!(secret["state"], "missing");
    assert_eq!(secret["canWrite"], true);
    let file = folder(home.path()).join(secret["file"].as_str().unwrap());
    assert!(!file.exists());

    let keys = below(&home.path().join("data/keys"));
    let [own] = keys.as_slice() else {
        panic!("{keys:?}")
    };
    let key = fs::read(own).unwrap()[..32].to_vec();
    let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
    let has = |file: &Path, part: &[u8]| {
        let content = fs::read(file).unwrap();
        content.windows(part.len()).any(|window| window == part)
    };
    for file in below(&folder(home.path())) {
        assert!(!has(&file, &key), "{file:?}");
        assert!(!has(&file, hex.as_bytes()), "{file:?}");
    }
    // The page says which file the run needs.
    let page = fs::read_to_string(folder(home.path()).join("README.html")).unwrap();
    assert!(page.contains(".key"), "the page names the file of the key");

    let view = call(&app, "put_pipeline_secrets", json!({ "language": "en" }));
    assert_eq!(view["problem"], Value::Null, "{view}");
    assert_eq!(view["secrets"][0]["state"], "ready", "{view}");
    assert_eq!(view["secrets"][0]["canWrite"], false);
    assert_eq!(fs::read_to_string(&file).unwrap().trim(), hex);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
    // No other file of the folder got it.
    for other in below(&folder(home.path())) {
        assert!(other == file || !has(&other, hex.as_bytes()), "{other:?}");
    }

    // A key of somebody else gives other codes for the same person, and the app says so.
    fs::write(&file, "ab".repeat(32)).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let view = shown(&app);
    assert_eq!(view["secrets"][0]["state"], "other", "{view}");
    assert_eq!(view["secrets"][0]["canWrite"], true);
}

#[test]
fn a_new_export_keeps_the_settings_the_runs_and_the_answers() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    export(&app, home.path(), None);
    let folder = folder(home.path());

    // The person of the other computer wrote into the settings.
    let settings = folder.join("settings.toml");
    let own = format!(
        "# Changed by hand.\n{}",
        fs::read_to_string(&settings).unwrap()
    );
    fs::write(&settings, &own).unwrap();
    assert_eq!(datasmith(home.path(), &["run"]).0, 0);
    // Most orders are gone, and the person accepts it in the terminal.
    write(home.path(), "orders.csv", &orders(3, "Price"));
    let (code, said) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 2, "{said}");
    let view = shown(&app);
    assert_eq!(view["state"], "current", "{view}");
    assert_eq!(view["question"]["answers"][0]["word"], "accept", "{view}");
    assert!(view["question"]["text"].as_str().unwrap().len() > 20);
    let (code, said) = datasmith(home.path(), &["answer", "accept"]);
    assert_eq!(code, 0, "{said}");
    let answers = fs::read(folder.join("state/answers.json")).unwrap();
    let runs = below(&folder.join("state/runs")).len();
    assert!(runs > 0);

    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "current", "{view}");
    assert_eq!(view["problem"], Value::Null);
    assert_eq!(fs::read_to_string(&settings).unwrap(), own);
    assert_eq!(
        fs::read(folder.join("state/answers.json")).unwrap(),
        answers
    );
    assert_eq!(below(&folder.join("state/runs")).len(), runs);
    // The answer still counts: the run saves the three orders, and asks nothing.
    let (code, said) = datasmith(home.path(), &["run", "--json"]);
    assert_eq!(code, 0, "{said}");
}

#[test]
fn an_answer_of_the_folder_comes_into_the_project_with_the_next_export() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    export(&app, home.path(), None);
    asked(home.path());

    // The app shows the question of the folder, and takes the answer.
    let view = shown(&app);
    assert_eq!(view["state"], "current", "{view}");
    let question = &view["question"];
    assert!(
        question["text"].as_str().unwrap().contains("Amount"),
        "{view}"
    );
    let words: Vec<&str> = question["answers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|answer| answer["word"].as_str().unwrap())
        .collect();
    assert_eq!(words, ["yes"]);
    let mark = question["mark"].as_str().unwrap().to_owned();
    // An answer for a question that is not the open one changes nothing.
    let other = json!({ "word": "yes", "question": "0000000000000000", "language": "en" });
    let view = call(&app, "answer_pipeline", other);
    assert!(view["problem"].is_string(), "{view}");
    assert_eq!(view["question"]["mark"], mark.as_str(), "{view}");
    assert_eq!(view["taken"], json!([]), "{view}");
    let wrong = json!({ "word": "perhaps", "question": mark, "language": "en" });
    let view = call(&app, "answer_pipeline", wrong);
    assert!(view["problem"].is_string(), "{view}");
    assert_eq!(view["said"], Value::Null);
    assert!(view["question"].is_object(), "{view}");

    let view = call(
        &app,
        "answer_pipeline",
        json!({ "word": "yes", "question": mark, "language": "en" }),
    );
    assert_eq!(view["problem"], Value::Null, "{view}");
    assert!(view["said"].is_string(), "{view}");
    assert_eq!(view["question"], Value::Null);
    assert_eq!(view["state"], "answered");
    let [taken] = view["taken"].as_array().unwrap().as_slice() else {
        panic!("{view}")
    };
    assert!(taken["text"].as_str().unwrap().contains("Amount"));
    let before = call(&app, "project", json!({}))["status"]["revision"].clone();

    // The project did not change since its export, so the answer comes in without a question.
    let input = json!({ "path": null, "language": "en", "keep": null });
    let view = call(&app, "export_pipeline", input);
    assert_eq!(view["state"], "current", "{view}");
    assert_eq!(view["taken"], json!([]));
    let project = call(&app, "project", json!({}));
    assert_ne!(project["status"]["revision"], before, "{project}");
    assert_eq!(project["canUndo"], true, "{project}");
    // The app and the folder both read the file with the new name now.
    assert_eq!(datasmith(home.path(), &["run"]).0, 0);
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["decision"], Value::Null, "{after}");
    assert_ne!(after["runs"][0]["outcome"], "needsDecision", "{after}");
}

#[test]
fn a_person_chooses_when_the_folder_and_the_project_both_changed() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    let project = saved(&app, home.path());
    export(&app, home.path(), None);
    asked(home.path());
    assert_eq!(datasmith(home.path(), &["answer", "yes"]).0, 0);
    let table = project["tables"][0]["id"].clone();
    change(
        &app,
        &json!({ "type": "renameTable", "table": table, "name": "Sold" }),
    );
    let recipe = folder(home.path()).join("recipe.datasmith.json");
    let theirs = fs::read(&recipe).unwrap();

    let view = shown(&app);
    assert_eq!(view["state"], "both", "{view}");
    // Without a choice, nothing changes.
    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "both", "{view}");
    assert_eq!(view["problem"], Value::Null);
    assert_eq!(fs::read(&recipe).unwrap(), theirs);
    assert_eq!(view["taken"].as_array().unwrap().len(), 1);

    // The recipe of the folder stays: the new name of the table goes away, and undo brings it back.
    let view = export(&app, home.path(), Some("folder"));
    assert_eq!(view["state"], "current", "{view}");
    let now = call(&app, "project", json!({}));
    assert_ne!(now["tables"][0]["name"], "Sold", "{now}");
    assert_eq!(datasmith(home.path(), &["check"]).0, 0);
    call(&app, "undo", json!({}));
    let now = call(&app, "project", json!({}));
    assert_eq!(now["tables"][0]["name"], "Sold", "{now}");
    assert_eq!(shown(&app)["state"], "behind");

    // The folder gets an answer again, and this time the recipe of the app stays.
    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "current", "{view}");
    asked(home.path());
    assert_eq!(datasmith(home.path(), &["answer", "yes"]).0, 0);
    change(
        &app,
        &json!({ "type": "renameTable", "table": table, "name": "Paid" }),
    );
    assert_eq!(shown(&app)["state"], "both");
    let view = export(&app, home.path(), Some("app"));
    assert_eq!(view["state"], "current", "{view}");
    assert_eq!(view["taken"], json!([]));
    assert_eq!(view["question"], Value::Null);
    // The answer is gone with the recipe of the folder, so the folder asks again.
    assert_eq!(datasmith(home.path(), &["check"]).0, 2);
}

#[test]
fn an_export_says_in_a_sentence_why_it_did_not_work() {
    let home = tempfile::tempdir().unwrap();
    let missing = app(home.path()).with_runner(home.path().join("nothing"));
    saved(&missing, home.path());
    let view = export(&missing, home.path(), None);
    assert_eq!(view["state"], "none", "{view}");
    assert!(
        view["problem"].as_str().unwrap().contains("datasmith"),
        "{view}"
    );
    assert!(!folder(home.path()).exists());
    call(&missing, "close_project", json!({}));
    drop(missing);

    // A folder with files of the person is never taken.
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    fs::create_dir_all(folder(home.path())).unwrap();
    write(&folder(home.path()), "notes.txt", "mine");
    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "none", "{view}");
    assert!(view["problem"].is_string(), "{view}");
    assert!(!folder(home.path()).join("pipeline.json").exists());
    fs::remove_file(folder(home.path()).join("notes.txt")).unwrap();
    assert_eq!(export(&app, home.path(), None)["state"], "current");

    // The folder of one project is not the folder of another.
    call(&app, "close_project", json!({}));
    call(&app, "create_project", json!({ "name": "Other" }));
    let view = export(&app, home.path(), None);
    assert_eq!(view["state"], "none", "{view}");
    assert!(view["problem"].is_string(), "{view}");
}

/// Writes the file of a key the way a person does it, readable only by its owner.
fn write_key(file: &Path, text: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
    }
}

fn parts(home: &Path, command: &str) -> (u8, Value) {
    let (code, said) = datasmith(home, &[command, "--json"]);
    (code, serde_json::from_str(&said).unwrap())
}

#[test]
fn a_run_with_a_copy_changes_nothing_until_the_key_of_the_app_is_there() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    let file = clinic(&app, home.path());
    saving(&app);
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");
    add(&app, "One", "team");
    confirm(&app);
    let copy = save(&app);
    let copy = PathBuf::from(copy["copy"]["place"].as_str().unwrap());
    let view = export(&app, home.path(), None);
    let key_file = folder(home.path()).join(view["secrets"][0]["file"].as_str().unwrap());
    call(&app, "close_project", json!({}));
    drop(app);
    let keys = below(&home.path().join("data/keys"));
    let key = fs::read(&keys[0]).unwrap()[..32].to_vec();
    let key: String = key.iter().map(|byte| format!("{byte:02x}")).collect();

    // One more patient arrives.
    let database = home.path().join("clinic.sqlite");
    let more = "PT-0041,Planted41 Person,planted41@example.org,Porto,1991-06-14,120\n";
    let more = format!("{}{more}", fs::read_to_string(&file).unwrap());
    fs::write(&file, more).unwrap();
    let before = (fs::read(&database).unwrap(), fs::read(&copy).unwrap());
    let now = || (fs::read(&database).unwrap(), fs::read(&copy).unwrap());

    // Without the key of the copy, the database does not change either.
    let (code, said) = datasmith(home.path(), &["run"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains(".key"), "the sentence names the file: {said}");
    assert!(said.contains("No part started"), "{said}");
    assert!(now() == before);

    // The key of somebody else would give other tokens to the same people.
    write_key(&key_file, &"ab".repeat(32));
    let (code, said) = datasmith(home.path(), &["run"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("not the key"), "{said}");
    assert!(said.contains(".key"), "{said}");
    assert!(!said.contains("abab"), "{said}");
    assert!(now() == before);

    // With the key of the app, a check says what a run would do, and writes nothing.
    write_key(&key_file, &key);
    let (code, said) = parts(home.path(), "check");
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["parts"][0]["state"], "ready", "{said}");
    assert_eq!(said["parts"][1]["state"], "ready", "{said}");
    assert!(now() == before);

    let (code, said) = parts(home.path(), "run");
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["parts"][0]["state"], "saved", "{said}");
    assert_eq!(said["parts"][1]["state"], "saved", "{said}");
    assert_eq!(
        crate::number(&database, "SELECT count(*) FROM patients"),
        41
    );
    assert_eq!(crate::number(&copy, "SELECT count(*) FROM patients"), 41);

    // The same files again: the copy is not made a second time.
    let made = fs::read(&copy).unwrap();
    for command in ["check", "run"] {
        let (code, said) = parts(home.path(), command);
        assert_eq!(code, 0, "{said}");
        assert_eq!(said["parts"][0]["state"], "nothingNew", "{said}");
        assert_eq!(said["parts"][1]["state"], "nothingNew", "{said}");
    }
    assert!(fs::read(&copy).unwrap() == made);

    // A copy that somebody removed comes back.
    fs::remove_file(&copy).unwrap();
    let (code, said) = parts(home.path(), "run");
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["parts"][1]["state"], "saved", "{said}");
    assert_eq!(crate::number(&copy, "SELECT count(*) FROM patients"), 41);
}
