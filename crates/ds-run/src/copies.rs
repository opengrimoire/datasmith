//! Copies of the tables of servers. Every job reads the copy, so all of them see the same rows and only one of them
//! needs the connection.

use crate::RunError;
use crate::run::Run;
use ds_engine::EngineError;
use ds_import::copy::{CopiedColumn, CopyError, CopyWriter};
use ds_import::database::{LeftOut, Link, Links, WhyOut};
use ds_import::{Limits, ReadError, Source};
use ds_postgres::{Part, Password, PostgresError, Purpose, SourceTable, Stop, Unread, connect};
use ds_recipe::place::Server;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

const START: &str = "server-";
const END: &str = ".copy";

/// Finds the password for a server.
pub type Passwords = Arc<dyn Fn(&Server) -> Password + Send + Sync>;

/// How a run reads servers.
pub(crate) struct Copies {
    folder: PathBuf,
    project: String,
    passwords: Option<Passwords>,
    /// The copies of this run, or `None` when it can use older ones.
    made: Mutex<Option<BTreeSet<PathBuf>>>,
}

impl Copies {
    pub(crate) const fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            project: String::new(),
            passwords: None,
            made: Mutex::new(None),
        }
    }

    pub(crate) fn connect(&mut self, project: String, passwords: Passwords) {
        self.project = project;
        self.passwords = Some(passwords);
    }

    /// From now on the run reads each server one time again.
    pub(crate) fn renew(&self) {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.get_or_insert_default();
    }

    fn is_old(&self, place: &Path) -> bool {
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        made.as_ref().is_some_and(|made| !made.contains(place))
    }

    fn remember(&self, place: PathBuf) {
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(made) = made.as_mut() {
            made.insert(place);
        }
    }
}

/// Opens the tables of a server. It connects when there is no copy, or when the run needs a new one.
pub(crate) fn open(run: &Run, server: &Server, limits: Limits) -> Result<Source, RunError> {
    let copies = run.copies();
    let place = copies.folder.join(name(server));
    if !copies.is_old(&place) {
        match Source::open_copy(&place, run.watch()) {
            Err(ReadError::Gone | ReadError::Broken) => {}
            opened => return Ok(opened?),
        }
    }
    make(run, server, (&place, limits))?;
    copies.remember(place.clone());
    Ok(Source::open_copy(&place, run.watch())?)
}

/// The name of the copy. It says nothing about the server.
fn name(server: &Server) -> String {
    let mut hash = Sha256::new();
    let port = server.port.to_string();
    let host = server.host.to_ascii_lowercase();
    for part in [&host, &port, &server.database, &server.schema] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    let text: String = hash
        .finalize()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{START}{text}{END}")
}

/// Removes the copies of servers that are not a source anymore.
pub fn tidy_copies<'a>(folder: &Path, used: impl IntoIterator<Item = &'a Server>) {
    let used: BTreeSet<String> = used.into_iter().map(name).collect();
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let is_copy = name
            .to_str()
            .is_some_and(|name| name.starts_with(START) && !used.contains(name));
        if is_copy {
            // The next time looks again.
            let _ = fs::remove_file(file.path());
        }
    }
}

/// Removes the copy of a server, so that the next job reads the server again.
///
/// # Errors
///
/// When the system does not let us remove it.
pub fn forget_copy(folder: &Path, server: &Server) -> std::io::Result<()> {
    match fs::remove_file(folder.join(name(server))) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Why a copy was not made.
enum Failure {
    Server(PostgresError),
    Copy(CopyError),
}

impl From<PostgresError> for Failure {
    fn from(error: PostgresError) -> Self {
        Self::Server(error)
    }
}

impl From<CopyError> for Failure {
    fn from(error: CopyError) -> Self {
        Self::Copy(error)
    }
}

impl From<Failure> for RunError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Server(error) => error.into(),
            Failure::Copy(CopyError::Storage) => EngineError::Storage.into(),
            Failure::Copy(CopyError::TooLarge) => ReadError::TooLarge.into(),
            Failure::Copy(CopyError::Stopped) => ReadError::Stopped.into(),
        }
    }
}

fn make(run: &Run, server: &Server, (place, limits): (&Path, Limits)) -> Result<(), RunError> {
    let copies = run.copies();
    let watch = run.watch();
    let stop: Stop = Arc::new(move || watch.is_stopped());
    let password = copies.passwords.as_ref().map(|find| find(server));
    let password = password.unwrap_or_default();
    let mut session = connect(server, &password, Purpose::Source, stop)?;
    let result = write(
        run,
        &mut session,
        (server, &copies.project),
        (place, limits),
    );
    session.close();
    Ok(result?)
}

fn write(
    run: &Run,
    session: &mut ds_postgres::Session,
    (server, project): (&Server, &str),
    (place, limits): (&Path, Limits),
) -> Result<(), Failure> {
    let mut writer = CopyWriter::new(place, limits, run.watch())?;
    let home = (server.schema.as_str(), project);
    ds_postgres::read(session, home, limits.cell_bytes, |part| {
        match part {
            Part::Unread { table, column, why } => writer.leave_out(LeftOut {
                table: table.to_owned(),
                column: column.map(ToOwned::to_owned),
                why: why_out(why),
            }),
            Part::Table(table) => {
                let (columns, links) = described(table);
                writer.table(table.name.clone(), columns, links)?;
            }
            Part::Row(cells) => writer.row(cells.iter().copied())?,
        }
        Ok::<_, Failure>(())
    })?;
    Ok(writer.finish()?)
}

const fn why_out(why: Unread) -> WhyOut {
    match why {
        Unread::View => WhyOut::View,
        Unread::Foreign => WhyOut::Virtual,
        Unread::Empty => WhyOut::Empty,
        Unread::Denied => WhyOut::Denied,
        Unread::Hidden => WhyOut::Hidden,
        Unread::Content => WhyOut::Content,
    }
}

fn described(table: &SourceTable) -> (Vec<CopiedColumn>, Links) {
    let columns = table.columns.iter().map(|column| CopiedColumn {
        name: column.name.clone(),
        kind: column.kind,
        decimals: column.decimals,
    });
    let references = table.references.iter().map(|one| Link {
        columns: one.columns.clone(),
        table: one.table.clone(),
        to: one.to.clone(),
    });
    let links = Links {
        key: table.key.clone(),
        references: references.collect(),
        positions: Vec::new(),
    };
    (columns.collect(), links)
}
