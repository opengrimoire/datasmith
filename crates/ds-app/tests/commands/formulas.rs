//! Columns that a formula calculates, through the commands.

use crate::steps::{accepted, heads, id, in_english, input, people, refused, texts, tried, view};
use crate::{balances, call, change, named, number, page, saving, settled, start};
use ds_app::{App, FormulaFault, FormulaNeed, Problem};
use serde_json::{Value, json};

fn formula(text: &str, name: &str) -> Value {
    json!({ "type": "formula", "text": text, "language": "en", "name": name })
}

fn all() -> Value {
    json!({ "type": "all" })
}

/// The last step of the table that calculates a column.
fn step(project: &Value) -> Value {
    let steps = project["tables"][0]["steps"].as_array().unwrap();
    let mut formulas = steps.iter().rev();
    let found = formulas.find(|step| step["action"]["type"] == "formula");
    found.unwrap().clone()
}

/// Opens a step to change it.
fn opened(app: &App, project: &Value, step: &Value, language: &str) -> Result<Value, Problem> {
    let table = &project["tables"][0]["id"];
    let place = json!({ "table": table, "step": step["id"], "language": language });
    app.call("step", place)
}

#[test]
fn a_calculated_column_is_seen_first_and_then_saved() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let to = formula("ROUND([Price] * 1.16, 2)", "With tax");
    let seen = tried(&app, &project, &Value::Null, &to);
    assert_eq!(
        texts(&app, &seen, &view(&seen, false), "With tax"),
        ["1.74", "2.9", "4.06", "5.22"]
    );
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 0, "setAside": 0 })
    );

    let done = accepted(&app, &seen);
    let column = named(&done["tables"][0]["columns"], "With tax");
    assert_eq!(column["kind"], json!({ "type": "decimal", "scale": 2 }));
    assert_eq!(done["questions"], 0, "{done}");
    let action = json!({ "type": "formula", "name": "With tax" });
    assert_eq!(step(&done)["action"], action);

    saving(&app);
    start(&app, false);
    let saved = saving(&app);
    let last = &saved["runs"][0];
    assert_eq!(last["outcome"], "saved", "{saved}");
    let place = home.path().join("people.sqlite");
    let sum = "SELECT count(*) FROM people WHERE with_tax IN ('1.74', '2.90')";
    assert_eq!(number(&place, sum), 2);
}

#[test]
fn a_row_without_a_result_is_counted_before_a_person_accepts() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let to = formula("10 / ([Price] - 2.5)", "Share");
    let seen = tried(&app, &project, &Value::Null, &to);
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 0, "setAside": 1 })
    );
    let shown = page(&app, &seen, &seen["tables"][0], &view(&seen, true));
    assert_eq!(shown["rows"].as_array().unwrap().len(), 1, "{shown}");
    assert_eq!(shown["rows"][0]["goes"], "setAside");

    let done = accepted(&app, &seen);
    let count = &done["tables"][0]["count"];
    balances(count);
    assert_eq!(count["setAside"], 1);
    let by = json!({ "type": "step", "step": step(&done)["id"] });
    let taken = json!({ "type": "taken", "by": by });
    let shown = page(&app, &done, &done["tables"][0], &taken);
    assert_eq!(shown["rows"].as_array().unwrap().len(), 1, "{shown}");
}

#[test]
fn a_mistake_has_its_place() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());

    // The interface counts an emoji as two letters.
    let wrong = |from, to, why| Problem::Formula { from, to, why };
    let text = "\"\u{1f600}\" & [Prize]";
    let expected = wrong(7, 14, FormulaFault::UnknownColumn);
    assert_eq!(refused(&app, &project, &formula(text, "Double")), expected);

    let text = "[Region] * 2";
    let Problem::Formula { from, to, why } = refused(&app, &project, &formula(text, "Double"))
    else {
        panic!("not a mistake of the formula");
    };
    assert_eq!((from, to), (0, 8));
    let needs = FormulaNeed::Number;
    assert!(matches!(why, FormulaFault::Type { needs: found, .. } if found == needs));
    let empty = refused(&app, &project, &formula(" ", "Double"));
    assert!(matches!(
        empty,
        Problem::Formula {
            why: FormulaFault::Empty,
            ..
        }
    ));

    let taken = formula("[Price] * 2", "city");
    assert_eq!(refused(&app, &project, &taken), Problem::NameTaken);
}

#[test]
fn a_formula_opens_in_the_words_of_the_interface() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let text = "IF([Price] > 3, \"high; or more\", LEFT([City], 2))";
    let seen = tried(&app, &project, &Value::Null, &formula(text, "Level"));
    let shown = texts(&app, &seen, &view(&seen, false), "Level");
    assert_eq!(shown, ["Li", "li", "high; or more", "high; or more"]);
    let done = accepted(&app, &seen);
    let step = step(&done);
    let english = opened(&app, &done, &step, "en").unwrap();
    assert_eq!(english, formula(text, "Level"));
    let spanish = opened(&app, &done, &step, "es").unwrap();
    assert!(
        spanish["text"].as_str().unwrap().starts_with("SI("),
        "{spanish}"
    );

    // The same formula in other words changes nothing.
    let seen = tried(&app, &done, &step["id"], &spanish);
    assert_eq!(texts(&app, &seen, &view(&seen, false), "Level"), shown);
    let again = accepted(&app, &seen);
    assert_eq!(opened(&app, &again, &step, "en").unwrap(), english);
    assert_eq!(id(&again, "Level"), id(&done, "Level"));
}

#[test]
fn a_changed_formula_can_use_a_column_that_had_no_type() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let seen = tried(&app, &project, &Value::Null, &formula("[Price] * 2", "New"));
    let done = accepted(&app, &seen);
    let first = step(&done);
    let copy = json!({ "type": "copy", "column": id(&done, "New"), "name": "Copy" });
    let done = accepted(&app, &tried(&app, &done, &Value::Null, &copy));

    let to = formula("[Person] & \": \" & [Price]", "New");
    let seen = tried(&app, &done, &first["id"], &to);
    let expected = [
        "Ana Ruiz: 1.5",
        "Luis Mora Paz: 2.5",
        "Eva Sanz: 3.5",
        "Olga: 4.5",
    ];
    let plain = |text: String| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown = texts(&app, &seen, &view(&seen, false), "New");
    let shown: Vec<String> = shown.into_iter().map(plain).collect();
    assert_eq!(shown, expected);
    let done = accepted(&app, &seen);
    assert_eq!(done["questions"], 0, "{done}");
    // The copy got its values from the changed column.
    let copied = texts(&app, &done, &all(), "Copy");
    assert!(copied[3].starts_with("Olga: 4.5"), "{copied:?}");
}

#[test]
fn a_formula_without_its_column_shows_which_one_is_missing() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let seen = tried(
        &app,
        &project,
        &Value::Null,
        &formula("[Price] * 2", "Double"),
    );
    let done = accepted(&app, &seen);
    let table = done["tables"][0]["id"].clone();
    // A person removes the column first, and then moves this step before the formula.
    let remove = json!({ "type": "remove", "columns": [id(&done, "Price")] });
    let done = accepted(&app, &tried(&app, &done, &Value::Null, &remove));
    let steps = done["tables"][0]["steps"].as_array().unwrap();
    let last = steps.last().unwrap()["id"].clone();
    let to = steps.len() - 2;
    change(
        &app,
        &json!({ "type": "moveStep", "table": table, "step": last, "to": to }),
    );
    let broken = settled(&app);
    let step = step(&broken);
    assert_ne!(step["broken"], Value::Null, "{broken}");
    let open = opened(&app, &broken, &step, "en").unwrap();
    assert_eq!(open["text"], "[Price] * 2");
    let again = app.call("try_step", input(&broken, &step["id"], &open));
    let fault = Problem::Formula {
        from: 0,
        to: 7,
        why: FormulaFault::UnknownColumn,
    };
    assert_eq!(again.unwrap_err(), fault);
}

#[test]
fn a_calculated_cell_cannot_be_repaired() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let seen = tried(
        &app,
        &project,
        &Value::Null,
        &formula("[Price] * 2", "Double"),
    );
    let done = accepted(&app, &seen);
    let table = &done["tables"][0];
    page(&app, &done, table, &all());
    let cell = json!({
        "revision": done["status"]["revision"], "table": table["id"], "view": all(),
        "row": 0, "column": id(&done, "Double"),
    });
    assert_eq!(app.call("cell", cell).unwrap_err(), Problem::MadeByStep);
    let known = heads(&app, &done, &all());
    assert!(known.iter().any(|(name, _)| name == "Double"));
    let place = json!({ "table": table["id"], "step": step(&done)["id"] });
    assert_eq!(
        call(&app, "step", in_english(&place)),
        formula("[Price] * 2", "Double")
    );
}
