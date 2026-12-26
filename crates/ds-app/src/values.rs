//! The command that lists the different values of a column, for a step that makes something of each one.

use crate::session::State;
use crate::steps::kinds_at;
use crate::table::table_of;
use crate::{App, Problem};
use ds_engine::Work;
use ds_engine::rows::Rows;
use ds_engine::values::{Values, values};
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_run::RunError;
use ds_run::prepare::Snapshot;
use ds_run::tables::{Areas, plan_after};
use serde::{Deserialize, Serialize};

/// The most values that become columns. A person has to read all of them.
const MOST: usize = 200;

/// A column at a place of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ValuesInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The step that needs the values. The rows are the ones before it, or those of the result for a new step.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub step: Option<StepId>,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
}

/// The different values of a column.
#[derive(Clone, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ValuesView {
    /// False while the program still reads them.
    pub ready: bool,
    /// The values, in the order of their type. Texts are in the order of the files.
    pub values: Vec<String>,
    /// True when there are too many. Then these are only the first ones.
    pub more: bool,
}

impl From<&Values> for ValuesView {
    fn from(found: &Values) -> Self {
        Self {
            ready: true,
            values: found.values.clone(),
            more: found.more,
        }
    }
}

/// How many steps are before the rows.
fn steps_before(snapshot: &Snapshot, input: &ValuesInput) -> Option<usize> {
    let mut tables = snapshot.recipe.tables.iter();
    let table = tables.find(|table| table.id == input.table)?;
    match input.step {
        Some(step) => table.steps.iter().position(|known| known.id == step),
        None => Some(table.steps.len()),
    }
}

/// Gives the values, or asks the worker for them.
fn find(state: &mut State, input: ValuesInput) -> Result<ValuesView, Problem> {
    table_of(state, input.table)?;
    let steps = steps_before(&state.snapshot, &input).ok_or(Problem::NotThere)?;
    if !kinds_at(&state.snapshot.recipe, input.table, Some(steps))?
        .iter()
        .any(|known| known.id == input.column)
    {
        return Err(Problem::NotThere);
    }
    if let Some(found) = state.values.get(&input) {
        return found.as_ref().map(Into::into).map_err(|problem| *problem);
    }
    let prepared = state.tables.get(&input.table);
    let stages = prepared.and_then(|table| table.stages.as_ref());
    let stage = state.snapshot.checked.stage_after(input.table, steps).0;
    if stage >= stages.map_or(0, |stages| stages.len()) {
        let problem = prepared.and_then(|table| table.problem).or(state.problem);
        return problem.map_or(Ok(ValuesView::default()), Err);
    }
    if !state.wanted_values.contains(&input) {
        state.wanted_values.push_back(input);
    }
    Ok(ValuesView::default())
}

/// Reads the values in the working data.
pub(crate) fn read(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    stages: &[Rows],
    input: &ValuesInput,
) -> Result<Values, RunError> {
    let steps = steps_before(snapshot, input).ok_or(RunError::Unknown)?;
    let stage = snapshot.checked.stage_after(input.table, steps).0;
    let (plan, before) = plan_after(snapshot.decisions(), areas, input.table, steps)?;
    let rows = stages.get(stage).ok_or(RunError::Unknown)?;
    Ok(values(
        work,
        &plan,
        rows,
        steps - before,
        input.column,
        MOST,
    )?)
}

impl App {
    pub(crate) fn values(&self, input: ValuesInput) -> Result<ValuesView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let found = find(&mut state, input)?;
            if !found.ready {
                session.shared.wake.notify_all();
            }
            Ok(found)
        })
    }
}
