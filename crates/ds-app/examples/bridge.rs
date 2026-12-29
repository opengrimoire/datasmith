//! The commands of the app for a browser, only to develop and test the interface.
//!
//! The window of the app does not use it, and it is not in the packages. It accepts requests from this computer, with
//! a token, and from the page of the development server only. That server adds the token, so the page never knows it.
//!
//! - `DATASMITH_BRIDGE_TOKEN`: the token, at least 16 characters.
//! - `DATASMITH_BRIDGE_ORIGIN`: the address of the page.
//! - `DATASMITH_BRIDGE_PORT`: the port.
//! - `DATASMITH_BRIDGE_HOME`: a folder for the projects. Without it, they are gone when the bridge stops.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use ds_app::{App, Folders, Problem};
use ds_project::schedule::Memory;
use serde_json::Value;
use std::error::Error;
use std::ffi::OsStr;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The largest file that a test can send.
const LARGEST: usize = 256 * 1024 * 1024;
const SHORTEST_TOKEN: usize = 16;

struct Bridge {
    app: App,
    files: PathBuf,
    count: AtomicU32,
    token: String,
    origin: String,
}

/// True when a request has the token and comes from the page of the development server.
fn is_known(bridge: &Bridge, headers: &HeaderMap) -> bool {
    let header = |name| {
        let value = headers.get(name);
        value.and_then(|value| value.to_str().ok()).unwrap_or("")
    };
    header(header::AUTHORIZATION) == bridge.token && header(header::ORIGIN) == bridge.origin
}

/// Refuses everything else.
async fn check(State(bridge): State<Arc<Bridge>>, request: Request, next: Next) -> Response {
    if is_known(&bridge, request.headers()) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

/// Runs something that takes long outside of the threads that answer.
async fn away<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
) -> Result<T, Problem> {
    let result = tokio::task::spawn_blocking(work).await;
    result.unwrap_or(Err(Problem::Internal))
}

fn answer(result: Result<Value, Problem>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(problem) => (StatusCode::UNPROCESSABLE_ENTITY, Json(problem)).into_response(),
    }
}

async fn call(
    State(bridge): State<Arc<Bridge>>,
    Path(name): Path<String>,
    body: Bytes,
) -> Response {
    let run = move || {
        let input = serde_json::from_slice(&body).map_err(|_| Problem::Request)?;
        bridge.app.call(&name, input)
    };
    answer(away(run).await)
}

/// Keeps a file, because a browser does not say where it is.
async fn keep(
    State(bridge): State<Arc<Bridge>>,
    Path(name): Path<String>,
    body: Bytes,
) -> Response {
    let run = move || {
        let number = bridge.count.fetch_add(1, Ordering::Relaxed);
        let folder = bridge.files.join(number.to_string());
        let path = write(&folder, &name, &body)?;
        Ok(path.to_string_lossy().into())
    };
    answer(away(run).await)
}

/// Keeps a file of a folder, and gives the place of the folder. The files of one folder have the same key.
async fn keep_in_folder(
    State(bridge): State<Arc<Bridge>>,
    Path((key, folder, name)): Path<(String, String, String)>,
    body: Bytes,
) -> Response {
    let run = move || {
        let folder = bridge.files.join(plain(&key)?).join(plain(&folder)?);
        write(&folder, &name, &body)?;
        Ok(folder.to_string_lossy().into())
    };
    answer(away(run).await)
}

/// A name without a way to another folder.
fn plain(name: &str) -> Result<&OsStr, Problem> {
    let is_plain = |plain: &&OsStr| *plain == name;
    let plain = FilePath::new(name).file_name().filter(is_plain);
    plain.ok_or(Problem::Request)
}

fn write(folder: &FilePath, name: &str, body: &[u8]) -> Result<PathBuf, Problem> {
    let path = folder.join(plain(name)?);
    std::fs::create_dir_all(folder).map_err(|_| Problem::Folder)?;
    std::fs::write(&path, body).map_err(|_| Problem::Folder)?;
    Ok(path)
}

fn variable(name: &str) -> Result<String, Box<dyn Error>> {
    std::env::var(name).map_err(|_| format!("{name} is missing").into())
}

/// The program `datasmith` of the same build. An example is one folder under it.
fn runner() -> Option<PathBuf> {
    let example = std::env::current_exe().ok()?;
    let program = example.parent()?.parent()?.join(ds_cli::guide::PROGRAM);
    program.is_file().then_some(program)
}

fn main() -> Result<(), Box<dyn Error>> {
    let token = variable("DATASMITH_BRIDGE_TOKEN")?;
    if token.len() < SHORTEST_TOKEN {
        return Err("The token is too short".into());
    }
    let address = SocketAddr::from((
        Ipv4Addr::LOCALHOST,
        variable("DATASMITH_BRIDGE_PORT")?.parse()?,
    ));
    let temporary = tempfile::tempdir()?;
    let home = std::env::var_os("DATASMITH_BRIDGE_HOME")
        .map_or_else(|| temporary.path().to_owned(), PathBuf::from);
    // A try of the interface never installs a schedule for the person.
    let app = App::new(Folders {
        data: home.join("data"),
        cache: home.join("cache"),
        documents: home.clone(),
    })
    .with_scheduler(Arc::new(Memory::default()));
    let bridge = Arc::new(Bridge {
        app: match runner() {
            Some(runner) => app.with_runner(runner),
            None => app,
        },
        files: temporary.path().join("files"),
        count: AtomicU32::new(0),
        token: format!("Bearer {token}"),
        origin: variable("DATASMITH_BRIDGE_ORIGIN")?,
    });
    let routes = Router::new()
        .route("/call/{name}", post(call))
        .route("/files/{name}", post(keep))
        .route("/folders/{key}/{folder}/{name}", post(keep_in_folder))
        .layer(DefaultBodyLimit::max(LARGEST))
        .layer(middleware::from_fn_with_state(Arc::clone(&bridge), check))
        .with_state(bridge);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_io()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(address).await?;
        axum::serve(listener, routes).await
    })?;
    Ok(())
}
