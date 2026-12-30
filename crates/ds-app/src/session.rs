//! An open project: its decisions, what was found out about its data, and the work that waits.
//!
//! One thread does all long work, see [`crate::worker`]. Commands change the state in short steps and never wait for
//! it. Every decision raises the revision, and a result of an older revision is dropped.

use crate::proposals::Proposed;
use crate::protecting::Protecting;
use crate::steps::{AloneRows, Trial};
use crate::suggestions::Suggested;
use crate::values::{Found, Wanted};
use crate::view::View;
use crate::{Problem, worker};
use ds_engine::fit::Fit;
use ds_engine::rows::{Order, Rows};
use ds_engine::table::Plan;
use ds_engine::{EngineError, Resources, Work};
use ds_import::layout::Start;
use ds_project::files::private_folder;
use ds_project::keys::Keys as Vault;
use ds_project::project::Project;
use ds_project::secrets::Secrets;
use ds_recipe::about::About;
use ds_recipe::check::Place;
use ds_recipe::formula::Language;
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId, ValueId};
use ds_recipe::place;
use ds_recipe::private::Value;

use ds_recipe::recipe::{
    Area, AreaColumn, AreaDoubt, FileFormat, Input, Recipe, RowChoice, RowChoices, Source,
};
use ds_run::RunError;
use ds_run::compare::Accepted;
use ds_run::copies::tidy_copies;
use ds_run::evidence::Keys;
use ds_run::files::RawRow;
use ds_run::prepare::Snapshot;
use ds_run::propose::{ColumnStudy, Draft, Keep};
use ds_run::run::Run;
use ds_run::save::{Decision, Learned, ReadArea, remember};
use ds_run::tables::{Areas, Count, reads};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

/// The file of the engine in the folder with the working data.
const FILE: &str = "work.duckdb";

/// Locks something. A thread that broke does not take the project away, because every step leaves a good state.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An open project.
pub(crate) struct Session {
    pub(crate) shared: Arc<Shared>,
    worker: JoinHandle<()>,
    /// For pages and other short questions. Take it before the state.
    pub(crate) desk: Mutex<Work>,
}

impl Session {
    pub(crate) fn open(
        project: Project,
        resources: Resources,
        secrets: Secrets,
        vault: Vault,
    ) -> Result<Self, Problem> {
        let base = open_work(&project.working(), resources)?;
        let desk = Mutex::new(base.another()?);
        // The project opens also when its records cannot be put in order. The next time tries it again.
        let _ = ds_run::save::tidy(&project.runs());
        let servers = project.private().places.values();
        tidy_copies(base.folder(), servers.filter_map(place::Place::server));
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new(project, secrets.clone(), vault)),
            wake: Condvar::new(),
            secrets,
        });
        let theirs = Arc::clone(&shared);
        let worker = std::thread::Builder::new()
            .name("work".to_owned())
            .spawn(move || worker::run(&theirs, &base))
            .map_err(|_| Problem::Resources)?;
        Ok(Self {
            shared,
            worker,
            desk,
        })
    }

    /// Stops the work, and closes the working data before the project, because another place can open it then.
    pub(crate) fn close(self) -> Result<(), Problem> {
        {
            let mut state = lock(&self.shared.state);
            state.closing = true;
            if let Some(current) = &state.current {
                current.run.stop();
            }
        }
        self.shared.wake.notify_all();
        let worker = self.worker.join();
        drop(self.desk);
        let shared = Arc::into_inner(self.shared).ok_or(Problem::Internal)?;
        let state = shared
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        state.project.close()?;
        worker.map_err(|_| Problem::Internal)
    }

    pub(crate) fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.state)
    }

    /// Changes the decisions. Nothing happens when the interface looked at older ones, or when the change is not
    /// possible.
    pub(crate) fn change(
        &self,
        revision: u64,
        change: impl FnOnce(&mut Recipe, &mut Keep<'_>) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let mut state = self.state();
        state.is_current(revision)?;
        state.change(change)?;
        self.shared.wake(&state);
        Ok(())
    }
}

/// Opens the working data. It only has what the files and the decisions give, so a damaged one starts again.
fn open_work(folder: &Path, resources: Resources) -> Result<Work, Problem> {
    // The working data has the rows of the files, so other users of the computer must not open its folder.
    private_folder(folder).map_err(|_| Problem::Storage)?;
    match Work::open(folder, FILE, resources) {
        Err(EngineError::Storage) => {
            std::fs::remove_dir_all(folder).map_err(|_| Problem::Storage)?;
            private_folder(folder).map_err(|_| Problem::Storage)?;
            Ok(Work::open(folder, FILE, resources)?)
        }
        opened => Ok(opened?),
    }
}

/// What the commands and the worker share.
pub(crate) struct Shared {
    pub(crate) state: Mutex<State>,
    /// It wakes the worker.
    pub(crate) wake: Condvar,
    /// The passwords of the servers.
    pub(crate) secrets: Secrets,
}

impl Shared {
    /// Tells the worker that there is something to do. Work that nobody waits for makes place for it.
    pub(crate) fn wake(&self, state: &State) {
        if state.is_busy() {
            state.stop(Subject::Idle);
        }
        self.wake.notify_all();
    }
}

/// The state of an open project.
pub(crate) struct State {
    pub(crate) project: Project,
    /// The passwords of the servers.
    pub(crate) secrets: Secrets,
    /// The keys of protected copies.
    pub(crate) vault: Vault,
    /// The present decisions, ready to share with long work.
    pub(crate) snapshot: Snapshot,
    pub(crate) revision: u64,
    /// It grows with everything that a screen shows.
    pub(crate) changes: u64,
    /// The tables of files that are in the working data.
    pub(crate) areas: Arc<Areas>,
    pub(crate) area_problems: BTreeMap<AreaId, Problem>,
    /// What the values of the columns of a file show.
    pub(crate) studies: BTreeMap<AreaId, Vec<ColumnStudy>>,
    /// What the values of the columns that steps make show.
    pub(crate) made: BTreeMap<TableId, BTreeMap<ColumnId, ColumnStudy>>,
    /// What a person can clean next.
    pub(crate) suggestions: BTreeMap<TableId, Suggested>,
    pub(crate) proposed: Proposed,
    pub(crate) protecting: Protecting,
    pub(crate) tables: BTreeMap<TableId, Prepared>,
    /// Rows that a person looks at, besides the result. `None` when there is no such row.
    pub(crate) views: BTreeMap<(TableId, View), Result<Option<Listed>, Problem>>,
    pub(crate) drafts: BTreeMap<u32, DraftSlot>,
    next_draft: u32,
    /// The work that waits, the first kind first.
    pub(crate) jobs: VecDeque<(u32, DraftJob)>,
    /// A run that a person started. It goes before the tables and uses the decisions of its start.
    pub(crate) save: Option<SaveRequest>,
    pub(crate) prepare: bool,
    /// What the rows say about the keys, with the present decisions.
    pub(crate) keys: KeyLook,
    /// What a person accepted for the next runs. Each answer is only good for one content.
    pub(crate) accepted: Accepted,
    /// What the last run needs.
    pub(crate) decision: Option<Asked>,
    next_decision: u64,
    /// Why the last run failed.
    pub(crate) save_problem: Option<Problem>,
    pub(crate) wanted: VecDeque<(TableId, View)>,
    /// The different values of columns, for the form of a step.
    pub(crate) values: BTreeMap<Wanted, Result<Found, Problem>>,
    pub(crate) wanted_values: VecDeque<Wanted>,
    /// The step that a person tries. The next decision ends it.
    pub(crate) trial: Option<Trial>,
    pub(crate) next_trial: u64,
    pub(crate) current: Option<Current>,
    /// Why the last preparation did not finish.
    pub(crate) problem: Option<Problem>,
    pub(crate) closing: bool,
}

/// A decision that a run waits for. Its number names it, so an answer is never about another one.
pub(crate) struct Asked {
    pub(crate) number: u64,
    pub(crate) decision: Decision,
}

/// What the work of this moment is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    /// A file that is not in the project yet.
    Draft(u32),
    /// The tables with the present decisions. A new decision stops it.
    Tables,
    /// A step that a person tries.
    Trial,
    /// The destination. A new decision does not stop it.
    Save,
    /// What the rows say about people, and what remains in a protected copy. A new decision stops it.
    People,
    /// A protected copy that is written. A new decision does not stop it.
    Copy,
    /// Something that nobody waits for. Any other work stops it.
    Idle,
}

/// The work of this moment.
pub(crate) struct Current {
    pub(crate) run: Arc<Run>,
    pub(crate) about: Subject,
    /// True when a person stopped it, so it does not start again.
    pub(crate) by_person: bool,
}

/// Where the look at the keys of the tables is.
pub(crate) enum KeyLook {
    /// Nobody needs them.
    Unasked,
    /// They wait for their turn.
    Asked,
    /// The worker looks at them.
    Working,
    /// They are known.
    Done(Keys),
    /// It did not work, or a person stopped it. The next decision allows a new try.
    Failed,
}

/// A run that waits for its turn.
pub(crate) struct SaveRequest {
    /// The revision that it saves.
    pub(crate) revision: u64,
    pub(crate) snapshot: Snapshot,
    pub(crate) place: ds_recipe::place::Place,
    /// Where a file for the tables would be. A server gets its dictionary there.
    pub(crate) beside: PathBuf,
    pub(crate) accepted: Accepted,
    /// The language of the dictionary.
    pub(crate) language: Language,
}

/// Rows in the working data, with the source tables that they point to.
#[derive(Clone)]
pub(crate) struct Listed {
    pub(crate) order: Order,
    sources: Vec<String>,
}

impl Listed {
    pub(crate) fn new(order: Order, plan: &Plan<'_>) -> Self {
        let sources = plan.parts.iter().map(|part| part.source.clone()).collect();
        Self { order, sources }
    }

    /// True when the plan reads the same source tables.
    pub(crate) fn fits(&self, plan: &Plan<'_>) -> bool {
        self.sources
            .iter()
            .eq(plan.parts.iter().map(|part| &part.source))
    }
}

/// What is known about a table.
#[derive(Default)]
pub(crate) struct Prepared {
    /// The rows of the result. After a change they are the old ones for a moment, so that the screen is never empty.
    pub(crate) rows: Option<Listed>,
    /// What happened to each row, with the present decisions. When a step cannot run, only the stages before it.
    pub(crate) stages: Option<Arc<Vec<Rows>>>,
    /// Where the rows of the files ended, when all steps ran.
    pub(crate) count: Option<Count>,
    /// The cells of each column, with the present decisions.
    pub(crate) fits: Option<Vec<Fit>>,
    /// The rows that got nothing from the other table of a step, with the present decisions.
    pub(crate) alone: Vec<(StepId, AloneRows)>,
    /// The rows that refer to nothing, for each relation, with the present decisions.
    pub(crate) related: Vec<(RelationId, Listed)>,
    pub(crate) problem: Option<Problem>,
}

/// A file that is not in the project yet.
pub(crate) struct DraftSlot {
    pub(crate) place: place::Place,
    pub(crate) name: String,
    /// For a folder, the contents that a person uses or leaves out.
    pub(crate) folder: Option<BTreeMap<String, bool>>,
    /// The source of the project that it reads again.
    pub(crate) source: Option<SourceId>,
    /// How a person said that a text file is read, or how the project reads a source.
    pub(crate) format: Option<FileFormat>,
    /// How sheets are read, when somebody decided it already.
    pub(crate) sheets: BTreeMap<Option<String>, SheetChoice>,
    /// Columns of a source that a person wants now.
    pub(crate) wanted: Vec<(AreaId, String)>,
    pub(crate) draft: Option<Arc<Draft>>,
    /// Rows of the file as they are, by sheet and first row.
    pub(crate) raw: BTreeMap<(Option<String>, u64), Arc<Vec<RawRow>>>,
    pub(crate) problem: Option<Problem>,
}

/// A decision about how a sheet is read.
#[derive(Clone)]
pub(crate) struct SheetChoice {
    /// Where its table starts.
    pub(crate) start: Start,
    /// The decisions about rows in the project, with the questions that are still open there.
    pub(crate) rows: Option<(RowChoices, Vec<AreaDoubt>)>,
}

/// Long work for a draft.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum DraftJob {
    /// Reads the file and studies its tables.
    Read,
    /// Shows rows of the file as they are.
    Look(Option<String>, u64),
    /// Reads a sheet again, from the row that a person chose.
    Start(Option<String>, Start),
    /// Closes a question about how a table is read.
    Answer(usize, AreaDoubt, RowChoice),
}

impl State {
    /// True when a relation does nothing because one of its parts changed.
    pub(crate) fn is_broken(&self, relation: RelationId) -> bool {
        let place = Place::Relation(relation);
        let mut broken = self.snapshot.checked.broken.iter();
        broken.any(|fault| fault.place == place)
    }

    fn new(project: Project, secrets: Secrets, vault: Vault) -> Self {
        Self {
            snapshot: snapshot(&project),
            project,
            secrets,
            vault,
            revision: 1,
            changes: 1,
            areas: Arc::default(),
            area_problems: BTreeMap::new(),
            studies: BTreeMap::new(),
            made: BTreeMap::new(),
            suggestions: BTreeMap::new(),
            proposed: Proposed::default(),
            protecting: Protecting::default(),
            tables: BTreeMap::new(),
            views: BTreeMap::new(),
            drafts: BTreeMap::new(),
            next_draft: 1,
            jobs: VecDeque::new(),
            save: None,
            prepare: true,
            keys: KeyLook::Unasked,
            accepted: Accepted::default(),
            decision: None,
            next_decision: 1,
            save_problem: None,
            wanted: VecDeque::new(),
            values: BTreeMap::new(),
            wanted_values: VecDeque::new(),
            trial: None,
            next_trial: 1,
            current: None,
            problem: None,
            closing: false,
        }
    }

    pub(crate) const fn is_current(&self, revision: u64) -> Result<(), Problem> {
        if self.revision == revision {
            Ok(())
        } else {
            Err(Problem::Stale)
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.waited().is_some()
            || self.save.is_some()
            || self.prepare
            || self.trial.as_ref().is_some_and(|trial| trial.waits)
            || matches!(self.keys, KeyLook::Asked)
            || self.protecting.waits()
            || !self.jobs.is_empty()
            || !self.wanted.is_empty()
            || !self.wanted_values.is_empty()
    }

    /// The present work, when a person waits for it.
    pub(crate) fn waited(&self) -> Option<&Current> {
        let current = self.current.as_ref();
        current.filter(|current| current.about != Subject::Idle)
    }

    /// Stops the present work, when it is about this.
    pub(crate) fn stop(&self, about: Subject) {
        if let Some(current) = &self.current
            && current.about == about
        {
            current.run.stop();
        }
    }

    /// True when a run waits or works.
    pub(crate) fn is_saving(&self) -> bool {
        let current = self.current.as_ref();
        self.save.is_some() || current.is_some_and(|current| current.about == Subject::Save)
    }

    /// True when a protected copy waits to be written or is written.
    pub(crate) fn saves_copy(&self) -> bool {
        let current = self.current.as_ref();
        self.protecting.save.is_some()
            || current.is_some_and(|current| current.about == Subject::Copy)
    }

    /// Changes the recipe in one step that a person can undo.
    pub(crate) fn change(
        &mut self,
        change: impl FnOnce(&mut Recipe, &mut Keep<'_>) -> Result<(), Problem>,
    ) -> Result<(), Problem> {
        let mut recipe = Recipe::clone(self.project.recipe());
        let project = &mut self.project;
        let mut keep = |value: Value| -> Result<ValueId, RunError> {
            project.add_value(value).map_err(|_| RunError::Random)
        };
        change(&mut recipe, &mut keep)?;
        self.project.change(|old| *old = recipe)?;
        self.decided();
        Ok(())
    }

    /// Follows the project after any decision. The tables are prepared again, and old rows stay until the new ones
    /// are there.
    pub(crate) fn decided(&mut self) {
        let before = std::mem::replace(&mut self.snapshot, snapshot(&self.project)).recipe;
        self.revision += 1;
        self.changes += 1;
        self.prepare = true;
        self.problem = None;
        self.keys = KeyLook::Unasked;
        self.decision = None;
        self.save_problem = None;
        self.views.clear();
        self.wanted.clear();
        self.values.clear();
        self.wanted_values.clear();
        self.trial = None;
        self.proposed.decided(&self.snapshot, &self.studies);
        let recipe = &self.snapshot.recipe;
        self.accepted.forget(&before, recipe);
        let is_there = |id: &TableId| recipe.tables.iter().any(|table| table.id == *id);
        self.tables.retain(|id, _| is_there(id));
        self.made.retain(|id, _| is_there(id));
        for table in self.tables.values_mut() {
            table.stages = None;
            table.count = None;
            table.related.clear();
            table.fits = None;
            table.alone.clear();
            table.problem = None;
        }
        // What was read in another way before is not the table of the present decisions.
        let here = |id: &AreaId| match (reading(&before, *id), reading(recipe, *id)) {
            (Some(before), Some(now)) => before == now,
            (None, now) => now.is_some(),
            (Some(_), None) => false,
        };
        let areas = Arc::make_mut(&mut self.areas);
        areas.files.retain(|id, _| here(id));
        let checked = &self.snapshot.checked;
        let same = |id: &TableId| {
            let needed = reads(recipe, checked, *id);
            let mut needed = needed.iter().chain([id]);
            needed.all(|id| {
                let mut areas = areas_of(recipe, *id);
                is_same(&before, recipe, *id) && areas.all(|area| here(&area))
            })
        };
        let has_same_rows = recipe.tables.iter().all(|table| same(&table.id))
            && recipe.relations == before.relations
            && has_same_people(&before, recipe);
        self.protecting.decided(has_same_rows);
        areas.finished.retain(|id, _| same(id));
        self.suggestions.retain(|id, _| same(id));
        areas.borders.retain(|(id, _), _| same(id));
        self.studies.retain(|id, _| here(id));
        self.area_problems.clear();
        self.stop(Subject::Tables);
        self.stop(Subject::People);
        self.stop(Subject::Trial);
    }

    /// Shows what a run needs from a person.
    pub(crate) fn ask(&mut self, decision: Decision) {
        let number = self.next_decision;
        self.next_decision += 1;
        self.decision = Some(Asked { number, decision });
    }

    /// Takes what a run found out about the files. A file that changed since the tables were prepared makes them old.
    pub(crate) fn learn(&mut self, before: &Snapshot, learned: Learned) -> Result<(), Problem> {
        let place = |snapshot: &Snapshot, id: AreaId| {
            let mut sources = snapshot.recipe.sources.iter();
            let source = sources.find(|source| source.areas.iter().any(|area| area.id == id))?;
            snapshot.private.places.get(&source.id).cloned()
        };
        // A person can change how a file is read while the run saves it.
        let Learned {
            mut files,
            mut folders,
            shares,
            mut looks,
        } = learned;
        let is_current = |id: AreaId| {
            let now = reading(&self.snapshot.recipe, id);
            now.is_some()
                && now == reading(&before.recipe, id)
                && place(&self.snapshot, id) == place(before, id)
        };
        files.retain(|file| is_current(file.area));
        looks.retain(|area, _| is_current(*area));
        let recipe = Arc::clone(&self.snapshot.recipe);
        folders.retain(|(id, _)| {
            let source = recipe.sources.iter().find(|source| source.id == *id);
            source.is_some_and(|source| source.areas.iter().all(|area| is_current(area.id)))
        });
        let learned = Learned {
            files: files.clone(),
            folders,
            shares,
            looks,
        };
        self.project
            .change_private(|private| remember(private, &recipe, learned))?;
        self.refresh_private();
        files.retain(|file| self.areas.files.get(&file.area) != Some(&file.found));
        if !files.is_empty() {
            for ReadArea { area, found, .. } in files {
                self.studies.remove(&area);
                Arc::make_mut(&mut self.areas).files.insert(area, found);
            }
            let known = Arc::make_mut(&mut self.areas);
            known.finished.clear();
            known.borders.clear();
            self.suggestions.clear();
            self.decided();
            self.protecting.forget_rows();
        }
        Ok(())
    }

    /// Takes the private part again after it changed without a decision.
    pub(crate) fn refresh_private(&mut self) {
        self.snapshot.private = Arc::new(self.project.private().clone());
    }

    /// Starts a draft for a file, a folder or a server. A folder or a server that the project has already is read
    /// again.
    pub(crate) fn add_draft(
        &mut self,
        place: place::Place,
        is_folder: bool,
    ) -> Result<u32, Problem> {
        if is_folder || place.server().is_some() {
            let places = &self.snapshot.private.places;
            let mut sources = self.snapshot.recipe.sources.iter();
            let is_same = |source: &&Source| {
                let known = places.get(&source.id);
                source.folder == is_folder && known.is_some_and(|known| known.is_same(&place))
            };
            if let Some(source) = sources.find(is_same) {
                return self.read_again(source.id, Vec::new());
            }
        }
        let name = match &place {
            // A point in the name of a folder does not start an ending.
            place::Place::File(path) => {
                let name = if is_folder {
                    path.file_name()
                } else {
                    path.file_stem()
                };
                let name = name.unwrap_or(path.as_os_str());
                name.to_string_lossy().into_owned()
            }
            place::Place::Server(server) => server.database.clone(),
        };
        Ok(self.start_draft(DraftSlot {
            name,
            place,
            folder: is_folder.then(BTreeMap::new),
            source: None,
            format: None,
            sheets: BTreeMap::new(),
            wanted: Vec::new(),
            draft: None,
            raw: BTreeMap::new(),
            problem: None,
        }))
    }

    /// The contents of the files that the project uses, without those of one source.
    pub(crate) fn contents(&self, without: Option<SourceId>) -> BTreeMap<String, SourceId> {
        let private = &self.snapshot.private;
        let mut contents = BTreeMap::new();
        let sources = self.snapshot.recipe.sources.iter();
        for source in sources.filter(|source| Some(source.id) != without) {
            if source.folder {
                let files = private.folders.get(&source.id).into_iter().flatten();
                let used = files.filter(|file| !file.out);
                contents.extend(used.map(|file| (file.hash.clone(), source.id)));
            } else if let Some(hash) = private.contents.get(&source.id) {
                contents.insert(hash.clone(), source.id);
            }
        }
        contents
    }

    /// Starts a draft for a file of the project, read as the project reads it now. There is only one for each file, and
    /// one with other wanted columns takes its place.
    pub(crate) fn read_again(
        &mut self,
        id: SourceId,
        wanted: Vec<(AreaId, String)>,
    ) -> Result<u32, Problem> {
        let mut sources = self.snapshot.recipe.sources.iter();
        let source = sources.find(|source| source.id == id);
        let source = source.ok_or(Problem::NotThere)?;
        let is_here = |(area, _): &(AreaId, _)| source.areas.iter().any(|one| one.id == *area);
        if !wanted.iter().all(is_here) {
            return Err(Problem::NotThere);
        }
        let mut drafts = self.drafts.iter();
        let open = drafts.find(|(_, slot)| slot.source == Some(id));
        let old = match open {
            Some((draft, slot)) if wanted.is_empty() || slot.wanted == wanted => {
                return Ok(*draft);
            }
            open => open.map(|(draft, _)| *draft),
        };
        let place = self.snapshot.private.places.get(&id);
        let sheets = source.areas.iter().filter_map(|area| {
            // The place of one table does not say where the others of the same sheet start.
            let same = source
                .areas
                .iter()
                .filter(|other| other.sheet == area.sheet);
            let found = self
                .areas
                .files
                .get(&area.id)
                .filter(|_| same.count() == 1)?;
            let header = found.loaded.header;
            let start = Start {
                row: header.map_or(found.loaded.rows.0, |(first, _)| first),
                header_rows: area.header_rows,
            };
            let rows = Some((area.rows, area.open.clone()));
            Some((area.sheet.clone(), SheetChoice { start, rows }))
        });
        let folder = source.folder.then(|| {
            let files = self.snapshot.private.folders.get(&id);
            let files = files.into_iter().flatten();
            files.map(|file| (file.hash.clone(), !file.out)).collect()
        });
        let slot = DraftSlot {
            place: place.ok_or(Problem::NotThere)?.clone(),
            name: source.name.clone(),
            folder,
            source: Some(id),
            format: match &source.format {
                read @ (FileFormat::Text { .. } | FileFormat::Json { .. }) => Some(read.clone()),
                FileFormat::Book {} | FileFormat::Database {} => None,
            },
            sheets: sheets.collect(),
            wanted,
            draft: None,
            raw: BTreeMap::new(),
            problem: None,
        };
        if let Some(old) = old {
            self.drop_draft(old);
        }
        Ok(self.start_draft(slot))
    }

    fn start_draft(&mut self, slot: DraftSlot) -> u32 {
        let id = self.next_draft;
        self.next_draft += 1;
        self.drafts.insert(id, slot);
        self.push(id, DraftJob::Read);
        id
    }

    /// Adds work for a draft. It goes before the tables, because a person waits for it.
    pub(crate) fn push(&mut self, draft: u32, job: DraftJob) {
        if !self.jobs.contains(&(draft, job.clone())) {
            self.jobs.push_back((draft, job));
        }
        self.changes += 1;
        self.stop(Subject::Tables);
        self.stop(Subject::People);
        self.stop(Subject::Trial);
    }

    /// Forgets a draft and its work.
    pub(crate) fn drop_draft(&mut self, draft: u32) -> Option<DraftSlot> {
        self.jobs.retain(|(id, _)| *id != draft);
        self.stop(Subject::Draft(draft));
        self.changes += 1;
        self.drafts.remove(&draft)
    }
}

/// What decides which cells of a file a table has.
#[derive(PartialEq, Eq)]
struct Reading<'a> {
    format: FileFormat,
    is_folder: bool,
    sheet: Option<&'a str>,
    header_rows: u8,
    columns: &'a [AreaColumn],
}

fn reading(recipe: &Recipe, id: AreaId) -> Option<Reading<'_>> {
    let areas = recipe.sources.iter().flat_map(|source| {
        let areas = source.areas.iter();
        areas.map(move |area: &Area| (source, area))
    });
    let mut areas = areas.filter(|(_, area)| area.id == id);
    let (source, area) = areas.next()?;
    Some(Reading {
        format: source.format.clone(),
        is_folder: source.folder,
        sheet: area.sheet.as_deref(),
        header_rows: area.header_rows,
        columns: &area.columns,
    })
}

/// The parts of files that a table has.
fn areas_of(recipe: &Recipe, id: TableId) -> impl Iterator<Item = AreaId> {
    let table = recipe.tables.iter().find(move |table| table.id == id);
    let areas = table.map(|table| match &table.input {
        Input::Areas { areas, .. } => areas.as_slice(),
        Input::Split { .. } => &[],
    });
    areas.unwrap_or_default().iter().copied()
}

/// True when the rows of all tables are about the same people as before.
fn has_same_people(before: &Recipe, now: &Recipe) -> bool {
    let people = |recipe: &Recipe| -> Vec<_> {
        let tables = recipe.tables.iter();
        tables.map(|table| (table.id, table.about.who)).collect()
    };
    people(before) == people(now)
}

/// True when a table has the same rows of the same files, and the same steps. A refused suggestion and what a person
/// says about the columns change no row.
fn is_same(before: &Recipe, now: &Recipe, id: TableId) -> bool {
    let of = |recipe: &Recipe| {
        let table = recipe.tables.iter().find(|table| table.id == id);
        let mut table = table?.clone();
        table.refused.clear();
        table.about = About::default();
        Some(table)
    };
    let (Some(old), Some(new)) = (of(before), of(now)) else {
        return false;
    };
    let area = |recipe: &Recipe, id: &AreaId| {
        let mut areas = recipe.sources.iter().flat_map(|source| &source.areas);
        let area = areas.find(|area| area.id == *id);
        area.map(|area| (area.rows, area.ids().collect::<Vec<_>>()))
    };
    old == new
        && match &new.input {
            Input::Areas { areas, .. } => {
                let mut areas = areas.iter();
                areas.all(|id| area(before, id) == area(now, id))
            }
            // The table that it was a part of is compared on its own.
            Input::Split { .. } => true,
        }
}

fn snapshot(project: &Project) -> Snapshot {
    Snapshot {
        recipe: Arc::clone(project.recipe()),
        checked: Arc::new(project.checked().clone()),
        private: Arc::new(project.private().clone()),
    }
}
