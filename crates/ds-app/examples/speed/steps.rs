//! Tries, accepts and undoes each kind of step on the first table.

use super::{Outcome, Path};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// A page of a trial, as the screen asks for it.
const ROWS: u64 = 60;

/// The milliseconds since a moment.
fn since(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// The id of a column by its name.
fn id(table: &Value, name: &str) -> Outcome<Value> {
    let columns = table["columns"].as_array().into_iter().flatten();
    let mut found = columns.filter(|column| column["name"] == name);
    let column = found.next().ok_or(format!("no column {name}"))?;
    Ok(column["id"].clone())
}

/// One step of each kind, for the columns of the generated file.
fn inputs(table: &Value, cities: &Value) -> Outcome<Vec<(&'static str, Value)>> {
    let of = |name| id(table, name);
    let there = |name| id(cities, name);
    let all = table["columns"].as_array().into_iter().flatten();
    let amounts: Vec<&Value> = all
        .filter(|column| {
            column["name"]
                .as_str()
                .is_some_and(|name| name.starts_with("Amount"))
        })
        .map(|column| &column["id"])
        .collect();
    Ok(vec![
        (
            "remove",
            json!({ "type": "remove", "columns": [of("Note 5")?] }),
        ),
        (
            "clean",
            json!({
                "type": "clean", "columns": [of("City 4")?],
                "spaces": true, "accents": true, "case": "upper",
            }),
        ),
        (
            "copy",
            json!({ "type": "copy", "column": of("City 4")?, "name": "Copy" }),
        ),
        (
            "join",
            json!({
                "type": "join", "columns": [of("City 4")?, of("City 9")?],
                "between": "space", "name": "Both",
            }),
        ),
        (
            "cut",
            json!({
                "type": "cut", "column": of("Note 5")?, "at": "space",
                "from": "start", "names": ["Word", "Row"],
            }),
        ),
        (
            "fill down",
            json!({ "type": "fill", "columns": [of("City 4")?] }),
        ),
        (
            "formula",
            json!({
                "type": "formula", "text": "[Amount 2] * 2 + [Amount 7]", "language": "en",
                "name": "Sum",
            }),
        ),
        (
            "filter",
            json!({
                "type": "filter", "keep": true, "any": false,
                "conditions": [{ "type": "atLeast", "column": of("Amount 2")?, "limit": "50000" }],
            }),
        ),
        (
            "duplicates of one column",
            json!({
                "type": "duplicates", "all": false, "columns": [of("Code 6")?],
                "keep": { "type": "first" },
            }),
        ),
        (
            "duplicates of all columns",
            json!({
                "type": "duplicates", "all": true, "columns": [], "keep": { "type": "first" },
            }),
        ),
        (
            "lookup",
            json!({
                "type": "lookup", "table": cities["id"],
                "pairs": [{ "own": of("City 4")?, "other": there("Town")? }],
                "take": [{ "column": there("State")?, "name": "State" }],
            }),
        ),
        (
            "rule",
            json!({
                "type": "rule", "otherwise": "setAside",
                "rule": {
                    "type": "range", "column": of("Amount 2")?, "least": "100", "most": null,
                },
            }),
        ),
        (
            "columns to rows",
            json!({
                "type": "unpivot", "columns": amounts, "label": "Which", "value": "Amount",
                "leaveOut": true,
            }),
        ),
        (
            "group",
            json!({
                "type": "group", "columns": [of("City 4")?],
                "figures": [{ "what": "sum", "column": of("Amount 2")?, "name": "Total" }],
            }),
        ),
    ])
}

impl Path {
    /// The first page of a view that has rows, and the time until it was there.
    fn first(&self, table: &Value, view: &Value) -> Outcome<f64> {
        let start = Instant::now();
        loop {
            let revision = self.call("project", json!({}))?["status"]["revision"].clone();
            let input = json!({
                "revision": revision, "table": table, "view": view,
                "row": 0, "rows": ROWS, "column": 0, "columns": super::PAGE.1,
            });
            let page = self.call("table_page", input)?;
            if page["rows"].as_array().is_some_and(|rows| !rows.is_empty()) {
                return Ok(since(start));
            }
            let trial = &self.call("project", json!({}))?["trial"];
            if !trial["problem"].is_null() {
                return Err(format!("the trial has a problem: {}", trial["problem"]).into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// True when a person knows what the step does with all rows, and can accept it.
    fn is_complete(&self) -> Outcome<bool> {
        let trial = &self.call("project", json!({}))?["trial"];
        Ok(trial["ready"] == true && !trial["count"].is_null())
    }

    fn step(&self, table: &Value, name: &str, input: &Value) -> Outcome<()> {
        let revision = self.call("project", json!({}))?["status"]["revision"].clone();
        let start = Instant::now();
        let tried = json!({ "revision": revision, "table": table, "step": null, "to": input });
        let project = self.call("try_step", tried)?;
        let number = project["trial"]["number"].clone();
        let shown = self.first(
            table,
            &json!({ "type": "trial", "number": number, "touched": false }),
        )?;
        while !self.is_complete()? {
            std::thread::sleep(Duration::from_millis(5));
        }
        let ready = since(start);

        let start = Instant::now();
        self.call("accept_trial", json!({ "number": number }))?;
        let page = self.first(table, &json!({ "type": "all" }))?;
        self.wait(|status| status["busy"] == false)?;
        let accepted = since(start);

        let start = Instant::now();
        self.call("undo", json!({}))?;
        self.wait(|status| status["busy"] == false)?;
        println!(
            "{name}: shown {shown:.0} ms, counted {ready:.0} ms; accepted: page {page:.0} ms, \
             complete {accepted:.0} ms; undone {:.0} ms; highest memory {} MB",
            since(start),
            super::peak()
        );
        Ok(())
    }

    /// Measures each kind of step, and then the lists that the forms ask for.
    pub fn steps(&self) -> Outcome<()> {
        let project = self.call("project", json!({}))?;
        let [table, cities] = [&project["tables"][0], &project["tables"][1]];
        for (name, input) in inputs(table, cities)? {
            if let Err(error) = self.step(&table["id"], name, &input) {
                println!("{name}: {error}");
            }
        }
        for (command, column) in [
            ("values", "City 4"),
            ("spellings", "City 4"),
            ("spellings", "Note 5"),
        ] {
            let start = Instant::now();
            let mut place = json!({ "table": table["id"], "column": id(table, column)? });
            if command == "values" {
                place["step"] = Value::Null;
            }
            while self.call(command, place.clone())?["ready"] != true {
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("{command} of {column}: {:.0} ms", since(start));
        }
        let start = Instant::now();
        self.wait(|status| status["suggests"] == false)?;
        println!("suggestions: {:.0} ms", since(start));
        Ok(())
    }
}
