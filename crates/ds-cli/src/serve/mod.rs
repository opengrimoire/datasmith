//! The local API: `datasmith serve` answers questions about the tables of one destination and starts runs, for a
//! program on this computer. Data can only be read, and nothing takes SQL, a path or a recipe.
//!
//! Every request needs a token, names this computer in its `Host` header, and does not come from a web page.

pub mod ask;
pub mod openapi;
pub mod problem;
pub mod reader;
pub mod runs;
pub mod tokens;
pub mod words;

#[cfg(test)]
mod tests;

use crate::args::{Args, Command};
use crate::job::Stop;
use ask::Route;
use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, HOST, ORIGIN, TRANSFER_ENCODING,
    WWW_AUTHENTICATE, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use ds_output::served::{Answer, Cell, Shown};
use ds_project::pipeline::{Api, Pipeline, PipelineError};
use ds_recipe::check::ColumnType;
use ds_recipe::copies::Language;
use problem::Problem;
use reader::{Label, Reader, Table, Unserved};
use runs::{Book, Inbox, RunState};
use serde_json::{Map, Value, json};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokens::Right;

/// The port, when the settings name no other one.
pub const USUAL_PORT: u16 = 8737;
/// The largest sent file in megabytes, when the settings say nothing.
const USUAL_UPLOAD_MB: u32 = 100;
/// The longest token that is compared, in bytes.
const LONGEST_TOKEN: usize = 200;
/// How often the server looks whether somebody asked to stop.
const LOOK: Duration = Duration::from_millis(100);

struct App {
    pipeline: Pipeline,
    language: Language,
    reader: Reader,
    book: Book,
    inbox: Inbox,
    /// What a request can write in its `Host` header, in small letters.
    hosts: Vec<String>,
    jobs: Mutex<Sender<Option<u64>>>,
}

/// Forgets a run when its request ends before the run starts, for example when the sender goes away.
struct Pending<'a> {
    book: &'a Book,
    id: Option<u64>,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            self.book.give_up(id);
        }
    }
}

fn answered(status: u16, body: &Value) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = [
        (CONTENT_TYPE, "application/json"),
        (CACHE_CONTROL, "no-store"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (status, headers, body.to_string()).into_response()
}

fn one_header<'a>(headers: &'a HeaderMap, name: &axum::http::HeaderName) -> Option<&'a str> {
    let mut all = headers.get_all(name).iter();
    match (all.next(), all.next()) {
        (Some(value), None) => value.to_str().ok(),
        _ => None,
    }
}

const fn kind(kind: ColumnType) -> &'static str {
    match kind {
        ColumnType::Raw | ColumnType::Text => "text",
        ColumnType::Integer => "integer",
        ColumnType::Decimal { .. } => "decimal",
        ColumnType::Date => "date",
        ColumnType::DateTime => "datetime",
        ColumnType::Time => "time",
        ColumnType::Boolean => "boolean",
    }
}

fn described(table: &Table) -> Value {
    let columns = table.shown.columns.iter().zip(&table.required);
    let columns: Vec<Value> = columns
        .map(|(column, required)| {
            let mut described =
                json!({ "name": column.name, "type": kind(column.kind), "required": required });
            if let ColumnType::Decimal { scale } = column.kind {
                described["decimals"] = json!(scale);
            }
            described
        })
        .collect();
    let names = table.shown.key.iter();
    let key: Vec<&str> = names
        .filter_map(|place| Some(table.shown.columns.get(*place)?.name.as_str()))
        .collect();
    json!({ "name": table.shown.name, "columns": columns, "key": key })
}

fn rows(table: &Shown, answer: Answer) -> Vec<Value> {
    let rows = answer.rows.into_iter().map(|row| {
        let cells = table.columns.iter().zip(row).map(|(column, cell)| {
            let value = match cell {
                Cell::Empty => Value::Null,
                Cell::Text(text) => Value::String(text),
                Cell::Integer(number) => json!(number),
                Cell::Truth(truth) => Value::Bool(truth),
            };
            (column.name.clone(), value)
        });
        Value::Object(cells.collect::<Map<String, Value>>())
    });
    rows.collect()
}

impl App {
    /// Refuses a request that names another computer or comes from a web page. A page of another site can make
    /// the browser of the person ask this computer, and a name that the page controls can point here.
    fn guard(&self, headers: &HeaderMap) -> Result<(), Problem> {
        let host = one_header(headers, &HOST).map(str::to_ascii_lowercase);
        if !host.is_some_and(|host| self.hosts.contains(&host)) {
            return Err(Problem::WrongHost);
        }
        if headers.contains_key(ORIGIN) {
            return Err(Problem::OtherOrigin);
        }
        Ok(())
    }

    fn right(&self, headers: &HeaderMap) -> Result<Right, Problem> {
        let token =
            one_header(headers, &AUTHORIZATION).and_then(|value| value.strip_prefix("Bearer "));
        let token = token.map(str::trim).filter(|token| !token.is_empty());
        let token = token.ok_or(Problem::NoToken)?;
        if token.len() > LONGEST_TOKEN {
            return Err(Problem::WrongToken);
        }
        let right = tokens::right_of(&self.pipeline, token);
        right
            .map_err(|_| Problem::Unavailable)?
            .ok_or(Problem::WrongToken)
    }

    fn table(&self, name: &str) -> Result<Table, Problem> {
        let tables = self.reader.tables()?;
        let table = tables.iter().find(|table| table.shown.name == name);
        table.cloned().ok_or(Problem::NoTable)
    }

    /// Answers a request that only reads.
    fn read(&self, route: &Route, query: Option<&str>) -> Result<Value, Problem> {
        match route {
            Route::Describe => Ok(openapi::document()),
            Route::Tables => {
                let tables = self.reader.tables()?;
                let tables: Vec<Value> = tables.iter().map(described).collect();
                Ok(match self.reader.label() {
                    Label::Original => json!({ "serves": "original", "tables": tables }),
                    Label::Copy(name) => {
                        json!({ "serves": "protected copy", "name": name, "tables": tables })
                    }
                })
            }
            Route::Table(name) => {
                let table = self.table(name)?;
                let paged = ask::paged(&table.shown, query, self.reader.is_file())?;
                let answer = self.reader.answer(&paged.ask)?;
                Ok(json!({
                    "table": table.shown.name,
                    "page": paged.page,
                    "size": paged.ask.most,
                    "total": answer.total,
                    "rows": rows(&table.shown, answer),
                }))
            }
            Route::Row(name, key) => {
                let table = self.table(name)?;
                let answer = self.reader.answer(&ask::one(&table.shown, key)?)?;
                rows(&table.shown, answer).pop().ok_or(Problem::NoRow)
            }
            Route::Run(id) => match self.book.state(*id).ok_or(Problem::NoRun)? {
                RunState::Working => Ok(json!({ "id": id, "state": "working" })),
                RunState::Ended(report) => {
                    let report = serde_json::to_value(report).map_err(|_| Problem::Unavailable)?;
                    Ok(json!({ "id": id, "state": "ended", "report": report }))
                }
            },
            Route::NewRun => Err(Problem::Method),
        }
    }

    /// Takes the file of the request, when it has one, and starts a run.
    async fn start(&self, parts: &Parts, body: Body) -> Result<Value, Problem> {
        let headers = &parts.headers;
        let kind = one_header(headers, &CONTENT_TYPE).map(str::to_ascii_lowercase);
        let is_form = |kind: &String| {
            kind.starts_with("multipart/") || kind.starts_with("application/x-www-form-urlencoded")
        };
        if kind.as_ref().is_some_and(is_form) {
            return Err(Problem::Form);
        }
        let pairs = ask::pairs(parts.uri.query())?;
        let said = |name: &str| {
            let mut values = pairs.iter().filter(|(known, _)| known == name);
            values.next().map(|(_, value)| value.as_str())
        };
        let length =
            one_header(headers, &CONTENT_LENGTH).and_then(|length| length.parse::<u64>().ok());
        let has_body =
            length.is_some_and(|length| length > 0) || headers.contains_key(TRANSFER_ENCODING);
        let mut pending = Pending {
            book: &self.book,
            id: Some(self.book.begin()?),
        };
        match (said("name"), has_body) {
            (Some(name), _) => self.inbox.take(name, said("source"), length, body).await?,
            (None, true) => return Err(Problem::BadName),
            (None, false) => {}
        }
        let id = pending.id.ok_or(Problem::Unavailable)?;
        let jobs = self.jobs.lock().map_err(|_| Problem::Unavailable)?;
        jobs.send(Some(id)).map_err(|_| Problem::Unavailable)?;
        drop(jobs);
        pending.id = None;
        Ok(json!({ "id": id, "state": "working" }))
    }
}

async fn asked(app: &Arc<App>, parts: Parts, body: Body) -> Result<(u16, Value), Problem> {
    app.guard(&parts.headers)?;
    let right = app.right(&parts.headers)?;
    let route = ask::route(parts.method.as_str(), parts.uri.path())?;
    if route == Route::NewRun {
        if right < Right::Run {
            return Err(Problem::NoRight);
        }
        return Ok((202, app.start(&parts, body).await?));
    }
    let query = parts.uri.query().map(str::to_owned);
    let reader = Arc::clone(app);
    // The databases wait, so they answer on another thread.
    let read = tokio::task::spawn_blocking(move || reader.read(&route, query.as_deref()));
    Ok((200, read.await.map_err(|_| Problem::Unavailable)??))
}

async fn handle(State(app): State<Arc<App>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    match asked(&app, parts, body).await {
        Ok((status, body)) => answered(status, &body),
        Err(problem) => {
            let mut answer = answered(problem.status(), &problem.body(app.language));
            if matches!(problem, Problem::NoToken | Problem::WrongToken) {
                let bearer = axum::http::HeaderValue::from_static("Bearer");
                answer.headers_mut().insert(WWW_AUTHENTICATE, bearer);
            }
            answer
        }
    }
}

/// Where the server of these settings listens.
#[must_use]
pub fn address(api: &Api) -> SocketAddr {
    let address = api.listen.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    SocketAddr::new(address, api.port.unwrap_or(USUAL_PORT))
}

/// What a request can name as this computer.
fn hosts(api: &Api, address: SocketAddr) -> Vec<String> {
    let port = address.port();
    let mut hosts = vec![
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    if !address.ip().is_loopback() && !address.ip().is_unspecified() {
        hosts.push(address.to_string());
    }
    for name in &api.hosts {
        let name = name.to_ascii_lowercase();
        hosts.push(format!("{name}:{port}"));
        hosts.push(name);
    }
    hosts
}

/// Does the runs that the requests ask for, one after the other, until the server ends.
fn work(folder: &Path, stop: &Stop, jobs: &Receiver<Option<u64>>, app: &App) {
    let args = Args {
        command: Command::Run,
        folder: Some(folder.to_path_buf()),
        json: false,
        notify: false,
        wait: None,
        question: None,
    };
    while let Ok(Some(id)) = jobs.recv() {
        let (report, _) = crate::on_folder(&args, stop);
        app.book.end(id, report);
    }
}

/// Why the server did not start.
enum NotStarted {
    Folder(PipelineError),
    Unserved(Unserved),
    NoToken,
    NoAddress,
}

struct Ready {
    app: Arc<App>,
    listener: TcpListener,
    jobs: Receiver<Option<u64>>,
    end: Sender<Option<u64>>,
    is_asked: Arc<AtomicBool>,
    first: String,
}

fn ready(pipeline: Pipeline, port: Option<u16>) -> Result<Ready, NotStarted> {
    // Without a token nobody could ask, and a server that answers everybody is never what a person wants.
    if tokens::count(&pipeline).map_err(NotStarted::Folder)? == 0 {
        return Err(NotStarted::NoToken);
    }
    let is_asked = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&is_asked);
    let stop: ds_postgres::Stop = Arc::new(move || seen.load(Ordering::SeqCst));
    let reader = Reader::open(&pipeline, stop).map_err(|why| match why {
        Unserved::Folder(error) => NotStarted::Folder(error),
        other => NotStarted::Unserved(other),
    })?;
    let api = pipeline.settings().api.clone();
    let megabytes = u64::from(api.upload_mb.unwrap_or(USUAL_UPLOAD_MB));
    let inbox = Inbox::open(&pipeline, megabytes * 1024 * 1024).map_err(NotStarted::Folder)?;
    let mut address = address(&api);
    if let Some(port) = port {
        address.set_port(port);
    }
    let listener = TcpListener::bind(address).map_err(|_| NotStarted::NoAddress)?;
    let ready = listener
        .set_nonblocking(true)
        .and_then(|()| listener.local_addr());
    let address = ready.map_err(|_| NotStarted::NoAddress)?;
    let language = pipeline.language();
    let open = !address.ip().is_loopback();
    let first = words::serving(reader.label(), address, open, language);
    let (send, jobs) = channel();
    let app = App {
        hosts: hosts(&api, address),
        pipeline,
        language,
        reader,
        book: Book::default(),
        inbox,
        jobs: Mutex::new(send.clone()),
    };
    Ok(Ready {
        app: Arc::new(app),
        listener,
        jobs,
        end: send,
        is_asked,
        first,
    })
}

/// Serves the folder until somebody asks to stop, and gives the exit code. `port` is used in the place of the
/// one of the settings, and `started` gets the address when the server listens.
pub fn serve(
    folder: &Path,
    port: Option<u16>,
    stop: &Stop,
    out: &mut dyn Write,
    started: &dyn Fn(SocketAddr),
) -> u8 {
    let system = crate::system_language();
    let pipeline = match Pipeline::open(folder) {
        Ok(pipeline) => pipeline,
        Err(error) => {
            let report = crate::unusable("serve", &error, system);
            let _ = out.write_all(report.text(system).as_bytes());
            return report.exit;
        }
    };
    let language = pipeline.language();
    let ready = match ready(pipeline, port) {
        Ok(ready) => ready,
        Err(NotStarted::Folder(error)) => {
            let report = crate::unusable("serve", &error, language);
            let _ = out.write_all(report.text(language).as_bytes());
            return report.exit;
        }
        Err(other) => {
            let text = match &other {
                NotStarted::NoToken => words::no_token(language),
                NotStarted::NoAddress => words::no_address(language),
                NotStarted::Unserved(why) => words::unserved(why, language),
                NotStarted::Folder(_) => "",
            };
            let _ = out.write_all(text.as_bytes());
            return crate::output::Exit::Failed.code();
        }
    };
    let runtime = tokio::runtime::Builder::new_current_thread();
    let Ok(runtime) = { runtime }.enable_io().enable_time().build() else {
        let _ = out.write_all(words::ended(language).as_bytes());
        return crate::output::Exit::Failed.code();
    };
    let _ = out
        .write_all(ready.first.as_bytes())
        .and_then(|()| out.flush());
    let Ready {
        app,
        listener,
        jobs,
        end,
        is_asked,
        ..
    } = ready;
    let folder: PathBuf = folder.to_path_buf();
    let is_done = AtomicBool::new(false);
    let served = std::thread::scope(|scope| {
        let worker = Arc::clone(&app);
        scope.spawn(move || work(&folder, stop, &jobs, &worker));
        scope.spawn(|| {
            while !stop.is_asked() && !is_done.load(Ordering::SeqCst) {
                std::thread::sleep(LOOK);
            }
            is_asked.store(true, Ordering::SeqCst);
        });
        let served = runtime.block_on(async {
            let address = listener.local_addr()?;
            let listener = tokio::net::TcpListener::from_std(listener)?;
            let router = Router::new().fallback(handle).with_state(Arc::clone(&app));
            let seen = Arc::clone(&is_asked);
            let until = async move {
                while !seen.load(Ordering::SeqCst) {
                    tokio::time::sleep(LOOK).await;
                }
            };
            started(address);
            axum::serve(listener, router)
                .with_graceful_shutdown(until)
                .await
        });
        is_done.store(true, Ordering::SeqCst);
        let _ = end.send(None);
        served
    });
    if served.is_err() {
        let _ = out.write_all(words::ended(language).as_bytes());
        return crate::output::Exit::Failed.code();
    }
    crate::output::Exit::Done.code()
}

/// Does `datasmith token`: makes a token and shows it one time, or removes all of them.
pub fn token(folder: &Path, word: Option<&str>, is_json: bool, out: &mut dyn Write) -> u8 {
    let system = crate::system_language();
    let failed = crate::output::Exit::Failed.code();
    let pipeline = match Pipeline::open(folder) {
        Ok(pipeline) => pipeline,
        Err(error) => {
            let report = crate::unusable("token", &error, system);
            let _ = out.write_all(report.text(system).as_bytes());
            return report.exit;
        }
    };
    let language = pipeline.language();
    let mut say = |text: &str| {
        let _ = out.write_all(text.as_bytes());
    };
    let of_folder = |error: &PipelineError| crate::unusable("token", error, language);
    let right = match word {
        Some("read") => Right::Read,
        Some("run") => Right::Run,
        Some("remove") => {
            return match tokens::remove_all(&pipeline) {
                Ok(count) if is_json => {
                    say(&format!("{}\n", json!({ "removed": count })));
                    0
                }
                Ok(count) => {
                    say(&words::removed(count, language));
                    0
                }
                Err(error) => {
                    let report = of_folder(&error);
                    say(&report.text(language));
                    report.exit
                }
            };
        }
        _ => {
            say(words::which_token(language));
            return failed;
        }
    };
    match tokens::create(&pipeline, right) {
        Ok(token) if is_json => {
            say(&format!("{}\n", json!({ "token": token, "right": right })));
            0
        }
        Ok(token) => {
            say(&words::made(&token, right, language));
            0
        }
        Err(tokens::TokenError::Folder(error)) => {
            let report = of_folder(&error);
            say(&report.text(language));
            report.exit
        }
        Err(other) => {
            say(&words::not_made(&other, language));
            failed
        }
    }
}
