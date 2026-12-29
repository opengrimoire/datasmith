//! The local API of a pipeline folder, as the app shows it and gives tokens for it.

use crate::call;
use crate::pipeline::{app_with_program, datasmith, export, folder, saved};
use serde_json::{Value, json};
use std::fs;

#[test]
fn a_project_without_a_folder_has_no_api_and_no_token() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    let view = call(&app, "local_api", json!({ "language": "en" }));
    assert_eq!(view["address"], Value::Null, "{view}");
    assert_eq!(view["tokens"], 0);
    let input = json!({ "right": "read", "language": "en" });
    assert!(app.call("new_api_token", input).is_err());
}

#[test]
fn a_token_of_the_app_is_shown_one_time_and_the_folder_keeps_only_its_mark() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    export(&app, home.path(), None);

    let before = call(&app, "local_api", json!({ "language": "en" }));
    assert_eq!(before["address"], "http://127.0.0.1:8737", "{before}");
    assert_eq!(before["serves"], json!({ "type": "original" }));
    assert_eq!(before["tokens"], 0);
    assert_eq!(before["token"], Value::Null);
    assert_eq!(before["problem"], Value::Null);

    let made = call(
        &app,
        "new_api_token",
        json!({ "right": "read", "language": "en" }),
    );
    let token = made["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with("ds_"), "{made}");
    assert_eq!(made["tokens"], 1);
    // No file of the folder has the token, and the app does not give it a second time.
    let kept = fs::read_to_string(folder(home.path()).join("state").join("tokens.json")).unwrap();
    assert!(!kept.contains(&token));
    let again = call(&app, "local_api", json!({ "language": "en" }));
    assert_eq!(again["token"], Value::Null, "{again}");
    assert_eq!(again["tokens"], 1);

    // The terminal sees the same tokens, and removes them for the app also.
    let (code, said) = datasmith(home.path(), &["token", "remove"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        call(&app, "local_api", json!({ "language": "en" }))["tokens"],
        0
    );

    call(
        &app,
        "new_api_token",
        json!({ "right": "run", "language": "en" }),
    );
    let removed = call(&app, "remove_api_tokens", json!({ "language": "en" }));
    assert_eq!(removed["tokens"], 0, "{removed}");
    assert_eq!(removed["problem"], Value::Null);
}

#[test]
fn the_settings_of_the_folder_say_the_address_and_a_mistake_in_them_is_a_sentence() {
    let home = tempfile::tempdir().unwrap();
    let app = app_with_program(home.path());
    saved(&app, home.path());
    export(&app, home.path(), None);
    let settings = folder(home.path()).join("settings.toml");
    let text = fs::read_to_string(&settings).unwrap();

    fs::write(
        &settings,
        format!("{text}\n[api]\nport = 9001\nserves = \"a copy that is not there\"\n"),
    )
    .unwrap();
    let view = call(&app, "local_api", json!({ "language": "en" }));
    assert_eq!(view["address"], "http://127.0.0.1:9001", "{view}");
    assert_eq!(view["serves"], Value::Null);
    let problem = view["problem"].as_str().unwrap();
    assert!(
        !problem.is_empty() && !problem.contains("a copy that is not there"),
        "{problem}"
    );

    fs::write(&settings, format!("{text}\n[api]\nprot = 9001\n")).unwrap();
    let view = call(&app, "local_api", json!({ "language": "en" }));
    assert_eq!(view["address"], Value::Null, "{view}");
    assert!(view["problem"].is_string());
}
