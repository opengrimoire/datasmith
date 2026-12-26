//! All tables of a project as they are with its present decisions, for a person who works on them.
//!
//! This does not ask and does not save. A file that cannot be read only takes away the tables that need it.

use crate::files::{FoundArea, Opened, Placed, known};
use crate::propose::{ColumnStudy, study};
use crate::run::{Run, State};
use crate::tables::{Areas, Count, count, finish_read, plan};
use crate::{RunError, made};
use ds_engine::Work;
use ds_engine::fit::{Fit, fit};
use ds_engine::lookup::{Alone, alone};
use ds_engine::rows::{Order, Rows, order, rows};
use ds_import::{Limits, ReadError};
use ds_recipe::check::Checked;
use ds_recipe::ids::{AreaId, ColumnId, StepId, TableId};
use ds_recipe::private::{Private, Twin};
use ds_recipe::recipe::{Action, Area, FileFormat, Recipe, Source};
use std::sync::Arc;

/// The decisions of a project at one moment. Long work uses them while a person already changes the next ones.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// The decisions.
    pub recipe: Arc<Recipe>,
    /// The columns of the tables after each step.
    pub checked: Arc<Checked>,
    /// The values.
    pub private: Arc<Private>,
}

/// What does not depend on the project.
#[derive(Clone, Copy, Debug)]
pub struct Context {
    /// What a file can have at most.
    pub limits: Limits,
    /// The year of today, for years with two digits.
    pub this_year: u16,
}

/// Something that is ready before the complete work is.
#[derive(Clone, Debug)]
pub enum Ready {
    /// A table of a file is in the working data, with the hash of the file.
    Area(AreaId, Box<FoundArea>, String),
    /// A table of a file cannot be used.
    NoArea(AreaId, RunError),
    /// The rows of a table before any value decides about them.
    First(TableId, Order),
    /// The final table of a table that others read.
    Finished(TableId, String),
    /// What happened to each row of a table, and the rows that stay.
    Counted(TableId, Rows, Count, Order),
    /// What the cells of each column are.
    Fits(TableId, Vec<Fit>),
    /// The rows of a table that got nothing from the other table of a step.
    Alone(TableId, Vec<(StepId, Alone)>),
    /// What the values of the columns of a table of a file show.
    Studied(AreaId, Vec<ColumnStudy>),
    /// What the values of the columns that the steps of a table make show.
    Made(TableId, Vec<(ColumnId, ColumnStudy)>),
    /// A table cannot be prepared.
    NoTable(TableId, RunError),
}

/// Prepares all tables and gives each part as soon as it is ready. `areas` has the tables of files that are known
/// already.
///
/// # Errors
///
/// When a person stopped it, or the working data cannot be used.
pub fn prepare(
    run: &Run,
    work: &Work,
    snapshot: &Snapshot,
    mut areas: Areas,
    context: Context,
    see: &mut dyn FnMut(Ready),
) -> Result<(), RunError> {
    for source in &snapshot.recipe.sources {
        load(run, work, snapshot, source, &mut areas, context.limits, see)?;
    }
    run.go(State::Preparing);
    let Snapshot {
        recipe,
        checked,
        private,
    } = snapshot;
    let mut there = Vec::with_capacity(checked.order.len());
    for table in &checked.order {
        match plan(recipe, checked, private, &areas, *table) {
            Ok(plan) => {
                let first = order(work, &plan, &rows(work, &plan, 0)?, 0)?;
                see(Ready::First(*table, first));
                there.push(*table);
            }
            Err(error) => see(Ready::NoTable(*table, error)),
        }
    }
    let mut counted = Vec::with_capacity(there.len());
    let decisions = (recipe.as_ref(), checked.as_ref(), private.as_ref());
    for table in there {
        let mut ready = || {
            for (other, name) in finish_read(work, decisions, &mut areas, table)? {
                see(Ready::Finished(other, name));
            }
            let plan = plan(recipe, checked, private, &areas, table)?;
            let (rows, count) = count(work, &plan)?;
            let last = order(work, &plan, &rows, plan.table.steps.len())?;
            see(Ready::Counted(table, rows.clone(), count, last));
            Ok((table, plan, rows))
        };
        match ready() {
            Ok(ready) => counted.push(ready),
            // A table that another one reads can have a file that is not there.
            Err(
                error @ (RunError::NeedsValues(_)
                | RunError::Value(_)
                | RunError::NotUnique(..)
                | RunError::Unknown),
            ) => see(Ready::NoTable(table, error)),
            Err(error) => return Err(error),
        }
    }
    run.go(State::Checking);
    for (table, plan, rows) in counted {
        see(Ready::Fits(table, fit(work, &plan, &rows)?));
        let mut studied = Vec::new();
        let mut without = Vec::new();
        for (place, step) in plan.table.steps.iter().enumerate() {
            studied.extend(made::study(work, &plan, place, context.this_year)?);
            if matches!(step.action, Action::Lookup { .. }) && !step.off {
                without.push((step.id, alone(work, &plan, &rows, step.id)?));
            }
        }
        if !without.is_empty() {
            see(Ready::Alone(table, without));
        }
        if !studied.is_empty() {
            see(Ready::Made(table, studied));
        }
    }
    for area in recipe.sources.iter().flat_map(|source| &source.areas) {
        if let Some(found) = areas.files.get(&area.id) {
            let studied = study(work, &found.loaded, area.rows, context.this_year)?;
            see(Ready::Studied(area.id, studied));
        }
    }
    Ok(())
}

/// Puts the tables of a source into the working data. The file is only opened when they are not there.
fn load(
    run: &Run,
    work: &Work,
    snapshot: &Snapshot,
    source: &Source,
    areas: &mut Areas,
    limits: Limits,
    see: &mut dyn FnMut(Ready),
) -> Result<(), RunError> {
    let content = snapshot.private.contents.get(&source.id);
    let mut missing = Vec::new();
    for area in &source.areas {
        if areas.files.contains_key(&area.id) {
            continue;
        }
        let found = match content {
            Some(hash) => known(work, hash, &source.format, area)?,
            None => None,
        };
        match found {
            Some(found) => {
                areas.files.insert(area.id, found.clone());
                let hash = content.cloned();
                see(Ready::Area(
                    area.id,
                    Box::new(found),
                    hash.unwrap_or_default(),
                ));
            }
            None => missing.push(area),
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let mut opened = match open(run, snapshot, source, limits) {
        Ok(opened) => opened,
        Err(error) => {
            // A file is often somewhere else, or open in another program. The other files are still useful.
            return not_there(error, missing.iter().map(|area| area.id), see);
        }
    };
    let placed = match opened.areas(work, &wanted(snapshot, source)) {
        Ok(placed) => placed,
        Err(error) => return not_there(error, missing.iter().map(|area| area.id), see),
    };
    for (area, placed) in source.areas.iter().zip(placed) {
        if areas.files.contains_key(&area.id) {
            continue;
        }
        match placed {
            Placed::Found(found) => {
                areas.files.insert(area.id, (*found).clone());
                see(Ready::Area(area.id, found, opened.hash().to_owned()));
            }
            Placed::Missing => see(Ready::NoArea(area.id, ReadError::NoTable.into())),
            Placed::Unclear => see(Ready::NoArea(area.id, RunError::Unclear)),
        }
    }
    Ok(())
}

/// All tables of a source, each with what a person accepted the last time.
pub(crate) fn wanted<'a>(snapshot: &Snapshot, source: &'a Source) -> Vec<(&'a Area, Option<Twin>)> {
    let shapes = &snapshot.private.shapes;
    let twin = |area: &Area| shapes.get(&area.id).and_then(|shape| shape.twin);
    let areas = source.areas.iter();
    areas.map(|area| (area, twin(area))).collect()
}

/// Opens the file of a source as the recipe reads it.
pub(crate) fn open(
    run: &Run,
    snapshot: &Snapshot,
    source: &Source,
    limits: Limits,
) -> Result<Opened, RunError> {
    let path = snapshot.private.places.get(&source.id);
    let path = path.ok_or(RunError::Read(ReadError::Gone))?;
    let format = match source.format {
        FileFormat::Text { read } => Some(read),
        FileFormat::Book {} => None,
    };
    let opened = Opened::new(path, format, limits, run.watch())?;
    if *opened.format() == source.format {
        Ok(opened)
    } else {
        Err(ReadError::Unsupported.into())
    }
}

/// Reports tables whose file has a problem. Everything else that fails ends the work.
fn not_there(
    error: RunError,
    areas: impl Iterator<Item = AreaId>,
    see: &mut dyn FnMut(Ready),
) -> Result<(), RunError> {
    match error {
        RunError::Read(problem) if !error.is_stopped() => {
            areas.for_each(|area| see(Ready::NoArea(area, problem.into())));
            Ok(())
        }
        _ => Err(error),
    }
}
