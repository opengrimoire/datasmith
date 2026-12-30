//! What a person can clean next. The worker looks for it when nobody waits for something else.

use crate::overview::studies;
use crate::session::{KeyLook, Shared, State, lock};
use crate::view::{ColumnsAndCells, SuggestionKind, SuggestionView};
use ds_engine::Work;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::{Refused, Table};
use ds_run::RunError;
use ds_run::evidence::{KeyFacts, Keys, keys};
use ds_run::prepare::Snapshot;
use ds_run::propose::ColumnStudy;
use ds_run::suggest::{Suggestion, Summaries, quick, slow};
use ds_run::tables::Areas;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// The suggestions of a table. They stay while its files and its steps are the same, also the refused ones.
#[derive(Default)]
pub(crate) struct Suggested {
    found: Vec<Suggestion>,
    /// True when nothing else will come.
    is_ready: bool,
}

/// The keys of the tables that have one.
type Known = BTreeMap<TableId, KeyFacts>;

/// Everything that the search needs.
pub(crate) struct SuggestTask {
    pub(crate) revision: u64,
    snapshot: Snapshot,
    areas: Arc<Areas>,
    /// `None` when nobody looked at the keys with the present decisions.
    keys: Option<Known>,
    tables: Vec<(TableId, HashMap<ColumnId, ColumnStudy>)>,
}

fn known(keys: &Keys) -> Known {
    let found = |result: &Result<Option<KeyFacts>, RunError>| result.as_ref().ok()?.clone();
    let keys = keys.iter();
    keys.filter_map(|(table, result)| Some((*table, found(result)?)))
        .collect()
}

/// The tables that are counted and whose suggestions are not complete.
fn waiting(state: &State) -> impl Iterator<Item = &Table> {
    let snapshot = &state.snapshot;
    let tables = &snapshot.checked.usable(&snapshot.recipe).tables;
    tables.iter().filter(|table| {
        let prepared = state.tables.get(&table.id);
        let can_look =
            prepared.is_some_and(|table| table.stages.is_some() && table.problem.is_none());
        let known = state.suggestions.get(&table.id);
        can_look && !known.is_some_and(|known| known.is_ready)
    })
}

/// True when the worker will still look for suggestions.
pub(crate) fn is_looking(state: &State) -> bool {
    waiting(state).next().is_some()
}

pub(crate) fn pick(state: &State) -> Option<SuggestTask> {
    let tables: Vec<_> = waiting(state)
        .map(|table| (table.id, studies(state, table)))
        .collect();
    let keys = match &state.keys {
        KeyLook::Done(keys) => Some(known(keys)),
        // Without a key, only the search for repeated rows knows less.
        KeyLook::Failed => Some(Known::new()),
        KeyLook::Unasked | KeyLook::Asked | KeyLook::Working => None,
    };
    (!tables.is_empty()).then(|| SuggestTask {
        revision: state.revision,
        snapshot: state.snapshot.clone(),
        areas: Arc::clone(&state.areas),
        keys,
        tables,
    })
}

/// Looks for the suggestions, first the ones that need no work. A table is the part that stays when it is stopped.
pub(crate) fn search(shared: &Shared, work: &Work, task: SuggestTask) -> Result<(), RunError> {
    let tables: Vec<(TableId, Summaries<'_>)> = task
        .tables
        .iter()
        .map(|(table, studies)| {
            let studies = studies.iter();
            let summaries = studies.map(|(column, study)| (*column, &study.summary));
            (*table, summaries.collect())
        })
        .collect();
    let mut found = BTreeMap::new();
    for (table, summaries) in &tables {
        let first = quick(&task.snapshot, *table, summaries);
        show(shared, task.revision, *table, first.clone(), false);
        found.insert(*table, first);
    }
    let keys = match task.keys {
        Some(keys) => keys,
        None => {
            let all = keys(work, &task.snapshot, &task.areas)?;
            let known = known(&all);
            let mut state = lock(&shared.state);
            if state.revision == task.revision && matches!(state.keys, KeyLook::Unasked) {
                state.keys = KeyLook::Done(all);
                state.changes += 1;
            }
            known
        }
    };
    for (table, summaries) in &tables {
        let key = keys.get(table);
        let mut all = found.remove(table).unwrap_or_default();
        let (snapshot, areas) = (&task.snapshot, &task.areas);
        all.extend(slow(work, snapshot, areas, *table, summaries, key)?);
        show(shared, task.revision, *table, all, true);
    }
    Ok(())
}

fn show(shared: &Shared, revision: u64, table: TableId, found: Vec<Suggestion>, is_ready: bool) {
    let mut state = lock(&shared.state);
    if state.revision == revision {
        state.changes += 1;
        let suggested = Suggested { found, is_ready };
        state.suggestions.insert(table, suggested);
    }
}

/// Ends the search. A search that something else stopped starts again later, and one that failed does not: without
/// suggestions nothing is missing, and the same problem shows itself where a person waits for a result.
pub(crate) fn finish(shared: &Shared, revision: u64, result: Result<(), RunError>) {
    let mut state = lock(&shared.state);
    state.current = None;
    if state.revision == revision && result.is_err_and(|error| !error.is_stopped()) {
        give_up(&mut state);
    }
}

/// Stops the search for the present decisions.
pub(crate) fn give_up(state: &mut State) {
    let tables: Vec<TableId> = waiting(state).map(|table| table.id).collect();
    for table in tables {
        state.suggestions.entry(table).or_default().is_ready = true;
    }
    state.changes += 1;
}

/// What a person sees for a table.
pub(crate) fn view(state: &State, table: &Table) -> Vec<SuggestionView> {
    let Some(suggested) = state.suggestions.get(&table.id) else {
        return Vec::new();
    };
    let found = suggested.found.iter();
    let left = found.filter_map(|suggestion| suggestion.without(&table.refused));
    left.map(Into::into).collect()
}

/// What the recipe remembers about a suggestion that a person does not want.
pub(crate) fn refusals(kind: SuggestionKind, columns: &[ColumnId]) -> Vec<Refused> {
    let of = |refused: fn(ColumnId) -> Refused| columns.iter().copied().map(refused).collect();
    match kind {
        SuggestionKind::Spaces => of(|column| Refused::Spaces { column }),
        SuggestionKind::Empty => of(|column| Refused::Empty { column }),
        SuggestionKind::Periods => of(|column| Refused::Periods { column }),
        SuggestionKind::Fill => of(|column| Refused::Fill { column }),
        SuggestionKind::Spellings => of(|column| Refused::Spellings { column }),
        SuggestionKind::Copies => vec![Refused::Copies {}],
        SuggestionKind::Repeated => of(|column| Refused::Repeated { column }),
    }
}

impl From<Suggestion> for SuggestionView {
    fn from(suggestion: Suggestion) -> Self {
        let counted = |all: Vec<(ColumnId, u64)>| ColumnsAndCells {
            cells: all.iter().map(|(_, cells)| cells).sum(),
            columns: all.into_iter().map(|(column, _)| column).collect(),
        };
        match suggestion {
            Suggestion::Spaces { columns } => Self::Spaces(counted(columns)),
            Suggestion::Fill { columns } => Self::Fill(counted(columns)),
            Suggestion::Empty { columns } => Self::Empty { columns },
            Suggestion::Periods { columns } => Self::Periods { columns },
            Suggestion::Spellings { column, names } => Self::Spellings { column, names },
            Suggestion::Copies { rows } => Self::Copies { rows },
            Suggestion::Repeated {
                columns,
                rows,
                date,
            } => Self::Repeated {
                columns,
                rows,
                date,
            },
        }
    }
}
