//! Commands that put the rows of one table of the project below the rows of another one.

use crate::drafts::SimilarTable;
use crate::table::table_of;
use crate::view::ProjectView;
use crate::{App, Problem, overview};
use ds_recipe::ids::{StepId, TableId};
use ds_run::join::{Target, unions, unite};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A table of the project.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TableInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
}

/// Two tables that become one.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct UniteInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The table that disappears.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The table that takes its rows.
    #[cfg_attr(test, ts(as = "String"))]
    pub into: TableId,
}

/// The tables that can go below one table.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct UnionsView {
    /// False while the app still reads the files of a table.
    pub ready: bool,
    /// The tables, the best one first.
    pub tables: Vec<UnionView>,
}

/// A table that can go below another one.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct UnionView {
    /// The table, and how its columns go with the other one.
    pub other: SimilarTable,
    /// Its steps that disappear with it.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub steps: Vec<StepId>,
}

impl App {
    pub(crate) fn unions(&self, input: TableInput) -> Result<UnionsView, Problem> {
        self.with(|session| {
            let state = session.state();
            table_of(&state, input.table)?;
            let recipe = &state.snapshot.recipe;
            let mut areas = recipe.sources.iter().flat_map(|source| &source.areas);
            let ready = areas.all(|area| {
                state.studies.contains_key(&area.id) || state.area_problems.contains_key(&area.id)
            });
            let found = unions(recipe, input.table, &state.studies);
            let named = found.into_iter().filter_map(|union| {
                let mut tables = recipe.tables.iter();
                let table = tables.find(|table| table.id == union.table)?;
                Some(UnionView {
                    other: SimilarTable::of(table, union.fitting),
                    steps: union.lost,
                })
            });
            Ok(UnionsView {
                ready,
                tables: named.collect(),
            })
        })
    }

    pub(crate) fn unite(&self, input: UniteInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            state.is_current(input.revision)?;
            let found = unions(&state.snapshot.recipe, input.into, &state.studies);
            if !found.iter().any(|union| union.table == input.table) {
                return Err(Problem::DoesNotFit);
            }
            let private = Arc::clone(&state.snapshot.private);
            let studies = state.studies.clone();
            state.change(|recipe, keep| {
                let mut target = Target {
                    recipe,
                    keep,
                    values: &private.values,
                };
                Ok(unite(&mut target, input.table, input.into, &studies)?)
            })?;
            session.shared.wake.notify_all();
            Ok(overview::project(&state))
        })
    }
}
