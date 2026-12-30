//! The runs that a program started through the API, and the files that it sent. Only one run works at a time, and
//! the numbers of the runs live only as long as the program.

use super::problem::Problem;
use crate::output::Report;
use axum::body::{Body, HttpBody};
use ds_project::pipeline::{Pipeline, PipelineError};
use ds_recipe::place::Place;
use std::collections::BTreeMap;
use std::future::poll_fn;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Mutex;

/// How many ended runs the program remembers.
const REMEMBERED: usize = 50;
/// The longest name of a sent file, in bytes.
const LONGEST_NAME: usize = 200;
/// Signs that a file name cannot have on one of the systems.
const REFUSED_SIGNS: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// How a run goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunState {
    /// It works now.
    Working,
    /// It ended with this report.
    Ended(Report),
}

#[derive(Default)]
struct Known {
    last: u64,
    working: Option<u64>,
    ended: BTreeMap<u64, Report>,
}

/// The owner of the states of the runs.
#[derive(Default)]
pub struct Book(Mutex<Known>);

impl Book {
    /// Starts a run and gives its number.
    ///
    /// # Errors
    ///
    /// [`Problem::Working`] when a run works now.
    pub fn begin(&self) -> Result<u64, Problem> {
        let mut known = self.0.lock().map_err(|_| Problem::Unavailable)?;
        if known.working.is_some() {
            return Err(Problem::Working);
        }
        known.last += 1;
        known.working = Some(known.last);
        Ok(known.last)
    }

    /// Forgets a run that did not start, for example because its file did not arrive.
    pub fn give_up(&self, id: u64) {
        if let Ok(mut known) = self.0.lock()
            && known.working == Some(id)
        {
            known.working = None;
        }
    }

    /// Ends the run that works.
    pub fn end(&self, id: u64, report: Report) {
        let Ok(mut known) = self.0.lock() else {
            return;
        };
        if known.working == Some(id) {
            known.working = None;
            known.ended.insert(id, report);
            while known.ended.len() > REMEMBERED {
                known.ended.pop_first();
            }
        }
    }

    /// How a run goes, when the program remembers it.
    pub fn state(&self, id: u64) -> Option<RunState> {
        let known = self.0.lock().ok()?;
        if known.working == Some(id) {
            return Some(RunState::Working);
        }
        known.ended.get(&id).cloned().map(RunState::Ended)
    }
}

/// The folders of the project that take files, each with the identifier and the name of its source.
pub struct Inbox {
    folders: Vec<(String, String, PathBuf)>,
    /// The largest file, in bytes.
    limit: u64,
}

impl Inbox {
    /// Finds the folders.
    ///
    /// # Errors
    ///
    /// When the folder of the pipeline cannot be read.
    pub fn open(pipeline: &Pipeline, limit: u64) -> Result<Self, PipelineError> {
        let recipe = pipeline.recipe()?;
        let private = pipeline.private(&recipe)?;
        let sources = recipe.sources.iter().filter(|source| source.folder);
        let folders = sources.filter_map(|source| match private.places.get(&source.id)? {
            Place::File(folder) => {
                Some((source.id.to_string(), source.name.clone(), folder.clone()))
            }
            Place::Server(_) => None,
        });
        Ok(Self {
            folders: folders.collect(),
            limit,
        })
    }

    fn folder(&self, asked: Option<&str>) -> Result<&Path, Problem> {
        let mut fit = self
            .folders
            .iter()
            .filter(|(id, name, _)| asked.is_none_or(|asked| id == asked || name == asked));
        match (fit.next(), fit.next()) {
            (Some((_, _, folder)), None) => Ok(folder),
            _ => Err(Problem::NoSource),
        }
    }

    /// Takes the file of a request into the folder of a source. The file appears with its name only when it is
    /// complete, and never in the place of another file.
    ///
    /// # Errors
    ///
    /// When the name cannot be used, the file is too large, or the folder does not take it.
    pub async fn take(
        &self,
        name: &str,
        source: Option<&str>,
        length: Option<u64>,
        mut body: Body,
    ) -> Result<(), Problem> {
        if !is_usable(name) {
            return Err(Problem::BadName);
        }
        let folder = self.folder(source)?;
        if length.is_some_and(|length| length > self.limit) {
            return Err(Problem::TooLarge);
        }
        let place = folder.join(name);
        if place.symlink_metadata().is_ok() {
            return Err(Problem::Exists);
        }
        // A name with a point at the start is not a file of the source, so no run reads a half file.
        let made = tempfile::Builder::new()
            .prefix(".sent-")
            .tempfile_in(folder);
        let mut file = made.map_err(|_| Problem::Unavailable)?;
        let mut size: u64 = 0;
        while let Some(frame) = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await {
            let frame = frame.map_err(|_| Problem::Unavailable)?;
            let Ok(bytes) = frame.into_data() else {
                continue;
            };
            size = size.saturating_add(bytes.len() as u64);
            if size > self.limit {
                return Err(Problem::TooLarge);
            }
            let written = file.write_all(&bytes);
            written.map_err(|_| Problem::Unavailable)?;
        }
        if size == 0 {
            return Err(Problem::BadName);
        }
        let synced = file.as_file().sync_all();
        synced.map_err(|_| Problem::Unavailable)?;
        match file.persist_noclobber(&place) {
            Ok(_) => Ok(()),
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => Err(Problem::Exists),
            Err(_) => Err(Problem::Unavailable),
        }
    }
}

/// True when a name is only the name of a file that a source reads, on every system.
fn is_usable(name: &str) -> bool {
    let is_plain = !name
        .chars()
        .any(|sign| sign.is_control() || REFUSED_SIGNS.contains(&sign));
    let is_shown = !name.starts_with('.') && !name.starts_with("~$");
    let is_whole = !name.ends_with(['.', ' ']) && !name.starts_with(' ');
    let is_short = !name.is_empty() && name.len() <= LONGEST_NAME;
    is_plain && is_shown && is_whole && is_short && ds_run::folder::is_read(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sent_file_needs_a_name_that_is_only_a_name() {
        for good in ["sales.csv", "Ventas de marzo.xlsx", "año 2026.CSV"] {
            assert!(is_usable(good), "{good}");
        }
        let long = format!("{}.csv", "a".repeat(LONGEST_NAME));
        let bad = [
            "",
            "sales",
            "sales.exe",
            "../sales.csv",
            "a/b.csv",
            "a\\b.csv",
            "C:x.csv",
            ".hidden.csv",
            "~$open.xlsx",
            "a\n.csv",
            "a.csv ",
            " a.csv",
            "a.csv.",
            "a?.csv",
            &long,
        ];
        for bad in bad {
            assert!(!is_usable(bad), "{bad}");
        }
    }

    #[test]
    fn only_one_run_works_at_a_time() {
        let book = Book::default();
        let first = book.begin().unwrap();
        assert_eq!(book.begin(), Err(Problem::Working));
        assert_eq!(book.state(first), Some(RunState::Working));
        let report = Report {
            command: "run",
            exit: 0,
            message: None,
            parts: Vec::new(),
        };
        book.end(first, report.clone());
        assert_eq!(book.state(first), Some(RunState::Ended(report)));
        let second = book.begin().unwrap();
        assert_ne!(first, second);
        book.give_up(second);
        assert_eq!(book.state(second), None);
        assert!(book.begin().is_ok());
    }
}
