//! The same work without the app: the pipeline folder with the program `datasmith`, a file with another header, and
//! the local API.

use crate::company::{Company, MONTHS, code as coded};
use crate::person::items;
use crate::protected::{JOINED, left};
use crate::{Journey, Outcome, check};
use ds_lab::random::Random;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The month that arrives when nobody has the app open.
const LATER: usize = 4;
/// How many times a run is stopped by force.
const KILLS: usize = 10;
/// The moments of the stops are the same in each run of the scenario.
const SEED: u64 = 20_270_101;
/// What a program of a desktop reads to find the folders of its user.
const HOMES: [&str; 8] = [
    "HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
];
/// More than the start of the server needs, also on a slow computer.
const PATIENCE: Duration = Duration::from_secs(60);
/// A token of the right form that nobody made.
const INVENTED: &str = "ds_00000000000000000000000000000000000000000000000000000000000000ff";

/// The program `datasmith` of the same build. An example is one folder under it.
pub fn program() -> Option<PathBuf> {
    let example = std::env::current_exe().ok()?;
    let program = example.parent()?.parent()?.join(ds_cli::guide::PROGRAM);
    program.is_file().then_some(program)
}

/// The program on one pipeline folder, as a schedule starts it.
struct Runner {
    program: PathBuf,
    folder: PathBuf,
    /// An empty home. The program gets it in place of the one of the person.
    home: PathBuf,
}

impl Runner {
    fn command(&self, words: &[&str]) -> Command {
        let mut command = Command::new(&self.program);
        command.arg("--folder").arg(&self.folder).args(words);
        command.stdin(Stdio::null());
        for name in HOMES {
            command.env(name, &self.home);
        }
        command
    }

    /// Does a command to its end. Gives the exit code, what it says for a program, and every text that it printed.
    fn does(&self, words: &[&str]) -> Outcome<(i32, Value, String)> {
        let output = self.command(words).arg("--json").output()?;
        let code = output.status.code().ok_or("something stopped the runner")?;
        let printed = String::from_utf8_lossy(&output.stdout).into_owned();
        let said = serde_json::from_str(&printed).unwrap_or(Value::Null);
        let errors = String::from_utf8_lossy(&output.stderr);
        Ok((code, said, format!("{printed}{errors}")))
    }

    /// Starts the API, and waits until it listens.
    fn serves(&self, port: u16) -> Outcome<Serving> {
        let mut command = self.command(&["serve"]);
        let mut serving = Serving(command.stdout(Stdio::null()).spawn()?);
        let start = Instant::now();
        while TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err() {
            if let Some(end) = serving.0.try_wait()? {
                return Err(format!("the API ended at once: {end}").into());
            }
            if start.elapsed() > PATIENCE {
                return Err("the API does not start".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(serving)
    }
}

/// The API while it runs. It ends with this value.
struct Serving(Child);

impl Drop for Serving {
    fn drop(&mut self) {
        // The program can be at its end already, and then there is nothing to stop.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A port that no program uses at this moment.
fn free_port() -> Outcome<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

/// One request to the API of this computer. Gives the code of the answer and its content.
fn asks(port: u16, method: &str, path: &str, token: Option<&str>) -> Outcome<(u16, String)> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    stream.set_read_timeout(Some(PATIENCE))?;
    let key = token.map_or_else(String::new, |token| {
        format!("Authorization: Bearer {token}\r\n")
    });
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Length: 0\r\n{key}\r\n"
    )?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer)?;
    let answer = String::from_utf8_lossy(&answer);
    let code = answer.split(' ').nth(1).and_then(|code| code.parse().ok());
    let content = answer
        .split_once("\r\n\r\n")
        .map_or("", |(_, content)| content);
    Ok((code.ok_or("the API gave no answer")?, content.to_owned()))
}

/// The states of the parts of a run, in the order of the report.
fn states(said: &Value) -> Vec<&Value> {
    items(&said["parts"])
        .iter()
        .map(|part| &part["state"])
        .collect()
}

impl Journey<'_> {
    /// Makes the folder with the app, then works only with the program of the folder.
    pub(crate) fn runs_alone(&self) -> Outcome<()> {
        println!("  Without the app");
        let Some(program) = program() else {
            return Err("the program datasmith is not built".into());
        };
        let folder = self.home.join("alone");
        let person = &self.person;
        let input = json!({ "path": folder, "language": "en", "keep": null });
        let view = person.call("export_pipeline", input)?;
        check(
            "the app makes the pipeline folder",
            view["state"] == "current" && view["problem"] == Value::Null,
            &(&view["state"], &view["problem"]),
        )?;
        let view = person.call("put_pipeline_secrets", json!({ "language": "en" }))?;
        let secrets: Vec<&Value> = items(&view["secrets"]).iter().collect();
        check(
            "the folder has every password and key that it needs",
            secrets.iter().all(|secret| secret["state"] == "ready"),
            &secrets
                .iter()
                .map(|secret| &secret["state"])
                .collect::<Vec<_>>(),
        )?;
        let nobody = self.home.join("nobody");
        std::fs::create_dir_all(&nobody)?;
        let runner = Runner {
            program,
            folder,
            home: nobody,
        };

        let before = self.content()?;
        let (code, said, _) = runner.does(&["run"])?;
        check(
            "the program of the folder ends with code 0 for the same files",
            code == 0,
            &(code, &said),
        )?;
        check(
            "and the database has what the app saved",
            self.content()? == before,
            &"another content",
        )?;

        println!("  The files of {}, with another header", MONTHS[LATER].0);
        let company = self.company;
        std::fs::write(
            self.files.join(Company::file(LATER)),
            company.orders(LATER, "Qty"),
        )?;
        std::fs::write(self.files.join("payments.json"), company.payments(LATER))?;
        let (code, said, printed) = runner.does(&["run"])?;
        check(
            "the program stops with code 2 and a question",
            code == 2 && states(&said).contains(&&json!("waits")),
            &(code, states(&said)),
        )?;
        let planted = company.planted();
        let told: Vec<&String> = planted
            .iter()
            .filter(|text| printed.contains(*text))
            .collect();
        check(
            "what it prints has no value of a person",
            told.is_empty(),
            &told,
        )?;
        check(
            "the database did not change",
            self.content()? == before,
            &"another content",
        )?;
        let (code, _, _) = runner.does(&["run"])?;
        check("without an answer it stops again", code == 2, &code)?;
        let (code, said, _) = runner.does(&["answer", "yes"])?;
        check(
            "the answer is taken in the terminal",
            code == 0,
            &(code, &said),
        )?;
        let (code, said, _) = runner.does(&["run"])?;
        check(
            "after the answer the program saves the month",
            code == 0,
            &(code, &said),
        )?;
        self.is_right(LATER, 3)?;
        let joined = self.copy.texts(JOINED)?;
        let orders = company.until(LATER).to_string();
        check(
            "the protected copy has the new orders too",
            joined == [orders],
            &joined,
        )?;
        let there = left(&self.copy, &planted)?;
        check(
            "and still no name, mail, phone or code of a client",
            there.is_empty(),
            &there,
        )?;
        let view = person.call("pipeline", json!({ "language": "en" }))?;
        let runs = items(&view["runs"]).len();
        check("the app shows the runs of the folder", runs >= 4, &runs)?;
        self.serves(&runner)?;
        self.is_stopped_by_force(&runner)?;
        self.moves(runner)
    }

    /// The payments that the database has, as the checks count them.
    fn received(&self) -> Outcome<Vec<String>> {
        self.place.texts(crate::RECEIVED)
    }

    /// Something ends a run without a warning, as a power cut does. The payments of the last month come and go, so
    /// each run has something to write.
    fn is_stopped_by_force(&self, runner: &Runner) -> Outcome<()> {
        println!("  Stopped by force at {KILLS} moments");
        let company = self.company;
        let payments = self.files.join("payments.json");
        let states = [company.received(LATER - 1), company.received(LATER)];
        std::fs::write(&payments, company.payments(LATER - 1))?;
        let start = Instant::now();
        let (code, said, _) = runner.does(&["run"])?;
        let whole = start.elapsed();
        let found = self.received()?;
        check(
            "payments that left the file leave the database",
            code == 0 && found == states[..1],
            &(code, &said, &found),
        )?;
        let mut random = Random::new(SEED, "kills");
        let mut ends = [0, 0];
        for round in 0..KILLS {
            // The first round brings the payments back, the second one takes them away again.
            let new = (round + 1) % 2;
            std::fs::write(&payments, company.payments(LATER - 1 + new))?;
            let mut command = runner.command(&["run"]);
            command.stdout(Stdio::null()).stderr(Stdio::null());
            let mut child = command.spawn()?;
            let share = u32::try_from(random.between(0, 1000)).unwrap_or(0);
            std::thread::sleep(whole * share / 1000);
            // The run can be at its end already, and then there is nothing to stop.
            let _ = child.kill();
            child.wait()?;
            let found = self.received()?;
            let Some(state) = states.iter().position(|state| found == [state.clone()]) else {
                return Err(format!("WRONG: a mix after a stop by force: {found:?}").into());
            };
            ends[usize::from(state == new)] += 1;
            let faults = (self.place.faults()?, self.copy.faults()?);
            if faults != (Vec::new(), Vec::new()) {
                return Err(
                    format!("WRONG: broken rules after a stop by force: {faults:?}").into(),
                );
            }
            let (code, said, _) = runner.does(&["run"])?;
            let found = self.received()?;
            if code != 0 || found != [states[new].clone()] {
                return Err(format!(
                    "WRONG: the run after a stop by force: {code} {said} {found:?}"
                )
                .into());
            }
        }
        println!(
            "      {} times the old state, {} times the new one",
            ends[0], ends[1]
        );
        check(
            "the database is always the old or the new state, never a mix",
            ends[0] + ends[1] == KILLS,
            &ends,
        )?;
        check("and the next run always ends well", true, &())?;
        let joined = self.copy.texts(JOINED)?;
        check(
            "the protected copy has every order after all stops",
            joined == [company.until(LATER).to_string()],
            &joined,
        )
    }

    /// The folder goes to another place, and a new file arrives there.
    fn moves(&self, runner: Runner) -> Outcome<()> {
        println!("  The folder in another place");
        let moved = self.home.join("moved").join("pipeline");
        std::fs::create_dir_all(self.home.join("moved"))?;
        std::fs::rename(&runner.folder, &moved)?;
        let runner = Runner {
            folder: moved,
            ..runner
        };
        let company = self.company;
        std::fs::write(self.files.join("payments.json"), company.payments(LATER))?;
        let (code, said, _) = runner.does(&["run"])?;
        check(
            "the moved folder saves a new file, with an empty home",
            code == 0,
            &(code, &said),
        )?;
        self.is_right(LATER, 3)?;
        let written: Vec<PathBuf> = std::fs::read_dir(&runner.home)?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .collect();
        check(
            "the program wrote nothing into the home",
            written.is_empty(),
            &written,
        )
    }

    /// The API of the folder answers only a request that has a token of the folder.
    fn serves(&self, runner: &Runner) -> Outcome<()> {
        println!("  The local API");
        let port = free_port()?;
        let settings = runner.folder.join("settings.toml");
        let mut text = std::fs::read_to_string(&settings)?;
        text.push_str(&format!("\n[api]\nserves = \"original\"\nport = {port}\n"));
        std::fs::write(&settings, text)?;
        let input = json!({ "right": "read", "language": "en" });
        let view = self.person.call("new_api_token", input)?;
        let token = view["token"].as_str().ok_or("the app made no token")?;
        let address = format!("http://127.0.0.1:{port}");
        check(
            "the app says the address of the folder",
            view["address"] == address.as_str() && view["problem"] == Value::Null,
            &(&view["address"], &view["problem"]),
        )?;
        let _serving = runner.serves(port)?;
        let planted = self.company.planted();
        let (code, content) = asks(port, "GET", "/tables/orders", None)?;
        let told = planted.iter().any(|text| content.contains(text));
        check(
            "without a token the API answers 401 and gives no row",
            code == 401 && !told,
            &code,
        )?;
        let (code, _) = asks(port, "GET", "/tables", Some(INVENTED))?;
        check("a token that nobody made gets 401", code == 401, &code)?;
        let (code, content) = asks(port, "GET", "/tables", Some(token))?;
        check(
            "with the token it lists the tables",
            code == 200 && content.contains("\"orders\"") && content.contains("\"client\""),
            &(code, content.len()),
        )?;
        let last = self.company.until(LATER) - 1;
        let path = format!("/tables/orders/{}", coded('A', last));
        let (code, content) = asks(port, "GET", &path, Some(token))?;
        check(
            "and gives the last order that the program saved",
            code == 200 && content.contains("\"order_date\":\"2027-01-"),
            &code,
        )?;
        let (code, _) = asks(port, "POST", "/runs", Some(token))?;
        check("a token for reading cannot start a run", code == 403, &code)
    }
}
