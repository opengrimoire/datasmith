//! The commands that list the different values of a column, for a step that makes something of each one.

use crate::session::State;
use crate::steps::kinds_at;
use crate::table::table_of;
use crate::view::Alike;
use crate::{App, Problem};
use ds_engine::Work;
use ds_engine::rows::Rows;
use ds_engine::values::{common, values};
use ds_model::spellings::groups;
use ds_model::suggestions::is_name_with_spellings;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_recipe::rules::shape;
use ds_run::RunError;
use ds_run::prepare::Snapshot;
use ds_run::suggest::MOST_COMPARED;
use ds_run::tables::{Areas, plan_after};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::HashMap;

/// The most values that become columns. A person has to read all of them.
const MOST: usize = 200;
/// The most shapes of a column. A person has to read all of them.
const MOST_SHAPES: usize = 100;
/// The most groups of spellings for one time. The next ones come after a person joined these.
const MOST_GROUPS: usize = 200;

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
#[derive(Clone, Debug, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ValuesView {
    /// False while the program still reads them.
    pub ready: bool,
    /// The values, in the order of their type. Texts are in the order of the files.
    pub values: Vec<String>,
    /// True when there are too many. Then these are only the first ones.
    pub more: bool,
}

/// The shapes of the texts of a column.
#[derive(Clone, Debug, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ShapesView {
    /// False while the program still reads the values.
    pub ready: bool,
    /// The shapes. Those with the most cells come first.
    pub shapes: Vec<ShapeView>,
    /// True when there are more shapes or values than the program looks at.
    pub more: bool,
}

/// Texts that are written in the same way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ShapeView {
    /// `A` for a capital letter, `a` for another letter and `0` for a digit. Other signs are themselves.
    pub shape: String,
    /// The most common text with it.
    pub example: String,
    /// The number of cells.
    pub cells: u64,
}

/// A column whose spellings are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpellingsInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
}

/// The values of a column that look like the same thing. Nothing changes until a person joins them.
#[derive(Clone, Debug, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SpellingsView {
    /// False while the program still compares them.
    pub ready: bool,
    /// The groups. Those with the most cells come first.
    pub groups: Vec<SpellingGroup>,
    /// True when there are more groups. They come after a person joined these.
    pub more: bool,
    /// True when the column has too many values. Then the least common ones were not compared.
    pub left_out: bool,
}

/// Values that look like the same thing.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SpellingGroup {
    /// The value that is proposed for all.
    pub main: String,
    /// The number of its cells.
    pub cells: u64,
    /// The other values. The surest and most common ones come first.
    pub others: Vec<OtherSpelling>,
    /// True for a group that the suggestion of the column counts.
    pub suggested: bool,
}

/// Another spelling of a value.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OtherSpelling {
    /// The value.
    pub text: String,
    /// The number of its cells.
    pub cells: u64,
    /// Why it looks like the main one.
    pub alike: Alike,
}

/// What a form wants to know about the values of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Wanted {
    /// The different ones.
    Values(ValuesInput),
    /// The ways in which they are written.
    Shapes(ValuesInput),
    /// Those that look like the same thing.
    Spellings(SpellingsInput),
}

/// The answer for a [`Wanted`].
#[derive(Clone, Debug)]
pub(crate) enum Found {
    Values(ValuesView),
    Shapes(ShapesView),
    Spellings(SpellingsView),
}

impl Wanted {
    pub(crate) const fn table(self) -> TableId {
        match self {
            Self::Values(ValuesInput { table, .. })
            | Self::Shapes(ValuesInput { table, .. })
            | Self::Spellings(SpellingsInput { table, .. }) => table,
        }
    }

    const fn column(self) -> ColumnId {
        match self {
            Self::Values(ValuesInput { column, .. })
            | Self::Shapes(ValuesInput { column, .. })
            | Self::Spellings(SpellingsInput { column, .. }) => column,
        }
    }

    /// How many steps are before the rows. Other spellings are the ones where a new list of other values goes.
    fn steps_before(self, snapshot: &Snapshot) -> Option<usize> {
        let mut tables = snapshot.recipe.tables.iter();
        let table = tables.find(|table| table.id == self.table())?;
        match self {
            Self::Values(ValuesInput { step, .. }) | Self::Shapes(ValuesInput { step, .. }) => {
                match step {
                    Some(step) => table.steps.iter().position(|known| known.id == step),
                    None => Some(table.steps.len()),
                }
            }
            Self::Spellings(SpellingsInput { table, column }) => {
                snapshot.recipe.place_of_replace(table, column)
            }
        }
    }
}

/// Gives the answer, or `None` after asking the worker for it.
pub(crate) fn find(state: &mut State, wanted: Wanted) -> Result<Option<Found>, Problem> {
    let table = wanted.table();
    table_of(state, table)?;
    let steps = wanted
        .steps_before(&state.snapshot)
        .ok_or(Problem::NotThere)?;
    let kinds = kinds_at(&state.snapshot.recipe, table, Some(steps))?;
    let column = kinds.iter().find(|known| known.id == wanted.column());
    let column = column.ok_or(Problem::NotThere)?;
    // Only a text of the file can have another one in its place.
    if matches!(wanted, Wanted::Spellings(_)) && column.kind != ColumnType::Raw {
        return Err(Problem::DoesNotFit);
    }
    if let Some(found) = state.values.get(&wanted) {
        return found.clone().map(Some);
    }
    let prepared = state.tables.get(&table);
    let stages = prepared.and_then(|table| table.stages.as_ref());
    let stage = state.snapshot.checked.stage_after(table, steps).0;
    if stage >= stages.map_or(0, |stages| stages.len()) {
        let problem = prepared.and_then(|table| table.problem).or(state.problem);
        return problem.map_or(Ok(None), Err);
    }
    if !state.wanted_values.contains(&wanted) {
        state.wanted_values.push_back(wanted);
    }
    Ok(None)
}

/// Finds the spellings of the same thing in values with their cells.
fn compare(values: &[(String, u64)], left_out: bool) -> SpellingsView {
    let texts: Vec<(&str, u64)> = values
        .iter()
        .map(|(text, cells)| (text.as_str(), *cells))
        .collect();
    let mut groups = groups(&texts);
    let more = groups.len() > MOST_GROUPS;
    groups.truncate(MOST_GROUPS);
    let of = |place: usize| texts.get(place).copied().unwrap_or_default();
    let views = groups.into_iter().map(|group| {
        let suggested = is_name_with_spellings(&texts, &group);
        let (main, cells) = of(group.main);
        let others = group.others.iter().map(|other| {
            let (text, cells) = of(other.value);
            OtherSpelling {
                text: text.to_owned(),
                cells,
                alike: other.alike.into(),
            }
        });
        SpellingGroup {
            main: main.to_owned(),
            cells,
            others: others.collect(),
            suggested,
        }
    });
    SpellingsView {
        ready: true,
        groups: views.collect(),
        more,
        left_out,
    }
}

/// Counts the shapes of values with their cells. The most common values come first.
fn shapes_of(values: &[(String, u64)], left_out: bool) -> ShapesView {
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut shapes: Vec<ShapeView> = Vec::new();
    for (text, cells) in values {
        let shape = shape(text);
        let place = *places.entry(shape.clone()).or_insert(shapes.len());
        match shapes.get_mut(place) {
            Some(known) => known.cells += cells,
            None => shapes.push(ShapeView {
                shape,
                example: text.clone(),
                cells: *cells,
            }),
        }
    }
    shapes.sort_by_key(|shape| Reverse(shape.cells));
    let more = left_out || shapes.len() > MOST_SHAPES;
    shapes.truncate(MOST_SHAPES);
    ShapesView {
        ready: true,
        shapes,
        more,
    }
}

/// Reads the values in the working data.
pub(crate) fn read(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    stages: &[Rows],
    wanted: Wanted,
) -> Result<Found, RunError> {
    let (table, column) = (wanted.table(), wanted.column());
    let steps = wanted.steps_before(snapshot).ok_or(RunError::Unknown)?;
    let stage = snapshot.checked.stage_after(table, steps).0;
    let (plan, before) = plan_after(snapshot.decisions(), areas, table, steps)?;
    let rows = stages.get(stage).ok_or(RunError::Unknown)?;
    let steps = steps - before;
    Ok(match wanted {
        Wanted::Values(_) => {
            let found = values(work, &plan, rows, steps, column, MOST)?;
            Found::Values(ValuesView {
                ready: true,
                values: found.values,
                more: found.more,
            })
        }
        Wanted::Shapes(_) => {
            let found = common(work, &plan, rows, steps, column, MOST_COMPARED)?;
            Found::Shapes(shapes_of(&found.values, found.more))
        }
        Wanted::Spellings(_) => {
            let found = common(work, &plan, rows, steps, column, MOST_COMPARED)?;
            Found::Spellings(compare(&found.values, found.more))
        }
    })
}

impl App {
    fn listed(&self, wanted: Wanted) -> Result<Option<Found>, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let found = find(&mut state, wanted)?;
            if found.is_none() {
                session.shared.wake(&state);
            }
            Ok(found)
        })
    }

    pub(crate) fn values(&self, input: ValuesInput) -> Result<ValuesView, Problem> {
        Ok(match self.listed(Wanted::Values(input))? {
            Some(Found::Values(found)) => found,
            _ => ValuesView::default(),
        })
    }

    pub(crate) fn shapes(&self, input: ValuesInput) -> Result<ShapesView, Problem> {
        Ok(match self.listed(Wanted::Shapes(input))? {
            Some(Found::Shapes(found)) => found,
            _ => ShapesView::default(),
        })
    }

    pub(crate) fn spellings(&self, input: SpellingsInput) -> Result<SpellingsView, Problem> {
        Ok(match self.listed(Wanted::Spellings(input))? {
            Some(Found::Spellings(found)) => found,
            _ => SpellingsView::default(),
        })
    }
}
