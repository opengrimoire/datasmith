//! What a person does in the app, through the same commands as the window.

use crate::Outcome;
use ds_app::{App, Folders};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

/// More than any work of the scenario needs, also on a slow computer.
const PATIENCE: Duration = Duration::from_secs(300);

/// Somebody with the app and an own home.
pub struct Person {
    app: App,
}

/// The items of a list.
pub fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

impl Person {
    /// Opens the app for the first time in a home.
    pub fn new(home: &Path) -> Self {
        let app = App::new(Folders {
            data: home.join("data"),
            cache: home.join("cache"),
            documents: home.join("documents"),
        });
        // The app of a person has the program beside it. Here it comes from the same build.
        Self {
            app: match crate::alone::program() {
                Some(program) => app.with_runner(program),
                None => app,
            },
        }
    }

    /// Gives a command, and takes its answer.
    pub fn call(&self, name: &str, input: Value) -> Outcome<Value> {
        self.app
            .call(name, input)
            .map_err(|problem| format!("{name}: {problem:?}").into())
    }

    /// Waits until no work is left, also the search for proposals, and gives the project.
    pub fn waits(&self) -> Outcome<Value> {
        let start = Instant::now();
        loop {
            let status = self.call("status", json!({}))?;
            if status["busy"] == false && status["suggests"] == false {
                return self.call("project", json!({}));
            }
            if start.elapsed() > PATIENCE {
                return Err("the work does not end".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Reads one file or folder, and adds the tables as the app proposes them.
    pub fn adds(&self, path: &Path) -> Outcome<Value> {
        self.call("read_files", json!({ "paths": [path] }))?;
        let project = self.waits()?;
        for draft in items(&project["drafts"]) {
            let view = self.call("draft", json!({ "draft": draft["id"] }))?;
            if view["problem"] != Value::Null {
                return Err(format!("a file cannot be read: {}", view["problem"]).into());
            }
            let column = (!view["folder"].is_null()).then_some("File");
            let input =
                json!({ "draft": draft["id"], "tables": view["proposed"], "column": column });
            self.call("add_draft", input)?;
        }
        self.waits()
    }

    /// Makes one decision about the project.
    pub fn changes(&self, change: &Value) -> Outcome<Value> {
        let revision = self.revision()?;
        self.call("change", json!({ "revision": revision, "change": change }))?;
        self.waits()
    }

    fn revision(&self) -> Outcome<Value> {
        Ok(self.call("project", json!({}))?["status"]["revision"].clone())
    }

    /// Says yes to each guess of the app that waits for an answer, and gives how many there were.
    pub fn accepts_guesses(&self) -> Outcome<usize> {
        let mut count = 0;
        loop {
            let project = self.waits()?;
            let open = items(&project["tables"]).iter().find_map(|table| {
                let mut steps = items(&table["steps"]).iter();
                let step = steps.find(|step| step["open"] == true)?;
                Some(json!({ "type": "accept", "table": table["id"], "step": step["id"] }))
            });
            let Some(answer) = open else {
                return Ok(count);
            };
            self.changes(&answer)?;
            count += 1;
        }
    }

    /// Accepts each offer to take away extra spaces, and gives how many there were.
    pub fn accepts_spaces(&self) -> Outcome<usize> {
        let mut count = 0;
        loop {
            let project = self.waits()?;
            let offer = items(&project["tables"]).iter().find_map(|table| {
                let mut offers = items(&table["suggestions"]).iter();
                let offer = offers.find(|offer| offer["type"] == "spaces")?;
                Some((table, &offer["columns"]))
            });
            let Some((table, columns)) = offer else {
                return Ok(count);
            };
            let step = json!({
                "type": "clean", "columns": columns, "spaces": true, "accents": false, "case": null,
            });
            self.keeps_step(&project, table, &step)?;
            count += 1;
        }
    }

    /// Accepts the proposals for the database: the certain ones together, then the others one by one.
    pub fn accepts_proposals(&self) -> Outcome<usize> {
        let mut count = 0;
        loop {
            let project = self.waits()?;
            let known = items(&project["proposals"]);
            let numbers = |certain: bool| {
                let known = known
                    .iter()
                    .filter(move |known| known["certain"] == certain);
                known.map(|known| known["number"].clone())
            };
            let mut chosen: Vec<Value> = numbers(true).collect();
            if chosen.is_empty() {
                chosen = numbers(false).take(1).collect();
            }
            if chosen.is_empty() {
                return Ok(count);
            }
            count += chosen.len();
            let revision = &project["status"]["revision"];
            let input = json!({ "revision": revision, "proposals": chosen });
            self.call("accept_proposals", input)?;
        }
    }

    /// Tries a new step, looks at its count, and keeps it.
    pub fn keeps_step(&self, project: &Value, table: &Value, step: &Value) -> Outcome<Value> {
        let input = json!({
            "revision": project["status"]["revision"], "table": table["id"], "step": null,
            "to": step,
        });
        self.call("try_step", input)?;
        let project = self.waits()?;
        let trial = &project["trial"];
        balances(&trial["count"])?;
        self.call("accept_trial", json!({ "number": trial["number"] }))?;
        self.waits()
    }

    /// What the save screen says when no work is left.
    pub fn saving(&self) -> Outcome<Value> {
        self.call("saving", json!({}))?;
        self.waits()?;
        self.call("saving", json!({}))
    }

    /// Saves, with an answer to the question of the last run if there is one, and gives what the screen says after it.
    pub fn saves(&self, say: Option<&str>) -> Outcome<Value> {
        let asked = self.saving()?["asked"].clone();
        let input = json!({
            "revision": self.revision()?,
            "answer": say.map(|say| json!({ "number": asked, "say": say })),
            "number": "Number", "language": "en",
        });
        self.call("save", input)?;
        self.saving()
    }
}

/// Each row that was read has exactly one place.
pub fn balances(count: &Value) -> Outcome<u64> {
    let part = |name: &str| {
        count[name]
            .as_u64()
            .ok_or(format!("no count of {name}: {count}"))
    };
    let places = part("saved")? + part("joined")? + part("setAside")? + part("removed")?;
    let read = part("read")?;
    if places == read {
        Ok(read)
    } else {
        Err(format!("{places} of {read} rows have a place").into())
    }
}
