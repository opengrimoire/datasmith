//! Rules, and what happens with a row for which one of them does not hold.

use crate::lookup::{CITIES, there, with_cities};
use crate::shape::listed;
use crate::steps::{accepted, ends, heads, id, people, refused, texts, tried, view};
use crate::{balances, call, change, named, saving, settled, start};
use ds_app::Problem;
use serde_json::{Value, json};

fn rule(rule: &Value, otherwise: &str) -> Value {
    json!({ "type": "rule", "rule": rule, "otherwise": otherwise })
}

/// The step of the first table that is a rule.
fn rule_of(project: &Value) -> &Value {
    let mut steps = project["tables"][0]["steps"].as_array().unwrap().iter();
    steps.find(|step| step["action"]["type"] == "rule").unwrap()
}

#[test]
fn a_rule_shows_the_rows_that_fail_before_it_is_a_decision() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let price = id(&project, "Price");
    let range = json!({ "type": "range", "column": price, "least": "2", "most": "4.00" });
    let to = rule(&range, "setAside");
    let seen = tried(&app, &project, &Value::Null, &to);
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 0, "setAside": 2 })
    );
    assert_eq!(seen["trial"]["changed"], Value::Null);
    let aside = json!("setAside");
    assert_eq!(
        ends(&app, &seen),
        [aside.clone(), Value::Null, Value::Null, aside]
    );
    assert_eq!(
        texts(&app, &seen, &view(&seen, true), "Price"),
        ["1.5", "4.5"]
    );

    let project = accepted(&app, &seen);
    let count = &project["tables"][0]["count"];
    balances(count);
    assert_eq!(
        (&count["saved"], &count["setAside"]),
        (&json!(2), &json!(2))
    );
    let step = rule_of(&project);
    let limits = json!({ "type": "range", "column": price, "least": "2", "most": "4" });
    let action = json!({ "type": "rule", "what": "range", "rule": limits, "from": null, "otherwise": "setAside" });
    assert_eq!((&step["action"], &step["took"]), (&action, &json!(2)));
    let place =
        json!({ "table": project["tables"][0]["id"], "step": step["id"], "language": "en" });
    assert_eq!(call(&app, "step", place), rule(&limits, "setAside"));

    // The same rule makes the values empty, and then no row goes.
    let seen = tried(&app, &project, &step["id"], &rule(&range, "empty"));
    assert_eq!(seen["trial"]["gone"], Value::Null);
    assert_eq!(
        seen["trial"]["changed"],
        json!([{ "column": price, "cells": 2 }])
    );
    let project = accepted(&app, &seen);
    let all = json!({ "type": "all" });
    assert_eq!(
        texts(&app, &project, &all, "Price"),
        ["-", "2.5", "3.5", "-"]
    );
    assert_eq!(project["tables"][0]["count"]["saved"], 4);
}

#[test]
fn a_run_stops_at_a_rule_and_nothing_is_saved() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let unique = json!({ "type": "unique", "columns": [id(&project, "City")] });
    let seen = tried(&app, &project, &Value::Null, &rule(&unique, "stop"));
    assert_eq!(
        seen["trial"]["gone"],
        json!({ "removed": 0, "setAside": 2 })
    );
    let project = accepted(&app, &seen);
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    let (table, step) = (&project["tables"][0]["id"], &rule_of(&project)["id"]);
    assert_eq!(
        after["decision"],
        json!({ "type": "rule", "table": table, "step": step, "rows": 2 })
    );
    let run = &after["runs"][0];
    assert_eq!(
        (&run["outcome"], &run["cause"]),
        (&json!("needsDecision"), &json!("rule"))
    );
    assert!(!home.path().join("people.sqlite").exists());

    // Without the rule the same project saves.
    change(
        &app,
        &json!({ "type": "setOff", "table": table, "step": step, "off": true }),
    );
    settled(&app);
    saving(&app);
    start(&app, false);
    assert_eq!(saving(&app)["runs"][0]["outcome"], "saved");
}

#[test]
fn a_rule_about_text_starts_from_the_texts_of_the_column() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let place = |step: &Value| json!({ "table": project["tables"][0]["id"], "step": step, "column": id(&project, "City") });
    let found = listed(&app, "shapes", &place(&Value::Null));
    let shapes = json!([
        { "shape": "Aaaaa", "example": "Cusco", "cells": 2 },
        { "shape": "Aaaa", "example": "Lima", "cells": 1 },
        { "shape": "aaaa", "example": "lima", "cells": 1 },
    ]);
    assert_eq!(
        found,
        json!({ "ready": true, "shapes": shapes, "more": false })
    );

    // An example is as good as its shape, and one of them is enough.
    let like = |shapes: &Value| json!({ "type": "like", "column": id(&project, "City"), "shapes": shapes });
    let to = rule(&like(&json!(["Rome", "Paris", "Aaaaa"])), "setAside");
    let seen = tried(&app, &project, &Value::Null, &to);
    assert_eq!(texts(&app, &seen, &view(&seen, true), "City"), ["lima"]);
    let project = accepted(&app, &seen);
    let step = rule_of(&project);
    assert_eq!(step["action"]["rule"], like(&json!(["Aaaa", "Aaaaa"])));
    // The values are those before the rule, so a person can open it again.
    let again = listed(&app, "shapes", &place(&step["id"]));
    assert_eq!(again["shapes"], shapes);
    assert_eq!(heads(&app, &project, &json!({ "type": "all" })).len(), 5);
}

#[test]
fn a_value_must_be_in_another_table() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = with_cities(home.path(), CITIES);
    let cities = &project["tables"][1];
    let exists = json!({
        "type": "exists", "column": id(&project, "City"), "table": cities["id"], "there": there(&project, "Town"),
    });
    let seen = tried(&app, &project, &Value::Null, &rule(&exists, "setAside"));
    assert_eq!(seen["trial"]["gone"]["setAside"], 3);
    let project = accepted(&app, &seen);
    let people = &project["tables"][0];
    assert_eq!(people["reads"], json!([cities["id"]]));
    assert_eq!(rule_of(&project)["action"]["from"], "cities");

    // A city that the other table sets aside is not there.
    let table = &project["tables"][1];
    let founded = named(&table["columns"], "Founded");
    let late = json!({ "type": "range", "column": founded["id"], "least": "1536", "most": null });
    call(
        &app,
        "try_step",
        json!({
            "revision": project["status"]["revision"], "table": table["id"], "step": null, "to": rule(&late, "setAside"),
        }),
    );
    let project = accepted(&app, &settled(&app));
    let count = &project["tables"][0]["count"];
    balances(count);
    assert_eq!(
        (&count["saved"], &count["setAside"]),
        (&json!(0), &json!(4))
    );

    // A table cannot look in one that already looks in it.
    let back = json!({
        "type": "exists", "column": there(&project, "Town"),
        "table": project["tables"][0]["id"], "there": id(&project, "City"),
    });
    let circle = json!({
        "revision": project["status"]["revision"], "table": project["tables"][1]["id"], "step": null,
        "to": rule(&back, "setAside"),
    });
    assert_eq!(
        app.call("try_step", circle).unwrap_err(),
        Problem::DoesNotFit
    );
}

#[test]
fn a_rule_that_says_nothing_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (app, project) = people(home.path());
    let (price, city) = (id(&project, "Price"), id(&project, "City"));
    for wrong in [
        json!({ "type": "range", "column": price, "least": null, "most": null }),
        json!({ "type": "range", "column": price, "least": "ten", "most": null }),
        json!({ "type": "list", "column": city, "values": [] }),
        json!({ "type": "like", "column": city, "shapes": [" "] }),
        json!({ "type": "unique", "columns": [] }),
    ] {
        let to = rule(&wrong, "setAside");
        assert_eq!(refused(&app, &project, &to), Problem::BadValue, "{wrong}");
    }
    // A text has no order, and a missing value cannot become empty.
    for (wrong, otherwise) in [
        (
            json!({ "type": "range", "column": city, "least": "A", "most": null }),
            "setAside",
        ),
        (json!({ "type": "notEmpty", "column": city }), "empty"),
        (json!({ "type": "unique", "columns": [city] }), "empty"),
    ] {
        let to = rule(&wrong, otherwise);
        assert_eq!(refused(&app, &project, &to), Problem::DoesNotFit, "{wrong}");
    }
}
