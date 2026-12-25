//! Changes that a person makes to the guesses of a recipe. The app, the command and the measurement use the same ones.
//!
//! A change can make a later step impossible, so check the recipe again before you keep it.

use crate::ids::{AreaId, ColumnId, StepId, TableId, ValueId};
use crate::recipe::{
    Action, Area, AreaDoubt, Key, Misfits, Recipe, RowChoice, RowChoices, Step, Table, TypeChoice,
};

/// The table, the column or the step of a change is not in the recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotThere;

impl Recipe {
    /// Gives a column its type. This answers the question about the type of the column.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_type(
        &mut self,
        table: TableId,
        column: ColumnId,
        to: TypeChoice,
        misfits: Misfits,
    ) -> Result<StepId, NotThere> {
        let is_type = |action: &Action| matches!(action, Action::SetType { column: known, .. } if *known == column);
        let action = Action::SetType {
            column,
            to,
            misfits,
        };
        let is_raw = |action: &Action| match action {
            Action::Missing { column: known, .. } | Action::Replace { column: known, .. } => {
                *known == column
            }
            Action::Clean { columns, .. } => columns.contains(&column),
            _ => false,
        };
        self.put(table, is_type, action, |steps| {
            let after_raw = steps.iter().rposition(|step| is_raw(&step.action));
            preparation(steps).max(after_raw.map_or(0, |place| place + 1))
        })
    }

    /// Says which words of a column mean that there is no value. This answers the question about them. `None` means that
    /// every word is a value.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_missing(
        &mut self,
        table: TableId,
        column: ColumnId,
        words: Option<ValueId>,
    ) -> Result<Option<StepId>, NotThere> {
        let is_missing = |action: &Action| matches!(action, Action::Missing { column: known, .. } if *known == column);
        let Some(words) = words else {
            let table = self.table_mut(table)?;
            table.steps.retain(|step| !is_missing(&step.action));
            return Ok(None);
        };
        let action = Action::Missing { column, words };
        self.put(table, is_missing, action, |steps| {
            before_type(steps, column)
        })
        .map(Some)
    }

    /// Gives a column another name.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn rename(
        &mut self,
        table: TableId,
        column: ColumnId,
        name: String,
    ) -> Result<StepId, NotThere> {
        let is_name = |action: &Action| matches!(action, Action::Rename { column: known, .. } if *known == column);
        self.put(table, is_name, Action::Rename { column, name }, preparation)
    }

    /// Changes complete values of a column before it gets its type.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn replace(
        &mut self,
        table: TableId,
        column: ColumnId,
        pairs: ValueId,
    ) -> Result<StepId, NotThere> {
        let is_replace = |action: &Action| matches!(action, Action::Replace { column: known, .. } if *known == column);
        let action = Action::Replace { column, pairs };
        self.put(table, is_replace, action, |steps| {
            before_type(steps, column)
        })
    }

    /// Stops using a step, or uses it again. It keeps its place and its decisions.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn set_off(&mut self, table: TableId, step: StepId, off: bool) -> Result<(), NotThere> {
        let table = self.table_mut(table)?;
        let step = table.steps.iter_mut().find(|known| known.id == step);
        step.ok_or(NotThere)?.off = off;
        Ok(())
    }

    /// Removes a step.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn remove_step(&mut self, table: TableId, step: StepId) -> Result<(), NotThere> {
        let steps = &mut self.table_mut(table)?.steps;
        let place = steps.iter().position(|known| known.id == step);
        steps.remove(place.ok_or(NotThere)?);
        Ok(())
    }

    /// Accepts the guess of a step as it is.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn accept(&mut self, table: TableId, step: StepId) -> Result<(), NotThere> {
        let table = self.table_mut(table)?;
        let step = table.steps.iter_mut().find(|known| known.id == step);
        step.ok_or(NotThere)?.open = false;
        Ok(())
    }

    /// Answers a question about a table of a file. `rows` says what happens with the rows of the question. The answers
    /// about the letters and the header have no rows: they accept what is there.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table of the file.
    pub fn answer_area(
        &mut self,
        area: AreaId,
        doubt: AreaDoubt,
        rows: RowChoice,
    ) -> Result<(), NotThere> {
        let mut areas = self.sources.iter_mut().flat_map(|source| &mut source.areas);
        let area = areas.find(|known| known.id == area).ok_or(NotThere)?;
        area.answer(doubt, rows);
        Ok(())
    }

    /// Chooses the columns that name each row, or a number that the app gives. A row without its name cannot be saved,
    /// so the columns of the key must have a value.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn set_key(&mut self, table: TableId, key: Option<Key>) -> Result<(), NotThere> {
        let table = self.table_mut(table)?;
        let before = std::mem::replace(&mut table.key, key);
        if let Some(Key::Columns { columns }) = before {
            table.required.retain(|column| !columns.contains(column));
        }
        if let Some(Key::Columns { columns }) = &table.key {
            for column in columns {
                if !table.required.contains(column) {
                    table.required.push(*column);
                }
            }
        }
        Ok(())
    }

    fn table_mut(&mut self, table: TableId) -> Result<&mut Table, NotThere> {
        let mut tables = self.tables.iter_mut();
        tables.find(|known| known.id == table).ok_or(NotThere)
    }

    /// Changes the step that `is_same` finds, or adds one at a place.
    fn put(
        &mut self,
        table: TableId,
        is_same: impl Fn(&Action) -> bool,
        action: Action,
        place: impl FnOnce(&[Step]) -> usize,
    ) -> Result<StepId, NotThere> {
        let known = self.table_mut(table)?;
        if let Some(step) = known.steps.iter_mut().find(|step| is_same(&step.action)) {
            step.action = action;
            step.off = false;
            step.open = false;
            return Ok(step.id);
        }
        let id = StepId(self.take_id());
        let table = self.table_mut(table)?;
        let place = place(&table.steps);
        table.steps.insert(
            place,
            Step {
                id,
                off: false,
                open: false,
                action,
            },
        );
        Ok(id)
    }
}

impl RowChoices {
    /// Changes the decision that a question is about. The questions about letters and headers have none.
    pub const fn answer(&mut self, doubt: AreaDoubt, choice: RowChoice) {
        match doubt {
            AreaDoubt::Letters | AreaDoubt::Header => {}
            AreaDoubt::HiddenRows => self.hidden_rows = choice,
            AreaDoubt::DoubtfulTotals => self.doubtful_totals = choice,
            AreaDoubt::SingleCells => self.single_cells = choice,
        }
    }
}

impl Area {
    /// Answers a question about this table.
    pub fn answer(&mut self, doubt: AreaDoubt, choice: RowChoice) {
        self.rows.answer(doubt, choice);
        self.open.retain(|open| *open != doubt);
    }
}

/// The place before the step that gives a column its type.
fn before_type(steps: &[Step], column: ColumnId) -> usize {
    let typed = steps.iter().position(
        |step| matches!(step.action, Action::SetType { column: known, .. } if known == column),
    );
    typed.unwrap_or_else(|| preparation(steps))
}

/// The number of steps at the start that only prepare columns. New types go after them, and before the other steps, which
/// can need the type.
fn preparation(steps: &[Step]) -> usize {
    let prepares = |step: &Step| {
        matches!(
            step.action,
            Action::Rename { .. }
                | Action::Clean { .. }
                | Action::Missing { .. }
                | Action::Replace { .. }
                | Action::SetType { .. }
        )
    };
    steps.iter().take_while(|step| prepares(step)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ProjectId;
    use crate::reading::number::Mark;
    use crate::recipe::{Condition, Input};

    const TABLE: TableId = TableId(1);
    const COLUMN: ColumnId = ColumnId(2);
    const INTEGER: TypeChoice = TypeChoice::Integer {
        mark: Mark::Point,
        unit: None,
    };

    fn recipe(actions: Vec<Action>) -> Recipe {
        let mut recipe = Recipe::new(ProjectId(1), "Ventas".to_owned());
        recipe.next_id = 10;
        let steps = actions.into_iter().map(|action| Step {
            id: StepId(recipe.take_id()),
            off: false,
            open: true,
            action,
        });
        let steps = steps.collect();
        recipe.tables.push(Table {
            id: TABLE,
            name: "ventas".to_owned(),
            input: Input::Areas {
                areas: Vec::new(),
                columns: Vec::new(),
            },
            steps,
            key: None,
            required: Vec::new(),
            notes: Vec::new(),
        });
        recipe
    }

    fn missing(words: u64) -> Action {
        Action::Missing {
            column: COLUMN,
            words: ValueId(words),
        }
    }

    fn typed(to: TypeChoice) -> Action {
        Action::SetType {
            column: COLUMN,
            to,
            misfits: Misfits::SetAside,
        }
    }

    fn filter() -> Action {
        Action::Filter {
            keep: true,
            condition: Condition::NotEmpty { column: COLUMN },
        }
    }

    fn steps(recipe: &Recipe) -> Vec<(u32, bool, Action)> {
        let steps = recipe.tables.iter().flat_map(|table| &table.steps);
        steps
            .map(|step| (step.id.0, step.open, step.action.clone()))
            .collect()
    }

    #[test]
    fn an_answer_changes_the_step_of_the_question() {
        let mut recipe = recipe(vec![missing(1), typed(TypeChoice::Text {})]);
        recipe
            .set_type(TABLE, COLUMN, INTEGER, Misfits::SetAside)
            .unwrap();
        recipe.set_missing(TABLE, COLUMN, Some(ValueId(5))).unwrap();
        let expected = [(10, false, missing(5)), (11, false, typed(INTEGER))];
        assert_eq!(steps(&recipe), expected);
        recipe.set_missing(TABLE, COLUMN, None).unwrap();
        assert_eq!(steps(&recipe), [(11, false, typed(INTEGER))]);
    }

    #[test]
    fn a_new_step_goes_where_it_can_work() {
        let mut recipe = recipe(vec![filter()]);
        recipe
            .set_type(TABLE, COLUMN, INTEGER, Misfits::SetAside)
            .unwrap();
        recipe.set_missing(TABLE, COLUMN, Some(ValueId(5))).unwrap();
        let expected = [
            (12, false, missing(5)),
            (11, false, typed(INTEGER)),
            (10, true, filter()),
        ];
        assert_eq!(steps(&recipe), expected);
    }

    #[test]
    fn a_type_goes_after_every_repair_of_the_text() {
        let mut recipe = recipe(vec![filter(), missing(1)]);
        recipe
            .set_type(TABLE, COLUMN, INTEGER, Misfits::Stop)
            .unwrap();
        let ids: Vec<u32> = steps(&recipe).iter().map(|step| step.0).collect();
        assert_eq!(ids, [10, 11, 12]);
    }

    #[test]
    fn a_step_can_rest_or_go_away() {
        let mut recipe = recipe(vec![missing(1), typed(INTEGER), filter()]);
        recipe.set_off(TABLE, StepId(10), true).unwrap();
        assert!(recipe.tables[0].steps[0].off);
        recipe.set_off(TABLE, StepId(10), false).unwrap();
        recipe.remove_step(TABLE, StepId(11)).unwrap();
        let ids: Vec<u32> = steps(&recipe).iter().map(|step| step.0).collect();
        assert_eq!(ids, [10, 12]);
        assert!(!recipe.tables[0].steps[0].off);
        assert_eq!(recipe.remove_step(TABLE, StepId(11)), Err(NotThere));
        assert_eq!(recipe.set_off(TABLE, StepId(11), true), Err(NotThere));
    }

    #[test]
    fn a_repair_and_a_name_change_the_step_that_is_there() {
        let mut recipe = recipe(vec![typed(INTEGER), filter()]);
        recipe.replace(TABLE, COLUMN, ValueId(1)).unwrap();
        recipe.replace(TABLE, COLUMN, ValueId(2)).unwrap();
        recipe.rename(TABLE, COLUMN, "a".to_owned()).unwrap();
        recipe.rename(TABLE, COLUMN, "b".to_owned()).unwrap();
        let replace = Action::Replace {
            column: COLUMN,
            pairs: ValueId(2),
        };
        let rename = Action::Rename {
            column: COLUMN,
            name: "b".to_owned(),
        };
        let expected = [
            (12, false, replace),
            (10, true, typed(INTEGER)),
            (13, false, rename),
            (11, true, filter()),
        ];
        assert_eq!(steps(&recipe), expected);
    }

    #[test]
    fn a_change_of_something_that_is_not_there_is_an_error() {
        let mut recipe = recipe(vec![missing(1)]);
        let before = recipe.clone();
        let other = TableId(9);
        let result = recipe.set_type(other, COLUMN, INTEGER, Misfits::Stop);
        assert_eq!(result, Err(NotThere));
        assert_eq!(recipe.accept(TABLE, StepId(99)), Err(NotThere));
        assert_eq!(recipe, before);
        recipe.accept(TABLE, StepId(10)).unwrap();
        assert_eq!(steps(&recipe), [(10, false, missing(1))]);
    }

    #[test]
    fn the_columns_of_a_key_are_required_and_the_old_ones_are_not_anymore() {
        let mut recipe = recipe(Vec::new());
        let key = |column| {
            Some(Key::Columns {
                columns: vec![ColumnId(column)],
            })
        };
        recipe.tables[0].required = vec![ColumnId(7)];
        recipe.set_key(TABLE, key(2)).unwrap();
        assert_eq!(recipe.tables[0].required, [ColumnId(7), ColumnId(2)]);
        recipe.set_key(TABLE, key(3)).unwrap();
        assert_eq!(recipe.tables[0].required, [ColumnId(7), ColumnId(3)]);
        recipe.set_key(TABLE, None).unwrap();
        assert_eq!(recipe.tables[0].required, [ColumnId(7)]);
        assert_eq!(recipe.set_key(TableId(9), None), Err(NotThere));
    }
}
