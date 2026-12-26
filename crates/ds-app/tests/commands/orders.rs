//! Any steps in any order: each row still has one place, or the app says clearly why it cannot do it.

use crate::{add_all, app, balances, call, named, number, page, saving, settled, start, write};
use ds_app::{App, Problem};
use ds_lab::random::Random;
use serde_json::{Value, json};
use std::path::Path;

/// Projects in each run of the tests. `ORDERS` sets another number for a longer search.
const PROJECTS: u64 = 6;
/// Things that a person does in each project.
const DECISIONS: usize = 14;
/// Rows of the first file.
const SALES: usize = 60;

/// A file with missing cells, repeated rows, codes and numbers that do not fit, and one with the regions of its cities.
fn files(home: &Path, random: &mut Random) -> [(&'static str, usize); 2] {
    let mut lines = vec!["Order;Day;City;Units;Price;Person".to_owned()];
    for row in 1..SALES {
        let city = random.pick(&["Lyon", "Paris", "PARIS", " Rouen", "Brest", ""]);
        let units = random.pick(&["1", "2", "3", "12", "", "-"]);
        let price = match random.index(12) {
            0 => String::new(),
            1 => "ask".to_owned(),
            _ => format!("{}.{}5", random.between(1, 900), random.index(10)),
        };
        let person = random.pick(&["Ana Ruiz", "Leo Diaz", "Mia  Sol", "Noa", ""]);
        let day = random.between(13, 28);
        lines.push(format!(
            "V-{row:03};{day}/01/2026;{city};{units};{price};{person}"
        ));
    }
    let again = lines[random.index(SALES - 1) + 1].clone();
    lines.push(again);
    write(home, "sales.csv", &(lines.join("\n") + "\n"));
    let regions =
        "City;Region;Since\nLyon;East;1950\nParis;North;1920\nRouen;North;1955\nBrest;West;1961\n";
    write(home, "regions.csv", regions);
    [("sales", SALES), ("regions", 4)]
}

/// One of some items.
fn one<'a>(random: &mut Random, items: &'a [Value]) -> &'a Value {
    &items[random.index(items.len())]
}

/// A few different columns of a table.
fn some(random: &mut Random, columns: &[Value], most: usize) -> Vec<Value> {
    let mut columns = columns.to_vec();
    random.shuffle(&mut columns);
    let count = random.index(most.min(columns.len())) + 1;
    columns.truncate(count);
    columns
}

/// The ids of the columns, with the ones of a kind first when some have it.
fn ids(table: &Value, kinds: &[&str]) -> Vec<Value> {
    let columns = table["columns"].as_array().unwrap();
    let id = |column: &Value| column["id"].clone();
    let has_kind = |column: &&Value| {
        let kind = column["kind"]["type"].as_str();
        kind.is_some_and(|kind| kinds.contains(&kind))
    };
    let fit: Vec<Value> = columns.iter().filter(has_kind).map(id).collect();
    if fit.is_empty() {
        columns.iter().map(id).collect()
    } else {
        fit
    }
}

/// Any step for a table. Some of them ask for something that is not possible.
fn any_step(random: &mut Random, project: &Value, table: &Value, new: &mut usize) -> Value {
    let mut name = || {
        *new += 1;
        format!("New {new}")
    };
    let all = ids(table, &[]);
    let numbers = ids(table, &["integer", "decimal"]);
    let words = ids(table, &["text"]);
    let any = one(random, &all).clone();
    let number = one(random, &numbers).clone();
    let text = one(random, &words).clone();
    match random.index(16) {
        0 => json!({ "type": "remove", "columns": some(random, &all, 2) }),
        1 => json!({
            "type": "clean", "columns": some(random, &words, 2), "spaces": random.chance(70),
            "accents": random.chance(30), "case": random.pick(&["lower", "upper", "words"]),
        }),
        2 => json!({ "type": "copy", "column": any, "name": name() }),
        3 => json!({
            "type": "join", "columns": some(random, &all, 3), "between": "dash", "name": name(),
        }),
        4 => json!({
            "type": "cut", "column": text, "at": "space",
            "from": random.pick(&["start", "end"]), "names": [name(), name()],
        }),
        5 => json!({ "type": "fill", "columns": some(random, &all, 2) }),
        6 => {
            let condition = match random.index(4) {
                0 => json!({ "type": "empty", "column": any }),
                1 => json!({ "type": "notEmpty", "column": any }),
                2 => json!({ "type": "atLeast", "column": number, "limit": "3" }),
                _ => json!({ "type": "contains", "column": text, "text": "a" }),
            };
            json!({
                "type": "filter", "keep": random.chance(50), "any": random.chance(50),
                "conditions": [condition],
            })
        }
        7 => {
            json!({ "type": "duplicates", "all": true, "columns": [], "keep": { "type": "first" } })
        }
        8 => {
            let keep = match random.index(3) {
                0 => json!({ "type": "last" }),
                1 => json!({ "type": "largest", "column": number }),
                _ => json!({ "type": "smallest", "column": number }),
            };
            let columns = some(random, &all, 2);
            json!({ "type": "duplicates", "all": false, "columns": columns, "keep": keep })
        }
        9 => {
            let tables = project["tables"].as_array().unwrap();
            let there = one(random, tables);
            let others = ids(there, &["text"]);
            json!({
                "type": "lookup", "table": there["id"],
                "pairs": [{ "own": text, "other": one(random, &others) }],
                "take": [{ "column": one(random, &ids(there, &[])), "name": name() }],
            })
        }
        10 => json!({
            "type": "unpivot", "columns": some(random, &numbers, 3), "label": name(),
            "value": name(), "leaveOut": random.chance(50),
        }),
        11 => {
            let what = random.pick(&["sum", "average", "smallest", "largest", "first", "last"]);
            json!({
                "type": "group", "columns": some(random, &all, 2), "figures": [
                    { "what": "count", "column": null, "name": name() },
                    { "what": what, "column": number, "name": name() },
                ],
            })
        }
        12 => json!({
            "type": "pivot", "columns": some(random, &all, 2), "label": text, "value": number,
            "to": [{ "text": "Paris", "name": name() }, { "text": "North", "name": name() }],
            "several": random.chance(60).then_some("sum"),
        }),
        13 => json!({
            "type": "formula", "text": random.pick(&["[Units] * [Price]", "[Price] / [Units]"]),
            "language": "en", "name": name(),
        }),
        14 => json!({
            "type": "rule", "rule": { "type": "notEmpty", "column": any }, "otherwise": "setAside",
        }),
        _ => json!({
            "type": "rule", "otherwise": random.pick(&["setAside", "empty", "stop"]),
            "rule": { "type": "range", "column": number, "least": "2", "most": null },
        }),
    }
}

/// True when the app says what is wrong, and false when something broke.
const fn is_clear(problem: &Problem) -> bool {
    !matches!(
        problem,
        Problem::Request
            | Problem::Stale
            | Problem::NothingOpen
            | Problem::Damaged
            | Problem::Storage
            | Problem::Resources
            | Problem::Stopped
            | Problem::Internal
    )
}

/// The same for a problem in an answer.
fn is_clear_in(problem: &Value) -> bool {
    let broken = [
        "request",
        "stale",
        "nothing_open",
        "damaged",
        "storage",
        "resources",
        "stopped",
        "internal",
    ];
    let code = problem["code"].as_str().unwrap();
    !broken.contains(&code)
}

/// Does one thing. `None` when the app refused it.
fn decide(app: &App, random: &mut Random, project: &Value, new: &mut usize) -> (String, bool) {
    let table = one(random, project["tables"].as_array().unwrap());
    let steps = table["steps"].as_array().unwrap();
    let revision = &project["status"]["revision"];
    let kind = random.index(10);
    if kind < 6 || steps.is_empty() {
        let to = any_step(random, project, table, new);
        let said = format!("{} {to}", table["name"]);
        let input = json!({ "revision": revision, "table": table["id"], "step": null, "to": to });
        if let Err(problem) = app.call("try_step", input) {
            assert!(is_clear(&problem), "{said}: {problem:?}");
            return (said, false);
        }
        let trial = settled(app)["trial"].clone();
        if !trial["problem"].is_null() {
            assert!(is_clear_in(&trial["problem"]), "{said}: {trial}");
            call(app, "drop_trial", json!({ "number": trial["number"] }));
            return (said, false);
        }
        assert_eq!(trial["ready"], true, "{said}: {trial}");
        balances(&trial["count"]);
        call(app, "accept_trial", json!({ "number": trial["number"] }));
        let after = settled(app);
        let now = named(&after["tables"], table["name"].as_str().unwrap());
        // Nothing is different after the person says yes. The steps of new columns can add misfits.
        let (seen, done) = (&trial["count"], &now["count"]);
        assert_eq!(seen["read"], done["read"], "{said}");
        return (said, true);
    }
    let step = one(random, steps);
    let (table, step_id) = (&table["id"], &step["id"]);
    let change = match kind {
        6 => json!({
            "type": "moveStep", "table": table, "step": step_id, "to": random.index(steps.len()),
        }),
        7 => {
            json!({ "type": "setOff", "table": table, "step": step_id, "off": step["off"] != true })
        }
        8 => json!({ "type": "removeStep", "table": table, "step": step_id }),
        _ => {
            let name = random.pick(&["undo", "redo"]);
            let is_done = app.call(name, json!({})).is_ok();
            // The tables themselves came with a decision too.
            let tables = call(app, "project", json!({}))["tables"].clone();
            if tables.as_array().unwrap().len() < 2 {
                call(app, "redo", json!({}));
                return (name.to_owned(), false);
            }
            return (name.to_owned(), is_done);
        }
    };
    let said = format!("{change} of {}", step["action"]);
    match app.call("change", json!({ "revision": revision, "change": change })) {
        Ok(_) => (said, true),
        Err(problem) => {
            assert!(is_clear(&problem), "{said}: {problem:?}");
            (said, false)
        }
    }
}

/// Each row of a file has one place, and the table on the screen has as many rows as its count says.
fn has_all_rows(app: &App, project: &Value, files: &[(&str, usize)], story: &[String]) {
    for (name, rows) in files {
        let table = named(&project["tables"], name);
        if !table["problem"].is_null() {
            assert!(is_clear_in(&table["problem"]), "{table} after {story:#?}");
            continue;
        }
        let count = &table["count"];
        assert!(
            !count.is_null(),
            "{name} has no count and no reason after {story:#?}"
        );
        balances(count);
        assert_eq!(count["read"], *rows, "{name} after {story:#?}");
        let page = page(app, project, table, &json!({ "type": "all" }));
        assert_eq!(page["total"], count["rows"], "{name} after {story:#?}");
    }
}

/// Answers what waits for a person: each guess is right, and a step that does not work goes away.
fn answer_all(app: &App, project: &Value) {
    for table in project["tables"].as_array().unwrap() {
        for step in table["steps"].as_array().unwrap() {
            let kind = if step["broken"].is_null() {
                "accept"
            } else {
                "removeStep"
            };
            if kind == "accept" && step["open"] != true {
                continue;
            }
            let revision = call(app, "project", json!({}))["status"]["revision"].clone();
            let answer = json!({ "type": kind, "table": table["id"], "step": step["id"] });
            // An answer before can take this step away too.
            let _ = app.call("change", json!({ "revision": revision, "change": answer }));
        }
    }
    settled(app);
}

/// Saves, and compares the database with the counts of the run. A question or a clear problem changes nothing.
fn ends_well(app: &App, home: &Path, story: &[String]) -> bool {
    saving(app);
    start(app, false);
    let after = saving(app);
    if !after["decision"].is_null() {
        assert!(!home.join("sales.sqlite").exists(), "after {story:#?}");
        return false;
    }
    let run = &after["runs"][0];
    assert_eq!(run["outcome"], "saved", "{after} after {story:#?}");
    for table in run["tables"].as_array().unwrap() {
        balances(&table["count"]);
        let name = table["name"].as_str().unwrap().to_lowercase();
        let rows = number(
            &home.join("sales.sqlite"),
            &format!("select count(*) from \"{name}\""),
        );
        assert_eq!(table["count"]["rows"], rows, "{name} after {story:#?}");
    }
    true
}

#[test]
fn any_order_of_steps_balances_or_is_refused() {
    let projects = std::env::var("ORDERS").ok();
    let projects = projects.and_then(|number| number.parse().ok());
    let (mut done, mut refused, mut saved) = (0, 0, 0);
    let projects = projects.unwrap_or(PROJECTS);
    for seed in 0..projects {
        let mut random = Random::new(seed, "orders");
        let home = tempfile::tempdir().unwrap();
        let app = app(home.path());
        let files = files(home.path(), &mut random);
        call(&app, "create_project", json!({ "name": "Sales" }));
        let paths = ["sales.csv", "regions.csv"].map(|name| home.path().join(name));
        call(&app, "read_files", json!({ "paths": paths }));
        let mut project = add_all(&app);
        let mut story = vec![format!("seed {seed}")];
        let mut new = 0;
        for _ in 0..DECISIONS {
            let (said, is_done) = decide(&app, &mut random, &project, &mut new);
            if is_done {
                done += 1;
                story.push(said);
            } else {
                refused += 1;
            }
            project = settled(&app);
            has_all_rows(&app, &project, &files, &story);
        }
        answer_all(&app, &project);
        saved += u64::from(ends_well(&app, home.path(), &story));
    }
    // The test says something only when most of its steps are possible and most projects can be saved.
    println!("{done} done, {refused} refused, {saved} of {projects} saved");
    assert!(done > refused, "{done} done and {refused} refused");
    assert!(saved * 4 > projects, "{saved} of {projects} saved");
}
