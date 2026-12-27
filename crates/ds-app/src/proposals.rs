//! The tables and relations that the database can have. The worker looks for them when nobody waits for something else,
//! and a person decides about each one.

use crate::session::{Shared, State, lock};
use crate::view::ProjectView;
use crate::{App, Problem, overview};
use ds_engine::Work;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::{Recipe, Refused};
use ds_run::RunError;
use ds_run::join::{SameTables, Studies, Target, same_tables, unite};
use ds_run::prepare::Snapshot;
use ds_run::proposals::{self, Proposal, proposals};
use ds_run::tables::Areas;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Something that a person can decide about the tables of the database.
#[derive(Clone, PartialEq, Eq)]
enum Offer {
    /// Two tables with the same columns become one.
    Same(SameTables),
    /// A table inside another one, or a relation.
    Structure(Proposal),
}

impl Offer {
    /// True when a person can accept it together with others. The names of two tables can say what no column says, so
    /// they always need a look.
    const fn is_certain(&self) -> bool {
        match self {
            Self::Same(_) => false,
            Self::Structure(proposal) => proposal.is_certain(),
        }
    }

    /// The table that remembers the answer, and what it remembers.
    fn refusals(&self) -> (TableId, Vec<Refused>) {
        match self {
            Self::Same(same) => (same.table, vec![Refused::Same { with: same.into }]),
            Self::Structure(proposal) => (proposal.table(), proposal.refusals()),
        }
    }

    /// True when it is about the same decision as another one, also when it counted other rows.
    fn is_about(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Same(own), Self::Same(other)) => own == other,
            (Self::Structure(Proposal::Split(own)), Self::Structure(Proposal::Split(other))) => {
                (own.table, own.key) == (other.table, other.key)
            }
            (
                Self::Structure(Proposal::Relation(own)),
                Self::Structure(Proposal::Relation(other)),
            ) => (own.table, &own.columns, own.to) == (other.table, &other.columns, other.to),
            _ => false,
        }
    }

    /// True when nobody refused it and it still works.
    fn is_open(&self, snapshot: &Snapshot, studies: &Studies) -> bool {
        let Self::Structure(proposal) = self else {
            return self.is_still_same(snapshot, studies);
        };
        let (table, refusals) = self.refusals();
        let mut tables = snapshot.recipe.tables.iter();
        tables.find(|known| known.id == table).is_some_and(|table| {
            let is_refused = refusals.iter().all(|one| table.refused.contains(one));
            !is_refused && proposals::accepted(snapshot, proposal).is_some()
        })
    }

    /// True when two tables still have the same columns, and joining them takes no step away.
    fn is_still_same(&self, snapshot: &Snapshot, studies: &Studies) -> bool {
        let Self::Same(same) = self else {
            return false;
        };
        same_tables(&snapshot.recipe, studies).contains(same)
    }
}

/// What the worker found. After a decision, the proposals that still work stay until the new ones are there.
#[derive(Default)]
pub(crate) struct Proposed {
    found: Vec<(u32, Offer)>,
    /// The last number that a proposal got.
    last: u32,
    /// True when they are about the present decisions.
    is_ready: bool,
}

impl Proposed {
    /// Takes a new result. A proposal that was there keeps its number, so a screen can follow it.
    fn take(&mut self, new: Vec<Offer>) {
        let old = std::mem::take(&mut self.found);
        for offer in new {
            let mut known = old.iter();
            let number = match known.find(|(_, known)| known.is_about(&offer)) {
                Some((number, _)) => *number,
                None => {
                    self.last += 1;
                    self.last
                }
            };
            self.found.push((number, offer));
        }
        self.is_ready = true;
    }

    /// Says that the rows are other ones now. The proposals stay until the new ones are there.
    pub(crate) const fn look_again(&mut self) {
        self.is_ready = false;
    }

    /// Follows a decision of a person.
    pub(crate) fn decided(&mut self, snapshot: &Snapshot, studies: &Studies) {
        self.is_ready = false;
        self.found
            .retain(|(_, offer)| offer.is_open(snapshot, studies));
    }

    fn get(&self, number: u32) -> Option<&Offer> {
        let mut found = self.found.iter();
        Some(&found.find(|(known, _)| *known == number)?.1)
    }
}

/// Everything that the search needs.
pub(crate) struct ProposeTask {
    pub(crate) revision: u64,
    snapshot: Snapshot,
    areas: Arc<Areas>,
    studies: Studies,
}

/// True when the worker will look for proposals: every table was prepared, or cannot be.
pub(crate) fn is_looking(state: &State) -> bool {
    let snapshot = &state.snapshot;
    let mut tables = snapshot.checked.usable(&snapshot.recipe).tables.iter();
    let is_known = |id: TableId| {
        let prepared = state.tables.get(&id);
        prepared.is_some_and(|table| table.stages.is_some() || table.problem.is_some())
    };
    !state.proposed.is_ready
        && !snapshot.recipe.tables.is_empty()
        && tables.all(|table| is_known(table.id))
}

pub(crate) fn pick(state: &State) -> Option<ProposeTask> {
    is_looking(state).then(|| ProposeTask {
        revision: state.revision,
        snapshot: state.snapshot.clone(),
        areas: Arc::clone(&state.areas),
        studies: state.studies.clone(),
    })
}

/// Looks for the proposals and shows them, when nobody decided something else meanwhile.
pub(crate) fn search(shared: &Shared, work: &Work, task: &ProposeTask) -> Result<(), RunError> {
    let same = same_tables(&task.snapshot.recipe, &task.studies);
    let waiting: BTreeSet<TableId> = same
        .iter()
        .flat_map(|same| [same.table, same.into])
        .collect();
    let others = proposals(work, &task.snapshot, &task.areas, &waiting)?;
    let same = same.into_iter().map(Offer::Same);
    let found = same.chain(others.into_iter().map(Offer::Structure));
    let mut state = lock(&shared.state);
    if state.revision == task.revision {
        state.changes += 1;
        state.proposed.take(found.collect());
    }
    Ok(())
}

/// Ends the search. One that something else stopped starts again later. One that failed does not: a person can still
/// decide everything by hand, and the same problem shows itself where somebody waits for a result.
pub(crate) fn finish(shared: &Shared, revision: u64, result: Result<(), RunError>) {
    let mut state = lock(&shared.state);
    state.current = None;
    if state.revision == revision && result.is_err_and(|error| !error.is_stopped()) {
        give_up(&mut state);
    }
}

/// Stops the search for the present decisions.
pub(crate) fn give_up(state: &mut State) {
    state.proposed.is_ready = true;
    state.changes += 1;
}

/// Something that a person can decide about the tables of the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ProposalView {
    /// Its number. It stays the same while the proposal is about the same thing.
    pub number: u32,
    /// True when no row says something else, so "Accept all" takes it.
    pub certain: bool,
    /// What changes.
    pub what: ProposalKind,
}

/// What a proposal changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ProposalKind {
    /// The rows of a table go below the rows of another one with the same columns.
    Same {
        /// The table that disappears.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The table that takes its rows.
        #[cfg_attr(test, ts(as = "String"))]
        into: TableId,
    },
    /// Columns that repeat with another one move to a table of their own.
    Split {
        /// The table that has them.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The name of the new table.
        name: String,
        /// The column that names each thing.
        #[cfg_attr(test, ts(as = "String"))]
        key: ColumnId,
        /// The columns that move.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// Different things.
        things: u64,
        /// Rows that name a thing.
        rows: u64,
        /// Rows that say something else than most rows of the same thing.
        conflicts: u64,
        /// Rows that say something about a thing without its name.
        without_key: u64,
        /// Rows without a value that other rows of the same thing have.
        filled: u64,
    },
    /// Columns refer to the key of another table.
    Relation {
        /// The table that has them.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// The other table.
        #[cfg_attr(test, ts(as = "String"))]
        to: TableId,
        /// Different values.
        different: u64,
        /// Different values that the other table does not have.
        without_partner: u64,
        /// Rows with such a value.
        rows: u64,
        /// The columns with whole numbers that become texts, because the other side has texts.
        texts: Vec<TextColumn>,
    },
}

/// A column that becomes a text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TextColumn {
    /// Its table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
}

impl From<&Offer> for ProposalKind {
    fn from(offer: &Offer) -> Self {
        match offer {
            Offer::Same(SameTables { table, into }) => Self::Same {
                table: *table,
                into: *into,
            },
            Offer::Structure(Proposal::Split(things)) => Self::Split {
                table: things.table,
                name: things.name.clone(),
                key: things.key,
                columns: things.columns.clone(),
                things: things.things,
                rows: things.rows,
                conflicts: things.conflicts,
                without_key: things.without_key,
                filled: things.filled,
            },
            Offer::Structure(Proposal::Relation(reference)) => Self::Relation {
                table: reference.table,
                columns: reference.columns.clone(),
                to: reference.to,
                different: reference.different,
                without_partner: reference.without_partner,
                rows: reference.rows,
                texts: reference
                    .texts
                    .iter()
                    .map(|&(table, column)| TextColumn { table, column })
                    .collect(),
            },
        }
    }
}

/// What a person sees.
pub(crate) fn view(state: &State) -> Vec<ProposalView> {
    let found = state.proposed.found.iter();
    found
        .map(|(number, offer)| ProposalView {
            number: *number,
            certain: offer.is_certain(),
            what: offer.into(),
        })
        .collect()
}

/// An answer to proposals.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ProposalsInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The numbers of the proposals.
    pub proposals: Vec<u32>,
}

impl App {
    /// Accepts proposals in one step that a person can undo. Several at once are only possible when no row says
    /// something else. One that does not work after the others stays open.
    pub(crate) fn accept_proposals(&self, input: ProposalsInput) -> Result<ProjectView, Problem> {
        self.decide(&input, |state, offers| match offers {
            [] => Err(Problem::Request),
            [Offer::Same(same)] => join(state, *same),
            _ => accept(state, offers),
        })
    }

    /// Keeps the tables as they are. The proposals do not come back.
    pub(crate) fn refuse_proposals(&self, input: ProposalsInput) -> Result<ProjectView, Problem> {
        self.decide(&input, |state, offers| {
            state.change(|recipe, _| {
                for offer in offers {
                    let (table, refusals) = offer.refusals();
                    recipe.refuse(table, &refusals)?;
                }
                Ok(())
            })
        })
    }

    fn decide(
        &self,
        input: &ProposalsInput,
        decide: impl FnOnce(&mut State, &[Offer]) -> Result<(), Problem>,
    ) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            state.is_current(input.revision)?;
            let numbers = input.proposals.iter();
            let offers = numbers.map(|number| state.proposed.get(*number).cloned());
            let offers: Option<Vec<Offer>> = offers.collect();
            decide(&mut state, &offers.ok_or(Problem::Stale)?)?;
            session.shared.wake(&state);
            Ok(overview::project(&state))
        })
    }
}

fn accept(state: &mut State, offers: &[Offer]) -> Result<(), Problem> {
    let is_certain = offers.iter().all(Offer::is_certain);
    if offers.len() > 1 && !is_certain {
        return Err(Problem::Request);
    }
    let mut next: Option<Snapshot> = None;
    for offer in offers {
        let Offer::Structure(proposal) = offer else {
            return Err(Problem::Request);
        };
        let now = next.as_ref().unwrap_or(&state.snapshot);
        if let Some(after) = proposals::accepted(now, proposal) {
            next = Some(after);
        }
    }
    let next = next.ok_or(Problem::DoesNotFit)?;
    state.change(|recipe, _| {
        *recipe = Recipe::clone(&next.recipe);
        Ok(())
    })
}

/// Puts the rows of a table below the rows of another one.
fn join(state: &mut State, same: SameTables) -> Result<(), Problem> {
    let private = Arc::clone(&state.snapshot.private);
    let studies = state.studies.clone();
    if !same_tables(&state.snapshot.recipe, &studies).contains(&same) {
        return Err(Problem::DoesNotFit);
    }
    state.change(|recipe, keep| {
        let mut target = Target {
            recipe,
            keep,
            values: &private.values,
        };
        Ok(unite(&mut target, same.table, same.into, &studies)?)
    })
}
