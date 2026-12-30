//! Values that look like the same thing.

use crate::shape::{group, listed};
use crate::steps::{accepted, id, texts, tried};
use crate::{add_all, app, call, write};
use ds_app::Problem;
use serde_json::{Value, json};

const CITIES: &str = "Order;City;Amount
A-1;Monterrey;10
A-2;Monterrey;11
A-3;Guadalajara;12
A-4;monterrey;13
A-5;Monterey;14
A-6;Guadalajara;15
A-7;Monterrey;16
A-8;Leon;17
";

#[test]
fn a_group_of_spellings_becomes_a_list_of_other_values() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let file = write(home.path(), "cities.csv", CITIES);
    call(&app, "create_project", json!({ "name": "Cities" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    let place = |project: &Value, column: &str| json!({ "table": project["tables"][0]["id"], "column": id(project, column) });
    let found = listed(&app, "spellings", &place(&project, "City"));
    let expected = json!({ "main": "Monterrey", "cells": 3, "others": [
        { "text": "monterrey", "cells": 1, "alike": "writing" },
        { "text": "Monterey", "cells": 1, "alike": "letters" },
    ], "suggested": true });
    assert_eq!(
        found,
        json!({ "ready": true, "groups": [expected], "more": false, "leftOut": false })
    );
    // Numbers have no spelling.
    let found = listed(&app, "spellings", &place(&project, "Amount"));
    assert_eq!(found["groups"], json!([]));

    let pairs = ["monterrey", "Monterey"]
        .map(|from| json!({ "from": from, "stored": null, "to": "Monterrey" }));
    let to = json!({ "type": "replace", "column": id(&project, "City"), "pairs": pairs });
    let trial = tried(&app, &project, &Value::Null, &to);
    assert_eq!(trial["trial"]["changed"][0]["cells"], 2);
    let project = accepted(&app, &trial);
    let city = texts(&app, &project, &json!({ "type": "all" }), "City");
    assert_eq!(city.iter().filter(|text| *text == "Monterrey").count(), 5);
    // The texts are the ones after the list, so nobody joins the same thing again.
    let found = listed(&app, "spellings", &place(&project, "City"));
    assert_eq!(found["groups"], json!([]));

    // A number that a step made cannot get other texts.
    let count = group(&project, &["City"], &[("count", None, "Orders")]);
    let project = accepted(&app, &tried(&app, &project, &Value::Null, &count));
    let refused = app.call("spellings", place(&project, "Orders"));
    assert_eq!(refused.unwrap_err(), Problem::DoesNotFit);
}
