//! The optional help of a language model, through the commands.

use crate::shape::listed;
use crate::steps::{accepted, id, people, tried};
use crate::{add_all, app, call, files_with, settled, write};
use ds_app::{App, HelperProblem, Problem};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread::{self, JoinHandle};

/// The values of the cells. The fourth, the fifth and the sixth name of a column are values too, as in a file that
/// lost its header.
const CELLS: [[&str; 7]; 6] = [
    [
        "Zulema Quiroga",
        "QUIZ850312MDFRLL07",
        "1985-03-12",
        "Tlaquepaque",
        "zulema.quiroga@example.org",
        "5598765432",
        "alergia penicilina",
    ],
    [
        "Wenceslao Ibarra",
        "IBAW790621HJCRRN03",
        "1979-06-21",
        "Tlaquepaque",
        "wenceslao@example.org",
        "3312345678",
        "diabetes gestacional",
    ],
    [
        "Ximena Olvera",
        "OLVX910130MNLLRM09",
        "1991-01-30",
        "Zapopan",
        "ximena.olvera@example.org",
        "8187654321",
        "hipertensa",
    ],
    [
        "Yahir Betancourt",
        "BETY880817HDFTNH01",
        "1988-08-17",
        "Zapopan",
        "yahir.b@example.org",
        "5544332211",
        "fractura tibia",
    ],
    [
        "Vianey Carrasco",
        "CARV930405MDFRRN02",
        "1993-04-05",
        "Tonalá",
        "vianey@example.org",
        "3398761234",
        "asma",
    ],
    [
        "Ulises Zavala",
        "ZAVU750923HJCVLL08",
        "1975-09-23",
        "Tonalá",
        "uzavala@example.org",
        "3344556677",
        "ninguna",
    ],
];

const HEADER: [&str; 7] = [
    "Paciente",
    "Clave",
    "Nacimiento",
    "Tlaquepaque",
    "ulises.zavala@example.org",
    "5511223344",
    "Nota",
];

/// A project with one table about people. Three of its columns have a value as their name.
fn patients(home: &Path) -> (App, Value) {
    let app = app(home);
    let mut text = HEADER.join(";");
    for row in CELLS {
        text.push('\n');
        text.push_str(&row.join(";"));
    }
    let file = write(home, "patients.csv", &text);
    call(&app, "create_project", json!({ "name": "Patients" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    // The app sees that the first row looks like the other rows and asks. The person says that it is the header.
    let draft = settled(&app)["drafts"][0]["id"].clone();
    let start = json!({ "type": "start", "sheet": null, "start": { "row": 1, "headerRows": 1 } });
    call(
        &app,
        "change_draft",
        json!({ "draft": draft, "change": start }),
    );
    let project = add_all(&app);
    (app, project)
}

fn sent(app: &App, project: &Value, words: &str, names: bool) -> Value {
    let input = json!({ "table": project["tables"][0]["id"], "words": words, "names": names });
    listed(app, "helper_text", &input)
}

/// Every planted value, and every long word of one.
fn planted() -> Vec<String> {
    let cells = CELLS.iter().flatten().chain(&HEADER[3..6]).copied();
    let words = cells.clone().flat_map(|cell| cell.split([' ', '@', '.']));
    let words = words.filter(|word| word.len() >= 5 && *word != "example");
    cells.chain(words).map(str::to_lowercase).collect()
}

#[test]
fn the_text_for_a_model_has_no_value_also_when_a_header_is_one() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = patients(home.path());
    let names: Vec<&str> = project["tables"][0]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    // The app took the first row as the header, so the names of three columns are values.
    assert_eq!(names, HEADER);

    let found = sent(&app, &project, "Quita la nota", true);
    let text = found["text"].as_str().unwrap();
    let lower = text.to_lowercase();
    for value in planted() {
        assert!(!lower.contains(&value), "a planted value is in the text");
    }
    assert_eq!(found["hidden"], 3);
    // What a model needs is there: names that are not values, types, counts and shapes.
    assert!(text.contains("\"Paciente\""), "{text}");
    assert!(text.contains("\"Nota\""));
    assert!(text.contains("6 rows, 0 empty, 6 different values"));
    // A shape that few cells have is about some people, and not about the column.
    assert!(!text.contains("Aaaaa"), "{text}");
    assert!(text.contains("`AAAA000000AAAAAA00` (100%)"));
    assert!(text.contains("\"Nacimiento\": date;"));
    assert!(text.ends_with("Request of the person:\nQuita la nota\n"));

    // A person can keep all names on the computer.
    let found = sent(&app, &project, "Quita la nota", false);
    let text = found["text"].as_str().unwrap();
    assert!(!text.contains("Paciente") && !text.contains("\"Nota\""));
    for value in planted() {
        assert!(!text.to_lowercase().contains(&value));
    }
}

#[test]
fn a_request_that_is_too_long_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = patients(home.path());
    let input =
        json!({ "table": project["tables"][0]["id"], "words": "a".repeat(2_001), "names": true });
    assert!(app.call("helper_text", input).is_err());
}

/// Reads an answer about the table of people.
fn read(app: &App, project: &Value, words: &str, answer: &str) -> Value {
    let input = json!({
        "revision": project["status"]["revision"], "table": project["tables"][0]["id"],
        "words": words, "answer": answer,
    });
    call(app, "read_helper_answer", input)
}

/// Makes a proposed step ready for the table as it is now, as the screen does when a person opens it.
pub(crate) fn opened(app: &App, project: &Value, words: &str, step: &Value) -> Value {
    let input = json!({
        "revision": project["status"]["revision"], "table": project["tables"][0]["id"],
        "words": words, "text": step["text"],
    });
    call(app, "helper_step", input)
}

#[test]
fn a_step_after_one_that_was_not_accepted_never_opens_on_another_column() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let (person, city) = (id(&project, "Person"), id(&project, "City"));
    let answer = json!({ "steps": [
        { "type": "copy", "column": person, "name": "First" },
        { "type": "copy", "column": city, "name": "Second" },
        { "type": "remove", "columns": ["new:First"] },
    ] })
    .to_string();
    let words = "Copy two columns and remove the first copy";
    let found = read(&app, &project, words, &answer);
    assert_eq!(found["refused"], Value::Null, "{found}");
    let steps = found["steps"].as_array().unwrap();

    // The person does not accept the first step. The second one gets the id that the first one had in the answer.
    let second = opened(&app, &project, words, &steps[1]);
    let project = accepted(&app, &tried(&app, &project, &Value::Null, &second["step"]));
    let third = opened(&app, &project, words, &steps[2]);
    assert_eq!(
        (&third["step"], &third["refused"]),
        (&Value::Null, &json!("doesNotFit"))
    );

    // A step that a screen changed is checked again, as an answer is.
    let other =
        json!({ "text": json!({ "type": "formula", "name": "X", "formula": "1" }).to_string() });
    assert_ne!(
        opened(&app, &project, words, &other)["refused"],
        Value::Null
    );
    let other = json!({ "text": "DROP TABLE people" });
    assert_eq!(opened(&app, &project, words, &other)["refused"], "notJson");
}

#[test]
fn a_name_that_a_step_made_from_a_value_is_not_sent() {
    const NAMES: [&str; 14] = [
        "Alba", "Bruno", "Carla", "Dario", "Elena", "Fabio", "Gema", "Hugo", "Ines", "Joel",
        "Karen", "Leonor", "Marta", "Noelia",
    ];
    let home = tempfile::tempdir().unwrap();
    let rows = |name: &&str| format!("S-1;{name};10\nS-2;{name};20\n");
    let text = format!(
        "Shop;Patient;Amount\n{}",
        NAMES.iter().map(rows).collect::<String>()
    );
    let app = app(home.path());
    let file = write(home.path(), "visits.csv", &text);
    call(&app, "create_project", json!({ "name": "Visits" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let to: Vec<Value> = NAMES
        .iter()
        .map(|name| json!({ "text": name, "name": name }))
        .collect();
    let pivot = json!({
        "type": "pivot", "columns": [id(&project, "Shop")], "label": id(&project, "Patient"),
        "value": id(&project, "Amount"), "to": to, "several": null,
    });
    let project = accepted(&app, &tried(&app, &project, &Value::Null, &pivot));

    // The app only knows the most common values of a column, and the column of the names is gone.
    let found = sent(&app, &project, "Tidy this table", true);
    let text = found["text"].as_str().unwrap();
    assert!(text.contains("\"Shop\""), "{text}");
    for name in NAMES {
        assert!(!text.contains(name), "{name} is in the text");
    }
    assert_eq!(found["hidden"], NAMES.len());
}

#[test]
fn an_answer_becomes_proposed_steps_and_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let (person, city, region) = (
        id(&project, "Person"),
        id(&project, "City"),
        id(&project, "Region"),
    );
    // A model writes sentences and a fence around its answer. A later step uses a column of an earlier one.
    let answer = format!(
        "Here are the steps:\n```json\n{}\n```\nI hope this helps.",
        json!({ "steps": [
            { "type": "clean", "columns": [person], "spaces": true, "accents": false, "case": null },
            { "type": "cut", "column": person, "at": "space", "from": "start", "names": ["Nombre", "Apellido"] },
            { "type": "join", "columns": ["new:Nombre", city], "between": "comma", "name": "Lugar" },
            { "type": "filter", "keep": false, "any": false, "conditions": [
                { "type": "oneOf", "column": region, "values": ["South"] },
            ] },
        ] })
    );
    let words = "Limpia los nombres, sepáralos, únelos con la ciudad y quita la región south";
    let found = read(&app, &project, words, &answer);
    assert_eq!(found["refused"], Value::Null, "{found}");
    let steps = found["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 4);
    // The column of the earlier step has no id until the person accepts that step.
    assert_eq!(steps[2]["seen"]["type"], "join");
    assert!(steps[2]["text"].as_str().unwrap().contains("new:Nombre"));

    // Nothing is a decision, and nothing is tried.
    let after = settled(&app);
    assert_eq!(after["status"]["revision"], project["status"]["revision"]);
    assert_eq!(after["tables"][0]["steps"], project["tables"][0]["steps"]);
    assert_eq!(after["trial"], Value::Null);

    // A person looks at each step as at one of their own, and accepts it or not.
    let mut project = after;
    for step in steps {
        let ready = opened(&app, &project, words, step);
        assert_eq!(ready["refused"], Value::Null, "{ready}");
        let seen = tried(&app, &project, &Value::Null, &ready["step"]);
        project = accepted(&app, &seen);
    }
    let names: Vec<&str> = project["tables"][0]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"Apellido") && names.contains(&"Lugar"),
        "{names:?}"
    );
}

#[test]
fn an_answer_that_is_more_than_known_steps_is_refused_with_its_reason() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let (person, city) = (id(&project, "Person"), id(&project, "City"));
    let good = json!({ "type": "remove", "columns": [city] });
    let words = "Quita la ciudad y deja solo Lima";
    let refused = |steps: Value, why: &str, step: Value| {
        let answer = json!({ "steps": steps }).to_string();
        let found = read(&app, &project, words, &answer);
        assert_eq!(
            (&found["refused"], &found["step"], &found["steps"]),
            (&json!(why), &step, &json!([])),
            "{answer}"
        );
    };
    // A kind that does not exist, also after a good step.
    refused(
        json!([good, { "type": "sql", "text": "DROP TABLE people" }]),
        "unknownStep",
        json!(2),
    );
    refused(
        json!([{ "type": "script", "path": "/bin/sh" }]),
        "unknownStep",
        json!(1),
    );
    // A field that the kind does not have.
    refused(
        json!([{ "type": "remove", "columns": [city], "sql": "DELETE FROM people" }]),
        "unknownStep",
        json!(1),
    );
    refused(
        json!([{ "type": "copy", "column": city, "name": "Copia", "file": "/etc/passwd" }]),
        "unknownStep",
        json!(1),
    );
    // A kind that needs values or other tables, or that has its own language.
    let formula =
        json!({ "type": "formula", "text": "1; DROP TABLE people", "language": "en", "name": "x" });
    refused(json!([formula]), "notAllowed", json!(1));
    // A name with a path or with a piece of a query.
    let named = |name: &str| json!([{ "type": "copy", "column": city, "name": name }]);
    refused(named("../../etc/passwd"), "badName", json!(1));
    refused(named("C:\\Users\\x"), "badName", json!(1));
    refused(named("x\"; DROP TABLE people; --"), "badName", json!(1));
    refused(named(""), "badName", json!(1));
    // A value that the person did not write: a model never saw one.
    let only = |value: &str| {
        let condition = json!({ "type": "oneOf", "column": city, "values": [value] });
        json!([{ "type": "filter", "keep": true, "any": false, "conditions": [condition] }])
    };
    refused(only("Cusco"), "badValue", json!(1));
    refused(only("' OR 1=1 --"), "badValue", json!(1));
    // A column that the table does not have, with an id or with a path.
    refused(
        json!([{ "type": "remove", "columns": ["c999"] }]),
        "doesNotFit",
        json!(1),
    );
    refused(
        json!([{ "type": "remove", "columns": ["/etc/passwd"] }]),
        "unknownStep",
        json!(1),
    );
    refused(
        json!([{ "type": "remove", "columns": ["new:Nothing"] }]),
        "doesNotFit",
        json!(1),
    );
    refused(
        json!([good, { "type": "copy", "column": city, "name": "Copia" }]),
        "doesNotFit",
        json!(2),
    );
    // Too many steps.
    let many: Vec<Value> = (0..9)
        .map(|_| json!({ "type": "fill", "columns": [person] }))
        .collect();
    refused(json!(many), "tooMany", Value::Null);

    // Something else than a list of steps.
    let read = |answer: &str| read(&app, &project, words, answer);
    assert_eq!(read("I cannot help with that.")["refused"], "notJson");
    assert_eq!(read("{ steps: [ }")["refused"], "notJson");
    assert_eq!(
        read(r#"{"steps": [], "run": "rm -rf /"}"#)["refused"],
        "notSteps"
    );
    assert_eq!(
        read(r#"{"steps": "DROP TABLE people"}"#)["refused"],
        "notSteps"
    );
    // A value that the person wrote is fine, and no step is fine too.
    assert_eq!(
        read(&json!({ "steps": only("lima") }).to_string())["refused"],
        Value::Null
    );
    assert_eq!(
        read(r#"{"steps": []}"#),
        json!({ "steps": [], "refused": null, "step": null })
    );

    let after = settled(&app);
    assert_eq!(after["status"]["revision"], project["status"]["revision"]);
    assert_eq!(after["tables"][0]["steps"], project["tables"][0]["steps"]);
}

/// A server on this computer that answers one request in the chat form with this text of a model, and gives back
/// what it received.
fn model(says: &str) -> (String, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": says } }] });
    let body = body.to_string();
    let received = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut all = Vec::new();
        let mut piece = [0_u8; 4096];
        loop {
            let count = stream.read(&mut piece).unwrap();
            if count == 0 {
                break;
            }
            all.extend_from_slice(&piece[..count]);
            let text = String::from_utf8_lossy(&all).to_lowercase();
            let Some(end) = text.find("\r\n\r\n") else {
                continue;
            };
            let length = text.split("content-length: ").nth(1);
            let length = length.and_then(|rest| rest.split("\r\n").next());
            let length: usize = length.map_or(0, |digits| digits.parse().unwrap());
            if all.len() >= end + 4 + length {
                break;
            }
        }
        let answer = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(answer.as_bytes()).unwrap();
        String::from_utf8(all).unwrap()
    });
    (address, received)
}

fn helper(why: HelperProblem) -> Problem {
    Problem::Helper { why }
}

#[test]
fn without_a_decision_no_way_to_a_model_is_chosen() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = patients(home.path());
    let way = call(&app, "helper_way", json!({}));
    assert_eq!(way["way"], json!({ "type": "off" }));
    assert_eq!(way["hasKey"], false);
    let text = sent(&app, &project, "Quita la nota", true);
    let ask = |app: &App| {
        app.call(
            "ask_helper",
            json!({
                "revision": project["status"]["revision"], "table": project["tables"][0]["id"],
                "words": "Quita la nota", "names": true, "shown": text["text"],
            }),
        )
    };
    assert_eq!(ask(&app).unwrap_err(), helper(HelperProblem::Off));
    // Copy and paste sends nothing either, and has no key.
    call(&app, "set_helper_way", json!({ "type": "paste" }));
    assert_eq!(ask(&app).unwrap_err(), helper(HelperProblem::Off));
    let key = app.call("set_helper_key", json!({ "key": "planted-key" }));
    assert_eq!(key.unwrap_err(), helper(HelperProblem::Off));
    // A file that is not a way is no decision.
    std::fs::write(
        home.path().join("data/helper.json"),
        "{\"type\":\"everything\"}",
    )
    .unwrap();
    assert_eq!(
        call(&app, "helper_way", json!({}))["way"],
        json!({ "type": "off" })
    );
}

#[test]
fn a_key_belongs_to_one_address_and_an_address_must_be_safe() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let service = |address: &str| json!({ "type": "service", "form": "openAi", "address": address, "model": " some-model " });
    let way = call(
        &app,
        "set_helper_way",
        service(" https://api.example.org/v1/ "),
    );
    assert_eq!(way["way"]["address"], "https://api.example.org/v1/");
    assert_eq!(way["way"]["model"], "some-model");
    assert_eq!(way["hasKey"], false);
    let way = call(
        &app,
        "set_helper_key",
        json!({ "key": " planted-key-of-a-service " }),
    );
    assert_eq!(way["hasKey"], true);
    // The same address, written in another way.
    let way = call(
        &app,
        "set_helper_way",
        service("https://API.example.org/v1"),
    );
    assert_eq!(way["hasKey"], true);
    // The key is in one file that only this person can open, and not in the way.
    let found = files_with(home.path(), "planted-key-of-a-service");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        home.path().join("data/secrets").join(&found[0]).is_file(),
        "{found:?}"
    );
    // Another address never gets it.
    for other in [
        "https://api.example.com/v1",
        "https://api.example.org/v2",
        "https://api.example.org:8443/v1",
    ] {
        assert_eq!(
            call(&app, "set_helper_way", service(other))["hasKey"],
            false,
            "{other}"
        );
    }
    call(
        &app,
        "set_helper_way",
        service("https://api.example.org/v1"),
    );
    let way = call(&app, "set_helper_key", json!({ "key": null }));
    assert_eq!(way["hasKey"], false);
    assert!(files_with(home.path(), "planted-key-of-a-service").is_empty());

    let refused = |way: Value| app.call("set_helper_way", way).unwrap_err();
    assert_eq!(
        refused(service("http://api.example.org/v1")),
        helper(HelperProblem::Address)
    );
    assert_eq!(
        refused(service("https://user:word@api.example.org/v1")),
        helper(HelperProblem::Address)
    );
    assert_eq!(
        refused(service("api.example.org")),
        helper(HelperProblem::Address)
    );
    let local =
        |address: &str, model: &str| json!({ "type": "local", "address": address, "model": model });
    assert_eq!(
        refused(local("https://api.example.org/v1", "m")),
        helper(HelperProblem::NotLocal)
    );
    assert_eq!(
        refused(local("http://192.168.1.20:11434/v1", "m")),
        helper(HelperProblem::NotLocal)
    );
    assert_eq!(
        refused(local("http://localhost:11434/v1", " ")),
        helper(HelperProblem::Model)
    );
    // A refused way changes nothing.
    assert_eq!(
        call(&app, "helper_way", json!({}))["way"]["address"],
        "https://api.example.org/v1"
    );
    call(
        &app,
        "set_helper_way",
        local("http://localhost:11434/v1", "m"),
    );
}

#[test]
fn a_request_sends_only_the_text_that_the_person_saw_and_only_proposes_steps() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = patients(home.path());
    let note = id(&project, "Nota");
    let says = json!({ "steps": [{ "type": "remove", "columns": [note] }] }).to_string();
    let words = "Quita la nota";
    let text = sent(&app, &project, words, true);
    let ask = |shown: &Value| {
        app.call(
            "ask_helper",
            json!({
                "revision": project["status"]["revision"], "table": project["tables"][0]["id"],
                "words": words, "names": true, "shown": shown,
            }),
        )
    };

    // A server on this computer gets no key.
    let (address, received) = model(&says);
    call(
        &app,
        "set_helper_way",
        json!({ "type": "local", "address": address, "model": "small" }),
    );
    let found = ask(&text["text"]).unwrap();
    assert_eq!(found["refused"], Value::Null, "{found}");
    assert_eq!(
        found["steps"][0]["seen"],
        json!({ "type": "remove", "columns": [note] })
    );
    let received = received.join().unwrap();
    assert!(
        received.starts_with("POST /v1/chat/completions "),
        "{received}"
    );
    assert!(!received.to_lowercase().contains("authorization"));
    let body: Value = serde_json::from_str(received.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    let wanted =
        json!({ "model": "small", "messages": [{ "role": "user", "content": text["text"] }] });
    assert_eq!(body, wanted);
    for value in planted() {
        assert!(!received.contains(&value), "{value}");
    }
    // Nothing is a decision.
    let after = settled(&app);
    assert_eq!(after["status"]["revision"], project["status"]["revision"]);
    assert_eq!(after["trial"], Value::Null);

    // A service gets its key, and only the text that the person read can leave.
    let (address, received) = model(&says);
    let service =
        json!({ "type": "service", "form": "openAi", "address": address, "model": "small" });
    call(&app, "set_helper_way", service);
    call(&app, "set_helper_key", json!({ "key": "planted-key" }));
    let other = json!(format!("{} and more", text["text"].as_str().unwrap()));
    assert_eq!(ask(&other).unwrap_err(), Problem::Stale);
    let found = ask(&text["text"]).unwrap();
    assert_eq!(found["steps"].as_array().unwrap().len(), 1);
    let received = received.join().unwrap().to_lowercase();
    assert!(received.contains("authorization: bearer planted-key\r\n"));

    // An answer that is more than steps is refused as a pasted one is.
    let (address, received) =
        model("DROP TABLE patients; {\"steps\":[{\"type\":\"sql\",\"text\":\"DROP\"}]}");
    call(
        &app,
        "set_helper_way",
        json!({ "type": "local", "address": address, "model": "small" }),
    );
    let found = ask(&text["text"]).unwrap();
    assert_eq!(found["refused"], "unknownStep", "{found}");
    assert_eq!(found["steps"], json!([]));
    received.join().unwrap();

    // Nothing listens: the reason has no text of anybody.
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", free.local_addr().unwrap());
    drop(free);
    call(
        &app,
        "set_helper_way",
        json!({ "type": "local", "address": address, "model": "small" }),
    );
    assert_eq!(
        ask(&text["text"]).unwrap_err(),
        helper(HelperProblem::Unreachable)
    );
}

#[cfg(unix)]
#[test]
fn a_program_of_the_person_gets_the_same_text_and_only_proposes_steps() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    let (app, project) = patients(home.path());
    let note = id(&project, "Nota");
    let says = json!({ "steps": [{ "type": "remove", "columns": [note] }] }).to_string();
    let part = json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": {
        "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": says },
    } } });
    // An agent that keeps what it gets and answers with one step.
    let programs = tempfile::tempdir().unwrap();
    let agent = programs.path().join("agent");
    let lines = [
        "#!/bin/sh".to_owned(),
        "env > \"$0.variables\"".to_owned(),
        "read -r line".to_owned(),
        r#"printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'"#.to_owned(),
        "read -r line".to_owned(),
        r#"printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"one"}}'"#.to_owned(),
        "read -r line".to_owned(),
        "printf '%s\\n' \"$line\" > \"$0.prompt\"".to_owned(),
        format!("printf '%s\\n' '{part}'"),
        r#"printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}'"#.to_owned(),
    ];
    std::fs::write(&agent, lines.join("\n") + "\n").unwrap();
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();

    let words = "Quita la nota";
    let text = sent(&app, &project, words, true);
    let ask = || {
        app.call(
            "ask_helper",
            json!({
                "revision": project["status"]["revision"], "table": project["tables"][0]["id"],
                "words": words, "names": true, "shown": text["text"],
            }),
        )
    };
    let program = |command: &str| json!({ "type": "program", "agent": "other", "command": command, "arguments": ["acp"], "model": "" });
    let way = call(&app, "set_helper_way", program(agent.to_str().unwrap()));
    assert_eq!(way["missing"], Value::Null);
    assert_eq!(way["hasKey"], false);
    let found = ask().unwrap();
    assert_eq!(found["refused"], Value::Null, "{found}");
    assert_eq!(
        found["steps"][0]["seen"],
        json!({ "type": "remove", "columns": [note] })
    );
    let prompt = std::fs::read_to_string(programs.path().join("agent.prompt")).unwrap();
    let prompt: Value = serde_json::from_str(&prompt).unwrap();
    assert_eq!(prompt["params"]["prompt"][0]["text"], text["text"]);
    for value in planted() {
        assert!(!prompt.to_string().contains(&value), "{value}");
    }
    // The program gets the variables of a short list, and the working data of the app is not in them.
    let variables = std::fs::read_to_string(programs.path().join("agent.variables")).unwrap();
    assert!(!variables.contains(home.path().to_str().unwrap()));
    // Nothing is a decision.
    let after = settled(&app);
    assert_eq!(after["status"]["revision"], project["status"]["revision"]);

    // A program that this computer does not have is said in the settings, and a request starts nothing.
    let way = call(
        &app,
        "set_helper_way",
        program("no-such-program-of-datasmith"),
    );
    assert_eq!(way["missing"], "noProgram");
    assert_eq!(ask().unwrap_err(), helper(HelperProblem::NoProgram));
    // A command with a folder that does not start at the root is refused.
    let refused = app
        .call("set_helper_way", program("bin/agent"))
        .unwrap_err();
    assert_eq!(refused, helper(HelperProblem::Command));
    // A known program has no arguments of the person.
    let known = json!({ "type": "program", "agent": "claude", "command": "", "arguments": ["--tools", "all"], "model": " some-model " });
    let way = call(&app, "set_helper_way", known);
    assert_eq!(
        way["way"],
        json!({ "type": "program", "agent": "claude", "command": "", "arguments": [], "model": "some-model" })
    );
}
