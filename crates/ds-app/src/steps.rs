//! Steps that a person adds or changes. A step is tried first: the screen shows what it does, and only then it becomes
//! a decision. The trial and the decision use the same function, so they give the same recipe.

use crate::session::{Listed, State, Subject};
use crate::table::table_of;
use crate::view::{Case, Count, ProjectView, Reading, Separator, Side, StepAction, columns_of};
use crate::{App, Problem, overview};
use ds_recipe::check::{Checked, Fault, Place, Reason, check, made_by};
use ds_recipe::ids::{ColumnId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::{Pair, Private, Value};
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Action, Clean, NewColumn, Recipe, Step, Table};
use ds_run::made::{self, new_columns, place_of};
use ds_run::prepare::Snapshot;
use ds_run::propose::{ColumnStudy, Keep};
use ds_run::tables;
use serde::{Deserialize, Serialize};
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

/// A step of a table.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StepPlace {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The step.
    #[cfg_attr(test, ts(as = "String"))]
    pub step: StepId,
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
    /// The rows that reach the step.
    pub(crate) rows: Option<Listed>,
    pub(crate) studies: Option<MadeStudies>,
    pub(crate) count: Option<tables::Count>,
    /// The cells that change, and their rows.
    pub(crate) changed: Option<(Vec<(ColumnId, u64)>, Listed)>,
    pub(crate) problem: Option<Problem>,
}

impl Trial {
    /// The tried step.
    fn tried(&self) -> Option<(&Table, &Step)> {
        let mut tables = self.snapshot.recipe.tables.iter();
        let table = tables.find(|table| table.id == self.input.table)?;
        let step = table.steps.iter().find(|step| step.id == self.step)?;
        Some((table, step))
    }

    /// The place of the tried step, from 0.
    pub(crate) fn place(&self) -> Option<usize> {
        place_of(self.tried()?.0, self.step)
    }

    /// True when nothing is missing that the decision needs.
    fn is_ready(&self) -> bool {
        let action = self.tried().map(|(_, step)| &step.action);
        self.studies.is_some() || action.is_some_and(|action| new_columns(action).is_empty())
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
        let new = made_by(&step.action).iter().find(|new| new.id == *id)?;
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
        action: StepAction::of(&step.action, &trial.snapshot.private),
        made: made.collect(),
        changed: trial.changed.as_ref().map(|(columns, _)| {
            let columns = columns.iter();
            columns
                .map(|&(column, cells)| ChangedColumn { column, cells })
                .collect()
        }),
        count: trial.count.map(Into::into),
        breaks,
        ready: trial.is_ready(),
        problem: trial.problem,
    })
}

/// The columns whose cells a step changes in place.
pub(crate) fn changes_in_place(action: &Action) -> Vec<ColumnId> {
    match action {
        Action::Clean { .. } | Action::Fill { .. } | Action::Replace { .. } => columns_of(action),
        _ => Vec::new(),
    }
}

/// The decisions with the tried step, and the step. Nothing of it goes to the disk.
pub(crate) fn attempt(
    base: &Snapshot,
    input: &TryStepInput,
    studies: Option<&MadeStudies>,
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
    let step = write(&mut recipe, &mut keep, input, studies)?;
    let checked = check(&recipe).map_err(|_| Problem::DoesNotFit)?;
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
    studies: Option<&MadeStudies>,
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
    if let StepInput::Join { columns, .. } = to {
        let checked = check(recipe).map_err(|_| Problem::DoesNotFit)?;
        let known = checked.usable(recipe).tables.iter();
        let known = known.clone().find(|known| known.id == *table);
        let known = known.ok_or(Problem::NotThere)?;
        let states = checked.tables.get(table).ok_or(Problem::NotThere)?;
        let kinds = states.after(known, place.unwrap_or(known.steps.len()));
        let raw = kinds
            .iter()
            .filter(|kind| kind.kind.is_raw() && columns.contains(&kind.id));
        let raw: Vec<ColumnId> = raw.map(|kind| kind.id).collect();
        made::settle_text(recipe, *table, &raw)?;
    }
    let action = action(to, recipe, keep, &old)?;
    let id = match step {
        Some(step) => {
            recipe.change_step(*table, *step, action)?;
            *step
        }
        None => recipe.add_step(*table, action)?,
    };
    if let Some(studies) = studies {
        for (column, study) in &studies.now {
            let mut before = studies.before.iter();
            let before = before.find(|(known, _)| known == column);
            let before = before.map(|(_, study)| &study.guess);
            made::propose(recipe, keep, *table, *column, before, &study.guess)?;
        }
    }
    works(recipe, id)?;
    Ok(id)
}

/// Refuses a step that cannot work at its place. Other steps that stop working are shown, and a person repairs them.
pub(crate) fn works(recipe: &Recipe, step: StepId) -> Result<(), Problem> {
    let checked = check(recipe).map_err(|_| Problem::DoesNotFit)?;
    let own = |fault: &&Fault| fault.place == Place::Step(step);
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

/// A step as a person writes it, to change it.
fn opened(action: &Action, private: &Private) -> Result<StepInput, Problem> {
    Ok(match action {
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
        Action::Rename { .. }
        | Action::Missing { .. }
        | Action::SetType { .. }
        | Action::Filter { .. }
        | Action::Split { .. } => return Err(Problem::Request),
    })
}

impl State {
    /// True when the tables of the files of a table are in the working data.
    pub(crate) fn has_files(&self, table: TableId) -> bool {
        table_of(self, table).is_ok_and(|table| match &table.input {
            ds_recipe::recipe::Input::Areas { areas, .. } => {
                areas.iter().all(|area| self.areas.contains_key(area))
            }
            ds_recipe::recipe::Input::Split { .. } => false,
        })
    }

    fn try_step(&mut self, input: TryStepInput) -> Result<(), Problem> {
        self.is_current(input.revision)?;
        let (snapshot, step) = attempt(&self.snapshot, &input, None)?;
        // The rows that reach the step stay on the screen while a person writes.
        let number = self.next_trial;
        self.next_trial += 1;
        let mut trial = Trial {
            number,
            step,
            snapshot,
            waits: true,
            rows: None,
            studies: None,
            count: None,
            changed: None,
            problem: None,
            input: Arc::new(input),
        };
        let old = self.trial.take().filter(|old| {
            old.input.table == trial.input.table
                && old.step == trial.step
                && old.place() == trial.place()
        });
        trial.rows = old.and_then(|old| old.rows);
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
        self.change(|recipe, keep| {
            write(recipe, keep, &input, studies.as_ref())?;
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
    pub(crate) fn step(&self, input: StepPlace) -> Result<StepInput, Problem> {
        self.with(|session| {
            let state = session.state();
            let table = table_of(&state, input.table)?;
            let step = table.steps.iter().find(|step| step.id == input.step);
            opened(
                &step.ok_or(Problem::NotThere)?.action,
                &state.snapshot.private,
            )
        })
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
            session.shared.wake.notify_all();
            Ok(overview::project(&state))
        })
    }
}
