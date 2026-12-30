//! One piece of long work: its state, how far it is, and a way to stop it.

use crate::RunError;
use crate::copies::{Copies, Passwords};
use ds_engine::{Stopper, Work};
use ds_import::Watch;
use ds_import::watch::Progress;
use std::panic::{self, AssertUnwindSafe, Location, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

/// Where the work is. It only goes forward, and an end never changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// It reads files.
    Reading,
    /// It converts values and decides about rows.
    Preparing,
    /// It looks at the result.
    Checking,
    /// It writes to the destination.
    Saving,
    /// It is complete.
    Finished,
    /// It waits for an answer of a person. The destination did not change.
    NeedsDecision,
    /// Something is wrong. The destination did not change.
    Failed,
    /// A person stopped it. The destination did not change.
    Cancelled,
}

impl State {
    /// True when nothing more happens.
    #[must_use]
    pub const fn is_end(self) -> bool {
        matches!(
            self,
            Self::Finished | Self::NeedsDecision | Self::Failed | Self::Cancelled
        )
    }
}

/// The work of one thread. Other threads ask for its state and can stop it, but only the work changes the state.
pub struct Run {
    state: Mutex<State>,
    watch: Arc<Watch>,
    stopper: Stopper,
    copies: Copies,
}

impl Run {
    /// Work that will use this connection.
    #[must_use]
    pub fn new(work: &Work) -> Self {
        Self {
            state: Mutex::new(State::Reading),
            watch: Arc::default(),
            stopper: work.stopper(),
            copies: Copies::new(work.folder().to_owned()),
        }
    }

    /// Lets the run connect to the servers of its sources. `project` names the project in the tables that it made
    /// there, so that its results do not become a source.
    #[must_use]
    pub fn with_servers(mut self, project: String, passwords: Passwords) -> Self {
        self.copies.connect(project, passwords);
        self
    }

    /// From now on the run reads the servers of its sources again, and not the copy of an earlier job.
    pub fn read_servers_again(&self) {
        self.copies.renew();
    }

    pub(crate) const fn copies(&self) -> &Copies {
        &self.copies
    }

    /// Where the work is.
    #[must_use]
    pub fn state(&self) -> State {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How far the present state is: bytes and rows of a file, or cells that were converted.
    #[must_use]
    pub fn progress(&self) -> Progress {
        if self.state() == State::Reading {
            return self.watch.progress();
        }
        let (done, all) = self.stopper.progress();
        Progress { done, all, rows: 0 }
    }

    /// Stops the work soon.
    pub fn stop(&self) {
        self.watch.stop();
        self.stopper.stop();
    }

    /// What the reader of a file needs, to say how far it is and to stop.
    #[must_use]
    pub fn watch(&self) -> Arc<Watch> {
        Arc::clone(&self.watch)
    }

    /// Goes to a later state. Work with several files stays in the later state when it reads the next one.
    pub(crate) fn go(&self, next: State) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.is_end() && next > *state {
            *state = next;
        }
    }

    /// Ends the work because it needs an answer of a person.
    pub(crate) fn wait(&self) {
        self.go(State::NeedsDecision);
    }

    /// Does the work and gives it its end. A mistake of the program is a failure of the work, and not of the app.
    ///
    /// # Errors
    ///
    /// The error of the work.
    pub fn work<T>(&self, job: impl FnOnce(&Self) -> Result<T, RunError>) -> Result<T, RunError> {
        let result = catch_unwind(AssertUnwindSafe(|| job(self))).unwrap_or(Err(RunError::Broken));
        self.go(match &result {
            Ok(_) => State::Finished,
            Err(error) if error.is_stopped() => State::Cancelled,
            Err(_) => State::Failed,
        });
        result
    }
}

fn mistake(place: Option<&Location<'_>>) -> String {
    place.map_or_else(
        || "The program made a mistake".to_owned(),
        |place| format!("The program made a mistake at {place}"),
    )
}

/// Makes a mistake of the program say its place and never its message, because the message can have a value of a
/// person. Each program calls it one time, at its start.
pub fn hide_messages() {
    panic::set_hook(Box::new(|about| eprintln!("{}", mistake(about.location()))));
}
