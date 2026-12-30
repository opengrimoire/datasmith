//! The thread that does all long work of an open project, one piece after the other.
//!
//! What a person waits for goes first: files that they add, a run, the tables, and then other rows that they want to
//! see.

use crate::Problem;
use crate::proposals::{self, ProposeTask};
use crate::protecting::CopyRequest;
use crate::protecting::look::{self as people, LookTask};
use crate::session::{
    Current, DraftJob, KeyLook, Listed, SaveRequest, Shared, SheetChoice, State, Subject, lock,
};
use crate::steps::{
    AloneRows, Known, MadeStudies, TryStepInput, attempt, changes_in_place, takes_rows,
};
use crate::suggestions::{self, SuggestTask};
use crate::table::steps_of;
use crate::values::{Found, Wanted, read};
use crate::view::{Taker, View};
use ds_engine::Work;
use ds_engine::fit::{changed, with_state};
use ds_engine::lookup::alone;
use ds_engine::rows::{Rows, order, rows, taken, taken_by};
use ds_import::Limits;
use ds_postgres::Password;
use ds_project::project::ProjectError;
use ds_project::runs::Cause;
use ds_recipe::ids::{AreaId, ColumnId, SourceId, StepId, TableId};
use ds_recipe::place::Place;
use ds_recipe::private::FolderFile;
use ds_recipe::recipe::{Action, AreaDoubt, FileFormat, Step, Way};
use ds_run::copies::Passwords;
use ds_run::evidence::{Keys, keys, same_key};
use ds_run::files::{FoundArea, Opened, RawRow};
use ds_run::kept::kept_tables;
use ds_run::prepare::{Context, Ready, Snapshot, prepare};
use ds_run::propose::{Draft, DraftTable, KnownSource};
use ds_run::run::Run;
use ds_run::save::{End, Saved, Target, save};
use ds_run::tables::{
    Areas, Chain, Count, beginning, chain, finish_read, plan, plan_after, reach, reads,
};
use ds_run::{RunError, folder, made};
use std::borrow::Cow;
use std::collections::BTreeMap;

use std::sync::{Arc, PoisonError};

/// Parts of a file as it is that a draft remembers.
const MOST_RAW: usize = 20;

/// The decisions about how the sheets of a file are read.
type Sheets = BTreeMap<Option<String>, SheetChoice>;

/// The file, the folder or the server of a draft, and how it is read.
struct DraftFile {
    place: Place,
    format: Option<FileFormat>,
    sheets: Sheets,
    folder: Option<KnownFiles>,
    known: KnownSource,
}

/// What the project knows about the files of a folder.
struct KnownFiles {
    /// The contents that a person uses or leaves out.
    choices: BTreeMap<String, bool>,
    /// The contents of the other sources.
    already: BTreeMap<String, SourceId>,
    /// The files that the project uses now.
    accepted: Vec<FolderFile>,
}

/// Something to do, with everything that it needs.
enum Task {
    Draft {
        id: u32,
        job: DraftJob,
        file: Box<DraftFile>,
        draft: Option<Arc<Draft>>,
    },
    Prepare {
        revision: u64,
        snapshot: Snapshot,
        areas: Areas,
    },
    Save(Box<SaveRequest>),
    Trial(Box<TrialTask>),
    Keys {
        revision: u64,
        snapshot: Snapshot,
        areas: Arc<Areas>,
    },
    View {
        revision: u64,
        table: TableId,
        view: View,
        snapshot: Snapshot,
        areas: Arc<Areas>,
        stages: Arc<Vec<Rows>>,
    },
    Values {
        revision: u64,
        wanted: Wanted,
        snapshot: Snapshot,
        areas: Arc<Areas>,
        stages: Arc<Vec<Rows>>,
    },
    /// What the rows say about people, and what remains in the copy that a person looks at.
    People(Box<LookTask>),
    /// A protected copy.
    Copy(Box<CopyRequest>),
    Suggest(Box<SuggestTask>),
    Propose(Box<ProposeTask>),
}

/// A step to try, with everything that it needs.
struct TrialTask {
    number: u64,
    input: Arc<TryStepInput>,
    /// The present decisions.
    base: Snapshot,
    /// The decisions with the step.
    with: Snapshot,
    step: StepId,
    areas: Arc<Areas>,
    /// The columns that have no value in any file.
    empty: Vec<ColumnId>,
    /// What happens to the rows of each stage with the present decisions, when it is known.
    stages: Option<Arc<Vec<Rows>>>,
}

/// The password for a server. A file needs none.
fn password(shared: &Shared, place: Option<&Place>) -> Result<Password, ProjectError> {
    let server = place.and_then(Place::server);
    let password = server.map(|server| shared.secrets.read(server));
    let password = password.transpose()?.flatten();
    Ok(password.map(Password::new).unwrap_or_default())
}

/// Works until the project closes.
pub(crate) fn run(shared: &Shared, base: &Work) {
    let project = lock(&shared.state).snapshot.recipe.id.to_string();
    let secrets = shared.secrets.clone();
    // Without a password, the server says what is missing.
    let passwords: Passwords = Arc::new(move |server| {
        let password = secrets.read(server).ok().flatten();
        password.map(Password::new).unwrap_or_default()
    });
    while let Some((task, work, run)) = next(shared, base, (&project, &passwords)) {
        match task {
            Task::Draft {
                id,
                job,
                file,
                draft,
            } => {
                let result = run.work(|run| study(run, &work, &job, &file, draft));
                finish_draft(shared, id, job, result);
            }
            Task::Prepare {
                revision,
                snapshot,
                areas,
            } => {
                let runs = lock(&shared.state).project.runs();
                let mut see = |ready| see(shared, revision, &snapshot, ready);
                // A password that cannot be read is a problem of the run, which says it.
                let password = password(shared, snapshot.private.destination.as_ref());
                let password = password.unwrap_or_default();
                let result = run.work(|run| {
                    let kept = kept_tables(&work, &snapshot, &runs, &password)?;
                    let areas = Areas { kept, ..areas };
                    prepare(run, &work, &snapshot, areas, context(), &mut see)
                });
                finish_tables(shared, revision, result);
            }
            Task::Save(request) => {
                let runs = lock(&shared.state).project.runs();
                let result = run.work(|run| {
                    let password = password(shared, Some(&request.place));
                    let target = Target {
                        place: &request.place,
                        password: &password.map_err(|_| RunError::Record)?,
                        beside: &request.beside,
                        runs: &runs,
                        accepted: &request.accepted,
                        language: request.language,
                    };
                    save(run, &work, &request.snapshot, context(), target)
                });
                finish_save(shared, &request, result);
            }
            Task::Trial(task) => {
                let result = run.work(|_| try_step(shared, &work, &task));
                finish_trial(shared, task.number, result);
            }
            Task::Keys {
                revision,
                snapshot,
                areas,
            } => {
                let result = run.work(|_| keys(&work, &snapshot, &areas));
                finish_keys(shared, revision, result);
            }
            Task::View {
                revision,
                table,
                view,
                snapshot,
                areas,
                stages,
            } => {
                let key = (table, view);
                let result = run.work(|_| look(&work, &snapshot, &areas, &stages, key));
                finish_view(shared, revision, (table, view), result);
            }
            Task::Values {
                revision,
                wanted,
                snapshot,
                areas,
                stages,
            } => {
                let result = run.work(|_| read(&work, &snapshot, &areas, &stages, wanted));
                finish_values(shared, revision, wanted, result);
            }
            Task::People(task) => {
                let about = task.about();
                let result = run.work(|_| people::look(&work, *task));
                people::finish(shared, about, result);
            }
            Task::Copy(request) => {
                let runs = lock(&shared.state).project.runs_of(request.copy());
                let result = run.work(|run| {
                    let password = password(shared, Some(request.place()));
                    let password = password.map_err(|_| RunError::Record)?;
                    people::write(run, &work, &request, (&runs, &password), context())
                });
                people::finish_write(shared, &request, result);
            }
            Task::Suggest(task) => {
                let revision = task.revision;
                let result = run.work(|_| suggestions::search(shared, &work, *task));
                suggestions::finish(shared, revision, result);
            }
            Task::Propose(task) => {
                let result = run.work(|_| proposals::search(shared, &work, &task));
                proposals::finish(shared, task.revision, result);
            }
        }
    }
}

pub(crate) fn context() -> Context {
    let year = jiff::ZonedDateTime::now().year();
    Context {
        limits: Limits::default(),
        this_year: u16::try_from(year).unwrap_or_default(),
    }
}

/// Waits for the next work. `None` when the project closes.
fn next(
    shared: &Shared,
    base: &Work,
    (project, passwords): (&str, &Passwords),
) -> Option<(Task, Work, Arc<Run>)> {
    let mut state = lock(&shared.state);
    loop {
        if state.closing {
            return None;
        }
        let Some(task) = pick(&mut state) else {
            let woken = shared.wake.wait(state);
            state = woken.unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        // Nothing that a screen shows changes when work starts that nobody waits for.
        if !matches!(task, Task::Suggest(_) | Task::Propose(_)) {
            state.changes += 1;
        }
        match base.another() {
            Ok(work) => {
                let run = Run::new(&work);
                let run = Arc::new(run.with_servers(project.to_owned(), Arc::clone(passwords)));
                state.current = Some(Current {
                    run: Arc::clone(&run),
                    about: match &task {
                        Task::Draft { id, .. } => Subject::Draft(*id),
                        Task::Save(_) => Subject::Save,
                        Task::Trial(_) => Subject::Trial,
                        Task::People(_) => Subject::People,
                        Task::Copy(_) => Subject::Copy,
                        Task::Prepare { .. }
                        | Task::Keys { .. }
                        | Task::View { .. }
                        | Task::Values { .. } => Subject::Tables,
                        Task::Suggest(_) | Task::Propose(_) => Subject::Idle,
                    },
                    by_person: false,
                });
                return Some((task, work, run));
            }
            Err(error) => match task {
                Task::Draft { id, .. } => {
                    if let Some(slot) = state.drafts.get_mut(&id) {
                        slot.problem = Some(error.into());
                    }
                }
                Task::Save(_) => state.save_problem = Some(error.into()),
                Task::Trial(_) => {
                    if let Some(trial) = &mut state.trial {
                        trial.problem = Some(error.into());
                    }
                }
                Task::Prepare { .. } => state.problem = Some(error.into()),
                Task::Keys { .. } => {
                    state.keys = KeyLook::Failed;
                    state.problem = Some(error.into());
                }
                Task::View { table, view, .. } => {
                    state.views.insert((table, view), Err(error.into()));
                }
                Task::Values { wanted, .. } => {
                    state.values.insert(wanted, Err(error.into()));
                }
                Task::People(task) => state.protecting.fail(task.about(), error.into()),
                Task::Copy(request) => state.protecting.not_saved(request.copy(), error.into()),
                Task::Suggest(_) => suggestions::give_up(&mut state),
                Task::Propose(_) => proposals::give_up(&mut state),
            },
        }
    }
}

fn pick(state: &mut State) -> Option<Task> {
    while let Some((id, job)) = state.jobs.pop_front() {
        if let Some(slot) = state.drafts.get_mut(&id) {
            slot.problem = None;
        }
        if let Some(slot) = state.drafts.get(&id) {
            let folders = &state.snapshot.private.folders;
            let accepted = slot.source.and_then(|source| folders.get(&source));
            let mut sources = state.snapshot.recipe.sources.iter();
            let source = sources.find(|source| Some(source.id) == slot.source);
            let known = KnownSource {
                areas: source.map_or_else(Vec::new, |source| source.areas.clone()),
                wanted: slot.wanted.clone(),
            };
            let folder = slot.folder.as_ref().map(|choices| KnownFiles {
                choices: choices.clone(),
                already: state.contents(slot.source),
                accepted: accepted.cloned().unwrap_or_default(),
            });
            return Some(Task::Draft {
                id,
                job,
                file: Box::new(DraftFile {
                    place: slot.place.clone(),
                    format: slot.format.clone(),
                    sheets: slot.sheets.clone(),
                    folder,
                    known,
                }),
                draft: slot.draft.clone(),
            });
        }
    }
    if let Some(request) = state.save.take() {
        return Some(Task::Save(Box::new(request)));
    }
    if let Some(request) = state.protecting.save.take() {
        return Some(Task::Copy(Box::new(request)));
    }
    if let Some(task) = pick_trial(state) {
        return Some(task);
    }
    if state.prepare {
        state.prepare = false;
        return Some(Task::Prepare {
            revision: state.revision,
            snapshot: state.snapshot.clone(),
            areas: Areas::clone(&state.areas),
        });
    }
    if matches!(state.keys, KeyLook::Asked) {
        state.keys = KeyLook::Working;
        return Some(Task::Keys {
            revision: state.revision,
            snapshot: state.snapshot.clone(),
            areas: Arc::clone(&state.areas),
        });
    }
    while let Some((table, view)) = state.wanted.pop_front() {
        let prepared = state.tables.get(&table);
        if let Some(stages) = prepared.and_then(|table| table.stages.as_ref()) {
            return Some(Task::View {
                revision: state.revision,
                table,
                view,
                snapshot: state.snapshot.clone(),
                areas: Arc::clone(&state.areas),
                stages: Arc::clone(stages),
            });
        }
    }
    while let Some(wanted) = state.wanted_values.pop_front() {
        let prepared = state.tables.get(&wanted.table());
        if let Some(stages) = prepared.and_then(|table| table.stages.as_ref()) {
            return Some(Task::Values {
                revision: state.revision,
                wanted,
                snapshot: state.snapshot.clone(),
                areas: Arc::clone(&state.areas),
                stages: Arc::clone(stages),
            });
        }
    }
    if let Some(task) = people::pick(state) {
        return Some(Task::People(Box::new(task)));
    }
    if let Some(task) = suggestions::pick(state) {
        return Some(Task::Suggest(Box::new(task)));
    }
    proposals::pick(state).map(|task| Task::Propose(Box::new(task)))
}

/// The step that a person tries. It goes before the tables, but it needs their files.
fn pick_trial(state: &mut State) -> Option<Task> {
    let table = state
        .trial
        .as_ref()
        .filter(|trial| trial.waits)?
        .input
        .table;
    let trial = state.trial.as_ref()?;
    let (recipe, checked) = (&trial.snapshot.recipe, &trial.snapshot.checked);
    let mut needed = reads(recipe, checked, table);
    needed.push(table);
    let has_files = needed.iter().all(|table| state.has_files(*table));
    if !has_files && state.prepare {
        return None;
    }
    let areas = Arc::clone(&state.areas);
    let base = state.snapshot.clone();
    let prepared = state.tables.get(&table);
    let stages = prepared.and_then(|table| table.stages.clone());
    let missing = state.area_problems.values().next().copied();
    let trial = state.trial.as_mut()?;
    trial.waits = false;
    if !has_files {
        trial.problem = missing.or(state.problem).or(Some(Problem::Stale));
        state.changes += 1;
        return None;
    }
    trial.problem = None;
    Some(Task::Trial(Box::new(TrialTask {
        number: trial.number,
        input: Arc::clone(&trial.input),
        base,
        with: trial.snapshot.clone(),
        step: trial.step,
        empty: trial.empty.clone(),
        areas,
        stages,
    })))
}

/// What the work for a draft gives.
enum Studied {
    Draft(Box<Draft>),
    Raw(Vec<RawRow>),
}

fn study(
    run: &Run,
    work: &Work,
    job: &DraftJob,
    file: &DraftFile,
    draft: Option<Arc<Draft>>,
) -> Result<Studied, RunError> {
    let context = context();
    let year = context.this_year;
    let model = draft.as_deref().and_then(|draft| {
        let folder = draft.folder.as_ref()?;
        Some(folder.files.get(folder.model)?.name.as_str())
    });
    let open = || {
        let path = match &file.place {
            Place::File(path) => path,
            Place::Server(server) => return Opened::of_server(run, server, context.limits),
        };
        // The rows of a folder as they are, are the ones of the file that gives the columns.
        let path = match (&file.folder, model) {
            (Some(_), Some(name)) => Cow::Owned(path.join(name)),
            (Some(_), None) => return Err(RunError::Unknown),
            (None, _) => Cow::Borrowed(path.as_path()),
        };
        Opened::new(&path, file.format.as_ref(), context.limits, run.watch())
    };
    let follow_all = |opened: &mut Opened, draft: &mut Draft| {
        let mut sheets = file.sheets.iter();
        sheets.try_for_each(|(sheet, choice)| {
            follow(work, opened, draft, sheet.as_deref(), choice, year)
        })
    };
    let known = || {
        let known = draft.as_deref().cloned();
        known.ok_or(RunError::Unknown)
    };
    Ok(match (job, &file.folder) {
        // Another start of a table is another table in each file of a folder.
        (DraftJob::Read | DraftJob::Start(..), Some(folder)) => {
            let wanted = folder::Wanted {
                folder: file.place.file().ok_or(RunError::Unknown)?,
                format: match file.format {
                    Some(FileFormat::Text { read }) => Some(read),
                    _ => None,
                },
                choices: &folder.choices,
                already: &folder.already,
                accepted: &folder.accepted,
                known: &file.known,
            };
            let mut now = folder::draft(run, work, wanted, context, &mut |opened, draft| {
                follow_all(opened, draft)
            })?;
            if let Some(before) = draft.as_deref() {
                keep_answers(work, before, &mut now, year)?;
            }
            Studied::Draft(Box::new(now))
        }
        (DraftJob::Read, None) => {
            // Somebody asked to read it now.
            run.read_servers_again();
            let mut opened = open()?;
            let mut draft = Draft::new(work, opened.tables(work)?, year)?;
            draft.known = file.known.clone();
            follow_all(&mut opened, &mut draft)?;
            Studied::Draft(Box::new(draft))
        }
        (DraftJob::Look(sheet, from), _) => {
            Studied::Raw(open()?.look(work, sheet.as_deref(), *from)?)
        }
        (DraftJob::Start(sheet, start), None) => {
            let mut draft = known()?;
            let sheet = sheet.as_deref();
            let tables = open()?.tables_at(work, sheet, *start)?;
            draft.replace(work, sheet, tables, year)?;
            Studied::Draft(Box::new(draft))
        }
        (DraftJob::Answer(table, doubt, choice), _) => {
            let mut draft = known()?;
            let table = draft.tables.get_mut(*table).ok_or(RunError::Unknown)?;
            table.answer(work, *doubt, *choice, year)?;
            Studied::Draft(Box::new(draft))
        }
    })
}

/// Takes the answers of a person about the tables that did not change their place, after a folder was read again.
fn keep_answers(work: &Work, before: &Draft, now: &mut Draft, year: u16) -> Result<(), RunError> {
    for table in &mut now.tables {
        let is_same = |old: &&DraftTable| {
            (&old.loaded.sheet, old.loaded.header) == (&table.loaded.sheet, table.loaded.header)
        };
        let Some(old) = before.tables.iter().find(is_same) else {
            continue;
        };
        let is_answered =
            |doubt: &AreaDoubt| old.loaded.doubts.contains(doubt) && !old.open.contains(doubt);
        let open: Vec<AreaDoubt> = table
            .open
            .iter()
            .filter(|doubt| !is_answered(doubt))
            .copied()
            .collect();
        if old.rows != table.rows || open != table.open {
            table.follow(work, old.rows, &open, year)?;
        }
    }
    Ok(())
}

/// Reads a sheet as somebody decided before.
fn follow(
    work: &Work,
    file: &mut Opened,
    draft: &mut Draft,
    sheet: Option<&str>,
    choice: &SheetChoice,
    year: u16,
) -> Result<(), RunError> {
    // The file can be another one with the same name, without this sheet.
    if !draft
        .sheets
        .iter()
        .any(|known| known.name.as_deref() == sheet)
    {
        return Ok(());
    }
    let of_sheet = |table: &&mut DraftTable| table.loaded.sheet.as_deref() == sheet;
    let start = |table: &DraftTable| match table.loaded.header {
        Some((first, last)) => (first, last + 1 - first),
        None => (table.loaded.rows.0, 0),
    };
    let wanted = (choice.start.row, u64::from(choice.start.header_rows));
    let mut found = draft.tables.iter_mut().filter(of_sheet);
    let is_there = found.next().is_some_and(|table| start(table) == wanted);
    if !is_there || found.next().is_some() {
        let tables = file.tables_at(work, sheet, choice.start)?;
        draft.replace(work, sheet, tables, year)?;
    }
    if let Some((rows, open)) = &choice.rows
        && let Some(table) = draft.tables.iter_mut().find(of_sheet)
    {
        table.follow(work, *rows, open, year)?;
    }
    Ok(())
}

fn finish_draft(shared: &Shared, id: u32, job: DraftJob, result: Result<Studied, RunError>) {
    let mut state = lock(&shared.state);
    state.current = None;
    state.changes += 1;
    // A person can drop a draft while it is read.
    let Some(slot) = state.drafts.get_mut(&id) else {
        return;
    };
    match (result, job) {
        (Ok(Studied::Draft(draft)), _) => slot.draft = Some(Arc::from(draft)),
        (Ok(Studied::Raw(rows)), DraftJob::Look(sheet, from)) => {
            if slot.raw.len() >= MOST_RAW {
                slot.raw.clear();
            }
            slot.raw.insert((sheet, from), Arc::new(rows));
        }
        (Ok(Studied::Raw(_)), _) => {}
        (Err(error), _) => slot.problem = Some(error.into()),
    }
}

/// Remembers which content of a file the tables show. What a person accepted stays, so that a run can say what changed.
/// The same content in another reading is accepted already.
fn remember(state: &mut State, id: AreaId, found: &FoundArea, hash: String) -> Result<(), Problem> {
    let mut sources = state.snapshot.recipe.sources.iter();
    let source = sources.find(|source| source.areas.iter().any(|area| area.id == id));
    let source = source.ok_or(Problem::Internal)?;
    let private = &state.snapshot.private;
    let mut shape = found.remembered(&hash);
    // Each file of a folder has its own shape.
    let known = private.shapes.get(&id).filter(|_| !source.folder);
    if let Some(known) = known {
        // Only a run knows more about a content.
        shape.shares.clone_from(&known.shares);
        shape.unsaved = known.unsaved;
    }
    let source = source.id;
    let is_other = known.is_some_and(|known| known.hash == hash && *known != shape);
    if !is_other && private.contents.get(&source) == Some(&hash) {
        return Ok(());
    }
    state.project.change_private(|private| {
        private.contents.insert(source, hash);
        if is_other {
            private.shapes.insert(id, shape);
        }
    })?;
    state.refresh_private();
    Ok(())
}

/// Keeps something that became ready, when it still belongs to the present decisions.
fn see(shared: &Shared, revision: u64, snapshot: &Snapshot, ready: Ready) {
    let mut state = lock(&shared.state);
    if state.revision != revision {
        return;
    }
    state.changes += 1;
    let state = &mut *state;
    match ready {
        Ready::Area(id, found, hash) => {
            let kept = remember(state, id, &found, hash);
            if let Err(error) = kept {
                state.problem = Some(error);
            }
            state.area_problems.remove(&id);
            let known = Arc::make_mut(&mut state.areas);
            known.files.insert(id, *found);
            // What was found is about the file as it was, and other tables can read it.
            known.finished.clear();
            known.borders.clear();
            state.suggestions.clear();
            state.proposed.look_again();
        }
        Ready::NoArea(id, error) => {
            state.area_problems.insert(id, error.into());
        }
        Ready::First(id, order) => {
            let last = snapshot.checked.last_stage(id);
            let shown = plan(snapshot.decisions(), &state.areas, id, last);
            let first = plan(snapshot.decisions(), &state.areas, id, 0);
            let table = state.tables.entry(id).or_default();
            let old = table.rows.as_ref();
            let is_shown = shown.is_ok_and(|plan| old.is_some_and(|old| old.fits(&plan)));
            // The rows of the files are not the rows of the table when a step gives others.
            if let (Ok(first), false, 0) = (first, is_shown, last) {
                table.rows = Some(Listed::new(order, &first));
            }
        }
        Ready::Counted(id, counted) => {
            let known = Arc::make_mut(&mut state.areas);
            known.borders.extend(counted.borders);
            let last = snapshot.checked.last_stage(id);
            if let Ok(plan) = plan(snapshot.decisions(), &state.areas, id, last) {
                let table = state.tables.entry(id).or_default();
                table.rows = Some(Listed::new(counted.last, &plan));
                table.stages = Some(Arc::new(counted.stages));
                table.count = Some(counted.count);
            }
        }
        Ready::Partly(id, stages, borders, error) => {
            let known = Arc::make_mut(&mut state.areas);
            known.borders.extend(borders);
            let table = state.tables.entry(id).or_default();
            table.stages = Some(Arc::new(stages));
            table.problem = Some(error.into());
        }
        Ready::Finished(id, name) => {
            Arc::make_mut(&mut state.areas).finished.insert(id, name);
        }
        Ready::Alone(id, steps) => {
            let steps = steps.iter().map(|(step, alone)| (*step, alone.into()));
            state.tables.entry(id).or_default().alone = steps.collect();
        }
        Ready::Related(id, found) => {
            let last = snapshot.checked.last_stage(id);
            if let Ok(plan) = plan(snapshot.decisions(), &state.areas, id, last) {
                let found = found.into_iter();
                let found = found.map(|(relation, order)| (relation, Listed::new(order, &plan)));
                state.tables.entry(id).or_default().related = found.collect();
            }
        }
        Ready::Fits(id, fits) => state.tables.entry(id).or_default().fits = Some(fits),
        Ready::Studied(id, columns) => {
            state.studies.insert(id, columns);
        }
        Ready::Made(id, columns) => {
            state.made.insert(id, columns.into_iter().collect());
        }
        Ready::NoTable(id, error) => {
            state.tables.entry(id).or_default().problem = Some(error.into());
        }
    }
}

fn finish_tables(shared: &Shared, revision: u64, result: Result<(), RunError>) {
    let mut state = lock(&shared.state);
    let by_person = state
        .current
        .take()
        .is_some_and(|current| current.by_person);
    state.changes += 1;
    if state.revision != revision {
        return;
    }
    match result {
        Ok(()) => {}
        // Something else went first, so it continues later. What was ready is in the working data.
        Err(error) if error.is_stopped() && !by_person => state.prepare = true,
        Err(error) => state.problem = Some(error.into()),
    }
}

/// Something that a trial found out.
enum Tried {
    Finished(Vec<(TableId, String)>),
    Areas(Arc<Areas>),
    Alone(Box<(AloneRows, Listed)>),
    /// The first rows of a step that still makes the other ones.
    First(Arc<Areas>, Listed),
    Rows(Listed),
    Made(MadeStudies, Snapshot),
    Count(Count),
    Changed(Vec<(ColumnId, u64)>, Listed),
    Taken(Arc<Rows>, Option<Listed>),
}

/// Finds out what a step does, first what a person sees first.
fn try_step(shared: &Shared, work: &Work, task: &TrialTask) -> Result<(), RunError> {
    let table = task.input.table;
    let show = |tried| show(shared, task.number, tried);
    let of = |snapshot: &Snapshot| {
        let mut tables = snapshot.recipe.tables.iter();
        let table = tables.find(|known| known.id == table);
        table.map(|table| table.steps.clone())
    };
    let (Some(before), Some(steps)) = (of(&task.base), of(&task.with)) else {
        return Err(RunError::Unknown);
    };
    let place = steps.iter().position(|step| step.id == task.step);
    let place = place.ok_or(RunError::Unknown)?;
    let mut areas = Areas::clone(&task.areas);
    for snapshot in [&task.base, &task.with] {
        let decisions = snapshot.decisions();
        show(Tried::Finished(finish_read(
            work, decisions, &mut areas, table,
        )?));
    }
    let base = task.base.decisions();
    let is_other = steps
        .get(place)
        .is_some_and(|step| step.action.changes_shape());
    // The steps before this one are the same in both, besides types of text, which take no row.
    let earlier = steps.iter().take(place);
    let is_known = |step: &&Step| before.iter().any(|known| known.id == step.id);
    let earlier = earlier.filter(is_known).count();
    let (stage, _) = base.1.stage_after(table, earlier);
    let known = task.stages.as_ref().and_then(|stages| stages.get(stage));
    let known = known.filter(|_| !is_other);
    if let Some(rows) = known {
        let (plan, first) = plan_after(base, &areas, table, earlier)?;
        let order = order(work, &plan, rows, earlier - first)?;
        show(Tried::Areas(Arc::new(areas.clone())));
        show(Tried::Rows(Listed::new(order, &plan)));
    }
    if is_other {
        let decisions = task.with.decisions();
        let (stage, own) = decisions.1.stage_after(table, place + 1);
        if let Some(areas) = beginning(work, decisions, &areas, (table, stage))? {
            let plan = plan(decisions, &areas, table, stage)?;
            let order = order(work, &plan, &rows(work, &plan, own)?, own)?;
            let listed = Listed::new(order, &plan);
            show(Tried::First(Arc::new(areas), listed));
        }
    }
    let year = context().this_year;
    // The values of new columns need the tables that the steps until there make.
    let study = |snapshot: &Snapshot, place: usize| {
        let (decisions, mut areas) = (snapshot.decisions(), areas.clone());
        let (stage, _) = decisions.1.stage_after(table, place + 1);
        let until = (table, stage);
        reach(work, decisions, &mut areas, until, &mut Vec::new())?;
        made::study(work, decisions, &areas, (table, place), year)
    };
    let mut with = task.with.clone();
    let made = study(&with, place)?;
    if !made.is_empty() {
        let studies = MadeStudies {
            before: match task.input.step {
                Some(_) => study(&task.base, earlier)?,
                None => Vec::new(),
            },
            now: made,
        };
        let known = Known {
            empty: &task.empty,
            studies: Some(&studies),
        };
        let (snapshot, _) =
            attempt(&task.base, &task.input, known).map_err(|_| RunError::Unknown)?;
        with = snapshot;
        show(Tried::Made(studies, with.clone()));
    }
    let decisions = with.decisions();
    let Chain { stages, end } = chain(work, decisions, &mut areas, table)?;
    show(Tried::Areas(Arc::new(areas.clone())));
    let shown = if is_other { place + 1 } else { place };
    let (stage, own) = decisions.1.stage_after(table, shown);
    // A step that cannot run is this one or a later one.
    let Some(rows) = stages.get(stage) else {
        return end.map(|_| ());
    };
    let plan = plan(decisions, &areas, table, stage)?;
    if known.is_none() {
        let order = order(work, &plan, rows, own)?;
        show(Tried::Rows(Listed::new(order, &plan)));
    }
    // The rows that a step takes before it makes others are rows of the stage before.
    if let Some(ended) = stage.checked_sub(1).and_then(|last| stages.get(last))
        && is_other
    {
        show(Tried::Taken(Arc::new(ended.clone()), None));
    }
    show(Tried::Count(end?));
    let action = steps.get(place).map(|step| &step.action);
    if action.is_some_and(takes_rows) {
        let order = taken_by(work, rows, task.step)?;
        let fates = Arc::new(rows.clone());
        show(Tried::Taken(fates, Some(Listed::new(order, &plan))));
        return Ok(());
    }
    if matches!(action, Some(Action::Lookup { .. })) {
        let found = alone(work, &plan, rows, task.step)?;
        let counts = AloneRows::from(&found);
        let listed = Listed::new(found.order, &plan);
        show(Tried::Alone(Box::new((counts, listed))));
        return Ok(());
    }
    let columns = action.map(changes_in_place).unwrap_or_default();
    if !columns.is_empty() {
        let (cells, order) = changed(work, &plan, rows, own, &columns)?;
        show(Tried::Changed(cells, Listed::new(order, &plan)));
    }
    Ok(())
}

/// Keeps something that a trial found out, when a person still tries this step.
fn show(shared: &Shared, number: u64, tried: Tried) {
    let mut state = lock(&shared.state);
    let state = &mut *state;
    let trial = state.trial.as_mut();
    let Some(trial) = trial.filter(|trial| trial.number == number) else {
        return;
    };
    match tried {
        // A decision drops the trial, so these tables are the ones of the present decisions.
        Tried::Finished(tables) => {
            let known = Arc::make_mut(&mut state.areas);
            known.finished.extend(tables);
        }
        Tried::Alone(found) => {
            trial.alone = Some(found.0);
            trial.touched = Some(found.1);
        }
        Tried::Areas(areas) => trial.areas = Some(areas),
        Tried::First(areas, rows) => {
            trial.areas = Some(areas);
            trial.rows = Some(rows);
            trial.has_more = true;
        }
        Tried::Rows(rows) => {
            trial.rows = Some(rows);
            trial.has_more = false;
        }
        Tried::Made(studies, snapshot) => {
            trial.studies = Some(studies);
            trial.snapshot = snapshot;
        }
        Tried::Count(count) => trial.count = Some(count),
        Tried::Changed(cells, rows) => {
            trial.changed = Some(cells);
            trial.touched = Some(rows);
        }
        Tried::Taken(fates, rows) => {
            trial.fates = Some(fates);
            trial.touched = rows;
        }
    }
    state.changes += 1;
}

fn finish_trial(shared: &Shared, number: u64, result: Result<(), RunError>) {
    let mut state = lock(&shared.state);
    let by_person = state
        .current
        .take()
        .is_some_and(|current| current.by_person);
    state.changes += 1;
    let trial = state.trial.as_mut();
    let Some(trial) = trial.filter(|trial| trial.number == number) else {
        return;
    };
    match result {
        Ok(()) => {}
        Err(error) if error.is_stopped() && !by_person => trial.waits = true,
        Err(error) => trial.problem = Some(error.into()),
    }
}

/// Shows the end of a run. It counts also when a person decided something else during the run.
fn finish_save(shared: &Shared, request: &SaveRequest, result: Result<End, RunError>) {
    let mut state = lock(&shared.state);
    state.current = None;
    state.changes += 1;
    // What the run says about the old place is not about the one that somebody chose in the meantime.
    let has_moved = state.snapshot.private.destination != request.snapshot.private.destination;
    // Rows can refer to the ones that are in the database now.
    let recipe = &state.snapshot.recipe;
    let has_new = matches!(result, Ok(End::Saved(_)));
    if has_new && !recipe.relations.is_empty() && recipe.way() != Way::Replace {
        state.prepare = true;
    }
    match result {
        Ok(End::Saved(Saved { learned, .. }) | End::NothingNew(learned)) => {
            if let Err(problem) = state.learn(&request.snapshot, learned) {
                state.save_problem = Some(problem);
            }
        }
        Ok(End::Waits(decision)) if has_moved && decision.cause() == Cause::Destination => {}
        // What the run needs can be decided already.
        Ok(End::Waits(decision)) if state.revision == request.revision => {
            state.ask(decision);
        }
        Ok(End::Waits(_)) => {}
        Err(error) if has_moved || error.is_stopped() => {}
        Err(error) => state.save_problem = Some(error.into()),
    }
}

fn finish_keys(shared: &Shared, revision: u64, result: Result<Keys, RunError>) {
    let mut state = lock(&shared.state);
    let by_person = state
        .current
        .take()
        .is_some_and(|current| current.by_person);
    state.changes += 1;
    if state.revision != revision {
        return;
    }
    match result {
        Ok(keys) => state.keys = KeyLook::Done(keys),
        Err(error) if error.is_stopped() && !by_person => state.keys = KeyLook::Asked,
        Err(error) => {
            state.keys = KeyLook::Failed;
            state.problem = Some(error.into());
        }
    }
}

/// Writes the rows that a person wants to see. `None` when there is none.
fn look(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    stages: &[Rows],
    (table, view): (TableId, View),
) -> Result<Option<Listed>, RunError> {
    let decisions = snapshot.decisions();
    let mut tables = snapshot.recipe.tables.iter();
    let known = tables.find(|known| known.id == table);
    let steps = known.and_then(|known| steps_of(known, view).ok());
    let steps = steps.ok_or(RunError::Unknown)?;
    let (stage, own) = decisions.1.stage_after(table, steps);
    let plan = plan(decisions, areas, table, stage)?;
    let rows = stages.get(stage).ok_or(RunError::Unknown)?;
    let found = match view {
        View::All {} | View::After { .. } => order(work, &plan, rows, own)?,
        // They come with the relations, whatever happens with them.
        View::Taken {
            by: Taker::NoPartner { .. },
        } => return Ok(None),
        View::Taken { by } => {
            let mut reasons = rows.reasons.iter().map(|(reason, _)| *reason);
            match reasons.find(|reason| Taker::from(*reason) == by) {
                Some(reason) => taken(work, rows, reason)?,
                None => return Ok(None),
            }
        }
        View::Alone { step } => alone(work, &plan, rows, step)?.order,
        View::SameKey {} => match same_key(work, snapshot, areas, table, stages)? {
            Some(order) => order,
            None => return Ok(None),
        },
        View::Cells { column, kind } => with_state(work, &plan, rows, column, kind.states())?,
        // The rows of a trial are in the trial.
        View::Trial { .. } => return Ok(None),
    };
    Ok(Some(Listed::new(found, &plan)))
}

fn finish_view(
    shared: &Shared,
    revision: u64,
    key: (TableId, View),
    result: Result<Option<Listed>, RunError>,
) {
    let mut state = lock(&shared.state);
    let by_person = state
        .current
        .take()
        .is_some_and(|current| current.by_person);
    state.changes += 1;
    if state.revision != revision {
        return;
    }
    match result {
        Err(error) if error.is_stopped() && !by_person => state.wanted.push_front(key),
        result => {
            state.views.insert(key, result.map_err(Into::into));
        }
    }
}

fn finish_values(shared: &Shared, revision: u64, wanted: Wanted, result: Result<Found, RunError>) {
    let mut state = lock(&shared.state);
    let by_person = state
        .current
        .take()
        .is_some_and(|current| current.by_person);
    state.changes += 1;
    if state.revision != revision {
        return;
    }
    match result {
        Err(error) if error.is_stopped() && !by_person => state.wanted_values.push_front(wanted),
        result => {
            state.values.insert(wanted, result.map_err(Into::into));
        }
    }
}
