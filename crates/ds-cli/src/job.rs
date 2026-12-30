//! Runs the parts of a pipeline folder: its destination, and then each protected copy that has a place.

use crate::told::Notice;
use ds_engine::{EngineError, Resources, Work};
use ds_import::Limits;
use ds_project::pipeline::{Pipeline, PipelineError, Thing, kept_key};
use ds_protect::key::Key;
use ds_recipe::check::check_with;
use ds_recipe::copies::{Language, ProtectedCopy};
use ds_recipe::formula;
use ds_recipe::ids::{CopyId, TableId};
use ds_recipe::place::{Place, Server};
use ds_recipe::recipe::Recipe;
use ds_run::compare::Accepted;
use ds_run::copies::Passwords;
use ds_run::prepare::{Context, Snapshot};
use ds_run::protect::save as copy;
use ds_run::run::Run;
use ds_run::save::{self, Decision, Learned, Target, Trial};
use ds_run::tables::Count;
use ds_run::{Password, RunError};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The state file with what a person accepted in the terminal.
pub const ANSWERS: &str = "answers";
/// The state file with the open question.
pub const QUESTION: &str = "question";
/// The state file with what each copy was made from.
const MADE: &str = "made";
/// The file of the working data.
const WORK_FILE: &str = "work.duckdb";
/// The folder for the pages about a destination that is a server.
const PAGES: &str = "pages";
/// What the working data can use of the computer.
const RESOURCES: Resources = Resources {
    memory_mb: 512,
    threads: 2,
    disk_mb: 4096,
};

/// A part of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    /// The tables of the project.
    Destination,
    /// A protected copy.
    Copy(CopyId),
}

/// The open question of a folder, as `state/question.json` has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Question {
    /// The part that asked.
    pub part: Part,
    /// What it asks.
    pub notice: Notice,
}

impl Question {
    /// A short mark of a question. An answer that names a mark counts only for the question with this mark, so
    /// an answer never goes to a question that the person did not read.
    #[must_use]
    pub fn mark(part: Part, notice: &Notice) -> String {
        let written = serde_json::to_vec(&(part, notice)).unwrap_or_default();
        let digest = Sha256::digest(&written);
        let mut text = String::new();
        for byte in digest.iter().take(8) {
            let _ = write!(text, "{byte:02x}");
        }
        text
    }
}

/// What a copy was made from. While nothing of it changes, a run does not write the copy again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Made {
    /// The revision of the folder.
    revision: u64,
    /// When the destination was saved the last time.
    saved: Timestamp,
    /// Where the copy is.
    place: Place,
}

/// How far a command goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// It reads and compares, and stops before the destination changes.
    Check,
    /// It saves.
    Run,
}

/// Why a copy was not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Columns are new or not confirmed, or a method cannot protect its column.
    Blocks(usize),
    /// Nobody accepted the risk of the copy in the app.
    NotAccepted,
    /// The copy would be worse than what a person accepted.
    Worse,
    /// The place is the one of the original.
    Original,
    /// The place has things of others.
    Shared,
}

/// How a part ended.
#[derive(Debug)]
pub enum Ended {
    /// The destination has the tables.
    Saved(Vec<(TableId, Count)>),
    /// A run would save these tables.
    Ready(Vec<(TableId, Count)>),
    /// The destination has these files already.
    NothingNew,
    /// The place of the copy has it now.
    Copied(Vec<(TableId, u64)>),
    /// A run would write the copy.
    WouldCopy(Vec<(TableId, u64)>),
    /// A person must decide.
    Waits(Box<Decision>),
    /// The copy must not be written like this.
    Refused(Refused),
    /// The work failed.
    Failed(RunError),
    /// The folder cannot be used.
    Folder(PipelineError),
    /// A person or the system stopped the work.
    Stopped,
}

impl From<RunError> for Ended {
    fn from(error: RunError) -> Self {
        if error.is_stopped() {
            Self::Stopped
        } else {
            Self::Failed(error)
        }
    }
}

impl From<PipelineError> for Ended {
    fn from(error: PipelineError) -> Self {
        Self::Folder(error)
    }
}

impl Ended {
    /// True when the next part can start.
    #[must_use]
    pub const fn is_good(&self) -> bool {
        matches!(
            self,
            Self::Saved(_)
                | Self::Ready(_)
                | Self::NothingNew
                | Self::Copied(_)
                | Self::WouldCopy(_)
        )
    }
}

/// Stops the work when a person or the system asks for it.
#[derive(Default)]
pub struct Stop {
    is_asked: AtomicBool,
    run: Mutex<Option<Arc<Run>>>,
}

impl Stop {
    /// Stops the work soon. It returns true when somebody asked for it before.
    pub fn now(&self) -> bool {
        let was_asked = self.is_asked.swap(true, Ordering::SeqCst);
        if let Ok(run) = self.run.lock()
            && let Some(run) = run.as_ref()
        {
            run.stop();
        }
        was_asked
    }

    /// True when somebody asked to stop.
    pub fn is_asked(&self) -> bool {
        self.is_asked.load(Ordering::SeqCst)
    }

    fn watch(&self, run: &Arc<Run>) {
        if let Ok(mut known) = self.run.lock() {
            *known = Some(Arc::clone(run));
        }
        if self.is_asked() {
            run.stop();
        }
    }
}

/// The work of one command on a folder. The command holds the lock of the folder while it lives.
pub struct Job<'a> {
    pipeline: &'a Pipeline,
    stop: &'a Stop,
    work: Work,
    run: Arc<Run>,
    snapshot: Snapshot,
    context: Context,
    /// What a person accepted in the terminal.
    pub accepted: Accepted,
    /// The database changed in this job, or a check found that it would. Its copies are made again.
    is_fresh: bool,
}

/// Opens the working data. It only has what the files give, so a damaged one starts again.
fn open_work(pipeline: &Pipeline) -> Result<Work, PipelineError> {
    let folder = pipeline.working();
    let storage = |_| PipelineError::Storage;
    std::fs::create_dir_all(&folder).map_err(storage)?;
    match Work::open(&folder, WORK_FILE, RESOURCES) {
        Err(EngineError::Storage) => {
            std::fs::remove_dir_all(&folder).map_err(storage)?;
            std::fs::create_dir_all(&folder).map_err(storage)?;
            Work::open(&folder, WORK_FILE, RESOURCES).map_err(|_| PipelineError::Storage)
        }
        opened => opened.map_err(|_| PipelineError::Storage),
    }
}

/// The year of today, for the guesses about dates.
fn context() -> Context {
    let year = jiff::ZonedDateTime::now().year();
    Context {
        limits: Limits::default(),
        this_year: u16::try_from(year).unwrap_or_default(),
    }
}

const fn pages_language(language: Language) -> formula::Language {
    match language {
        Language::Es => formula::Language::Spanish,
        Language::En => formula::Language::English,
    }
}

impl<'a> Job<'a> {
    /// Reads the folder and opens its working data.
    ///
    /// # Errors
    ///
    /// When the folder cannot be used: a file is damaged, a place or a password is missing.
    pub fn open(pipeline: &'a Pipeline, stop: &'a Stop) -> Result<Self, PipelineError> {
        let recipe = pipeline.recipe()?;
        let private = pipeline.private(&recipe)?;
        let checked = check_with(&recipe, &private).map_err(|_| PipelineError::Faults)?;
        let mut known: Vec<(Server, Password)> = Vec::new();
        for (source, place) in &private.places {
            if let Place::Server(server) = place {
                let password = pipeline.password(Thing::Source(*source))?;
                let password = password.map(Password::new).unwrap_or_default();
                known.push((server.clone(), password));
            }
        }
        // Without a password, the server says what is missing.
        let passwords: Passwords = Arc::new(move |server| {
            let mut known = known.iter();
            let found = known.find(|(one, _)| one == server);
            found
                .map(|(_, password)| password.clone())
                .unwrap_or_default()
        });
        let accepted = pipeline.read_state::<Accepted>(ANSWERS)?;
        let work = open_work(pipeline)?;
        let run = Run::new(&work).with_servers(recipe.id.to_string(), passwords);
        let run = Arc::new(run);
        stop.watch(&run);
        Ok(Self {
            pipeline,
            stop,
            work,
            run,
            snapshot: Snapshot {
                recipe: Arc::new(recipe),
                checked: Arc::new(checked),
                private: Arc::new(private),
            },
            context: context(),
            accepted: accepted.unwrap_or_default(),
            is_fresh: false,
        })
    }

    /// The recipe of the folder.
    #[must_use]
    pub fn recipe(&self) -> &Recipe {
        &self.snapshot.recipe
    }

    /// The parts that have a place in the settings, in the order of a run.
    #[must_use]
    pub fn parts(&self) -> Vec<Part> {
        let private = &self.snapshot.private;
        let destination = private.destination.as_ref().map(|_| Part::Destination);
        let copies = self.snapshot.recipe.copies.iter();
        let copies = copies.filter(|copy| private.copies.contains_key(&copy.id));
        let copies = copies.map(|copy| Part::Copy(copy.id));
        destination.into_iter().chain(copies).collect()
    }

    /// Does all parts, and stops at the first one that does not end well. The open question of the folder is the one
    /// of this work, or none.
    pub fn all(&mut self, depth: Depth) -> Vec<(Part, Ended)> {
        let parts = self.parts();
        if let Some((part, error)) = self.unready() {
            return vec![(part, Ended::Folder(error))];
        }
        let mut ends = Vec::new();
        for part in parts {
            let ended = self.part(part, depth);
            let is_good = ended.is_good();
            ends.push((part, ended));
            if !is_good {
                break;
            }
        }
        if let Err(error) = self.keep_question(ends.last()) {
            ends.push((Part::Destination, Ended::Folder(error)));
        }
        let is_done = depth == Depth::Run && ends.iter().all(|(_, ended)| ended.is_good());
        if is_done && let Err(error) = self.forget_accepted() {
            ends.push((Part::Destination, Ended::Folder(error)));
        }
        ends
    }

    /// The first part that the folder does not let work, and why. A missing key of a copy must not stop the run
    /// after the database changed, so no part starts then.
    #[must_use]
    pub fn unready(&self) -> Option<(Part, PipelineError)> {
        let parts = self.parts().into_iter();
        let mut unready = parts.filter_map(|part| Some((part, self.ready(part).err()?)));
        unready.next()
    }

    /// What a person accepted counts until a run ends well. An answer that no run needed must not wait for the
    /// day when the same content comes again.
    fn forget_accepted(&mut self) -> Result<(), PipelineError> {
        self.accepted = Accepted::default();
        self.pipeline.remove_state(ANSWERS)
    }

    /// Checks what a part needs from the folder: its place, the folder of its file, its password and its key.
    fn ready(&self, part: Part) -> Result<(), PipelineError> {
        let private = &self.snapshot.private;
        let (thing, place) = match part {
            Part::Destination => (Thing::Destination, private.destination.as_ref()),
            Part::Copy(id) => (Thing::Copy(id), private.copies.get(&id)),
        };
        let place = place.ok_or(PipelineError::NoPlace(thing))?;
        Pipeline::has_folder_of(thing, place)?;
        self.password(thing, place)?;
        if let Part::Copy(id) = part {
            let mut copies = self.snapshot.recipe.copies.iter();
            let protected = copies.find(|copy| copy.id == id);
            if protected.and_then(|copy| kept_key(copy.key)).is_some() {
                self.pipeline.key(id)?;
            }
        }
        Ok(())
    }

    /// What a copy would be made from now. `None` when the project has no saved database to compare with.
    fn made_from(&self, place: &Place) -> Result<Option<Made>, PipelineError> {
        let Some(destination) = self.snapshot.private.destination.as_ref() else {
            return Ok(None);
        };
        let saved = save::last_saved_at(&self.pipeline.runs(), destination);
        let saved = saved.map_err(|_| PipelineError::Storage)?;
        Ok(saved.map(|saved| Made {
            revision: self.pipeline.manifest().revision,
            saved,
            place: place.clone(),
        }))
    }

    /// True when the copy of the place was made from what the folder has now.
    fn is_made(
        &self,
        id: CopyId,
        place: &Place,
        from: Option<&Made>,
    ) -> Result<bool, PipelineError> {
        // A file that somebody removed is written again.
        if self.is_fresh || matches!(place, Place::File(file) if !file.exists()) {
            return Ok(false);
        }
        let made: Option<BTreeMap<CopyId, Made>> = self.pipeline.read_state(MADE)?;
        let made = made.unwrap_or_default();
        Ok(from.is_some() && made.get(&id) == from)
    }

    fn keep_made(&self, id: CopyId, from: Option<Made>) -> Result<(), PipelineError> {
        let made: Option<BTreeMap<CopyId, Made>> = self.pipeline.read_state(MADE)?;
        let mut made = made.unwrap_or_default();
        match from {
            Some(from) => made.insert(id, from),
            None => made.remove(&id),
        };
        self.pipeline.write_state(MADE, &made)
    }

    /// Writes the question of a part that waits, and removes the question of an earlier run when nothing waits.
    ///
    /// # Errors
    ///
    /// When the state cannot be written.
    pub fn keep_question(&self, last: Option<&(Part, Ended)>) -> Result<(), PipelineError> {
        match last {
            Some((part, Ended::Waits(decision))) => {
                let notice = Notice::of(self.recipe(), decision);
                let question = Question {
                    part: *part,
                    notice,
                };
                self.pipeline.write_state(QUESTION, &question)
            }
            // A run that did not get to the files says nothing about the question.
            Some((_, Ended::Folder(_) | Ended::Stopped | Ended::Failed(_))) => Ok(()),
            _ => self.pipeline.remove_state(QUESTION),
        }
    }

    /// Does one part.
    pub fn part(&mut self, part: Part, depth: Depth) -> Ended {
        if self.stop.is_asked() {
            return Ended::Stopped;
        }
        let ended = match part {
            Part::Destination => self.destination(depth),
            Part::Copy(id) => self.copy(id, depth),
        };
        let ended = ended.unwrap_or_else(|ended| ended);
        if part == Part::Destination && matches!(ended, Ended::Saved(_) | Ended::Ready(_)) {
            self.is_fresh = true;
        }
        ended
    }

    /// The password of a place that is a server.
    fn password(&self, thing: Thing, place: &Place) -> Result<Password, PipelineError> {
        if place.server().is_none() {
            return Ok(Password::default());
        }
        let password = self.pipeline.password(thing)?;
        Ok(password.map(Password::new).unwrap_or_default())
    }

    /// The pages about a server go beside this path, inside the folder.
    fn beside(&self, place: &Place, name: &str) -> Result<PathBuf, PipelineError> {
        let pages = self.pipeline.folder().join(PAGES);
        if place.server().is_some() {
            std::fs::create_dir_all(&pages).map_err(|_| PipelineError::Storage)?;
        }
        Ok(pages.join(name))
    }

    fn destination(&mut self, depth: Depth) -> Result<Ended, Ended> {
        let thing = Thing::Destination;
        let place = self.snapshot.private.destination.clone();
        let place = place.ok_or(PipelineError::NoPlace(thing))?;
        let password = self.password(thing, &place)?;
        let beside = self.beside(&place, "database")?;
        let runs = self.pipeline.runs();
        let target = Target {
            place: &place,
            password: &password,
            beside: &beside,
            runs: &runs,
            accepted: &self.accepted,
            language: pages_language(self.pipeline.language()),
        };
        let (work, snapshot, context) = (&self.work, &self.snapshot, self.context);
        match depth {
            Depth::Check => {
                let trial = self
                    .run
                    .work(|run| save::check(run, work, snapshot, context, target))?;
                Ok(match trial {
                    Trial::Ready(tables) => Ended::Ready(tables),
                    Trial::NothingNew => Ended::NothingNew,
                    Trial::Waits(decision) => Ended::Waits(Box::new(decision)),
                })
            }
            Depth::Run => {
                save::tidy(&runs)?;
                let end = self
                    .run
                    .work(|run| save::save(run, work, snapshot, context, target))?;
                match end {
                    save::End::Saved(saved) => {
                        self.learn(saved.learned)?;
                        Ok(Ended::Saved(saved.tables))
                    }
                    save::End::NothingNew(learned) => {
                        self.learn(learned)?;
                        Ok(Ended::NothingNew)
                    }
                    save::End::Waits(decision) => Ok(Ended::Waits(Box::new(decision))),
                }
            }
        }
    }

    /// Keeps what a run found out about the files, so that the next run compares with it.
    fn learn(&mut self, learned: Learned) -> Result<(), PipelineError> {
        let mut private = (*self.snapshot.private).clone();
        save::remember(&mut private, &self.snapshot.recipe, learned);
        self.pipeline.learn(&private)?;
        self.snapshot.private = Arc::new(private);
        Ok(())
    }

    fn copy(&self, id: CopyId, depth: Depth) -> Result<Ended, Ended> {
        let thing = Thing::Copy(id);
        let mut copies = self.snapshot.recipe.copies.iter();
        let protected: &ProtectedCopy =
            copies.find(|copy| copy.id == id).ok_or(RunError::Unknown)?;
        let place = self.snapshot.private.copies.get(&id);
        let place = place.ok_or(PipelineError::NoPlace(thing))?;
        let password = self.password(thing, place)?;
        let beside = self.beside(place, &id.to_string())?;
        let from = self.made_from(place)?;
        if self.is_made(id, place, from.as_ref())? {
            return Ok(Ended::NothingNew);
        }
        let runs = self.pipeline.runs_of(id);
        let kept = kept_key(protected.key);
        let (key, before) = match kept {
            Some(key) => (self.pipeline.key(id)?, self.pipeline.copies_with(key)?),
            // A copy without a kept key gets a new one each time, so two of them cannot be joined.
            None => (Key::random().ok_or(RunError::Random)?, 0),
        };
        let target = Target {
            place,
            password: &password,
            beside: &beside,
            runs: &runs,
            accepted: &self.accepted,
            language: pages_language(self.pipeline.language()),
        };
        let (work, shared) = (&self.work, (&self.snapshot, self.context));
        let end = match depth {
            Depth::Check => self
                .run
                .work(|run| copy::check(run, work, shared, (protected, &key), target))?,
            Depth::Run => {
                save::tidy(&runs)?;
                let job = (protected, &key, before);
                self.run
                    .work(|run| copy::save(run, work, shared, job, target))?
            }
        };
        match end {
            copy::End::Saved { tables, .. } if depth == Depth::Check => {
                Ok(Ended::WouldCopy(tables))
            }
            copy::End::Saved { tables, .. } => {
                if let Some(key) = kept {
                    self.pipeline.count_copy(key)?;
                }
                self.keep_made(id, from)?;
                Ok(Ended::Copied(tables))
            }
            copy::End::Waits(decision) => Ok(Ended::Waits(Box::new(decision))),
            copy::End::Refused(refusal) => Ok(Ended::Refused(match refusal {
                copy::Refusal::Blocks(blocks) => Refused::Blocks(blocks.len()),
                copy::Refusal::NotAccepted => Refused::NotAccepted,
                copy::Refusal::Worse(_) => Refused::Worse,
                copy::Refusal::Original => Refused::Original,
                copy::Refusal::Shared => Refused::Shared,
            })),
        }
    }
}
