//! New columns of a file, in a table that turns columns into rows. A new column can be a new month, so a run never goes
//! on without it in silence.

use crate::files::FoundArea;
use crate::prepare::Context;
use crate::propose::study;
use crate::renamed::{becomes_rows, examples, is_same_kind, new_places};
use crate::save::Decision;
use crate::{RunError, join::own_column};
use ds_engine::Work;
use ds_recipe::ids::{AreaId, ColumnId, StepId};
use ds_recipe::names::Names;
use ds_recipe::recipe::{Action, Area, AreaColumn, Input, InputColumn, Recipe, Rule, Step, Table};
use std::fmt::{self, Debug, Formatter};

/// A new column of a file, and a known one that becomes rows.
#[derive(Clone, PartialEq, Eq)]
pub struct NewColumn {
    /// The header of the new one.
    pub header: String,
    /// The nearest column of the file that becomes rows.
    pub beside: ColumnId,
    /// True when the new one comes before it.
    pub is_before: bool,
}

/// It never shows the header, because it can be a value that somebody wrote as a column.
impl Debug for NewColumn {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NewColumn")
            .field("beside", &self.beside)
            .finish_non_exhaustive()
    }
}

/// Asks about new columns of a file that can belong to the ones that become rows. All columns with the same kind of
/// values as those are one question, and each other column is its own.
pub(crate) fn new_columns(
    work: &Work,
    recipe: &Recipe,
    context: Context,
    (area, found): (&Area, &FoundArea),
) -> Result<Option<Decision>, RunError> {
    let known: Vec<(ColumnId, Option<usize>)> = area
        .columns
        .iter()
        .zip(&found.places)
        .filter(|(column, _)| becomes_rows(recipe, column.id))
        .map(|(column, place)| (column.id, *place))
        .collect();
    let new = new_places(area, found);
    let (Some(last), false) = (known.last(), new.is_empty()) else {
        return Ok(None);
    };
    let studies = study(work, &found.loaded, area.rows, context.this_year)?;
    // The nearest one, and the one before it when two are as near.
    let beside = |place: usize| {
        let placed = known.iter().filter_map(|(id, at)| Some((*id, (*at)?)));
        let nearest = placed.min_by_key(|(_, at)| (at.abs_diff(place), *at));
        nearest.map_or((last.0, false), |(id, at)| (id, place < at))
    };
    let mut asked: Vec<NewColumn> = Vec::new();
    let mut shown = Vec::new();
    let mut is_like_them = false;
    for place in new {
        let Some(study) = studies.get(place).filter(|one| !one.summary.is_empty()) else {
            // It has no value that could get lost.
            continue;
        };
        let (beside, is_before) = beside(place);
        let is_same = is_same_kind(recipe, beside, study);
        if asked.is_empty() {
            is_like_them = is_same;
            shown = examples(study);
        } else if !(is_like_them && is_same) {
            continue;
        }
        asked.push(NewColumn {
            header: found.loaded.columns[place].clone(),
            beside,
            is_before,
        });
    }
    Ok((!asked.is_empty()).then_some(Decision::NewColumns {
        area: area.id,
        columns: asked,
        examples: shown,
    }))
}

/// Puts new columns of a file into the steps that turn columns into rows, prepared like the ones beside them.
pub(crate) fn add_to_rows(
    recipe: &mut Recipe,
    area: AreaId,
    columns: &[NewColumn],
) -> Result<(), RunError> {
    // Each one lands directly beside a known one, so the last of the ones after it goes first.
    let before = columns.iter().filter(|column| column.is_before);
    let after = columns.iter().filter(|column| !column.is_before);
    for column in before.chain(after.rev()) {
        let id = ColumnId(recipe.take_id());
        let mut areas = recipe.sources.iter_mut().flat_map(|one| &mut one.areas);
        let known = areas.find(|known| known.id == area);
        let known = &mut known.ok_or(RunError::Unknown)?.columns;
        let is_beside = |known: &AreaColumn| known.id == column.beside;
        let place = known.iter().position(is_beside).ok_or(RunError::Unknown)?;
        let place = place + usize::from(!column.is_before);
        known.insert(place, AreaColumn::new(id, column.header.clone()));
        for place in 0..recipe.tables.len() {
            let mut table = recipe.tables[place].clone();
            add_to_table(recipe, &mut table, id, column);
            recipe.tables[place] = table;
        }
    }
    Ok(())
}

/// Gives a table the new column when it turns the known one into rows.
fn add_to_table(recipe: &mut Recipe, table: &mut Table, from: ColumnId, new: &NewColumn) {
    let mut names = Names::default();
    let Input::Areas { columns, .. } = &mut table.input else {
        return;
    };
    let is_beside = |column: &InputColumn| column.from.contains(&new.beside);
    let Some(place) = columns.iter().position(is_beside) else {
        return;
    };
    let beside = columns[place].id;
    let turns = |step: &Step| {
        !step.off
            && matches!(&step.action, Action::Unpivot { columns, .. } if columns.contains(&beside))
    };
    let Some(end) = table.steps.iter().position(turns) else {
        return;
    };
    for column in columns.iter() {
        names.take(&column.name);
    }
    let id = ColumnId(recipe.take_id());
    let column = InputColumn {
        id,
        name: names.make(&new.header),
        from: vec![from],
    };
    columns.insert(place + usize::from(!new.is_before), column);

    let rest = table.steps.split_off(end);
    let mut steps = Vec::with_capacity(table.steps.len() + rest.len() + 2);
    for mut step in table.steps.drain(..) {
        let copy = (!step.off).then(|| prepared(&mut step.action, beside, id, new.is_before));
        steps.push(step);
        steps.extend(copy.flatten().map(|action| Step {
            id: StepId(recipe.take_id()),
            off: false,
            open: false,
            action,
        }));
    }
    steps.extend(rest);
    for step in &mut steps {
        if let Action::Unpivot { columns, .. } = &mut step.action {
            put_beside(columns, beside, id, new.is_before);
        }
    }
    table.steps = steps;
}

/// Prepares a new column like another one: it enters a step for many columns, or it gets a step of its own. Repaired
/// values are not copied, because the same text can be another mistake in another month.
fn prepared(
    action: &mut Action,
    beside: ColumnId,
    new: ColumnId,
    is_before: bool,
) -> Option<Action> {
    let is_of_it = own_column(action) == Some(beside);
    match action {
        Action::Clean { columns, .. } | Action::Fill { columns, .. } => {
            put_beside(columns, beside, new, is_before);
            None
        }
        Action::Missing { words, .. } if is_of_it => Some(Action::Missing {
            column: new,
            words: *words,
        }),
        Action::SetType { to, misfits, .. } if is_of_it => Some(Action::SetType {
            column: new,
            to: to.clone(),
            misfits: *misfits,
        }),
        Action::Rule { rule, otherwise } => Some(Action::Rule {
            rule: same_rule(rule, beside, new)?,
            otherwise: *otherwise,
        }),
        _ => None,
    }
}

/// The rule of one column for another one.
fn same_rule(rule: &Rule, beside: ColumnId, new: ColumnId) -> Option<Rule> {
    let mut rule = rule.clone();
    match &mut rule {
        Rule::Unique { .. } => None,
        Rule::NotEmpty { column }
        | Rule::Range { column, .. }
        | Rule::List { column, .. }
        | Rule::Like { column, .. }
        | Rule::Email { column }
        | Rule::Exists { column, .. } => {
            let is_same = *column == beside;
            *column = new;
            is_same.then_some(rule)
        }
    }
}

/// Puts a column into a list that has the one beside it.
fn put_beside(columns: &mut Vec<ColumnId>, beside: ColumnId, new: ColumnId, is_before: bool) {
    if let Some(place) = columns.iter().position(|known| *known == beside) {
        columns.insert(place + usize::from(!is_before), new);
    }
}
