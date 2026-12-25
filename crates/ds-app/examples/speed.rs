//! Measures the complete path with a large file, through the same commands as the app.
//!
//! `cargo run --release --workspace --example speed -- <file> <empty folder>`

use ds_app::{App, Folders};
use serde_json::{Value, json};
use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Jumps to far places of the table.
const JUMPS: u64 = 40;
/// The size of a page, as a large window asks for it.
const PAGE: (u64, u64) = (100, 40);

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
    let [file, home] = arguments.as_slice() else {
        return Err("usage: speed <file> <empty folder>".into());
    };
    let mut path = Path {
        app: App::new(Folders {
            data: home.join("data"),
            cache: home.join("cache"),
            documents: home.clone(),
        }),
        start: Instant::now(),
    };
    path.call("create_project", json!({ "name": "Speed" }))?;
    path.call("read_files", json!({ "paths": [file] }))?;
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
    let revision = path.call("project", json!({}))?["status"]["revision"].clone();
    let input = json!({ "revision": revision, "accept": false, "number": "Number" });
    path.call("save", input)?;
    path.call("saving", json!({}))?;
    path.wait(|status| status["busy"] == false)?;
    path.say("saved");
    let saving = path.call("saving", json!({}))?;
    let place = saving["place"].as_str().unwrap_or_default();
    println!(
        "problem {}, decision {}, database {} MB",
        saving["problem"],
        saving["decision"],
        std::fs::metadata(place)?.len() / 1_000_000
    );
    Ok(())
}
