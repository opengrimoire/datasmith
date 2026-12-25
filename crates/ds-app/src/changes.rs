//! Commands that change the decisions of the open project.

use crate::projects::Nothing;
use crate::session::{Session, State, lock};
use crate::table::{Found, PageCell, find, steps_of, table_of};
use crate::view::{AreaDoubt, KeyChoice, Misfits, ProjectView, Reading, RowChoice, View};
use crate::{App, Problem, overview};
use ds_engine::preview;
use ds_recipe::cells::Program;
use ds_recipe::check::check;
use ds_recipe::ids::{AreaId, ColumnId, SourceId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::{Pair, Value};
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Action, Key, NewColumn, Recipe, Step};
use ds_run::propose::Keep;
use ds_run::tables::plan;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;

/// A decision of a person.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ChangeInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The decision.
    pub change: Change,
}

/// What a person decides.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Change {
    /// The name of the project.
    RenameProject {
        /// The new name.
        name: String,
    },
    /// The name of a table.
    RenameTable {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The new name.
        name: String,
    },
    /// The name of a column.
    RenameColumn {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The new name.
        name: String,
    },
    /// The type of a column.
    SetType {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The type.
        to: Reading,
        /// What happens with values that do not fit.
        misfits: Misfits,
    },
    /// The words that mean that there is no value. Without words, every text is a value.
    SetMissing {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The words.
        words: Vec<String>,
    },
    /// The guess of a step is right.
    Accept {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// The answer to a question about how a file is read.
    AnswerArea {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The question.
        doubt: AreaDoubt,
        /// What happens with the rows.
        choice: RowChoice,
    },
    /// Lets a step rest, or uses it again.
    SetOff {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// True to let it rest.
        off: bool,
    },
    /// Removes a step.
    RemoveStep {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// What names each row of a table.
    SetKey {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The key.
        key: KeyChoice,
    },
}

/// Another text for a cell. All equal cells of the column change with it, also in the next files.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct RepairInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The rows that the person looks at.
    pub view: View,
    /// The place of the row in them, from 0.
    pub row: u64,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// The new text, or nothing for no value.
    pub to: Option<String>,
}

/// A text that a person writes for a cell.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TryTextInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// The text.
    pub text: String,
}

/// A new place for a file.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PlaceInput {
    /// The file.
    #[cfg_attr(test, ts(as = "String"))]
    pub source: SourceId,
    /// Its place.
    pub path: PathBuf,
}

fn apply(change: Change, recipe: &mut Recipe, keep: &mut Keep<'_>) -> Result<(), Problem> {
    match change {
        Change::RenameProject { name } => name.trim().clone_into(&mut recipe.name),
        Change::RenameTable { table, name } => {
            let mut names = Names::default();
            let others = recipe.tables.iter().filter(|known| known.id != table);
            others.for_each(|other| names.take(&other.name));
            let mut tables = recipe.tables.iter_mut();
            let table = tables.find(|known| known.id == table);
            table.ok_or(Problem::NotThere)?.name = names.make(&name);
        }
        Change::RenameColumn {
            table,
            column,
            name,
        } => {
            let name = Names::default().make(&name);
            recipe.rename(table, column, name)?;
        }
        Change::SetType {
            table,
            column,
            to,
            misfits,
        } => {
            let to = to.choice(keep)?;
            recipe.set_type(table, column, to, misfits.into())?;
        }
        Change::SetMissing {
            table,
            column,
            words,
        } => {
            let words = if words.is_empty() {
                None
            } else {
                Some(keep(Value::Texts(words))?)
            };
            recipe.set_missing(table, column, words)?;
        }
        Change::Accept { table, step } => recipe.accept(table, step)?,
        Change::AnswerArea {
            area,
            doubt,
            choice,
        } => recipe.answer_area(area, doubt.into(), choice.into())?,
        Change::SetOff { table, step, off } => recipe.set_off(table, step, off)?,
        Change::RemoveStep { table, step } => recipe.remove_step(table, step)?,
        Change::SetKey { table, key } => set_key(recipe, table, key)?,
    }
    Ok(())
}

/// Decides what names each row of a table. The column of a number keeps its id when only its name changes.
pub(crate) fn set_key(recipe: &mut Recipe, table: TableId, key: KeyChoice) -> Result<(), Problem> {
    let key = match key {
        KeyChoice::Columns { columns } => Key::Columns { columns },
        KeyChoice::Generated { name } => {
            let mut tables = recipe.tables.iter();
            let known = tables.find(|known| known.id == table);
            let id = match known.ok_or(Problem::NotThere)?.key.as_ref() {
                Some(Key::Generated { column }) => column.id,
                _ => ColumnId(recipe.take_id()),
            };
            let states = check(recipe).map_err(|_| Problem::DoesNotFit)?;
            let mut names = Names::default();
            let columns = states.tables.get(&table).map(|states| &states.last);
            for column in columns
                .into_iter()
                .flatten()
                .filter(|column| column.id != id)
            {
                names.take(&column.name);
            }
            Key::Generated {
                column: NewColumn {
                    id,
                    name: names.make(&name),
                },
            }
        }
    };
    recipe.set_key(table, Some(key))?;
    Ok(())
}

/// The place of the repairs of a column in the steps, and the steps after it. A new step goes to the same place where
/// the recipe puts it.
fn around_repairs(
    state: &State,
    table: TableId,
    column: ColumnId,
) -> Result<(usize, Vec<Step>), Problem> {
    let mut trial = Recipe::clone(&state.snapshot.recipe);
    let step = trial.replace(table, column, ValueId(0))?;
    let mut tables = trial.tables.into_iter();
    let table = tables.find(|known| known.id == table);
    let mut steps = table.ok_or(Problem::NotThere)?.steps;
    let place = steps.iter().position(|known| known.id == step);
    let place = place.ok_or(Problem::NotThere)?;
    let after = steps.split_off(place + 1);
    Ok((place, after))
}

/// What a text becomes when it replaces a cell. The steps after the repairs read it like a text of the file.
fn try_text(state: &State, input: &TryTextInput) -> Result<PageCell, Problem> {
    let (_, after) = around_repairs(state, input.table, input.column)?;
    let program = Program::of(&after, input.column, &state.snapshot.private)
        .map_err(|_| Problem::NeedsValues)?;
    let outcome = program.run(&input.text, Stored::Text);
    Ok(PageCell {
        text: outcome.text.map(Into::into),
        state: outcome.state.into(),
    })
}

/// The place of the repairs of a column in the steps, with the repairs that are there.
fn repairs(state: &State, input: &RepairInput) -> Result<(usize, Vec<Pair>), Problem> {
    let (place, _) = around_repairs(state, input.table, input.column)?;
    let now = table_of(state, input.table)?;
    let known = match now.steps.get(place).map(|step| &step.action) {
        Some(Action::Replace { column, pairs }) if *column == input.column => {
            match state.snapshot.private.values.get(pairs) {
                Some(Value::Pairs(pairs)) => pairs.clone(),
                _ => return Err(Problem::NeedsValues),
            }
        }
        _ => Vec::new(),
    };
    Ok((place, known))
}

fn repair(session: &Session, input: &RepairInput) -> Result<(), Problem> {
    let desk = lock(&session.desk);
    let mut state = session.state();
    state.is_current(input.revision)?;
    steps_of(table_of(&state, input.table)?, input.view)?;
    let Found::Rows(listed, true) = find(&mut state, input.table, input.view)? else {
        return Err(Problem::Stale);
    };
    let (place, mut pairs) = repairs(&state, input)?;
    let snapshot = state.snapshot.clone();
    let plan = plan(
        &snapshot.recipe,
        &snapshot.checked,
        &snapshot.private,
        &state.areas,
        input.table,
    )?;
    if !listed.fits(&plan) || input.row >= listed.order.rows {
        return Err(Problem::Stale);
    }
    let (from, stored) =
        preview::cell(&desk, &plan, &listed.order, place, input.row, input.column)?;
    let from = from.unwrap_or_default();
    // An empty cell has no kind.
    let stored = if from.is_empty() {
        Stored::Text
    } else {
        stored
    };
    pairs.retain(|pair| (&pair.from, pair.stored) != (&from, stored));
    pairs.push(Pair {
        from,
        stored,
        to: input.to.clone(),
    });
    state.change(|recipe, keep| {
        let pairs = keep(Value::Pairs(pairs))?;
        recipe.replace(input.table, input.column, pairs)?;
        Ok(())
    })
}

impl App {
    pub(crate) fn change(&self, input: ChangeInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            session.change(input.revision, |recipe, keep| {
                apply(input.change, recipe, keep)
            })?;
            Ok(overview::project(&session.state()))
        })
    }

    pub(crate) fn repair(&self, input: RepairInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            repair(session, &input)?;
            session.shared.wake.notify_all();
            Ok(overview::project(&session.state()))
        })
    }

    pub(crate) fn try_text(&self, input: TryTextInput) -> Result<PageCell, Problem> {
        self.with(|session| try_text(&session.state(), &input))
    }

    pub(crate) fn undo(&self, _: Nothing) -> Result<ProjectView, Problem> {
        self.go(|state| Ok(state.project.undo()?))
    }

    pub(crate) fn redo(&self, _: Nothing) -> Result<ProjectView, Problem> {
        self.go(|state| Ok(state.project.redo()?))
    }

    fn go(
        &self,
        step: impl FnOnce(&mut State) -> Result<bool, Problem>,
    ) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            if step(&mut state)? {
                state.decided();
                session.shared.wake.notify_all();
            }
            Ok(overview::project(&state))
        })
    }

    /// Says where a file is now. It is read again.
    pub(crate) fn place_source(&self, input: PlaceInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let sources = &state.snapshot.recipe.sources;
            let source = sources.iter().find(|source| source.id == input.source);
            let source = source.ok_or(Problem::NotThere)?;
            let areas: Vec<AreaId> = source.areas.iter().map(|area| area.id).collect();
            state.project.change_private(|private| {
                private.places.insert(input.source, input.path);
                private.shapes.retain(|id, _| !areas.contains(id));
            })?;
            Arc::make_mut(&mut state.areas).retain(|id, _| !areas.contains(id));
            state.studies.retain(|id, _| !areas.contains(id));
            state.decided();
            session.shared.wake.notify_all();
            Ok(overview::project(&state))
        })
    }
}
