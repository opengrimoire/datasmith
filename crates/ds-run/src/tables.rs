//! The tables of a recipe over the files in the working data, and the count of their rows.

use crate::RunError;
use crate::files::FoundArea;
use ds_engine::Work;
use ds_engine::rows::{Reason, Rows, rows};
use ds_engine::table::{Part, Plan};
use ds_recipe::check::Checked;
use ds_recipe::ids::{AreaId, TableId};
use ds_recipe::private::Private;
use ds_recipe::recipe::{Input, Misfits, Recipe, RowChoice};
use std::collections::BTreeMap;

/// The tables of files that are in the working data, by their place in the recipe.
pub type Areas = BTreeMap<AreaId, FoundArea>;

/// Prepares the plan of a table. A broken step does nothing there.
///
/// # Errors
///
/// When the recipe has no such table, or one of its files is not in the working data.
pub fn plan<'a>(
    recipe: &'a Recipe,
    checked: &'a Checked,
    private: &'a Private,
    files: &Areas,
    table: TableId,
) -> Result<Plan<'a>, RunError> {
    let recipe = checked.usable(recipe);
    let found = recipe.tables.iter().find(|known| known.id == table);
    let table = found.ok_or(RunError::Unknown)?;
    let states = checked.tables.get(&table.id).ok_or(RunError::Unknown)?;
    let Input::Areas { areas, .. } = &table.input else {
        return Err(RunError::Unknown);
    };
    let mut parts = Vec::with_capacity(areas.len());
    for id in areas {
        let area = recipe
            .sources
            .iter()
            .flat_map(|source| &source.areas)
            .find(|area| area.id == *id)
            .ok_or(RunError::Unknown)?;
        let found = files.get(id).ok_or(RunError::Unknown)?;
        let columns = area.columns.iter().zip(&found.places);
        parts.push(Part {
            source: found.loaded.source.clone(),
            shape: found.loaded.shape(),
            area,
            places: columns
                .filter_map(|(column, place)| Some((column.id, (*place)?)))
                .collect(),
        });
    }
    Ok(Plan {
        table,
        states,
        private,
        parts,
    })
}

/// Where the rows of the files ended. Each one is in exactly one place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    /// All rows that belong to the table.
    pub read: u64,
    /// Rows of the files that are in the database.
    pub saved: u64,
    /// Rows that became one with another row.
    pub joined: u64,
    /// Rows that wait for a person.
    pub set_aside: u64,
    /// Rows that a step or a decision removed.
    pub removed: u64,
    /// Rows of the database. One row of a file can become several, and several can become one.
    pub rows: u64,
}

impl Count {
    /// The count of a table.
    #[must_use]
    pub fn of(rows: &Rows) -> Self {
        let mut count = Self {
            read: rows.all(),
            saved: rows.kept,
            rows: rows.kept,
            ..Self::default()
        };
        for (reason, found) in &rows.reasons {
            match reason {
                Reason::Read(RowChoice::SetAside)
                | Reason::Misfit(..)
                | Reason::Tie(_)
                | Reason::Required(_) => {
                    count.set_aside += found;
                }
                Reason::Read(RowChoice::Remove | RowChoice::Keep)
                | Reason::Filter(_)
                | Reason::Duplicate(_) => {
                    count.removed += found;
                }
            }
        }
        count
    }

    /// True when every row has one place.
    #[must_use]
    pub const fn balances(&self) -> bool {
        self.read == self.saved + self.joined + self.set_aside + self.removed
    }
}

/// Decides about every row of a table.
///
/// # Errors
///
/// When a step cannot run, the work was stopped, or the count does not balance.
pub fn count(work: &Work, plan: &Plan<'_>) -> Result<(Rows, Count), RunError> {
    let rows = rows(work, plan, plan.table.steps.len())?;
    let count = Count::of(&rows);
    if count.balances() {
        Ok((rows, count))
    } else {
        Err(RunError::Unknown)
    }
}

/// The first step that says that the run must stop, because a value does not fit.
#[must_use]
pub fn stop(rows: &Rows) -> Option<(ds_recipe::ids::StepId, u64)> {
    rows.reasons
        .iter()
        .find_map(|(reason, found)| match reason {
            Reason::Misfit(step, Misfits::Stop) if *found > 0 => Some((*step, *found)),
            _ => None,
        })
}
