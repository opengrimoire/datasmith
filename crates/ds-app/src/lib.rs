//! The commands of the app, without a window.
//!
//! The interface sends a name and an input, and it gets an output or a [`Problem`]. The window, the tests of the
//! interface and the scenario all use [`App::call`], so there is one way in.

mod changes;
mod column;
mod commands;
mod drafts;
mod example;
mod overview;
mod problem;
mod projects;
mod saving;
mod session;
mod table;
mod view;
mod worker;

pub use ds_run::run::hide_messages;
pub use problem::{DestinationProblem, FileProblem, Problem};

use ds_engine::Resources;
use ds_project::store::Store;
use session::Session;
use std::path::PathBuf;
use std::sync::{PoisonError, RwLock};

/// What the engine can use at most.
const RESOURCES: Resources = Resources {
    memory_mb: 512,
    threads: 2,
    disk_mb: 4096,
};

/// The folders of the app on this computer.
#[derive(Clone, Debug)]
pub struct Folders {
    /// For what must stay: projects and their values.
    pub data: PathBuf,
    /// For what the app can make again.
    pub cache: PathBuf,
    /// For the results of files that the app made, such as the examples.
    pub documents: PathBuf,
}

/// The state of the app. It has one owner, and every command borrows it. One project is open at a time.
pub struct App {
    folders: Folders,
    store: Store,
    resources: Resources,
    open: RwLock<Option<Session>>,
}

impl App {
    /// An app without an open project.
    #[must_use]
    pub fn new(folders: Folders) -> Self {
        Self {
            store: Store::new(folders.data.clone(), folders.cache.clone()),
            folders,
            resources: RESOURCES,
            open: RwLock::new(None),
        }
    }

    /// Runs something with the open project.
    pub(crate) fn with<T>(
        &self,
        job: impl FnOnce(&Session) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let open = self.open.read().unwrap_or_else(PoisonError::into_inner);
        job(open.as_ref().ok_or(Problem::NothingOpen)?)
    }

    /// Closes the open project, and puts another one in its place.
    pub(crate) fn switch(
        &self,
        next: impl FnOnce() -> Result<Option<Session>, Problem>,
    ) -> Result<(), Problem> {
        let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = open.take() {
            session.close()?;
        }
        *open = next()?;
        Ok(())
    }
}

/// The working data is closed before the program ends.
impl Drop for App {
    fn drop(&mut self) {
        // Nobody is there to hear about a problem. The decisions are on the disk already.
        let _ = self.switch(|| Ok(None));
    }
}
