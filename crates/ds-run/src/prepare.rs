//! All tables of a project as they are with its present decisions, for a person who works on them.
//!
//! This does not ask and does not save. A file that cannot be read only takes away the tables that need it.

use crate::files::{FoundArea, Opened, Placed, known};
use crate::propose::{ColumnStudy, study};
use crate::relations::{end_all, is_related};
use crate::run::{Run, State};
use crate::tables::{Areas, Chain, Count, Decisions, chain, finish_read, plan};
use crate::{RunError, folder, made};
use ds_engine::Work;
use ds_engine::borders::Border;
use ds_engine::fit::{Fit, fit};
use ds_engine::lookup::{Alone, alone};
use ds_engine::rows::{Order, Rows, order, rows, staying};
use ds_import::{Limits, ReadError};
use ds_recipe::check::Checked;
use ds_recipe::ids::{AreaId, ColumnId, RelationId, StepId, TableId};
use ds_recipe::place::Place;
use ds_recipe::private::{Private, Twin};
use ds_recipe::recipe::{Action, Area, FileFormat, Input, Recipe, Source};
use std::collections::BTreeSet;
use std::path::Path;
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
    Counted(TableId, Box<Counted>),
    /// Rows of a table that refer to nothing, for each of its relations.
    Related(TableId, Vec<(RelationId, Order)>),
    /// A step of a table cannot run. These are the stages before it, with the tables between them.
    Partly(TableId, Vec<Rows>, Borders, RunError),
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

/// The tables that the steps of a table made, by the stage that reads them.
pub type Borders = Vec<((TableId, usize), Border)>;

/// A table that was calculated completely.
#[derive(Clone, Debug)]
pub struct Counted {
    /// What happened to the rows of each stage.
    pub stages: Vec<Rows>,
    /// The tables between the stages.
    pub borders: Borders,
    /// Where the rows of the files ended.
    pub count: Count,
    /// The rows that stay, for a person who looks at them.
    pub last: Order,
}

impl Snapshot {
    /// The parts of the decisions.
    #[must_use]
    pub fn decisions(&self) -> Decisions<'_> {
        (&self.recipe, &self.checked, &self.private)
    }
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
    let decisions = snapshot.decisions();
    let mut there = Vec::with_capacity(snapshot.checked.order.len());
    let parts = snapshot.checked.usable(&snapshot.recipe).tables.iter();
    let parts = parts.filter(|table| matches!(table.input, Input::Split { .. }));
    let parts: BTreeSet<TableId> = parts.map(|table| table.id).collect();
    for table in &snapshot.checked.order {
        // Its rows come from all rows of another table, so there is no first part to show.
        if parts.contains(table) {
            there.push(*table);
            continue;
        }
        match plan(decisions, &areas, *table, 0) {
            Ok(plan) => {
                let first = order(work, &plan, &rows(work, &plan, 0)?, 0)?;
                see(Ready::First(*table, first));
                there.push(*table);
            }
            Err(error) => see(Ready::NoTable(*table, error)),
        }
    }
    let mut counted = Vec::with_capacity(there.len());
    for table in there {
        match finish_read(work, decisions, &mut areas, table) {
            Ok(others) => {
                for (other, name) in others {
                    see(Ready::Finished(other, name));
                }
            }
            // A table that another one reads can have a file that is not there.
            Err(error) if error.is_of_table() => {
                see(Ready::NoTable(table, error));
                continue;
            }
            Err(error) => return Err(error),
        }
        let Chain { stages, end } = chain(work, decisions, &mut areas, table)?;
        let borders = areas.borders.range((table, 0)..=(table, usize::MAX));
        let borders = borders.map(|(place, border)| (*place, border.clone()));
        let borders: Borders = borders.collect();
        match end {
            Ok(count) => {
                let last = remaining(work, &stages)?;
                see(Ready::Counted(
                    table,
                    Box::new(Counted {
                        stages: stages.clone(),
                        borders,
                        count,
                        last,
                    }),
                ));
                counted.push((table, stages, count));
            }
            Err(error) if stages.is_empty() => see(Ready::NoTable(table, error)),
            Err(error) => see(Ready::Partly(table, stages, borders, error)),
        }
    }
    run.go(State::Checking);
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let (related, mut counted): (Vec<_>, Vec<_>) = counted
        .into_iter()
        .partition(|(table, ..)| is_related(recipe, *table));
    for (table, ended) in end_all(work, decisions, &areas, related.clone())? {
        let steps = related.iter().find(|(known, ..)| *known == table);
        if steps.is_none_or(|(_, _, count)| *count != ended.count) {
            let last = remaining(work, &ended.stages)?;
            see(Ready::Counted(
                table,
                Box::new(Counted {
                    stages: ended.stages.clone(),
                    borders: Borders::new(),
                    count: ended.count,
                    last,
                }),
            ));
        }
        if let Some(found) = ended.related {
            see(Ready::Related(table, found.orders(work)?));
        }
        counted.push((table, ended.stages, ended.count));
    }
    for (table, stages, _) in counted {
        describe(work, decisions, &areas, (table, &stages), context, see)?;
    }
    let sources = &snapshot.recipe.sources;
    for area in sources.iter().flat_map(|source| &source.areas) {
        if let Some(found) = areas.files.get(&area.id) {
            let studied = study(work, &found.loaded, area.rows, context.this_year)?;
            see(Ready::Studied(area.id, studied));
        }
    }
    Ok(())
}

/// The rows of the last stage of a table that stay, in their order.
fn remaining(work: &Work, stages: &[Rows]) -> Result<Order, RunError> {
    let rows = stages.last().ok_or(RunError::Unknown)?;
    Ok(staying(work, rows)?)
}

/// Finds out what a person sees around the rows of a table.
fn describe(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (table, stages): (TableId, &[Rows]),
    context: Context,
    see: &mut dyn FnMut(Ready),
) -> Result<(), RunError> {
    let mut studied = Vec::new();
    let mut without = Vec::new();
    for (stage, rows) in stages.iter().enumerate() {
        let plan = plan(decisions, areas, table, stage)?;
        if stage + 1 == stages.len() {
            see(Ready::Fits(table, fit(work, &plan, rows)?));
        }
        let first = decisions.1.stages(table).get(stage);
        let first = first.map_or(0, |stage| stage.first);
        for (place, step) in (first..).zip(&plan.table.steps) {
            let made = (table, place);
            studied.extend(made::study(
                work,
                decisions,
                areas,
                made,
                context.this_year,
            )?);
            if matches!(step.action, Action::Lookup { .. }) && !step.off {
                without.push((step.id, alone(work, &plan, rows, step.id)?));
            }
        }
    }
    if !without.is_empty() {
        see(Ready::Alone(table, without));
    }
    if !studied.is_empty() {
        see(Ready::Made(table, studied));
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
    if source.folder {
        let (hash, found) = match folder::load(run, work, snapshot, source, limits) {
            Ok(found) => found,
            Err(error) => return not_there(error, missing.iter().map(|area| area.id), see),
        };
        for (area, found) in source.areas.iter().zip(found) {
            if areas.files.contains_key(&area.id) {
                continue;
            }
            let Some(found) = found else {
                see(Ready::NoArea(area.id, ReadError::NoTable.into()));
                continue;
            };
            areas.files.insert(area.id, found.clone());
            see(Ready::Area(area.id, Box::new(found), hash.clone()));
        }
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
    match snapshot.private.places.get(&source.id) {
        Some(Place::File(path)) => opened_as(run, path, source.format.clone(), limits),
        // Only the private part says that the tables are not in a file.
        Some(Place::Server(server)) if source.format == (FileFormat::Database {}) => {
            Opened::of_server(run, server, limits)
        }
        Some(Place::Server(_)) => Err(ReadError::Unsupported.into()),
        None => Err(ReadError::Gone.into()),
    }
}

/// Opens a file that has to be of this format.
pub(crate) fn opened_as(
    run: &Run,
    path: &Path,
    format: FileFormat,
    limits: Limits,
) -> Result<Opened, RunError> {
    Opened::of_recipe(path, format, limits, run.watch())
}

/// Reports tables whose file or server has a problem. Everything else that fails ends the work.
fn not_there(
    error: RunError,
    areas: impl Iterator<Item = AreaId>,
    see: &mut dyn FnMut(Ready),
) -> Result<(), RunError> {
    match error {
        RunError::Read(_) | RunError::Server(_) if !error.is_stopped() => {
            areas.for_each(|area| see(Ready::NoArea(area, error)));
            Ok(())
        }
        _ => Err(error),
    }
}
