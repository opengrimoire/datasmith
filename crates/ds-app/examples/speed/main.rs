//! Measures the complete path with a large file, through the same commands as the app.
//!
//! `cargo run --release --workspace --example speed -- <file> <empty folder> [steps|add]`
//!
//! With `steps` it measures each kind of step in place of saving. The steps need the columns of the
//! generated file with 20 columns. With `add`, the rows only have a number, and the database keeps its rows.

mod steps;

use ds_app::{App, Folders};
use serde_json::{Value, json};
use std::error::Error;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Jumps to far places of the table.
const JUMPS: u64 = 40;
/// The size of a page, as a large window asks for it.
const PAGE: (u64, u64) = (100, 40);
/// The other table of a lookup.
const CITIES: &str = "Town;State\nMérida;Yucatán\nPuebla;Puebla\nOaxaca;Oaxaca\n";

type Outcome<T> = Result<T, Box<dyn Error>>;

/// The highest memory of this process in megabytes, where the system says it.
fn peak() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"));
    line.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}

struct Path {
    app: App,
    start: Instant,
}

impl Path {
    fn call(&self, name: &str, input: Value) -> Outcome<Value> {
        self.app
            .call(name, input)
            .map_err(|problem| format!("{name}: {problem:?}").into())
    }

    /// Waits until a value of the status is what is expected.
    fn wait(&self, until: impl Fn(&Value) -> bool) -> Outcome<()> {
        while !until(&self.call("status", json!({}))?) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    fn say(&mut self, what: &str) {
        let seconds = self.start.elapsed().as_secs_f64();
        println!("{what}: {seconds:.2} s, highest memory {} MB", peak());
        self.start = Instant::now();
    }

    /// Reads a file and adds the tables that the app proposes.
    fn add(&self, file: &std::path::Path) -> Outcome<()> {
        self.call("read_files", json!({ "paths": [file] }))?;
        self.wait(|status| status["busy"] == false)?;
        let project = self.call("project", json!({}))?;
        let draft = &project["drafts"][0]["id"];
        let view = self.call("draft", json!({ "draft": draft }))?;
        let input = json!({ "draft": draft, "tables": view["proposed"] });
        self.call("add_draft", input)?;
        Ok(())
    }

    fn change(&self, change: &Value) -> Outcome<()> {
        let revision = self.call("project", json!({}))?["status"]["revision"].clone();
        self.call("change", json!({ "revision": revision, "change": change }))?;
        self.wait(|status| status["busy"] == false)
    }

    /// Saves, and says how the run ended.
    fn save(&mut self, what: &str) -> Outcome<()> {
        self.answer(what, &Value::Null)
    }

    /// Saves with an answer to the open question.
    fn answer(&mut self, what: &str, answer: &Value) -> Outcome<()> {
        self.call("saving", json!({}))?;
        self.wait(|status| status["busy"] == false)?;
        self.start = Instant::now();
        let revision = self.call("project", json!({}))?["status"]["revision"].clone();
        let input =
            json!({ "revision": revision, "answer": answer, "number": "Number", "language": "en" });
        self.call("save", input)?;
        self.call("saving", json!({}))?;
        let mut part = (String::new(), Instant::now());
        loop {
            let status = self.call("status", json!({}))?;
            let state = status["work"]["state"].as_str().unwrap_or_default();
            if state != part.0 {
                if !part.0.is_empty() {
                    println!("  {}: {:.2} s", part.0, part.1.elapsed().as_secs_f64());
                }
                part = (state.to_owned(), Instant::now());
            }
            if status["busy"] == false {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.say(what);
        let saving = self.call("saving", json!({}))?;
        println!(
            "  outcome {}, problem {}, decision {}",
            saving["runs"][0]["outcome"], saving["problem"], saving["decision"]
        );
        Ok(())
    }

    fn page(&self, table: &Value, row: u64) -> Outcome<Value> {
        let revision = self.call("project", json!({}))?["status"]["revision"].clone();
        let input = json!({
            "revision": revision, "table": table, "view": { "type": "all" },
            "row": row, "rows": PAGE.0, "column": 0, "columns": PAGE.1,
        });
        self.call("table_page", input)
    }

    /// Jumps to places that are far from each other, and says how long the pages needed.
    fn jump(&mut self, table: &Value) -> Outcome<()> {
        let total = self.page(table, 0)?["total"].as_u64().unwrap_or(0);
        let mut times = Vec::new();
        for jump in 0..JUMPS {
            // A step that shares no factor with the number of jumps, so no page is beside the last one.
            let row = total / JUMPS * (jump * 17 % JUMPS);
            let start = Instant::now();
            self.page(table, row)?;
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let at = |part: usize| times.get(times.len() * part / 100).copied().unwrap_or(0.0);
        println!(
            "jumps in {total} rows: middle {:.0} ms, 95 of 100 below {:.0} ms, longest {:.0} ms",
            at(50),
            at(95),
            times.last().copied().unwrap_or(0.0)
        );
        self.start = Instant::now();
        Ok(())
    }
}

fn main() -> Outcome<()> {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (file, home, what) = match arguments.as_slice() {
        [file, home] => (file, home, ""),
        [file, home, what] if what.as_os_str() == "steps" => (file, home, "steps"),
        [file, home, what] if what.as_os_str() == "add" => (file, home, "add"),
        _ => return Err("usage: speed <file> <empty folder> [steps|add]".into()),
    };
    // A copy, because the second save needs a file that changed.
    let copy = home.join("large.csv");
    std::fs::copy(file, &copy)?;
    let mut path = Path {
        app: App::new(Folders {
            data: home.join("data"),
            cache: home.join("cache"),
            documents: home.clone(),
        }),
        start: Instant::now(),
    };
    path.call("create_project", json!({ "name": "Speed" }))?;
    path.call("read_files", json!({ "paths": [copy] }))?;
    path.wait(|status| status["busy"] == false)?;
    path.say("file read");

    let project = path.call("project", json!({}))?;
    let draft = &project["drafts"][0]["id"];
    let view = path.call("draft", json!({ "draft": draft }))?;
    path.call(
        "add_draft",
        json!({ "draft": draft, "tables": view["proposed"] }),
    )?;
    let table = path.call("project", json!({}))?["tables"][0]["id"].clone();
    while path.page(&table, 0)?["rows"]
        .as_array()
        .is_none_or(Vec::is_empty)
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    path.say("first page after adding the table");
    path.jump(&table)?;
    path.wait(|status| status["busy"] == false)?;
    path.say("table prepared");
    path.jump(&table)?;

    // The proposals of the app are taken as they are.
    let project = path.call("project", json!({}))?;
    for step in project["tables"][0]["steps"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if step["open"] == true {
            let revision = path.call("project", json!({}))?["status"]["revision"].clone();
            let change = json!({ "type": "accept", "table": table, "step": step["id"] });
            path.call("change", json!({ "revision": revision, "change": change }))?;
        }
    }
    path.wait(|status| status["busy"] == false)?;
    path.call("saving", json!({}))?;
    path.wait(|status| status["busy"] == false)?;
    path.say("key proposed");
    if what == "steps" {
        let cities = home.join("cities.csv");
        std::fs::write(&cities, CITIES)?;
        path.add(&cities)?;
        path.wait(|status| status["busy"] == false)?;
        return path.steps();
    }
    if what == "add" {
        let key = json!({ "type": "generated", "name": "Number" });
        path.change(&json!({ "type": "setKey", "table": table, "key": key }))?;
    }
    path.save("saved")?;
    if what == "add" {
        path.change(&json!({ "type": "setWay", "way": "add" }))?;
    }
    path.save("saved again without a change")?;
    let mut lines = BufReader::new(File::open(&copy)?).lines();
    let row = lines.nth(1).ok_or("the file has no rows")??;
    // Its codes are new, or the key stops the run.
    let row = row.replace("C-0000000", "C-9999999");
    writeln!(File::options().append(true).open(&copy)?, "{row}")?;
    path.save("saved again with one more row")?;
    if what == "add" {
        let number = path.call("saving", json!({}))?["asked"].clone();
        let answer = json!({ "number": number, "say": "without" });
        path.answer("only the new row added", &answer)?;
    }
    Ok(())
}
