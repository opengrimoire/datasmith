//! Steps that a person adds or changes. A step is tried first: the screen shows what it does, and only then it becomes
//! a decision. The trial and the decision use the same function, so they give the same recipe.

use crate::rules::RuleInput;
use crate::session::{Listed, State, Subject};
use crate::table::table_of;
use crate::view::{
    Case, Count, Language, Misfits, ProjectView, Reading, Separator, Side, StepAction, Summary,
    columns_of,
};
use crate::{App, Problem, formula, overview};
use ds_engine::lookup::Alone;
use ds_engine::rows::Rows;
use ds_recipe::cells::value_of;
use ds_recipe::check::{Checked, Column, Fault, Place, Reason, check, check_with, made_by};
use ds_recipe::formula::Formula;
use ds_recipe::formula::write::write as write_formula;
use ds_recipe::ids::{ColumnId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::{Pair, Private, Value};
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{
    self, Action, Clean, Condition, Figure, Match, NewColumn, NoValue, Recipe, Step, Table, Taken,
};
use ds_run::made::{self, new_columns, place_of};
use ds_run::prepare::Snapshot;
use ds_run::propose::{ColumnStudy, Keep};
use ds_run::tables::{self, Areas};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A step as a person writes it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum StepInput {
    /// Takes columns away.
    Remove {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// Changes how text is written.
    Clean {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// Extra spaces go away.
        spaces: bool,
        /// Accents go away.
        accents: bool,
        /// The case of the letters.
        case: Option<Case>,
    },
    /// The same column a second time.
    Copy {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The name of the new column.
        name: String,
    },
    /// Columns that become one text in a new column.
    Join {
        /// The columns, in the order of the text.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// What stands between them.
        between: Separator,
        /// The name of the new column.
        name: String,
    },
    /// A new column that a formula calculates.
    Formula {
        /// The formula, with the words of the language and the names of the columns before the step.
        text: String,
        /// The language of its words.
        language: Language,
        /// The name of the new column.
        name: String,
    },
    /// Parts of a text that become new columns.
    Cut {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// What stands between the parts.
        at: Separator,
        /// Where the count of the parts starts.
        from: Side,
        /// The names of the new columns.
        names: Vec<String>,
    },
    /// Empty cells take the value from above.
    Fill {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// Complete values change.
    Replace {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The old and the new values.
        pairs: Vec<PairInput>,
    },
    /// Rows stay or go because of their values.
    Filter {
        /// True when the rows that fit stay, and false when they go.
        keep: bool,
        /// True when one of the conditions is enough.
        any: bool,
        /// The conditions.
        conditions: Vec<ConditionInput>,
    },
    /// One of the rows that say the same stays.
    Duplicates {
        /// True when every column must be the same.
        all: bool,
        /// The columns that must be the same, when not all of them count.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// The row that stays.
        keep: Kept,
    },
    /// Columns that come from the row of another table that says the same.
    Lookup {
        /// The other table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The columns that must say the same.
        pairs: Vec<MatchInput>,
        /// The columns that come.
        take: Vec<TakenInput>,
    },
    /// One row for each of some columns.
    #[serde(rename_all = "camelCase")]
    Unpivot {
        /// The columns that become rows.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// The name of the new column with their names.
        label: String,
        /// The name of the new column with their values.
        value: String,
        /// True when a cell without a value becomes no row.
        leave_out: bool,
    },
    /// One row for all the rows that say the same.
    Group {
        /// The columns that must say the same.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// What the new row says about them.
        figures: Vec<FigureInput>,
    },
    /// One column for each value of a column.
    Pivot {
        /// The columns that must say the same in a new row.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// The column with the values that become columns.
        #[cfg_attr(test, ts(as = "String"))]
        label: ColumnId,
        /// The column with the cells of the new columns.
        #[cfg_attr(test, ts(as = "String"))]
        value: ColumnId,
        /// The new columns.
        to: Vec<LabelInput>,
        /// What a new cell says when more than one row has a value for it. Without this, such rows are a question.
        several: Option<Summary>,
    },
    /// Something must be true.
    Rule {
        /// What.
        rule: RuleInput,
        /// What happens when it is not.
        otherwise: Misfits,
    },
}

/// A value of a column that becomes a column.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct LabelInput {
    /// The value, as the program writes it.
    pub text: String,
    /// The name of the new column.
    pub name: String,
}

/// What a new row says about the rows of its group.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FigureInput {
    /// What it says.
    pub what: Summary,
    /// The column that it speaks about. Only a number of rows has none.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub column: Option<ColumnId>,
    /// The name of the new column.
    pub name: String,
}

/// A column of the table and the one of the other table that says the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MatchInput {
    /// The column of the table.
    #[cfg_attr(test, ts(as = "String"))]
    pub own: ColumnId,
    /// The column of the other table.
    #[cfg_attr(test, ts(as = "String"))]
    pub other: ColumnId,
}

/// A column that comes from another table.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TakenInput {
    /// The column there.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// Its name here.
    pub name: String,
}

/// The row that stays when more than one says the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Kept {
    /// The first one, in the order of the files.
    First {},
    /// The last one.
    Last {},
    /// The one with the largest value.
    Largest {
        /// The column of the value.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// The one with the smallest value.
    Smallest {
        /// The column of the value.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
}

impl From<recipe::Kept> for Kept {
    fn from(keep: recipe::Kept) -> Self {
        match keep {
            recipe::Kept::First {} => Self::First {},
            recipe::Kept::Last {} => Self::Last {},
            recipe::Kept::Largest { column } => Self::Largest { column },
            recipe::Kept::Smallest { column } => Self::Smallest { column },
        }
    }
}

impl From<Kept> for recipe::Kept {
    fn from(keep: Kept) -> Self {
        match keep {
            Kept::First {} => Self::First {},
            Kept::Last {} => Self::Last {},
            Kept::Largest { column } => Self::Largest { column },
            Kept::Smallest { column } => Self::Smallest { column },
        }
    }
}

/// A condition about one column. Numbers have a point for the decimals and no other marks, and days start with the
/// year.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ConditionInput {
    /// The cell has no value of its type.
    Empty {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// The cell has a value.
    NotEmpty {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// The value is one of these.
    OneOf {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The values.
        values: Vec<String>,
    },
    /// The value is none of these. An empty cell is none of them either.
    NotOneOf {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The values.
        values: Vec<String>,
    },
    /// The text has this part, without looking at case and accents.
    Contains {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The part.
        text: String,
    },
    /// The value is this one or more.
    AtLeast {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The limit.
        limit: String,
    },
    /// The value is this one or less.
    AtMost {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The limit.
        limit: String,
    },
}

impl ConditionInput {
    /// The condition for the recipe. Its values stay in the private part.
    fn write(&self, kinds: &[Column], keep: &mut Keep<'_>) -> Result<Condition, Problem> {
        let value = |column: &ColumnId, text: &str| {
            let kind = kinds.iter().find(|kind| kind.id == *column);
            let kind = kind.ok_or(Problem::NotThere)?.kind;
            let value = value_of(kind, text).filter(|value| !value.is_empty());
            value.ok_or(Problem::BadValue)
        };
        let mut list = |column: &ColumnId, values: &[String]| {
            if values.is_empty() || values.len() > MOST_VALUES {
                return Err(Problem::BadValue);
            }
            let values = values.iter().map(|text| value(column, text));
            Ok(keep(Value::Texts(values.collect::<Result<_, _>>()?))?)
        };
        Ok(match self {
            Self::Empty { column } => Condition::Empty { column: *column },
            Self::NotEmpty { column } => Condition::NotEmpty { column: *column },
            Self::OneOf { column, values } => Condition::OneOf {
                column: *column,
                values: list(column, values)?,
            },
            Self::NotOneOf { column, values } => Condition::NotOneOf {
                column: *column,
                values: list(column, values)?,
            },
            Self::Contains { column, text } => {
                let part = Value::Text(text.clone());
                if !part.can_be_searched() {
                    return Err(Problem::BadValue);
                }
                Condition::Contains {
                    column: *column,
                    text: keep(part)?,
                }
            }
            Self::AtLeast { column, limit } => Condition::AtLeast {
                column: *column,
                limit: keep(Value::Text(value(column, limit)?))?,
            },
            Self::AtMost { column, limit } => Condition::AtMost {
                column: *column,
                limit: keep(Value::Text(value(column, limit)?))?,
            },
        })
    }

    /// A condition as a person writes it. The form has one list of them, so it cannot show a list inside of a list.
    fn read(condition: &Condition, private: &Private) -> Result<Self, Problem> {
        let texts = |id| match private.values.get(id) {
            Some(Value::Texts(texts)) => Ok(texts.clone()),
            _ => Err(Problem::NeedsValues),
        };
        let text = |id| match private.values.get(id) {
            Some(Value::Text(text)) => Ok(text.clone()),
            _ => Err(Problem::NeedsValues),
        };
        Ok(match condition {
            Condition::All { .. } | Condition::Any { .. } => return Err(Problem::Request),
            Condition::Empty { column } => Self::Empty { column: *column },
            Condition::NotEmpty { column } => Self::NotEmpty { column: *column },
            Condition::OneOf { column, values } => Self::OneOf {
                column: *column,
                values: texts(values)?,
            },
            Condition::NotOneOf { column, values } => Self::NotOneOf {
                column: *column,
                values: texts(values)?,
            },
            Condition::Contains { column, text: part } => Self::Contains {
                column: *column,
                text: text(part)?,
            },
            Condition::AtLeast { column, limit } => Self::AtLeast {
                column: *column,
                limit: text(limit)?,
            },
            Condition::AtMost { column, limit } => Self::AtMost {
                column: *column,
                limit: text(limit)?,
            },
        })
    }
}

/// The conditions of a filter as a person writes them, and if one of them is enough.
pub(crate) fn conditions_of(
    condition: &Condition,
    private: &Private,
) -> Result<(bool, Vec<ConditionInput>), Problem> {
    let (any, parts) = match condition {
        Condition::All { of } => (false, of.as_slice()),
        Condition::Any { of } => (true, of.as_slice()),
        one => (false, std::slice::from_ref(one)),
    };
    let parts = parts.iter().map(|part| ConditionInput::read(part, private));
    Ok((any, parts.collect::<Result<_, _>>()?))
}

/// A value that changes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PairInput {
    /// The complete old value.
    pub from: String,
    /// How the file stored it, or nothing for every way.
    #[cfg_attr(test, ts(type = "string | null"))]
    pub stored: Option<Stored>,
    /// The new value, or nothing to leave the cell empty.
    pub to: Option<String>,
}

/// A step that a person wants to see before it is a decision.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TryStepInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The step that changes, or nothing for a new one.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub step: Option<StepId>,
    /// What it does.
    pub to: StepInput,
}

/// Most values in the list of one condition.
pub(crate) const MOST_VALUES: usize = 1000;

/// A step that a person opens to change it.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct OpenStepInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The step.
    #[cfg_attr(test, ts(as = "String"))]
    pub step: StepId,
    /// The language for the words of a formula.
    pub language: Language,
}

/// The number of a trial.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TrialNumber {
    /// The number.
    pub number: u64,
}

/// The step that a person tries.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TrialView {
    /// It names the trial, so an answer is never about another one.
    pub number: u64,
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The step that changes, or nothing for a new one.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub step: Option<StepId>,
    /// What it does.
    pub action: StepAction,
    /// The new columns, when their values are known.
    pub made: Vec<MadeColumn>,
    /// The cells that change in each column, when they are counted.
    pub changed: Option<Vec<ChangedColumn>>,
    /// The rows that the step takes, when they are counted.
    pub gone: Option<GoneRows>,
    /// The rows that get nothing from the other table, when they are counted.
    pub alone: Option<AloneRows>,
    /// Where the rows of the table would end, when they are counted.
    pub count: Option<Count>,
    /// Other steps that would not work any more.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub breaks: Vec<StepId>,
    /// True when it can become a decision.
    pub ready: bool,
    /// Why it cannot be shown.
    pub problem: Option<Problem>,
}

/// A column that a tried step makes.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MadeColumn {
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: ColumnId,
    /// Its name.
    pub name: String,
    /// The type that the app proposes.
    pub to: Reading,
    /// True when the app is not sure and will ask.
    pub open: bool,
}

/// The cells of a column that a tried step changes.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ChangedColumn {
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// How many.
    pub cells: u64,
}

/// Rows that a tried step takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GoneRows {
    /// Rows that it removes.
    pub removed: u64,
    /// Rows that would wait for a person.
    pub set_aside: u64,
}

/// Rows that get nothing from the other table of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AloneRows {
    /// Rows without a value to look for.
    pub without_value: u64,
    /// Rows with a value that the other table does not have.
    pub without_partner: u64,
}

impl From<&Alone> for AloneRows {
    fn from(alone: &Alone) -> Self {
        Self {
            without_value: alone.without_value,
            without_partner: alone.without_partner,
        }
    }
}

impl GoneRows {
    pub(crate) fn of(rows: &Rows, step: StepId) -> Self {
        let mut gone = Self::default();
        let own = rows.reasons.iter();
        for (reason, rows) in own.filter(|(reason, _)| reason.step() == Some(step)) {
            if reason.waits() {
                gone.set_aside += rows;
            } else {
                gone.removed += rows;
            }
        }
        gone
    }
}

/// What the values of new columns show.
#[derive(Clone, Default)]
pub(crate) struct MadeStudies {
    /// Before the step changed.
    pub(crate) before: Vec<(ColumnId, ColumnStudy)>,
    /// With the step.
    pub(crate) now: Vec<(ColumnId, ColumnStudy)>,
}

/// A step that a person tries, with what is known about it. It is never written to the disk.
pub(crate) struct Trial {
    pub(crate) number: u64,
    pub(crate) input: Arc<TryStepInput>,
    /// The tried step in its recipe.
    pub(crate) step: StepId,
    /// The decisions as they would be.
    pub(crate) snapshot: Snapshot,
    /// True when the worker has to start with it.
    pub(crate) waits: bool,
    /// The tables that its rows are read from, when they are not the ones of the present decisions.
    pub(crate) areas: Option<Arc<Areas>>,
    /// The rows that reach the step, or the ones that it gives when they are others.
    pub(crate) rows: Option<Listed>,
    /// True while the rows are only the first ones that the step gives.
    pub(crate) has_more: bool,
    pub(crate) studies: Option<MadeStudies>,
    pub(crate) count: Option<tables::Count>,
    /// The cells that change.
    pub(crate) changed: Option<Vec<(ColumnId, u64)>>,
    /// What takes each row, for a step that takes some.
    pub(crate) fates: Option<Arc<Rows>>,
    /// The rows that get nothing from the other table.
    pub(crate) alone: Option<AloneRows>,
    /// The rows that the step changes, takes or leaves without a partner.
    pub(crate) touched: Option<Listed>,
    /// The columns that had no value in any file when the trial started.
    pub(crate) empty: Vec<ColumnId>,
    pub(crate) problem: Option<Problem>,
}

impl Trial {
    /// True when nothing more will be known about the rows. Until then a page of them can lack what the step does.
    pub(crate) fn knows_rows(&self) -> bool {
        if self.has_more && self.problem.is_none() {
            return false;
        }
        let takes = self
            .tried()
            .is_some_and(|(_, step)| takes_rows(&step.action));
        !takes || self.fates.is_some() || self.problem.is_some()
    }

    /// The tried step.
    fn tried(&self) -> Option<(&Table, &Step)> {
        let mut tables = self.snapshot.recipe.tables.iter();
        let table = tables.find(|table| table.id == self.input.table)?;
        let step = table.steps.iter().find(|step| step.id == self.step)?;
        Some((table, step))
    }

    /// True when the rows after the step are others than the ones before.
    pub(crate) fn gives_others(&self) -> bool {
        self.tried()
            .is_some_and(|(_, step)| step.action.changes_shape())
    }

    /// The place of the tried step, from 0.
    pub(crate) fn place(&self) -> Option<usize> {
        place_of(self.tried()?.0, self.step)
    }

    /// True when the new columns of the step, if they need a type, have one.
    fn knows_new(&self, action: &Action) -> bool {
        self.studies.is_some() || new_columns(action).is_empty()
    }

    /// True when nothing is missing that the decision needs.
    fn is_ready(&self) -> bool {
        match self.tried().map(|(_, step)| &step.action) {
            None => false,
            // The other table can have two rows for one value, and then the step cannot work.
            Some(Action::Lookup { .. }) => self.alone.is_some(),
            // A step can give more rows than the app can work with.
            Some(action) if action.changes_shape() => {
                self.knows_new(action) && self.count.is_some()
            }
            Some(action) => self.knows_new(action),
        }
    }
}

/// What the interface sees of the trial.
pub(crate) fn trial(state: &State) -> Option<TrialView> {
    let trial = state.trial.as_ref()?;
    let (table, step) = trial.tried()?;
    let broken = |checked: &Checked| -> Vec<StepId> {
        let places = checked.broken.iter().map(|fault| fault.place);
        let steps = places.filter_map(|place| match place {
            Place::Step(step) => Some(step),
            _ => None,
        });
        steps.collect()
    };
    let already = broken(&state.snapshot.checked);
    let mut breaks = broken(&trial.snapshot.checked);
    breaks.retain(|step| !already.contains(step));
    let studied = trial.studies.iter().flat_map(|studies| &studies.now);
    let made = studied.filter_map(|(id, _)| {
        let new = made_by(&step.action)
            .into_iter()
            .find(|new| new.id == *id)?;
        let mut types = table.steps.iter().filter_map(|step| match &step.action {
            Action::SetType { column, to, .. } if column == id => Some((to, step.open)),
            _ => None,
        });
        let (to, open) = types
            .next()
            .map_or((Reading::Text {}, false), |(to, open)| {
                (Reading::of(to, &trial.snapshot.private), open)
            });
        Some(MadeColumn {
            id: *id,
            name: new.name.clone(),
            to,
            open,
        })
    });
    Some(TrialView {
        number: trial.number,
        table: trial.input.table,
        step: trial.input.step,
        action: StepAction::of(&step.action, &trial.snapshot),
        made: made.collect(),
        changed: trial.changed.as_ref().map(|columns| {
            let columns = columns.iter();
            columns
                .map(|&(column, cells)| ChangedColumn { column, cells })
                .collect()
        }),
        gone: trial
            .fates
            .as_ref()
            .map(|rows| GoneRows::of(rows, trial.step)),
        alone: trial.alone,
        count: trial.count.map(Into::into),
        breaks,
        ready: trial.is_ready(),
        problem: trial.problem,
    })
}

/// The columns whose cells a step changes in place.
pub(crate) fn changes_in_place(action: &Action) -> Vec<ColumnId> {
    match action {
        Action::Clean { .. }
        | Action::Fill { .. }
        | Action::Replace { .. }
        | Action::Rule {
            otherwise: recipe::Misfits::Empty,
            ..
        } => columns_of(action),
        _ => Vec::new(),
    }
}

/// True for a step that takes rows because of what is in them.
pub(crate) const fn takes_rows(action: &Action) -> bool {
    matches!(
        action,
        Action::Filter { .. }
            | Action::Duplicates { .. }
            | Action::Formula { .. }
            | Action::Rule {
                otherwise: recipe::Misfits::SetAside | recipe::Misfits::Stop,
                ..
            }
    )
}

/// What the app knows about the values that a tried step works with.
#[derive(Clone, Copy)]
pub(crate) struct Known<'a> {
    /// The columns that have no value in any file.
    pub(crate) empty: &'a [ColumnId],
    /// What the values of its new columns show.
    pub(crate) studies: Option<&'a MadeStudies>,
}

/// The decisions with the tried step, and the step. Nothing of it goes to the disk.
pub(crate) fn attempt(
    base: &Snapshot,
    input: &TryStepInput,
    known: Known<'_>,
) -> Result<(Snapshot, StepId), Problem> {
    let mut recipe = Recipe::clone(&base.recipe);
    let mut private = Private::clone(&base.private);
    let mut next = 0;
    let values = &mut private.values;
    let mut keep = |value: Value| {
        while values.contains_key(&ValueId(next)) {
            next += 1;
        }
        values.insert(ValueId(next), value);
        Ok(ValueId(next))
    };
    let step = write(&mut recipe, &mut keep, input, known)?;
    let checked = check_with(&recipe, &private).map_err(|_| Problem::DoesNotFit)?;
    let snapshot = Snapshot {
        recipe: Arc::new(recipe),
        checked: Arc::new(checked),
        private: Arc::new(private),
    };
    Ok((snapshot, step))
}

/// Puts the step into the recipe, with the types of the columns that it needs and makes.
fn write(
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    input: &TryStepInput,
    facts: Known<'_>,
) -> Result<StepId, Problem> {
    let TryStepInput {
        table, step, to, ..
    } = input;
    let mut tables = recipe.tables.iter();
    let known = tables.find(|known| known.id == *table);
    let known = known.ok_or(Problem::NotThere)?;
    let place = match step {
        Some(step) => Some(place_of(known, *step).ok_or(Problem::NotThere)?),
        None => None,
    };
    let old = place.and_then(|place| known.steps.get(place));
    let old: Vec<ColumnId> = old
        .map(|step| made_by(&step.action).iter().map(|new| new.id).collect())
        .unwrap_or_default();
    let action = match to {
        StepInput::Join { columns, .. } => {
            let kinds = kinds_at(recipe, *table, place)?;
            let raw = kinds
                .iter()
                .filter(|kind| kind.kind.is_raw() && columns.contains(&kind.id));
            let raw: Vec<ColumnId> = raw.map(|kind| kind.id).collect();
            made::settle_text(recipe, *table, &raw)?;
            action(to, recipe, keep, &old)?
        }
        StepInput::Formula {
            text,
            language,
            name,
        } => {
            let kinds = kinds_at(recipe, *table, place)?;
            let formula = formula::read(text, *language, &kinds, keep)?;
            made::settle_text(recipe, *table, &formula::raw(&formula, &kinds))?;
            let to = NewColumn {
                id: match old.first() {
                    Some(id) => *id,
                    None => ColumnId(recipe.take_id()),
                },
                name: Names::default().make(name),
            };
            Action::Formula { formula, to }
        }
        StepInput::Unpivot { columns, .. } => {
            let empty = columns.iter().filter(|column| facts.empty.contains(column));
            let empty: Vec<ColumnId> = empty.copied().collect();
            made::settle_like(recipe, *table, &empty, columns)?;
            action(to, recipe, keep, &old)?
        }
        StepInput::Filter {
            keep: stay,
            any,
            conditions,
        } => {
            let kinds = kinds_at(recipe, *table, place)?;
            if conditions.is_empty() {
                return Err(Problem::BadValue);
            }
            let of = conditions.iter().map(|one| one.write(&kinds, keep));
            let of = of.collect::<Result<_, _>>()?;
            Action::Filter {
                keep: *stay,
                condition: if *any {
                    Condition::Any { of }
                } else {
                    Condition::All { of }
                },
            }
        }
        StepInput::Rule { rule, otherwise } => {
            let kinds = kinds_at(recipe, *table, place)?;
            let rule = rule.write(&kinds, keep)?;
            // The other two look at any cell, and do not have to know how it is written.
            if let Some(column) = rule.value_column() {
                let is_raw = |known: &&Column| known.id == column && known.kind.is_raw();
                let raw: Vec<ColumnId> = kinds.iter().filter(is_raw).map(|kind| kind.id).collect();
                made::settle_text(recipe, *table, &raw)?;
            }
            Action::Rule {
                rule,
                otherwise: (*otherwise).into(),
            }
        }
        StepInput::Pivot {
            label, to: labels, ..
        } => {
            let kinds = kinds_at(recipe, *table, place)?;
            let known = kinds.iter().find(|known| known.id == *label);
            let kind = known.ok_or(Problem::NotThere)?.kind;
            let different: HashSet<&String> = labels.iter().map(|one| &one.text).collect();
            let good = |one: &LabelInput| value_of(kind, &one.text).as_ref() == Some(&one.text);
            if different.len() < labels.len() || !labels.iter().all(good) {
                return Err(Problem::BadValue);
            }
            action(to, recipe, keep, &old)?
        }
        _ => action(to, recipe, keep, &old)?,
    };
    let id = match step {
        Some(step) => {
            recipe.change_step(*table, *step, action)?;
            *step
        }
        None => recipe.add_step(*table, action)?,
    };
    if let Some(studies) = facts.studies {
        for (column, study) in &studies.now {
            let mut before = studies.before.iter();
            let before = before.find(|(known, _)| known == column);
            let before = before.map(|(_, study)| &study.guess);
            made::propose(recipe, keep, *table, *column, before, &study.guess)?;
        }
        for (column, study) in &studies.before {
            if old.contains(column) && !studies.now.iter().any(|(known, _)| known == column) {
                made::withdraw(recipe, *table, *column, &study.guess)?;
            }
        }
    }
    works(recipe, Place::Step(id))?;
    Ok(id)
}

/// The columns that reach a step, or the end of the table for a new one.
pub(crate) fn kinds_at(
    recipe: &Recipe,
    table: TableId,
    place: Option<usize>,
) -> Result<Vec<Column>, Problem> {
    let checked = check(recipe).map_err(|_| Problem::DoesNotFit)?;
    let usable = checked.usable(recipe);
    let known = usable.tables.iter().find(|known| known.id == table);
    let known = known.ok_or(Problem::NotThere)?;
    let states = checked.tables.get(&table).ok_or(Problem::NotThere)?;
    let place = place.unwrap_or(known.steps.len());
    Ok(states.after(known, place).into_owned())
}

/// Refuses a step or a relation that cannot work as it is. Others that stop working are shown, and a person repairs
/// them.
pub(crate) fn works(recipe: &Recipe, place: Place) -> Result<(), Problem> {
    let checked = check(recipe).map_err(|_| Problem::DoesNotFit)?;
    let own = |fault: &&Fault| fault.place == place;
    match checked.broken.iter().find(own).map(|fault| fault.reason) {
        None => Ok(()),
        Some(Reason::SameName) => Err(Problem::NameTaken),
        Some(_) => Err(Problem::DoesNotFit),
    }
}

/// The action of a step. New columns keep the ids of the old ones, by their place.
fn action(
    to: &StepInput,
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    old: &[ColumnId],
) -> Result<Action, Problem> {
    let mut old = old.iter();
    let mut new = |name: &str| NewColumn {
        id: match old.next() {
            Some(id) => *id,
            None => ColumnId(recipe.take_id()),
        },
        name: Names::default().make(name),
    };
    Ok(match to {
        StepInput::Remove { columns } => Action::Remove {
            columns: columns.clone(),
        },
        StepInput::Clean {
            columns,
            spaces,
            accents,
            case,
        } => Action::Clean {
            columns: columns.clone(),
            how: Clean {
                spaces: *spaces,
                accents: *accents,
                case: case.map(Into::into),
            },
        },
        StepInput::Copy { column, name } => Action::Copy {
            column: *column,
            to: new(name),
        },
        StepInput::Join {
            columns,
            between,
            name,
        } => Action::Join {
            columns: columns.clone(),
            between: (*between).into(),
            to: new(name),
        },
        StepInput::Cut {
            column,
            at,
            from,
            names,
        } => Action::Cut {
            column: *column,
            at: (*at).into(),
            from: (*from).into(),
            to: names.iter().map(|name| new(name)).collect(),
        },
        StepInput::Fill { columns } => Action::Fill {
            columns: columns.clone(),
        },
        StepInput::Replace { column, pairs } => Action::Replace {
            column: *column,
            pairs: keep(Value::Pairs(pairs.iter().flat_map(pairs_of).collect()))?,
        },
        // An empty list would mean every column, which nobody chose here.
        StepInput::Duplicates {
            all: false,
            columns,
            ..
        } if columns.is_empty() => return Err(Problem::BadValue),
        StepInput::Duplicates { all, columns, keep } => Action::Duplicates {
            columns: if *all { Vec::new() } else { columns.clone() },
            keep: (*keep).into(),
        },
        StepInput::Lookup { pairs, take, .. } if pairs.is_empty() || take.is_empty() => {
            return Err(Problem::BadValue);
        }
        StepInput::Lookup { table, pairs, take } => Action::Lookup {
            table: *table,
            pairs: pairs
                .iter()
                .map(|pair| Match {
                    own: pair.own,
                    other: pair.other,
                })
                .collect(),
            take: take
                .iter()
                .map(|taken| Taken {
                    from: taken.column,
                    to: new(&taken.name),
                })
                .collect(),
        },
        StepInput::Unpivot {
            columns,
            label,
            value,
            leave_out,
        } => {
            if columns.is_empty() {
                return Err(Problem::BadValue);
            }
            Action::Unpivot {
                columns: columns.clone(),
                label: new(label),
                value: new(value),
                missing: if *leave_out {
                    NoValue::LeaveOut
                } else {
                    NoValue::Keep
                },
            }
        }
        StepInput::Group { columns, figures } => {
            if columns.is_empty() || figures.is_empty() {
                return Err(Problem::BadValue);
            }
            let figures = figures.iter().map(|figure| Figure {
                what: figure.what.into(),
                column: figure.column,
                to: new(&figure.name),
            });
            Action::Group {
                columns: columns.clone(),
                figures: figures.collect(),
            }
        }
        StepInput::Pivot { columns, to, .. } if columns.is_empty() || to.is_empty() => {
            return Err(Problem::BadValue);
        }
        StepInput::Pivot {
            columns,
            label,
            value,
            to,
            several,
        } => {
            let labels = to.iter().map(|one| one.text.clone()).collect();
            Action::Pivot {
                columns: columns.clone(),
                label: *label,
                value: *value,
                to: to.iter().map(|one| new(&one.name)).collect(),
                labels: keep(Value::Texts(labels))?,
                several: several.map(Into::into),
            }
        }
        // Its values need the types of the columns, so `write` makes it.
        // They need to know the columns, so `write` makes them.
        StepInput::Filter { .. } | StepInput::Rule { .. } | StepInput::Formula { .. } => {
            return Err(Problem::Request);
        }
    })
}

/// The pairs of a value. A person sees the same text for the text `12` and for the number 12 of a spreadsheet, so both
/// change when nothing else is said.
fn pairs_of(input: &PairInput) -> impl Iterator<Item = Pair> {
    let ways = match input.stored {
        Some(stored) => vec![stored],
        None if input.from.parse::<f64>().is_ok() => vec![Stored::Text, Stored::Number],
        None => vec![Stored::Text],
    };
    ways.into_iter().map(|stored| Pair {
        from: input.from.clone(),
        stored,
        to: input.to.clone(),
    })
}

/// The pairs as a person writes them: a value that changes in every way is there one time.
fn written(pairs: &[Pair]) -> Vec<PairInput> {
    let mut written: Vec<PairInput> = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let last = written.last_mut();
        let same = last.filter(|last| {
            last.stored == Some(Stored::Text)
                && pair.stored == Stored::Number
                && last.from == pair.from
                && last.to == pair.to
        });
        match same {
            Some(last) => last.stored = None,
            None => written.push(PairInput {
                from: pair.from.clone(),
                stored: Some(pair.stored),
                to: pair.to.clone(),
            }),
        }
    }
    written
}

/// The formula of a step as a person writes it. A column that is not there any more keeps its name, so that a person
/// sees what is missing.
fn opened_formula(
    snapshot: &Snapshot,
    input: OpenStepInput,
    formula: &Formula,
) -> Result<String, Problem> {
    let mut tables = snapshot.recipe.tables.iter();
    let table = tables.find(|table| table.id == input.table);
    let table = table.ok_or(Problem::NotThere)?;
    let there = kinds_at(&snapshot.recipe, input.table, place_of(table, input.step))?;
    let states = snapshot.checked.tables.get(&input.table);
    let start = states.map(|states| &states.start).into_iter().flatten();
    let made = table.steps.iter().flat_map(|step| made_by(&step.action));
    let mut names: HashMap<ColumnId, &str> = start
        .map(|column| (column.id, column.name.as_str()))
        .chain(made.map(|new| (new.id, new.name.as_str())))
        .collect();
    names.extend(there.iter().map(|column| (column.id, column.name.as_str())));
    let name = |column| names.get(&column).copied();
    let text = write_formula(formula, &name, &snapshot.private, input.language.into());
    text.map_err(|_| Problem::NeedsValues)
}

/// A step as a person writes it, to change it.
fn opened(snapshot: &Snapshot, input: OpenStepInput) -> Result<StepInput, Problem> {
    let private = &snapshot.private;
    let mut tables = snapshot.recipe.tables.iter();
    let table = tables.find(|table| table.id == input.table);
    let mut steps = table.ok_or(Problem::NotThere)?.steps.iter();
    let step = steps.find(|step| step.id == input.step);
    Ok(match &step.ok_or(Problem::NotThere)?.action {
        Action::Formula { formula, to } => StepInput::Formula {
            text: opened_formula(snapshot, input, formula)?,
            language: input.language,
            name: to.name.clone(),
        },
        Action::Remove { columns } => StepInput::Remove {
            columns: columns.clone(),
        },
        Action::Clean { columns, how } => StepInput::Clean {
            columns: columns.clone(),
            spaces: how.spaces,
            accents: how.accents,
            case: how.case.map(Into::into),
        },
        Action::Copy { column, to } => StepInput::Copy {
            column: *column,
            name: to.name.clone(),
        },
        Action::Join {
            columns,
            between,
            to,
        } => StepInput::Join {
            columns: columns.clone(),
            between: (*between).into(),
            name: to.name.clone(),
        },
        Action::Cut {
            column,
            at,
            from,
            to,
        } => StepInput::Cut {
            column: *column,
            at: (*at).into(),
            from: (*from).into(),
            names: to.iter().map(|new| new.name.clone()).collect(),
        },
        Action::Fill { columns } => StepInput::Fill {
            columns: columns.clone(),
        },
        Action::Replace { column, pairs } => StepInput::Replace {
            column: *column,
            pairs: match private.values.get(pairs) {
                Some(Value::Pairs(pairs)) => written(pairs),
                _ => return Err(Problem::NeedsValues),
            },
        },
        Action::Filter { keep, condition } => {
            let (any, conditions) = conditions_of(condition, private)?;
            StepInput::Filter {
                keep: *keep,
                any,
                conditions,
            }
        }
        Action::Duplicates { columns, keep } => StepInput::Duplicates {
            all: columns.is_empty(),
            columns: columns.clone(),
            keep: (*keep).into(),
        },
        Action::Lookup { table, pairs, take } => StepInput::Lookup {
            table: *table,
            pairs: pairs
                .iter()
                .map(|pair| MatchInput {
                    own: pair.own,
                    other: pair.other,
                })
                .collect(),
            take: take
                .iter()
                .map(|taken| TakenInput {
                    column: taken.from,
                    name: taken.to.name.clone(),
                })
                .collect(),
        },
        Action::Unpivot {
            columns,
            label,
            value,
            missing,
        } => StepInput::Unpivot {
            columns: columns.clone(),
            label: label.name.clone(),
            value: value.name.clone(),
            leave_out: *missing == NoValue::LeaveOut,
        },
        Action::Group { columns, figures } => StepInput::Group {
            columns: columns.clone(),
            figures: figures
                .iter()
                .map(|figure| FigureInput {
                    what: figure.what.into(),
                    column: figure.column,
                    name: figure.to.name.clone(),
                })
                .collect(),
        },
        Action::Pivot {
            columns,
            label,
            value,
            to,
            labels,
            several,
        } => {
            let Some(Value::Texts(labels)) = private.values.get(labels) else {
                return Err(Problem::NeedsValues);
            };
            let to = labels.iter().zip(to).map(|(text, new)| LabelInput {
                text: text.clone(),
                name: new.name.clone(),
            });
            StepInput::Pivot {
                columns: columns.clone(),
                label: *label,
                value: *value,
                to: to.collect(),
                several: several.map(Into::into),
            }
        }
        Action::Rule { rule, otherwise } => StepInput::Rule {
            rule: RuleInput::read(rule, private)?,
            otherwise: (*otherwise).into(),
        },
        Action::Rename { .. }
        | Action::Missing { .. }
        | Action::SetType { .. }
        | Action::Split { .. } => return Err(Problem::Request),
    })
}

impl State {
    /// True when the tables of the files of a table are in the working data. A part of another table needs the ones of
    /// that table.
    pub(crate) fn has_files(&self, table: TableId) -> bool {
        table_of(self, table).is_ok_and(|table| match &table.input {
            ds_recipe::recipe::Input::Areas { areas, .. } => {
                areas.iter().all(|area| self.areas.files.contains_key(area))
            }
            ds_recipe::recipe::Input::Split { table, .. } => self.has_files(*table),
        })
    }

    fn try_step(&mut self, input: TryStepInput) -> Result<(), Problem> {
        self.is_current(input.revision)?;
        let table = table_of(self, input.table)?;
        let studies = overview::studies(self, table).into_iter();
        let empty = studies.filter(|(_, study)| study.summary.is_empty());
        let empty: Vec<ColumnId> = empty.map(|(column, _)| column).collect();
        let known = Known {
            empty: &empty,
            studies: None,
        };
        let (snapshot, step) = attempt(&self.snapshot, &input, known)?;
        let number = self.next_trial;
        self.next_trial += 1;
        let mut trial = Trial {
            number,
            step,
            snapshot,
            waits: true,
            areas: None,
            rows: None,
            has_more: false,
            studies: None,
            count: None,
            changed: None,
            fates: None,
            alone: None,
            touched: None,
            empty,
            problem: None,
            input: Arc::new(input),
        };
        // The rows that reach the step stay on the screen while a person writes. The rows that a step makes are other
        // ones after each change.
        let old = self.trial.take().filter(|old| {
            old.input.table == trial.input.table
                && old.step == trial.step
                && old.place() == trial.place()
                && !old.gives_others()
                && !trial.gives_others()
        });
        if let Some(old) = old {
            trial.rows = old.rows;
            trial.areas = old.areas;
        }
        self.trial = Some(trial);
        self.changes += 1;
        self.stop(Subject::Trial);
        // The tables can wait, but a file that is read now would start again.
        if self
            .trial
            .as_ref()
            .is_some_and(|trial| self.has_files(trial.input.table))
        {
            self.stop(Subject::Tables);
        }
        Ok(())
    }

    fn drop_trial(&mut self, number: u64) {
        if self
            .trial
            .as_ref()
            .is_some_and(|trial| trial.number == number)
        {
            self.trial = None;
            self.changes += 1;
            self.stop(Subject::Trial);
        }
    }

    fn accept_trial(&mut self, number: u64) -> Result<(), Problem> {
        let trial = self.trial.as_ref().filter(|trial| trial.number == number);
        let trial = trial.ok_or(Problem::Stale)?;
        if !trial.is_ready() {
            return Err(Problem::Stale);
        }
        let input = Arc::clone(&trial.input);
        let studies = trial.studies.clone();
        let empty = trial.empty.clone();
        self.change(|recipe, keep| {
            let known = Known {
                empty: &empty,
                studies: studies.as_ref(),
            };
            write(recipe, keep, &input, known)?;
            Ok(())
        })?;
        if let Some(studies) = studies {
            let made = self.made.entry(input.table).or_default();
            made.extend(studies.now);
        }
        Ok(())
    }
}

impl App {
    /// A step to change it.
    pub(crate) fn step(&self, input: OpenStepInput) -> Result<StepInput, Problem> {
        self.with(|session| opened(&session.state().snapshot, input))
    }

    pub(crate) fn try_step(&self, input: TryStepInput) -> Result<ProjectView, Problem> {
        self.trying(|state| state.try_step(input))
    }

    pub(crate) fn drop_trial(&self, input: TrialNumber) -> Result<ProjectView, Problem> {
        self.trying(|state| {
            state.drop_trial(input.number);
            Ok(())
        })
    }

    pub(crate) fn accept_trial(&self, input: TrialNumber) -> Result<ProjectView, Problem> {
        self.trying(|state| state.accept_trial(input.number))
    }

    fn trying(
        &self,
        act: impl FnOnce(&mut State) -> Result<(), Problem>,
    ) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            act(&mut state)?;
            session.shared.wake(&state);
            Ok(overview::project(&state))
        })
    }
}
