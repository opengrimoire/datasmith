//! The long work of protected copies: what the rows say, what remains in a copy, and its save.

use super::About;
use super::view::{CopyEnd, Names};
use crate::Problem;
use crate::session::{Shared, State, lock};
use ds_engine::Work;
use ds_engine::risk::Use;
use ds_postgres::Password;
use ds_project::keys::KeptKey;
use ds_project::runs::Runs;
use ds_protect::key::Key;
use ds_recipe::copies::{CopyKey, ProtectedCopy};
use ds_recipe::formula::Language;
use ds_recipe::ids::{ColumnId, CopyId, TableId};
use ds_recipe::place::Place;
use ds_run::RunError;
use ds_run::compare::Accepted;
use ds_run::prepare::{Context, Snapshot};
use ds_run::protect::about::{Guessed, guesses};
use ds_run::protect::improve::{Improved, improve};
use ds_run::protect::make::{Example, Originals};
use ds_run::protect::measure::Remains;
use ds_run::protect::save::{End, save};
use ds_run::protect::{Finished, Made, still, try_copy};
use ds_run::run::Run;
use ds_run::save::Target;
use ds_run::tables::Areas;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// What the rows of each table say about people.
pub(super) type Guesses = BTreeMap<TableId, Guessed>;

/// What a look needs.
pub(crate) struct LookTask {
    revision: u64,
    snapshot: Snapshot,
    areas: Areas,
    /// What an earlier look found out, when the rows are the same.
    guesses: Option<Arc<Guesses>>,
    copy: Option<CopyId>,
    /// The copy with its secret, when this computer has it.
    secret: Option<Key>,
    /// True to look for a better copy too.
    improves: bool,
}

/// What the rows say with the decisions of one moment.
pub(crate) struct Look {
    pub(super) guesses: Arc<Guesses>,
    pub(super) rows: BTreeMap<TableId, u64>,
    /// The result of the copy that a person looks at.
    pub(super) measured: Option<Measured>,
}

/// A copy that was tried.
pub(super) struct Measured {
    pub(super) remains: Remains,
    pub(super) examples: BTreeMap<(TableId, ColumnId), Example>,
    pub(super) used: Use,
    /// What the search found. The inner value is empty when there is too much to search.
    pub(super) better: Option<Option<Improved>>,
}

/// A save of a copy that a person started.
pub(crate) struct CopyRequest {
    pub(super) snapshot: Snapshot,
    pub(super) copy: ProtectedCopy,
    pub(super) key: Key,
    /// Copies that were written with the key before.
    pub(super) copies: u64,
    pub(super) place: Place,
    /// Where a server gets the dictionary and the report.
    pub(super) beside: PathBuf,
    /// What a person accepted about the files.
    pub(super) accepted: Accepted,
    pub(super) language: Language,
}

/// The next look, when a screen asked for one.
pub(crate) fn pick(state: &mut State) -> Option<LookTask> {
    if !state.protecting.asks {
        return None;
    }
    state.protecting.asks = false;
    let copy = state.protecting.shown;
    let known = copy.and_then(|id| copy_of(&state.snapshot, id)).cloned();
    let secret = known.and_then(|copy| secret(state, &copy).ok().flatten());
    state.protecting.works = Some((state.revision, copy));
    Some(LookTask {
        revision: state.revision,
        snapshot: state.snapshot.clone(),
        areas: Areas::clone(&state.areas),
        guesses: state.protecting.guesses.clone(),
        copy,
        secret: secret.map(|kept| kept.key),
        improves: state.protecting.improves,
    })
}

pub(super) fn copy_of(snapshot: &Snapshot, id: CopyId) -> Option<&ProtectedCopy> {
    let mut copies = snapshot.recipe.copies.iter();
    copies.find(|copy| copy.id == id)
}

/// The key of a copy, with the copies that were written with it. `None` when this computer does not have it.
pub(super) fn secret(state: &mut State, copy: &ProtectedCopy) -> Result<Option<KeptKey>, Problem> {
    match copy.key {
        CopyKey::Kept { id } => Ok(state.vault.read(id)?),
        CopyKey::Once {} => {
            let known = &mut state.protecting.once;
            let key = match known.get(&copy.id) {
                Some(key) => key.clone(),
                None => {
                    let key = Key::random().ok_or(Problem::Internal)?;
                    known.insert(copy.id, key.clone());
                    key
                }
            };
            Ok(Some(KeptKey { key, copies: 0 }))
        }
    }
}

/// Reads what the rows say, and tries the copy.
pub(crate) fn look(work: &Work, task: LookTask) -> Result<Look, RunError> {
    let LookTask {
        snapshot,
        mut areas,
        guesses: known,
        copy,
        secret,
        improves,
        ..
    } = task;
    let finished = Finished::new(work, &snapshot, &mut areas)?;
    let originals = finished.originals();
    let guesses = match known {
        Some(known) => known,
        None => Arc::new(guesses(work, &snapshot, &originals)?),
    };
    let copy = copy.and_then(|id| copy_of(&snapshot, id));
    let measured = match copy.zip(secret.as_ref()) {
        Some((copy, key)) => {
            let made = try_copy(work, &snapshot, (copy, key), &originals, &guesses)?;
            let about = (&snapshot, copy);
            let measured = measured(work, about, (&made, &originals), &guesses, improves);
            // The tried rows go away also after an error.
            let removed = made.remove(work);
            let measured = measured?;
            removed?;
            Some(measured)
        }
        None => None,
    };
    let rows = originals.iter().map(|(id, table)| (*id, table.rows));
    Ok(Look {
        rows: rows.collect(),
        guesses,
        measured,
    })
}

fn measured(
    work: &Work,
    (snapshot, copy): (&Snapshot, &ProtectedCopy),
    (made, originals): (&Made, &Originals<'_>),
    guesses: &Guesses,
    improves: bool,
) -> Result<Measured, RunError> {
    let used = still(work, snapshot, made, originals, guesses)?;
    let better = improves
        .then(|| improve(work, snapshot, copy, (made, originals), guesses))
        .transpose()?;
    let examples = made.tables.iter().flat_map(|(table, copied)| {
        let examples = copied.examples.iter();
        examples.map(|(column, example)| ((*table, *column), example.clone()))
    });
    Ok(Measured {
        examples: examples.collect(),
        remains: made.remains.clone(),
        used,
        better,
    })
}

/// Keeps what a look found, when the decisions are still the same.
pub(crate) fn finish(shared: &Shared, about: About, result: Result<Look, RunError>) {
    let mut state = lock(&shared.state);
    let current = state.current.take();
    let by_person = current.is_some_and(|current| current.by_person);
    state.changes += 1;
    state.protecting.works = None;
    if about != (state.revision, state.protecting.shown) {
        return;
    }
    match result {
        Ok(look) => {
            state.protecting.guesses = Some(Arc::clone(&look.guesses));
            // A search that somebody asked for in the meantime still waits.
            let has_search = look.measured.as_ref().is_some_and(|m| m.better.is_some());
            state.protecting.improves &= !has_search;
            state.protecting.look = Some((about, Ok(look)));
        }
        Err(error) if error.is_stopped() && !by_person => state.protecting.asks = true,
        Err(error) => state.protecting.fail(about, error.into()),
    }
}

impl LookTask {
    /// The decisions and the copy that it is about.
    pub(crate) const fn about(&self) -> About {
        (self.revision, self.copy)
    }
}

/// Writes a copy.
pub(crate) fn write(
    run: &Run,
    work: &Work,
    request: &CopyRequest,
    (runs, password): (&Runs, &Password),
    context: Context,
) -> Result<End, RunError> {
    let target = Target {
        place: &request.place,
        password,
        beside: &request.beside,
        runs,
        accepted: &request.accepted,
        language: request.language,
    };
    let copy = (&request.copy, &request.key, request.copies);
    save(run, work, (&request.snapshot, context), copy, target)
}

/// Shows how a save ended, and counts the copy for its key.
pub(crate) fn finish_write(shared: &Shared, request: &CopyRequest, result: Result<End, RunError>) {
    let mut state = lock(&shared.state);
    state.current = None;
    state.changes += 1;
    let id = request.copy.id;
    let end = match result {
        Ok(End::Saved { .. }) => match count(&mut state, request) {
            Ok(()) => CopyEnd::Saved {},
            Err(problem) => CopyEnd::Failed { problem },
        },
        Ok(End::Waits(_)) => CopyEnd::Waits {},
        Ok(End::Refused(refusal)) => Names::new(&request.snapshot).refusal(&refusal),
        Err(error) if error.is_stopped() => {
            state.protecting.end = None;
            return;
        }
        Err(error) => CopyEnd::Failed {
            problem: error.into(),
        },
    };
    state.protecting.end = Some((id, end));
}

/// A key that stays knows how many copies it has. A key for one time ends with its copy.
fn count(state: &mut State, request: &CopyRequest) -> Result<(), Problem> {
    match request.copy.key {
        CopyKey::Kept { id } => {
            let kept = KeptKey {
                key: request.key.clone(),
                copies: request.copies.saturating_add(1),
            };
            Ok(state.vault.save(id, &kept)?)
        }
        CopyKey::Once {} => {
            state.protecting.once.remove(&request.copy.id);
            Ok(())
        }
    }
}
