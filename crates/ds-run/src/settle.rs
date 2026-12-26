//! Answers that change the recipe, so that nobody is asked again. The app and the runner use the same ones.

use crate::RunError;
use crate::added::add_to_rows;
use crate::looks::Unlike;
use crate::save::Decision;
use ds_recipe::ids::{StepId, TableId};
use ds_recipe::recipe::{Action, Recipe, TypeChoice};

impl Decision {
    /// True when a person can answer with this word, and the answer stays in the recipe.
    #[must_use]
    pub fn can_be_settled(&self, yes: bool) -> bool {
        match self {
            Self::InFolder { why, .. } => why.can_be_settled(yes),
            Self::NoColumns {
                same: Some(same), ..
            } => yes || same.can_miss,
            Self::NewColumns { .. } => true,
            Self::NoFit { more, .. } => yes && more.is_some(),
            Self::OtherWay { turned: to, .. }
            | Self::OtherLook {
                unlike: Unlike::Dates { turned: to, .. },
                ..
            } => yes && to.is_some(),
            _ => false,
        }
    }
}

/// Writes an answer in the recipe. "Yes" to a new column gives the old one another header, and "no" says that it is
/// another column, which is still new. "Yes" to values in another order reads the column in that order from now on, and
/// "yes" to values that do not fit reads their way too. "Yes" to new columns turns them into rows too, and "no" says that
/// nobody needs them.
///
/// # Errors
///
/// When the question does not have this answer, or the recipe does not have its parts anymore.
pub fn settle(recipe: &mut Recipe, decision: &Decision, yes: bool) -> Result<(), RunError> {
    if !decision.can_be_settled(yes) {
        return Err(RunError::Unknown);
    }
    match decision {
        Decision::InFolder { why, .. } => settle(recipe, why, yes),
        Decision::NoColumns {
            area,
            same: Some(same),
            ..
        } => {
            let mut areas = recipe.sources.iter_mut().flat_map(|one| &mut one.areas);
            let area = areas
                .find(|known| known.id == *area)
                .ok_or(RunError::Unknown)?;
            let mut columns = area.columns.iter_mut();
            let column = columns.find(|column| column.id == same.column);
            let column = column.ok_or(RunError::Unknown)?;
            let headers = if yes {
                &mut column.also
            } else {
                &mut column.never
            };
            headers.push(same.header.clone());
            Ok(())
        }
        Decision::NewColumns { area, columns, .. } if yes => add_to_rows(recipe, *area, columns),
        Decision::NewColumns { area, columns, .. } => {
            let mut areas = recipe.sources.iter_mut().flat_map(|one| &mut one.areas);
            let area = areas.find(|known| known.id == *area);
            let headers = columns.iter().map(|column| column.header.clone());
            area.ok_or(RunError::Unknown)?.ignored.extend(headers);
            Ok(())
        }
        Decision::NoFit {
            table,
            step,
            more: Some(more),
            ..
        } => read_as(recipe, (*table, *step), &more.to),
        Decision::OtherWay {
            table,
            step,
            turned: Some(turned),
            ..
        }
        | Decision::OtherLook {
            table,
            unlike:
                Unlike::Dates {
                    step,
                    turned: Some(turned),
                    ..
                },
            ..
        } => read_as(recipe, (*table, *step), turned),
        _ => Err(RunError::Unknown),
    }
}

/// Gives the step of a column another type.
fn read_as(
    recipe: &mut Recipe,
    (table, step): (TableId, StepId),
    choice: &TypeChoice,
) -> Result<(), RunError> {
    let mut tables = recipe.tables.iter_mut();
    let table = tables.find(|known| known.id == table);
    let mut steps = table.ok_or(RunError::Unknown)?.steps.iter_mut();
    let step = steps.find(|known| known.id == step);
    match step.map(|step| &mut step.action) {
        Some(Action::SetType { to, .. }) => to.clone_from(choice),
        _ => return Err(RunError::Unknown),
    }
    Ok(())
}
