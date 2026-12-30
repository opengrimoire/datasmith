//! Protected copies: what each column says about a person, how a copy changes it, what risk remains, and the writing.
//!
//! The preview, the measurement and the saving make the copy in the same way, so what a person saw is what is written.

pub mod about;
pub mod improve;
pub mod make;
pub mod measure;
pub mod plan;
pub mod report;
pub mod save;

use crate::RunError;
use crate::prepare::Snapshot;
use crate::tables::{Areas, chain, finish_read};
use about::{Guessed, class_of};
use ds_engine::Work;
use ds_engine::risk::{self, Use};
use ds_protect::key::Key;
use ds_recipe::copies::ProtectedCopy;
use ds_recipe::ids::{ColumnId, TableId};
use make::{Copied, Original, Originals, make};
use measure::{Remains, Sides, leave_out, measure};
use plan::Plan;
use std::collections::BTreeMap;

/// The working names and the rows of all finished tables.
#[derive(Clone, Debug, Default)]
pub struct Finished(BTreeMap<TableId, (String, u64)>);

impl Finished {
    /// Finishes all tables of a project from files that were read.
    ///
    /// # Errors
    ///
    /// When the engine fails, the work was stopped, or a rule or a step does not let a table end.
    pub fn new(work: &Work, snapshot: &Snapshot, areas: &mut Areas) -> Result<Self, RunError> {
        let decisions = snapshot.decisions();
        let mut counted = Vec::with_capacity(snapshot.checked.order.len());
        for id in &snapshot.checked.order {
            finish_read(work, decisions, areas, *id)?;
            let (stages, count) = chain(work, decisions, areas, *id)?.whole()?;
            counted.push((*id, stages, count));
        }
        let ended = crate::relations::end_all(work, decisions, areas, counted)?;
        let ended = ended.into_iter();
        Ok(Self(
            ended
                .map(|(id, ended)| (id, (ended.table.table, ended.count.rows)))
                .collect(),
        ))
    }

    /// The tables, for everything that reads them.
    #[must_use]
    pub fn originals(&self) -> Originals<'_> {
        let tables = self.0.iter();
        tables
            .map(|(id, (name, rows))| (*id, Original { name, rows: *rows }))
            .collect()
    }

    /// Their working names.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.values().map(|(name, _)| name.as_str())
    }
}

/// A copy in the working data, with what remains in it.
#[derive(Clone, Debug)]
pub struct Made {
    /// What happened to each column.
    pub plan: Plan,
    /// The copied tables.
    pub tables: BTreeMap<TableId, Copied>,
    /// What can still be learned from them.
    pub remains: Remains,
}

impl Made {
    /// Removes the copy from the working data.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn remove(&self, work: &Work) -> Result<(), RunError> {
        make::remove(work, &self.plan)
    }
}

/// Compares the columns of a made copy with the original ones: how many rows have a value, how many different values
/// there are, and for numbers the average, the spread and how two columns go together.
///
/// # Errors
///
/// When the snapshot is not whole, the engine fails or the work was stopped.
pub fn still(
    work: &Work,
    snapshot: &Snapshot,
    made: &Made,
    originals: &Originals<'_>,
    guesses: &BTreeMap<TableId, Guessed>,
) -> Result<Use, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let class = |table: TableId, column: ColumnId| class_of(recipe, guesses, table, column);
    let sides = Sides::new(snapshot, (&made.plan, originals), &made.tables, class)?;
    Ok(risk::still(work, &sides.pairs())?)
}

/// Makes a copy in the working data and measures it. After an error nothing of it stays there.
///
/// # Errors
///
/// When the snapshot is not whole, the engine fails or the work was stopped.
pub fn try_copy(
    work: &Work,
    snapshot: &Snapshot,
    (copy, key): (&ProtectedCopy, &Key),
    originals: &Originals<'_>,
    guesses: &BTreeMap<TableId, Guessed>,
) -> Result<Made, RunError> {
    let plan = Plan::new(snapshot, copy)?;
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let class = |table: TableId, column: ColumnId| class_of(recipe, guesses, table, column);
    let result = make(work, snapshot, (copy, key), &plan, originals).and_then(|mut tables| {
        let sides = Sides::new(snapshot, (&plan, originals), &tables, class)?;
        let (left_out, rows) = leave_out(work, snapshot, copy, &sides)?;
        let mut remains = measure(work, snapshot, copy, &plan, &tables, &sides)?;
        remains.left_out = left_out;
        drop(sides);
        for (table, gone) in rows {
            if let Some(copied) = tables.get_mut(&table) {
                copied.rows = copied.rows.saturating_sub(gone);
            }
        }
        Ok((tables, remains))
    });
    match result {
        Ok((tables, remains)) => Ok(Made {
            plan,
            tables,
            remains,
        }),
        Err(error) => {
            // The first problem is the one that matters.
            let _ = make::remove(work, &plan);
            Err(error)
        }
    }
}
