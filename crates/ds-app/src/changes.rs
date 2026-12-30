//! Commands that change the decisions of the open project.

use crate::destination::DestinationKind;
use crate::projects::Nothing;
use crate::server::ServerInput;
use crate::session::{Session, State, lock};
use crate::steps::{kinds_at, works};
use crate::suggestions::refusals;
use crate::table::{Found, PageCell, find, steps_of, table_of};
use crate::view::{
    AreaDoubt, BlanksChoice, ConflictChoice, KeyChoice, Misfits, OthersChoice, PartnerChoice,
    ProjectView, Reading, RowChoice, SuggestionKind, View, WayChoice,
};
use crate::{App, Problem, overview};
use ds_engine::{Work, preview};
use ds_postgres::Purpose;
use ds_recipe::check::{Column, Found as Types, Place, check};
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::place;
use ds_recipe::private::{Pair, Value};
use ds_recipe::program::Program;
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Action, FileFormat, Key, NewColumn, Recipe, Step};
use ds_run::copies::forget_copy;
use ds_run::propose::Keep;
use ds_run::tables::plan_after;
use serde::{Deserialize, Serialize};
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
        /// False when the person still has to answer another question about the column, so its step stays open.
        settles: bool,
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
    /// Columns of a file that a person never wants.
    IgnoreColumns {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// Their headers.
        headers: Vec<String>,
    },
    /// A suggestion that a person does not want. It never comes back.
    Refuse {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// What it proposes.
        suggestion: SuggestionKind,
        /// Its columns. Equal rows have none.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// Moves columns to a table of their own, with one row for each value of the key.
    Split {
        /// The table that has the columns.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The name of the new table.
        name: String,
        /// The columns that name each row of the new table. They stay in the first table too.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        key: Vec<ColumnId>,
        /// The columns that move.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// What happens with rows that say something else than the table that a step makes.
    SetConflicts {
        /// The table of the step.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// The choice.
        choice: ConflictChoice,
    },
    /// What a run makes: a database, a workbook or other files.
    SetDestination {
        /// The kind.
        kind: DestinationKind,
    },
    /// What a run does with a database that is already there.
    SetWay {
        /// The way.
        way: WayChoice,
    },
    /// What a table or one of its columns means, in the words of the person.
    SetMeaning {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The column, or `None` for the table.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        column: Option<ColumnId>,
        /// The text. An empty one removes it.
        text: String,
    },
    /// What happens with rows that have other values in the database.
    SetOthers {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The choice.
        choice: OthersChoice,
    },
    /// What happens with a value of the database when the cell of the file is empty.
    SetBlanks {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The choice.
        choice: BlanksChoice,
    },
    /// Says that the values of some columns are the key of rows in another table.
    Relate {
        /// The table with the columns.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The columns, in the order of the key.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// The other table.
        #[cfg_attr(test, ts(as = "String"))]
        to: TableId,
        /// The columns there that name each row. They become the key of the other table.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        key: Vec<ColumnId>,
    },
    /// Takes a relation away.
    Unrelate {
        /// The relation.
        #[cfg_attr(test, ts(as = "String"))]
        relation: RelationId,
    },
    /// What happens with rows that refer to nothing.
    SetWithoutPartner {
        /// The relation.
        #[cfg_attr(test, ts(as = "String"))]
        relation: RelationId,
        /// The choice.
        choice: PartnerChoice,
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
    /// Moves a step to another place.
    MoveStep {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// Its new place, from 0.
        to: usize,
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
    /// The text that the cell had when the person opened it.
    pub from: String,
    /// How it was stored.
    #[cfg_attr(test, ts(type = "string"))]
    pub stored: Stored,
    /// The new text, or nothing for no value.
    pub to: Option<String>,
}

/// A cell that a person opens to change it.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CellInput {
    /// The revision that the person sees.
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
}

/// The complete cell that a person changes.
#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct OpenedCell {
    /// The text to change, in the form of the column.
    pub text: String,
    /// The text that the steps have there. A repair sends it back, so it never changes another value.
    pub from: String,
    /// How the file stored it.
    #[cfg_attr(test, ts(type = "string"))]
    pub stored: Stored,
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

/// Where the tables of a source are now, when they are on a server.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PlaceServerInput {
    /// The source.
    #[cfg_attr(test, ts(as = "String"))]
    pub source: SourceId,
    /// The server.
    pub server: ServerInput,
}

/// Remembers where a source is, and reads it again.
fn put(session: &Session, id: SourceId, place: place::Place) -> Result<ProjectView, Problem> {
    let mut state = session.state();
    let sources = &state.snapshot.recipe.sources;
    let source = sources.iter().find(|source| source.id == id);
    let source = source.ok_or(Problem::NotThere)?;
    if place.server().is_some() && source.format != (FileFormat::Database {}) {
        return Err(Problem::Request);
    }
    let areas: Vec<AreaId> = source.areas.iter().map(|area| area.id).collect();
    state.project.change_private(|private| {
        private.places.insert(id, place);
        private.contents.remove(&id);
    })?;
    let known = Arc::make_mut(&mut state.areas);
    known.files.retain(|id, _| !areas.contains(id));
    known.finished.clear();
    known.borders.clear();
    state.studies.retain(|id, _| !areas.contains(id));
    state.suggestions.clear();
    state.decided();
    session.shared.wake(&state);
    Ok(overview::project(&state))
}

/// The steps of a table with an open question.
fn open_steps(recipe: &Recipe, table: TableId) -> Vec<StepId> {
    let table = recipe.tables.iter().find(|known| known.id == table);
    let steps = table.into_iter().flat_map(|table| &table.steps);
    steps.filter(|step| step.open).map(|step| step.id).collect()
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
            settles,
        } => {
            let to = to.choice(keep)?;
            let before = open_steps(recipe, recipe.home(table, column));
            let id = recipe.set_type(table, column, to, misfits.into())?;
            if !settles && before.contains(&id) {
                let mut steps = recipe.tables.iter_mut().flat_map(|table| &mut table.steps);
                steps
                    .find(|step| step.id == id)
                    .ok_or(Problem::NotThere)?
                    .open = true;
            }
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
        Change::IgnoreColumns { area, headers } => recipe.ignore(area, headers)?,
        Change::Refuse {
            table,
            suggestion,
            columns,
        } => recipe.refuse(table, &refusals(suggestion, &columns))?,
        Change::Split {
            table,
            name,
            key,
            columns,
        } => {
            let mut names = Names::default();
            recipe
                .tables
                .iter()
                .for_each(|known| names.take(&known.name));
            recipe.split(table, names.make(&name), key, columns)?;
        }
        Change::SetConflicts {
            table,
            step,
            choice,
        } => recipe.set_conflicts(table, step, choice.into())?,
        Change::SetDestination { kind } => recipe.set_destination(kind.into()),
        Change::SetWay { way } => recipe.set_way(way.into())?,
        Change::SetMeaning {
            table,
            column,
            text,
        } => recipe.set_note(table, column, &text)?,
        Change::SetOthers { table, choice } => recipe.set_others(table, choice.into())?,
        Change::SetBlanks { table, choice } => recipe.set_blanks(table, choice.into())?,
        Change::Relate {
            table,
            columns,
            to,
            key,
        } => {
            let other = recipe.tables.iter().find(|known| known.id == to);
            let key = Key::Columns { columns: key };
            if other.ok_or(Problem::NotThere)?.key.as_ref() != Some(&key) {
                recipe.set_key(to, Some(key))?;
            }
            let checked = check(recipe).map_err(|_| Problem::DoesNotFit)?;
            let relation = recipe.relate_as_text(&checked, table, columns, to)?;
            works(recipe, Place::Relation(relation))?;
        }
        Change::Unrelate { relation } => recipe.unrelate(relation)?,
        Change::SetWithoutPartner { relation, choice } => {
            recipe.set_without_partner(relation, choice.into())?;
            works(recipe, Place::Relation(relation))?;
        }
        Change::SetOff { table, step, off } => recipe.set_off(table, step, off)?,
        Change::RemoveStep { table, step } => {
            recipe.remove_step(table, step)?;
        }
        Change::MoveStep { table, step, to } => {
            recipe.move_step(table, step, to)?;
            works(recipe, Place::Step(step))?;
        }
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
/// the recipe puts it. For a column that moved to a table of its own, they are the steps of the table that it left.
fn around_repairs(
    state: &State,
    table: TableId,
    column: ColumnId,
) -> Result<(usize, Vec<Step>), Problem> {
    let mut trial = Recipe::clone(&state.snapshot.recipe);
    let step = trial.replace(table, column, ValueId(0))?;
    let home = trial.home(table, column);
    let mut tables = trial.tables.into_iter();
    let table = tables.find(|known| known.id == home);
    let mut steps = table.ok_or(Problem::NotThere)?.steps;
    let place = steps.iter().position(|known| known.id == step);
    let place = place.ok_or(Problem::NotThere)?;
    let after = steps.split_off(place + 1);
    Ok((place, after))
}

/// The types that the steps before a column bring from other columns.
fn types_of(state: &State, table: TableId, column: ColumnId) -> Result<&Types, Problem> {
    let home = state.snapshot.recipe.home(table, column);
    let states = state.snapshot.checked.tables.get(&home);
    states.map(|states| &states.found).ok_or(Problem::NotThere)
}

/// What a text becomes when it replaces a cell. The steps after the repairs read it like a text of the file.
fn try_text(state: &State, input: &TryTextInput) -> Result<PageCell, Problem> {
    let (_, after) = around_repairs(state, input.table, input.column)?;
    let program = Program::of(
        &after,
        input.column,
        types_of(state, input.table, input.column)?,
        &state.snapshot.private,
    )
    .map_err(|_| Problem::NeedsValues)?;
    let outcome = program.run_one(&input.text, Stored::Text);
    Ok(PageCell {
        text: outcome.text.map(Into::into),
        state: Some(outcome.state.into()),
        before: None,
    })
}

/// The repairs of a column that are there.
fn repairs(state: &State, table: TableId, column: ColumnId) -> Result<Vec<Pair>, Problem> {
    let (place, _) = around_repairs(state, table, column)?;
    let now = table_of(state, state.snapshot.recipe.home(table, column))?;
    match now.steps.get(place).map(|step| &step.action) {
        Some(Action::Replace {
            column: known,
            pairs,
        }) if *known == column => match state.snapshot.private.values.get(pairs) {
            Some(Value::Pairs(pairs)) => Ok(pairs.clone()),
            _ => Err(Problem::NeedsValues),
        },
        _ => Ok(Vec::new()),
    }
}

/// Reads the cell that a repair changes: its text at the place of the repairs, and how it was stored.
fn opened(
    state: &mut State,
    desk: &Work,
    (table, view, row): (TableId, View, u64),
    column: ColumnId,
) -> Result<(String, Stored), Problem> {
    let steps = steps_of(table_of(state, table)?, view)?;
    let Found::Rows(listed, true) = find(state, table, view)? else {
        return Err(Problem::Stale);
    };
    // One row of the other table stands for many rows of the file. They are repaired where they are.
    if state.snapshot.recipe.home(table, column) != table {
        return Err(Problem::MadeByStep);
    }
    let (place, _) = around_repairs(state, table, column)?;
    let snapshot = state.snapshot.clone();
    let (plan, before) = plan_after(snapshot.decisions(), &state.areas, table, steps)?;
    if !listed.fits(&plan) || row >= listed.order.rows {
        return Err(Problem::Stale);
    }
    // A row of the view can be made from many others, and then it does not say which one to repair. A value that a step
    // read already is repaired in the column that it comes from.
    let of_repairs = snapshot.checked.stage_after(table, place).0;
    let kinds = kinds_at(&snapshot.recipe, table, Some(place))?;
    let is_raw = |known: &Column| known.id == column && known.kind.is_raw();
    if of_repairs != snapshot.checked.stage_after(table, steps).0 || !kinds.iter().any(is_raw) {
        return Err(Problem::MadeByStep);
    }
    let own = place.saturating_sub(before);
    let (from, stored) = preview::cell(desk, &plan, &listed.order, own, row, column)?;
    let from = from.unwrap_or_default();
    // An empty cell has no kind.
    let stored = if from.is_empty() {
        Stored::Text
    } else {
        stored
    };
    Ok((from, stored))
}

fn open_cell(session: &Session, input: &CellInput) -> Result<OpenedCell, Problem> {
    let desk = lock(&session.desk);
    let mut state = session.state();
    state.is_current(input.revision)?;
    let place = (input.table, input.view, input.row);
    let (from, stored) = opened(&mut state, &desk, place, input.column)?;
    let (_, after) = around_repairs(&state, input.table, input.column)?;
    let program = Program::of(
        &after,
        input.column,
        types_of(&state, input.table, input.column)?,
        &state.snapshot.private,
    )
    .map_err(|_| Problem::NeedsValues)?;
    Ok(OpenedCell {
        text: program.write(&from, stored).into_owned(),
        from,
        stored,
    })
}

fn repair(session: &Session, input: &RepairInput) -> Result<(), Problem> {
    let desk = lock(&session.desk);
    let mut state = session.state();
    state.is_current(input.revision)?;
    let place = (input.table, input.view, input.row);
    let (from, stored) = opened(&mut state, &desk, place, input.column)?;
    if (&from, stored) != (&input.from, input.stored) {
        return Err(Problem::Stale);
    }
    let mut pairs = repairs(&state, input.table, input.column)?;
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

    pub(crate) fn cell(&self, input: CellInput) -> Result<OpenedCell, Problem> {
        self.with(|session| open_cell(session, &input))
    }

    pub(crate) fn repair(&self, input: RepairInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            repair(session, &input)?;
            session.shared.wake(&session.state());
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
                session.shared.wake(&state);
            }
            Ok(overview::project(&state))
        })
    }

    /// Says where a file is now. It is read again.
    pub(crate) fn place_source(&self, input: PlaceInput) -> Result<ProjectView, Problem> {
        self.with(|session| put(session, input.source, input.path.into()))
    }

    /// Says which server has the tables of a source now. They are read again.
    pub(crate) fn place_server(&self, input: PlaceServerInput) -> Result<ProjectView, Problem> {
        self.connected(input.server, Purpose::Source, |session, server| {
            let folder = session.state().project.working();
            forget_copy(&folder, &server).map_err(|_| Problem::Storage)?;
            put(session, input.source, server.into())
        })
    }
}
