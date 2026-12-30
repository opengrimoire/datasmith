//! The tables of a recipe over the files in the working data, and the count of their rows.

use crate::RunError;
use crate::files::FoundArea;
use ds_engine::Work;
use ds_engine::borders::{self, Border, border, ends};
use ds_engine::lookup::Finished;
use ds_engine::rows::{Reason, Rows, finish, rows};
use ds_engine::splits::{Exceptions, split};
use ds_engine::table::{Part, Plan};
use ds_recipe::check::{Checked, needed_by, read_by};
use ds_recipe::ids::{AreaId, StepId, TableId};
use ds_recipe::private::Private;
use ds_recipe::recipe::{Input, Misfits, Recipe, RowChoice};
use std::collections::{BTreeMap, BTreeSet};

/// The rows that a person sees while a step still makes the others. A page has fewer.
const FIRST_ROWS: u64 = 1_000;

/// The tables that are in the working data, by their place in the recipe.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Areas {
    /// The tables of files.
    pub files: BTreeMap<AreaId, FoundArea>,
    /// The final tables that other tables read, for the present decisions.
    pub finished: BTreeMap<TableId, String>,
    /// The tables that steps made, by the stage that reads them. After a change they are the old ones until the table is
    /// calculated again, so only a page of rows can use them before that.
    pub borders: BTreeMap<(TableId, usize), Border>,
    /// The keys that a database has already, when it keeps its rows, by the table that others refer to.
    pub kept: BTreeMap<TableId, String>,
}

impl Areas {
    /// The names of all tables that were made for the present decisions.
    pub fn made(&self) -> impl Iterator<Item = String> {
        let borders = self.borders.values();
        let borders = borders.flat_map(|border| [border.base.clone(), border.lineage.clone()]);
        let copies = self.finished.values().chain(self.kept.values());
        copies.cloned().chain(borders)
    }
}

/// The recipe, its columns and its values.
pub type Decisions<'a> = (&'a Recipe, &'a Checked, &'a Private);

/// The tables that a table needs, also through others, in an order in which they can be prepared: those that it reads,
/// and the one that it was a part of.
#[must_use]
pub fn reads(recipe: &Recipe, checked: &Checked, table: TableId) -> Vec<TableId> {
    let recipe = checked.usable(recipe);
    let mut needed = BTreeSet::from([table]);
    let mut found = Vec::new();
    for id in checked.order.iter().rev() {
        if !needed.contains(id) {
            continue;
        }
        if let Some(known) = recipe.tables.iter().find(|known| known.id == *id) {
            needed.extend(needed_by(known));
        }
        if *id != table {
            found.push(*id);
        }
    }
    found.reverse();
    found
}

/// Finishes the tables that a table reads, and gives those that were not ready. The table that it was a part of can stay
/// as it is, because only its rows count, but not the ones that this other table reads.
///
/// # Errors
///
/// When one of them cannot be prepared, the engine fails or the work was stopped.
pub fn finish_read(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &mut Areas,
    table: TableId,
) -> Result<Vec<(TableId, String)>, RunError> {
    let mut new = Vec::new();
    let needed = reads(decisions.0, decisions.1, table);
    let tables = decisions.1.usable(decisions.0).tables.iter();
    let tables = tables.filter(|known| known.id == table || needed.contains(&known.id));
    let read: BTreeSet<TableId> = tables.flat_map(read_by).collect();
    for id in needed.into_iter().filter(|id| read.contains(id)) {
        // Another job can have removed it already.
        if let Some(name) = areas.finished.get(&id)
            && work.has(name)?
        {
            continue;
        }
        let (stages, _) = chain(work, decisions, areas, id)?.whole()?;
        let name = finished(work, decisions, areas, (id, &stages))?;
        areas.finished.insert(id, name.clone());
        new.push((id, name));
    }
    Ok(new)
}

/// Writes the final table from the rows of all its stages, and gives its name.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn finished(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (table, stages): (TableId, &[Rows]),
) -> Result<String, RunError> {
    let plan = plan(decisions, areas, table, decisions.1.last_stage(table))?;
    let rows = stages.last().ok_or(RunError::Unknown)?;
    Ok(finish(work, &plan, rows)?)
}

/// The name that [`finished`] gives, without any work on the rows. The same name always has the same content.
///
/// # Errors
///
/// When the table has no such plan.
pub fn finished_name(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (table, stages): (TableId, &[Rows]),
) -> Result<String, RunError> {
    let plan = plan(decisions, areas, table, decisions.1.last_stage(table))?;
    let rows = stages.last().ok_or(RunError::Unknown)?;
    Ok(ds_engine::rows::finished_name(work, &plan, rows)?)
}

/// Prepares the plan of a stage of a table. A broken step does nothing there, and a column of another table that is not
/// finished waits.
///
/// A table whose steps keep its rows has only the stage 0.
///
/// # Errors
///
/// When the recipe has no such table, one of its files is not in the working data, or the step before the stage did not
/// run yet.
pub fn plan<'a>(
    (recipe, checked, private): Decisions<'a>,
    ready: &Areas,
    table: TableId,
    stage: usize,
) -> Result<Plan<'a>, RunError> {
    let recipe = checked.usable(recipe);
    let (table, states, area) = if let Some(known) = checked.stages(table).get(stage) {
        (&known.table, &known.states, known.area.as_ref())
    } else {
        let found = recipe.tables.iter().find(|known| known.id == table);
        let known = found.filter(|_| stage == 0).ok_or(RunError::Unknown)?;
        let states = checked.tables.get(&known.id).ok_or(RunError::Unknown)?;
        (known, states, None)
    };
    let parts = match area {
        Some(area) => {
            let border = ready.borders.get(&(table.id, stage));
            vec![border.ok_or(RunError::Waits)?.part(area)]
        }
        None => parts(recipe, ready, &table.input)?,
    };
    let others = read_by(table).into_iter().filter_map(|id| {
        let finished = Finished {
            table: ready.finished.get(&id)?.clone(),
            columns: checked.tables.get(&id)?.last.clone(),
        };
        Some((id, finished))
    });
    Ok(Plan {
        table,
        states,
        private,
        parts,
        others: others.collect(),
    })
}

/// The plan of the stage that a table is in after its first steps, and how many of these steps are before the stage.
///
/// # Errors
///
/// The same as for a plan.
pub fn plan_after<'a>(
    decisions: Decisions<'a>,
    ready: &Areas,
    table: TableId,
    steps: usize,
) -> Result<(Plan<'a>, usize), RunError> {
    let (stage, own) = decisions.1.stage_after(table, steps);
    Ok((plan(decisions, ready, table, stage)?, steps - own))
}

/// The tables of files that a table reads.
fn parts<'a>(recipe: &'a Recipe, ready: &Areas, input: &Input) -> Result<Vec<Part<'a>>, RunError> {
    let Input::Areas { areas, .. } = input else {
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
        let found = ready.files.get(id).ok_or(RunError::Unknown)?;
        let columns = area.ids().zip(&found.places);
        parts.push(Part {
            source: found.loaded.source.clone(),
            shape: found.loaded.shape(),
            area,
            places: columns
                .filter_map(|(column, place)| Some((column, (*place)?)))
                .collect(),
        });
    }
    Ok(parts)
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
    /// Rows of the database that no file has: their key was needed by another table.
    pub added: u64,
}

impl Count {
    /// The count of a table that has only one stage.
    fn of(rows: &Rows) -> Self {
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
                | Reason::Rule(..)
                | Reason::Tie(_)
                | Reason::NoColumn(_)
                | Reason::Conflict(_)
                | Reason::NoKey(_)
                | Reason::Required(_)
                | Reason::NoPartner(_) => {
                    count.set_aside += found;
                }
                Reason::Read(RowChoice::Remove | RowChoice::Keep)
                | Reason::Filter(_)
                | Reason::Duplicate(_)
                | Reason::NoValue(_) => {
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

/// What happened to the rows of a table in each of its stages.
#[derive(Clone, Debug)]
pub struct Chain {
    /// The rows of each stage that could be calculated, in order.
    pub stages: Vec<Rows>,
    /// Where the rows of the files ended, or the reason why a step cannot run.
    pub end: Result<Count, RunError>,
}

impl Chain {
    /// All stages with the count.
    ///
    /// # Errors
    ///
    /// When a step cannot run.
    pub fn whole(self) -> Result<(Vec<Rows>, Count), RunError> {
        Ok((self.stages, self.end?))
    }
}

/// Decides about every row of a table, through all its stages. The tables that steps make go into `areas`.
///
/// # Errors
///
/// When the work was stopped, or the engine fails. A step that cannot run is in the result, with the stages before it.
pub fn chain(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &mut Areas,
    table: TableId,
) -> Result<Chain, RunError> {
    let mut stages = Vec::new();
    let end = reach(work, decisions, areas, (table, usize::MAX), &mut stages)
        .and_then(|()| end(work, decisions.1, areas, table, &stages));
    match end {
        Err(error) if !error.is_of_table() => Err(error),
        end => Ok(Chain { stages, end }),
    }
}

/// Makes the tables that the steps before a stage give, so that the stage has a plan. The rows of the stages before it,
/// and of itself when it is the last one, go into `stages`. A table that was a part of another one also needs the rows
/// of that one.
///
/// # Errors
///
/// When a step cannot run, the engine fails or the work was stopped.
pub fn reach(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &mut Areas,
    (table, until): (TableId, usize),
    stages: &mut Vec<Rows>,
) -> Result<(), RunError> {
    if let Some((from, step)) = split_from(decisions, table) {
        let (stage, _) = decisions.1.stage_of(from, step);
        reach(work, decisions, areas, (from, stage), &mut Vec::new())?;
        let (_, made, _) = part(work, decisions, areas, (from, step))?;
        areas.borders.insert((table, 0), made);
    }
    for stage in 0..until {
        let plan = plan(decisions, areas, table, stage)?;
        let found = rows(work, &plan, plan.table.steps.len())?;
        stages.push(found.clone());
        let Some(next) = decisions.1.stages(table).get(stage + 1) else {
            return Ok(());
        };
        let made = border(work, &plan, &found, &next.states.start)?;
        areas.borders.insert((table, stage + 1), made);
    }
    Ok(())
}

/// The step at a place of a table, with the part of the table that it makes and the rows that do not repeat it.
fn part(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (from, place): (TableId, usize),
) -> Result<(StepId, Border, Exceptions), RunError> {
    let (stage, own) = decisions.1.stage_of(from, place);
    let plan = plan(decisions, areas, from, stage)?;
    let step = plan.table.steps.get(own).ok_or(RunError::Unknown)?.id;
    let (made, exceptions) = split(work, &plan, step)?;
    Ok((step, made, exceptions))
}

/// The rows that do not repeat a table that was a part of another one, with that other table and its step. `areas` has
/// the rows of the table already. Nothing when the table comes from files.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn exceptions(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    table: TableId,
) -> Result<Option<(TableId, StepId, Exceptions)>, RunError> {
    let Some((from, place)) = split_from(decisions, table) else {
        return Ok(None);
    };
    let (step, _, exceptions) = part(work, decisions, areas, (from, place))?;
    Ok(Some((from, step, exceptions)))
}

/// The table that a table was a part of, and the place of the step that made it.
fn split_from((recipe, checked, _): Decisions<'_>, table: TableId) -> Option<(TableId, usize)> {
    let tables = &checked.usable(recipe).tables;
    let known = tables.iter().find(|known| known.id == table)?;
    let Input::Split { table: from, step } = &known.input else {
        return None;
    };
    let other = tables.iter().find(|known| known.id == *from)?;
    let place = other.steps.iter().position(|known| known.id == *step)?;
    Some((*from, place))
}

/// The tables to read the first rows that a stage gets from the step before it, without waiting for all of them.
/// Nothing when that step needs all rows for its first one.
///
/// # Errors
///
/// When a step cannot run, the engine fails or the work was stopped.
pub fn beginning(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (table, stage): (TableId, usize),
) -> Result<Option<Areas>, RunError> {
    let (Some(last), Some(next)) = (stage.checked_sub(1), decisions.1.stages(table).get(stage))
    else {
        return Ok(None);
    };
    let mut areas = areas.clone();
    reach(work, decisions, &mut areas, (table, last), &mut Vec::new())?;
    let first = {
        let plan = plan(decisions, &areas, table, last)?;
        let rows = rows(work, &plan, plan.table.steps.len())?;
        borders::beginning(work, &plan, &rows, &next.states.start, FIRST_ROWS)?
    };
    Ok(first.map(|border| {
        areas.borders.insert((table, stage), border);
        areas
    }))
}

/// Where the rows of the files ended, from the rows of all stages.
pub(crate) fn end(
    work: &Work,
    checked: &Checked,
    areas: &Areas,
    table: TableId,
    stages: &[Rows],
) -> Result<Count, RunError> {
    let count = if let [rows] = stages {
        Count::of(rows)
    } else {
        let made = (1..stages.len()).map(|stage| areas.borders.get(&(table, stage)));
        let made: Option<Vec<&Border>> = made.collect();
        let ends = ends(work, stages, &made.ok_or(RunError::Unknown)?)?;
        let (Some(first), Some(last)) = (stages.first(), stages.last()) else {
            return Err(RunError::Unknown);
        };
        let parts = checked.stages(table).iter();
        let mut steps = parts.flat_map(|stage| &stage.table.steps);
        // A row that is only a part of a new one is in the database, but not as a row.
        let (saved, joined) = if steps.any(|step| !step.off && step.action.joins_rows()) {
            (0, ends.there)
        } else {
            (ends.there, 0)
        };
        Count {
            read: first.all(),
            saved,
            joined,
            set_aside: ends.waiting,
            removed: ends.removed,
            rows: last.kept,
            added: 0,
        }
    };
    if count.balances() {
        Ok(count)
    } else {
        Err(RunError::Unknown)
    }
}

/// Rows for which a step says that the run must stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// The step.
    pub step: StepId,
    /// How many rows.
    pub rows: u64,
    /// True when a rule does not hold, and false when a value does not fit its type.
    pub by_rule: bool,
}

/// The first step that says that the run must stop.
#[must_use]
pub fn stop(stages: &[Rows]) -> Option<Stop> {
    let mut reasons = stages.iter().flat_map(|rows| &rows.reasons);
    reasons.find_map(|(reason, found)| {
        let (step, by_rule) = match reason {
            Reason::Misfit(step, Misfits::Stop) => (*step, false),
            Reason::Rule(step, Misfits::Stop) => (*step, true),
            _ => return None,
        };
        (*found > 0).then_some(Stop {
            step,
            rows: *found,
            by_rule,
        })
    })
}
