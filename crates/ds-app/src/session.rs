//! An open project: its decisions, what was found out about its data, and the work that waits.
//!
//! One thread does all long work, see [`crate::worker`]. Commands change the state in short steps and never wait for
//! it. Every decision raises the revision, and a result of an older revision is dropped.

use crate::view::View;
use crate::{Problem, worker};
use ds_engine::fit::Fit;
use ds_engine::rows::{Order, Rows};
use ds_engine::table::Plan;
use ds_engine::{EngineError, Resources, Work};
use ds_import::layout::Start;
use ds_project::project::Project;
use ds_recipe::ids::{AreaId, TableId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::reading::text::TextFormat;
use ds_recipe::recipe::{AreaDoubt, Recipe, RowChoice};
use ds_run::RunError;
use ds_run::files::RawRow;
use ds_run::prepare::Snapshot;
use ds_run::propose::{ColumnStudy, Draft, Keep};
use ds_run::run::Run;
use ds_run::tables::{Areas, Count};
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
    pub(crate) fn open(project: Project, resources: Resources) -> Result<Self, Problem> {
        let base = open_work(&project.working(), resources)?;
        let desk = Mutex::new(base.another()?);
        let shared = Arc::new(Shared {
            state: Mutex::new(State::new(project)),
            wake: Condvar::new(),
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
            state.stop_current(None);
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
        self.shared.wake.notify_all();
        Ok(())
    }
}

/// Opens the working data. It only has what the files and the decisions give, so a damaged one starts again.
fn open_work(folder: &Path, resources: Resources) -> Result<Work, Problem> {
    std::fs::create_dir_all(folder).map_err(|_| Problem::Storage)?;
    match Work::open(folder, FILE, resources) {
        Err(EngineError::Storage) => {
            std::fs::remove_dir_all(folder).map_err(|_| Problem::Storage)?;
            std::fs::create_dir_all(folder).map_err(|_| Problem::Storage)?;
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
}

/// The state of an open project.
pub(crate) struct State {
    pub(crate) project: Project,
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
    pub(crate) tables: BTreeMap<TableId, Prepared>,
    /// Rows that a person looks at, besides the result. `None` when there is no such row.
    pub(crate) views: BTreeMap<(TableId, View), Result<Option<Listed>, Problem>>,
    pub(crate) drafts: BTreeMap<u32, DraftSlot>,
    next_draft: u32,
    /// The work that waits, the first kind first.
    pub(crate) jobs: VecDeque<(u32, DraftJob)>,
    pub(crate) prepare: bool,
    pub(crate) wanted: VecDeque<(TableId, View)>,
    pub(crate) current: Option<Current>,
    /// Why the last preparation did not finish.
    pub(crate) problem: Option<Problem>,
    pub(crate) closing: bool,
}

/// The work of this moment.
pub(crate) struct Current {
    pub(crate) run: Arc<Run>,
    /// The draft that it is about, or nothing when it is about the tables of the project.
    pub(crate) draft: Option<u32>,
    /// True when a person stopped it, so it does not start again.
    pub(crate) by_person: bool,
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
    /// What happened to each row, with the present decisions.
    pub(crate) counted: Option<(Arc<Rows>, Count)>,
    /// The cells of each column, with the present decisions.
    pub(crate) fits: Option<Vec<Fit>>,
    pub(crate) problem: Option<Problem>,
}

/// A file that is not in the project yet.
pub(crate) struct DraftSlot {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    /// How a person said that a text file is read.
    pub(crate) format: Option<TextFormat>,
    pub(crate) draft: Option<Arc<Draft>>,
    /// Rows of the file as they are, by sheet and first row.
    pub(crate) raw: BTreeMap<(Option<String>, u64), Arc<Vec<RawRow>>>,
    pub(crate) problem: Option<Problem>,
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
    fn new(project: Project) -> Self {
        Self {
            snapshot: snapshot(&project),
            project,
            revision: 1,
            changes: 1,
            areas: Arc::default(),
            area_problems: BTreeMap::new(),
            studies: BTreeMap::new(),
            tables: BTreeMap::new(),
            views: BTreeMap::new(),
            drafts: BTreeMap::new(),
            next_draft: 1,
            jobs: VecDeque::new(),
            prepare: true,
            wanted: VecDeque::new(),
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
        self.current.is_some() || self.prepare || !self.jobs.is_empty() || !self.wanted.is_empty()
    }

    /// Stops the present work, when it is about this draft, or about any without one.
    pub(crate) fn stop_current(&mut self, draft: Option<u32>) {
        if let Some(current) = &self.current
            && (draft.is_none() || current.draft == draft)
        {
            current.run.stop();
        }
    }

    /// Stops the work on the tables, because something else goes first or its result is old.
    pub(crate) fn stop_tables(&self) {
        if let Some(current) = &self.current
            && current.draft.is_none()
        {
            current.run.stop();
        }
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
        self.snapshot = snapshot(&self.project);
        self.revision += 1;
        self.changes += 1;
        self.prepare = true;
        self.problem = None;
        self.views.clear();
        self.wanted.clear();
        let recipe = &self.snapshot.recipe;
        self.tables
            .retain(|id, _| recipe.tables.iter().any(|table| table.id == *id));
        for table in self.tables.values_mut() {
            table.counted = None;
            table.fits = None;
            table.problem = None;
        }
        let here = |id: &AreaId| {
            let mut areas = recipe.sources.iter().flat_map(|source| &source.areas);
            areas.any(|area| area.id == *id)
        };
        Arc::make_mut(&mut self.areas).retain(|id, _| here(id));
        self.studies.retain(|id, _| here(id));
        self.area_problems.clear();
        self.stop_tables();
    }

    /// Takes the private part again after it changed without a decision.
    pub(crate) fn refresh_private(&mut self) {
        self.snapshot.private = Arc::new(self.project.private().clone());
    }

    pub(crate) fn add_draft(&mut self, path: PathBuf) -> u32 {
        let id = self.next_draft;
        self.next_draft += 1;
        let name = path.file_stem().unwrap_or(path.as_os_str());
        let slot = DraftSlot {
            name: name.to_string_lossy().into_owned(),
            path,
            format: None,
            draft: None,
            raw: BTreeMap::new(),
            problem: None,
        };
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
        self.stop_tables();
    }

    /// Forgets a draft and its work.
    pub(crate) fn drop_draft(&mut self, draft: u32) -> Option<DraftSlot> {
        self.jobs.retain(|(id, _)| *id != draft);
        self.stop_current(Some(draft));
        self.changes += 1;
        self.drafts.remove(&draft)
    }
}

fn snapshot(project: &Project) -> Snapshot {
    Snapshot {
        recipe: Arc::clone(project.recipe()),
        checked: Arc::new(project.checked().clone()),
        private: Arc::new(project.private().clone()),
    }
}
