//! The commands of the app, without a window.
//!
//! The interface sends a name and an input, and it gets an output or a [`Problem`]. The window, the tests of the
//! interface and the scenario all use [`App::call`], so there is one way in.

mod asking;
mod changes;
mod column;
mod commands;
mod destination;
mod drafts;
mod example;
mod formula;
mod helper;
pub mod licenses;
mod local_api;
mod overview;
mod pipeline;
mod problem;
mod projects;
mod proposals;
mod protecting;
mod rules;
mod saving;
mod schedule;
mod server;
mod session;
mod steps;
mod suggestions;
mod table;
mod unions;
mod values;
mod view;
mod worker;

pub use asking::{HelperProblem, requests_to_a_model};
pub use ds_run::run::hide_messages;
pub use formula::{FormulaFault, FormulaNeed};
pub use problem::{DestinationProblem, FileProblem, Problem};

use ds_engine::Resources;
use ds_project::schedule::{Scheduler, System};
use ds_project::store::Store;
use session::Session;
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock};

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
    /// The program `datasmith`, which a folder gets to run without the app.
    runner: Option<PathBuf>,
    /// What installs the schedule of a project for this user.
    scheduler: Arc<dyn Scheduler>,
    /// The file with the licenses of the packages inside the app, which an installed app has.
    licenses: Option<PathBuf>,
    open: RwLock<Option<Session>>,
}

/// The program `datasmith`, when it is beside this program.
fn beside_app() -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?;
    let program = app.parent()?.join(ds_cli::guide::PROGRAM);
    program.is_file().then_some(program)
}

impl App {
    /// An app without an open project.
    #[must_use]
    pub fn new(folders: Folders) -> Self {
        Self {
            store: Store::new(folders.data.clone(), folders.cache.clone()),
            folders,
            resources: RESOURCES,
            runner: beside_app(),
            scheduler: Arc::new(System),
            licenses: licenses::installed(),
            open: RwLock::new(None),
        }
    }

    /// Takes the program `datasmith` from this place, and not from the folder of the app.
    #[must_use]
    pub fn with_runner(mut self, runner: PathBuf) -> Self {
        self.runner = Some(runner);
        self
    }

    /// Takes the licenses of the included packages from this file, and not from the place of an installed app.
    #[must_use]
    pub fn with_licenses(mut self, licenses: PathBuf) -> Self {
        self.licenses = Some(licenses);
        self
    }

    /// Gives the schedules to this scheduler, and not to the system of the computer. The tests and the tries of
    /// the interface use it, so that they never install anything for the person.
    #[must_use]
    pub fn with_scheduler(mut self, scheduler: Arc<dyn Scheduler>) -> Self {
        self.scheduler = scheduler;
        self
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
    ///
    /// The decisions are on the disk before this. A project that cannot tidy up is closed too, so its problem does not
    /// keep the person from the next one.
    pub(crate) fn switch(
        &self,
        next: impl FnOnce() -> Result<Session, Problem>,
    ) -> Result<(), Problem> {
        let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = open.take() {
            let _ = session.close();
        }
        *open = Some(next()?);
        Ok(())
    }

    /// Closes the open project, if there is one. A problem says what could not be put in order; the project is closed
    /// in any case.
    ///
    /// # Errors
    ///
    /// When the folder of the project cannot be written, or the work ended with an error of the app.
    pub fn close(&self) -> Result<(), Problem> {
        let mut open = self.open.write().unwrap_or_else(PoisonError::into_inner);
        open.take().map_or(Ok(()), Session::close)
    }

    /// True when a run waits or works. It never waits for a project that opens or closes.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        let open = self.open.try_read();
        open.is_ok_and(|open| {
            open.as_ref()
                .is_some_and(|session| session.state().is_saving())
        })
    }
}

/// The working data is closed before the program ends.
impl Drop for App {
    fn drop(&mut self) {
        // Nobody is there to hear about a problem. The decisions are on the disk already.
        let _ = self.close();
    }
}
