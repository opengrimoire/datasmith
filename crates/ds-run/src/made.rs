//! Columns that a step makes from other columns: what their values show, and the type that the app proposes for them.

use crate::RunError;
use crate::files::{read_note, write_note};
use crate::propose::{ColumnStudy, Keep, steps_of, type_choice};
use crate::tables::{Areas, Decisions, plan};
use ds_engine::table::Plan;
use ds_engine::{Work, cache, column};
use ds_model::{ColumnGuess, ColumnProfile, ColumnSummary, guess_columns};
use ds_recipe::check::made_by;
use ds_recipe::ids::{ColumnId, StepId, TableId, ValueId};
use ds_recipe::program::Program;
use ds_recipe::reading::Reading;
use ds_recipe::recipe::{Action, Misfits, NewColumn, Recipe, Table, TypeChoice};

/// The new columns of a step whose values nobody read before. A copy has the values of its column, and a column of
/// another table was studied there, so there is nothing new to see. What a group or a formula says has a type from the
/// start.
#[must_use]
pub fn new_columns(action: &Action) -> Vec<&NewColumn> {
    match action {
        Action::Copy { .. }
        | Action::Lookup { .. }
        | Action::Formula { .. }
        | Action::Group { .. }
        | Action::Pivot { .. } => Vec::new(),
        action => made_by(action),
    }
}

/// Looks at the values of the columns that a step of a table makes, as they are right after it. The step has a place,
/// from 0.
///
/// # Errors
///
/// When a step has no values, the stage of the step is not ready, the work was stopped, or the engine fails.
pub fn study(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (table, step): (TableId, usize),
    this_year: u16,
) -> Result<Vec<(ColumnId, ColumnStudy)>, RunError> {
    let (recipe, checked, _) = decisions;
    let mut tables = checked.usable(recipe).tables.iter();
    let known = tables.find(|known| known.id == table);
    let made = known.and_then(|known| known.steps.get(step));
    let made = made.ok_or(RunError::Unknown)?;
    let columns = new_columns(&made.action);
    if made.off || columns.is_empty() {
        return Ok(Vec::new());
    }
    // The columns of a step that gives other rows are read from the table that it made.
    let (stage, steps) = checked.stage_after(table, step + 1);
    let plan = &plan(decisions, areas, table, stage)?;
    // A column that got its type from the cells of others says nothing new.
    let raw = plan.columns(steps);
    let raw = |wanted: &&NewColumn| {
        let mut known = raw.iter();
        known.any(|column| column.id == wanted.id && column.kind.is_raw())
    };
    let columns: Vec<&NewColumn> = columns.into_iter().filter(raw).collect();
    if columns.is_empty() {
        return Ok(Vec::new());
    }
    let steps = plan.table.steps.get(..steps).ok_or(RunError::Unknown)?;
    let programs = columns
        .iter()
        .map(|column| Program::of(steps, column.id, &plan.states.found, plan.private))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| RunError::NeedsValues(error.0))?;
    let note = note(plan, &columns, &programs, this_year)?;
    let studied: Vec<ColumnStudy> = match read_note(work, &note)? {
        Some(known) => known,
        None => {
            let studied = look(work, plan, &columns, &programs, this_year)?;
            write_note(work, &note, &studied)?;
            studied
        }
    };
    let ids = columns.iter().map(|column| column.id);
    Ok(ids.zip(studied).collect())
}

/// The name of the result in the working data. It has everything that the result depends on.
fn note(
    plan: &Plan<'_>,
    columns: &[&NewColumn],
    programs: &[Program],
    this_year: u16,
) -> Result<String, RunError> {
    let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
    let mut parts = vec![json(&(names, programs, this_year))?];
    for part in &plan.parts {
        let places: Vec<Vec<Option<usize>>> = programs
            .iter()
            .map(|program| {
                let files = program.files().into_iter();
                files.map(|column| plan.place(part, column)).collect()
            })
            .collect();
        parts.push(json(&(&part.source, part.area.rows, places))?);
    }
    let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    Ok(cache::name("p", &parts))
}

fn json(value: &impl serde::Serialize) -> Result<Vec<u8>, RunError> {
    serde_json::to_vec(value).map_err(|_| RunError::Unknown)
}

fn look(
    work: &Work,
    plan: &Plan<'_>,
    columns: &[&NewColumn],
    programs: &[Program],
    this_year: u16,
) -> Result<Vec<ColumnStudy>, RunError> {
    let mut profiles: Vec<ColumnProfile> = columns
        .iter()
        .map(|_| ColumnProfile::of_table(columns.len()))
        .collect();
    let all: Vec<&Program> = programs.iter().collect();
    for part in &plan.parts {
        column::results(
            work,
            &part.source,
            part.shape,
            part.area.rows,
            &all,
            |column| plan.place(part, column),
            |outcomes, rows| {
                for (profile, outcome) in profiles.iter_mut().zip(outcomes) {
                    let text = outcome.text.as_deref().unwrap_or_default();
                    profile.add_many(text, outcome.stored, rows);
                }
            },
        )?;
    }
    let named: Vec<(&str, &ColumnProfile)> = columns
        .iter()
        .map(|column| column.name.as_str())
        .zip(&profiles)
        .collect();
    let guesses = guess_columns(&named, this_year);
    let studied = profiles.iter().zip(guesses);
    Ok(studied
        .map(|(profile, guess)| ColumnStudy {
            summary: ColumnSummary::of(profile),
            guess,
        })
        .collect())
}

/// Writes what the app proposes for a new column, right after the step that makes it.
///
/// `before` is the guess from before the step changed. What a person decided about the column stays, and it becomes a
/// question when the values say something else now.
///
/// # Errors
///
/// When the recipe does not have the table, or a value cannot be kept.
pub fn propose(
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    table: TableId,
    column: ColumnId,
    before: Option<&ColumnGuess>,
    guess: &ColumnGuess,
) -> Result<(), RunError> {
    if before.is_some_and(|before| before == guess) {
        return Ok(());
    }
    let mut proposed = steps_of(recipe, keep, column, guess)?;
    let mut tables = recipe.tables.iter_mut();
    let table = tables.find(|known| known.id == table);
    let steps = &mut table.ok_or(RunError::Unknown)?.steps;
    let is_type = |action: &Action| matches!(action, Action::SetType { column: known, .. } if *known == column);
    let is_missing = |action: &Action| matches!(action, Action::Missing { column: known, .. } if *known == column);
    let own = steps.iter_mut().find_map(|step| match &step.action {
        Action::SetType {
            column: known, to, ..
        } if *known == column => {
            let is_proposal = before.is_some_and(|before| is_same(to, &before.reading));
            (!is_proposal).then_some((is_same(to, &guess.reading), step))
        }
        _ => None,
    });
    if let Some((is_right, step)) = own {
        step.open |= !is_right;
        proposed.retain(|step| !is_type(&step.action));
    } else {
        steps.retain(|step| !is_type(&step.action));
    }
    // Words that a person wrote stay too.
    if steps.iter().any(|step| is_missing(&step.action)) {
        proposed.retain(|step| !is_missing(&step.action));
    }
    let makes = |new: &&NewColumn| new.id == column;
    let maker = steps
        .iter()
        .position(|step| made_by(&step.action).iter().any(makes));
    let after = maker.ok_or(RunError::Unknown)? + 1;
    let rest = steps.split_off(after);
    // What reads the text of the column goes before its type.
    let raw = rest
        .iter()
        .rposition(|step| reads_text(&step.action, column));
    let type_place = raw.map_or(0, |place| place + 1);
    let (types, words): (Vec<_>, Vec<_>) =
        proposed.into_iter().partition(|step| is_type(&step.action));
    steps.extend(words);
    let mut rest = rest.into_iter();
    steps.extend(rest.by_ref().take(type_place));
    steps.extend(types);
    steps.extend(rest);
    Ok(())
}

/// Takes back the type that the app proposed for a new column, because the column has one without it now. A type that a
/// person chose stays, and shows that it does not work any more.
///
/// # Errors
///
/// When the recipe does not have the table.
pub fn withdraw(
    recipe: &mut Recipe,
    table: TableId,
    column: ColumnId,
    before: &ColumnGuess,
) -> Result<(), RunError> {
    let mut tables = recipe.tables.iter_mut();
    let table = tables.find(|known| known.id == table);
    let steps = &mut table.ok_or(RunError::Unknown)?.steps;
    steps.retain(|step| {
        !matches!(&step.action, Action::SetType { column: known, to, .. }
            if *known == column && is_same(to, &before.reading))
    });
    Ok(())
}

fn reads_text(action: &Action, column: ColumnId) -> bool {
    match action {
        Action::Missing { column: known, .. } | Action::Replace { column: known, .. } => {
            *known == column
        }
        Action::Clean { columns, .. } | Action::Fill { columns } => columns.contains(&column),
        _ => false,
    }
}

/// True when a step gives the type of a reading. The words for yes and no do not count.
fn is_same(to: &TypeChoice, reading: &Reading) -> bool {
    let mut keep = |_| Ok(ValueId(0));
    match (to, type_choice(reading, &mut keep)) {
        (TypeChoice::Boolean { .. }, Ok(TypeChoice::Boolean { .. })) => true,
        (to, Ok(other)) => *to == other,
        (_, Err(_)) => false,
    }
}

/// Gives the type of text to columns that have none, because a step needs to know how their values are written.
///
/// # Errors
///
/// When the recipe does not have the table.
pub fn settle_text(
    recipe: &mut Recipe,
    table: TableId,
    columns: &[ColumnId],
) -> Result<(), RunError> {
    for column in columns {
        let is_type = |table: &Table| {
            let mut steps = table.steps.iter();
            steps.any(|step| matches!(step.action, Action::SetType { column: known, .. } if known == *column))
        };
        let known = recipe.tables.iter().find(|known| known.id == table);
        if !is_type(known.ok_or(RunError::Unknown)?) {
            recipe
                .set_type(table, *column, TypeChoice::Text {}, Misfits::SetAside)
                .map_err(|_| RunError::Unknown)?;
        }
    }
    Ok(())
}

/// Gives columns without any value the type that others have, because a step puts the cells of all of them into one
/// column. It changes nothing when the others have no type, or one that needs its own words.
///
/// # Errors
///
/// When the recipe does not have the table.
pub fn settle_like(
    recipe: &mut Recipe,
    table: TableId,
    empty: &[ColumnId],
    others: &[ColumnId],
) -> Result<(), RunError> {
    let known = recipe.tables.iter().find(|known| known.id == table);
    let known = known.ok_or(RunError::Unknown)?;
    let type_of = |column: &ColumnId| {
        let mut steps = known.steps.iter().filter(|step| !step.off);
        steps.find_map(|step| match &step.action {
            Action::SetType {
                column: own, to, ..
            } if own == column => Some(to.clone()),
            _ => None,
        })
    };
    let mut typed = others.iter().filter(|column| !empty.contains(column));
    let to = typed.find_map(type_of);
    let to = to.filter(|to| !matches!(to, TypeChoice::Boolean { words: Some(_) }));
    let Some(to) = to else { return Ok(()) };
    let free: Vec<ColumnId> = empty
        .iter()
        .copied()
        .filter(|column| type_of(column).is_none())
        .collect();
    for column in free {
        recipe
            .set_type(table, column, to.clone(), Misfits::SetAside)
            .map_err(|_| RunError::Unknown)?;
    }
    Ok(())
}

/// The place of a step in its table, from 0.
#[must_use]
pub fn place_of(table: &Table, step: StepId) -> Option<usize> {
    table.steps.iter().position(|known| known.id == step)
}
