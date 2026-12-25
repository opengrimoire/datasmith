//! The thread that does all long work of an open project, one piece after the other.
//!
//! What a person waits for goes first: files that they add, then the tables, then other rows that they want to see.

use crate::session::{Current, DraftJob, Listed, Shared, State, lock};
use crate::view::{Taker, View};
use ds_engine::Work;
use ds_engine::fit::with_state;
use ds_engine::rows::{Rows, order, taken};
use ds_import::Limits;
use ds_recipe::ids::TableId;
use ds_recipe::reading::text::TextFormat;
use ds_run::RunError;
use ds_run::files::{Opened, RawRow};
use ds_run::prepare::{Context, Ready, Snapshot, prepare};
use ds_run::propose::Draft;
use ds_run::run::Run;
use ds_run::tables::{Areas, plan};
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

/// Parts of a file as it is that a draft remembers.
const MOST_RAW: usize = 20;

/// Something to do, with everything that it needs.
enum Task {
    Draft {
        id: u32,
        job: DraftJob,
        path: PathBuf,
        format: Option<TextFormat>,
        draft: Option<Arc<Draft>>,
    },
    Prepare {
        revision: u64,
        snapshot: Snapshot,
        areas: Areas,
    },
    View {
        revision: u64,
        table: TableId,
        view: View,
        snapshot: Snapshot,
        areas: Arc<Areas>,
        rows: Arc<Rows>,
    },
}

/// Works until the project closes.
pub(crate) fn run(shared: &Shared, base: &Work) {
    while let Some((task, work, run)) = next(shared, base) {
        match task {
            Task::Draft {
                id,
                job,
                path,
                format,
                draft,
            } => {
                let result = run.work(|run| study(run, &work, &job, &path, format, draft));
                finish_draft(shared, id, job, result);
            }
            Task::Prepare {
                revision,
                snapshot,
                areas,
            } => {
                let mut see = |ready| see(shared, revision, &snapshot, ready);
                let result =
                    run.work(|run| prepare(run, &work, &snapshot, areas, context(), &mut see));
                finish_tables(shared, revision, result);
            }
            Task::View {
                revision,
                table,
                view,
                snapshot,
                areas,
                rows,
            } => {
                let result = run.work(|_| look(&work, &snapshot, &areas, &rows, table, view));
                finish_view(shared, revision, (table, view), result);
            }
        }
    }
}

fn context() -> Context {
    let year = jiff::ZonedDateTime::now().year();
    Context {
        limits: Limits::default(),
        this_year: u16::try_from(year).unwrap_or_default(),
    }
}

/// Waits for the next work. `None` when the project closes.
fn next(shared: &Shared, base: &Work) -> Option<(Task, Work, Arc<Run>)> {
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
        state.changes += 1;
        match base.another() {
            Ok(work) => {
                let run = Arc::new(Run::new(&work));
                state.current = Some(Current {
                    run: Arc::clone(&run),
                    draft: match &task {
                        Task::Draft { id, .. } => Some(*id),
                        Task::Prepare { .. } | Task::View { .. } => None,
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
                Task::Prepare { .. } => state.problem = Some(error.into()),
                Task::View { table, view, .. } => {
                    state.views.insert((table, view), Err(error.into()));
                }
            },
        }
    }
}

fn pick(state: &mut State) -> Option<Task> {
    while let Some((id, job)) = state.jobs.pop_front() {
        if let Some(slot) = state.drafts.get_mut(&id) {
            slot.problem = None;
            return Some(Task::Draft {
                id,
                job,
                path: slot.path.clone(),
                format: slot.format,
                draft: slot.draft.clone(),
            });
        }
    }
    if state.prepare {
        state.prepare = false;
        return Some(Task::Prepare {
            revision: state.revision,
            snapshot: state.snapshot.clone(),
            areas: Areas::clone(&state.areas),
        });
    }
    while let Some((table, view)) = state.wanted.pop_front() {
        let prepared = state.tables.get(&table);
        if let Some((rows, _)) = prepared.and_then(|table| table.counted.as_ref()) {
            return Some(Task::View {
                revision: state.revision,
                table,
                view,
                snapshot: state.snapshot.clone(),
                areas: Arc::clone(&state.areas),
                rows: Arc::clone(rows),
            });
        }
    }
    None
}

/// What the work for a draft gives.
enum Studied {
    Draft(Draft),
    Raw(Vec<RawRow>),
}

fn study(
    run: &Run,
    work: &Work,
    job: &DraftJob,
    path: &std::path::Path,
    format: Option<TextFormat>,
    draft: Option<Arc<Draft>>,
) -> Result<Studied, RunError> {
    let context = context();
    let year = context.this_year;
    let open = || Opened::new(path, format, context.limits, run.watch());
    let known = draft.map(|draft| Draft::clone(&draft));
    let known = || known.ok_or(RunError::Unknown);
    Ok(match job {
        DraftJob::Read => {
            let tables = open()?.tables(work)?;
            Studied::Draft(Draft::new(work, tables, year)?)
        }
        DraftJob::Look(sheet, from) => Studied::Raw(open()?.look(work, sheet.as_deref(), *from)?),
        DraftJob::Start(sheet, start) => {
            let mut draft = known()?;
            let sheet = sheet.as_deref();
            let tables = open()?.tables_at(work, sheet, *start)?;
            draft.replace(work, sheet, tables, year)?;
            Studied::Draft(draft)
        }
        DraftJob::Answer(table, doubt, choice) => {
            let mut draft = known()?;
            let table = draft.tables.get_mut(*table).ok_or(RunError::Unknown)?;
            table.answer(work, *doubt, *choice, year)?;
            Studied::Draft(draft)
        }
    })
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
        (Ok(Studied::Draft(draft)), _) => slot.draft = Some(Arc::new(draft)),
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
            // What the file looked like the last time stays, so that a run can say what changed.
            if !state.snapshot.private.shapes.contains_key(&id) {
                let shape = found.remembered(&hash);
                let kept = state.project.change_private(|private| {
                    private.shapes.insert(id, shape);
                });
                match kept {
                    Ok(()) => state.refresh_private(),
                    Err(error) => state.problem = Some(error.into()),
                }
            }
            state.area_problems.remove(&id);
            Arc::make_mut(&mut state.areas).insert(id, *found);
        }
        Ready::NoArea(id, error) => {
            state.area_problems.insert(id, error.into());
        }
        Ready::First(id, order) => {
            let plan = plan(
                &snapshot.recipe,
                &snapshot.checked,
                &snapshot.private,
                &state.areas,
                id,
            );
            if let Ok(plan) = plan {
                let table = state.tables.entry(id).or_default();
                if !table.rows.as_ref().is_some_and(|old| old.fits(&plan)) {
                    table.rows = Some(Listed::new(order, &plan));
                }
            }
        }
        Ready::Counted(id, rows, count, order) => {
            let plan = plan(
                &snapshot.recipe,
                &snapshot.checked,
                &snapshot.private,
                &state.areas,
                id,
            );
            if let Ok(plan) = plan {
                let table = state.tables.entry(id).or_default();
                table.rows = Some(Listed::new(order, &plan));
                table.counted = Some((Arc::new(rows), count));
            }
        }
        Ready::Fits(id, fits) => state.tables.entry(id).or_default().fits = Some(fits),
        Ready::Studied(id, columns) => {
            state.studies.insert(id, columns);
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

/// Writes the rows that a person wants to see. `None` when there is none.
fn look(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    rows: &Rows,
    table: TableId,
    view: View,
) -> Result<Option<Listed>, RunError> {
    let plan = plan(
        &snapshot.recipe,
        &snapshot.checked,
        &snapshot.private,
        areas,
        table,
    )?;
    let found = match view {
        View::All {} => order(work, &plan, rows, plan.table.steps.len())?,
        View::After { step } => {
            let steps = plan.steps_until(step).ok_or(RunError::Unknown)?;
            order(work, &plan, rows, steps)?
        }
        View::Taken { by } => {
            let mut reasons = rows.reasons.iter().map(|(reason, _)| *reason);
            match reasons.find(|reason| Taker::from(*reason) == by) {
                Some(reason) => taken(work, rows, reason)?,
                None => return Ok(None),
            }
        }
        View::Cells { column, kind } => with_state(work, &plan, rows, column, kind.states())?,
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
