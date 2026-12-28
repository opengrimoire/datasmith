//! Changes that a person makes to the guesses of a recipe. The app, the command and the measurement use the same ones.
//!
//! A change can make a later step impossible, so check the recipe again before you keep it.

use crate::check::{columns_of, made_by, read_there, table_there};
use crate::ids::{AreaId, ColumnId, StepId, TableId, ValueId};
use crate::recipe::{
    Action, Area, AreaDoubt, Key, Match, Misfits, Recipe, Refused, RowChoice, RowChoices, Step,
    Table, TypeChoice,
};
use std::collections::HashSet;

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
        let table = self.home(table, column);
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
            Action::Clean { columns, .. } | Action::Fill { columns } => columns.contains(&column),
            _ => false,
        };
        self.put(table, is_type, action, |steps| {
            let after_raw = steps.iter().rposition(|step| is_raw(&step.action));
            preparation(steps, column).max(after_raw.map_or(0, |place| place + 1))
        })
    }

    /// Adds a step at the first place where it can work and where the steps that are there keep their meaning. A step
    /// about the texts of a file goes to the table where its columns come from.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn add_step(&mut self, table: TableId, action: Action) -> Result<StepId, NotThere> {
        let table = self.home_of(table, &action);
        let place = place_of(&self.table_mut(table)?.steps, &action);
        self.insert(table, action, |_| place)
    }

    /// The table that [`Self::add_step`] gives a step to.
    #[must_use]
    pub fn home_of(&self, table: TableId, action: &Action) -> TableId {
        if !speaks_about_file(action) {
            return table;
        }
        let mut homes = columns_of(action).into_iter();
        let mut homes = homes.by_ref().map(|column| self.home(table, column));
        match homes.next() {
            Some(home) if homes.all(|other| other == home) => home,
            _ => table,
        }
    }

    /// The place that [`Self::add_step`] gives to other values for a column. They replace the texts that the column has
    /// there. `None` when the recipe does not have the table.
    #[must_use]
    pub fn place_of_replace(&self, table: TableId, column: ColumnId) -> Option<usize> {
        let table = self.home(table, column);
        let table = self.tables.iter().find(|known| known.id == table)?;
        let pairs = ValueId(0);
        Some(place_of(&table.steps, &Action::Replace { column, pairs }))
    }

    /// Changes what a step does. It keeps its place. Returns the other steps that went away, because they were only
    /// about columns that the step does not make any more.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn change_step(
        &mut self,
        table: TableId,
        step: StepId,
        action: Action,
    ) -> Result<Vec<StepId>, NotThere> {
        let known = self.step_mut(table, step)?;
        let before = std::mem::replace(&mut known.action, action);
        known.open = false;
        known.off = false;
        let still = ids_of(&known.action);
        let gone = ids_of(&before).difference(&still).copied().collect();
        Ok(self.forget(gone))
    }

    /// Moves a step to another place in its table. A place after the end is the end.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn move_step(&mut self, table: TableId, step: StepId, to: usize) -> Result<(), NotThere> {
        let steps = &mut self.table_mut(table)?.steps;
        let place = steps.iter().position(|known| known.id == step);
        let step = steps.remove(place.ok_or(NotThere)?);
        steps.insert(to.min(steps.len()), step);
        Ok(())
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
        let table = self.home(table, column);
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
        self.put(table, is_name, Action::Rename { column, name }, |steps| {
            preparation(steps, column)
        })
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
        let table = self.home(table, column);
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
        self.step_mut(table, step)?.off = off;
        Ok(())
    }

    /// Removes a step. Returns the other steps that went away, because they were only about columns that it made. The
    /// table that a split made goes away with it.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn remove_step(&mut self, table: TableId, step: StepId) -> Result<Vec<StepId>, NotThere> {
        if matches!(self.step_mut(table, step)?.action, Action::Split { .. }) {
            let mut gone = self.unite_split(table, step)?;
            gone.retain(|known| *known != step);
            return Ok(gone);
        }
        let steps = &mut self.table_mut(table)?.steps;
        let place = steps.iter().position(|known| known.id == step);
        let step = steps.remove(place.ok_or(NotThere)?);
        Ok(self.forget(ids_of(&step.action)))
    }

    /// Takes away the steps that read a table which is gone, and everything about the columns that it made with `steps`.
    pub(crate) fn forget_table(&mut self, table: TableId, steps: &[Step]) -> Vec<StepId> {
        let mut gone: HashSet<ColumnId> =
            steps.iter().flat_map(|step| ids_of(&step.action)).collect();
        let mut removed = Vec::new();
        for copy in &mut self.copies {
            copy.columns.retain(|copied| copied.table != table);
        }
        for other in &mut self.tables {
            other.steps.retain(|step| {
                let reads = table_there(&step.action) == Some(table);
                if reads {
                    gone.extend(ids_of(&step.action));
                    removed.push(step.id);
                }
                !reads
            });
        }
        removed.extend(self.forget(gone));
        removed
    }

    /// Takes away everything about columns that no step makes any more. A split without its key or its columns goes away
    /// too.
    fn forget(&mut self, mut gone: HashSet<ColumnId>) -> Vec<StepId> {
        let mut removed = Vec::new();
        // The columns of a table can come from a table that is later in the list.
        loop {
            let before = gone.len();
            for table in &mut self.tables {
                table.steps.retain_mut(|step| {
                    let made = ids_of(&step.action);
                    let stays = keep_without(&mut step.action, &gone);
                    if stays {
                        let still = ids_of(&step.action);
                        gone.extend(made.difference(&still));
                    } else {
                        gone.extend(made);
                        removed.push(step.id);
                    }
                    stays
                });
            }
            if gone.len() == before {
                break;
            }
        }
        for table in &mut self.tables {
            table.required.retain(|column| !gone.contains(column));
            table
                .notes
                .retain(|note| note.column.is_none_or(|column| !gone.contains(&column)));
            table.about.keep(|column| !gone.contains(&column));
            let stays = |refused: &Refused| {
                let column = refused.column();
                column.is_none_or(|column| !gone.contains(&column))
            };
            table.refused.retain(stays);
            if matches!(&table.key, Some(Key::Columns { columns }) if columns.iter().any(|column| gone.contains(column)))
            {
                table.key = None;
            }
        }
        let lost = |column: &ColumnId| gone.contains(column);
        for copy in &mut self.copies {
            copy.columns.retain(|copied| !lost(&copied.column));
        }
        self.relations
            .retain(|relation| !relation.columns.iter().any(lost));
        removed.extend(self.unite_empty(&lost));
        removed
    }

    /// Accepts the guess of a step as it is.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the step.
    pub fn accept(&mut self, table: TableId, step: StepId) -> Result<(), NotThere> {
        self.step_mut(table, step)?.open = false;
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

    /// Never reads these columns of a file. A header that is there already changes nothing.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table of the file.
    pub fn ignore(&mut self, area: AreaId, headers: Vec<String>) -> Result<(), NotThere> {
        let mut areas = self.sources.iter_mut().flat_map(|source| &mut source.areas);
        let area = areas.find(|known| known.id == area).ok_or(NotThere)?;
        for header in headers {
            if !area.ignores(&header) {
                area.ignored.push(header);
            }
        }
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

    /// Remembers suggestions that a person does not want.
    ///
    /// # Errors
    ///
    /// When the recipe does not have the table.
    pub fn refuse(&mut self, table: TableId, refused: &[Refused]) -> Result<(), NotThere> {
        let table = self.table_mut(table)?;
        for one in refused {
            if !table.refused.contains(one) {
                table.refused.push(*one);
            }
        }
        Ok(())
    }

    pub(crate) fn table_mut(&mut self, table: TableId) -> Result<&mut Table, NotThere> {
        let mut tables = self.tables.iter_mut();
        tables.find(|known| known.id == table).ok_or(NotThere)
    }

    pub(crate) fn step_mut(&mut self, table: TableId, step: StepId) -> Result<&mut Step, NotThere> {
        let mut steps = self.table_mut(table)?.steps.iter_mut();
        steps.find(|known| known.id == step).ok_or(NotThere)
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
        self.insert(table, action, place)
    }

    fn insert(
        &mut self,
        table: TableId,
        action: Action,
        place: impl FnOnce(&[Step]) -> usize,
    ) -> Result<StepId, NotThere> {
        self.table_mut(table)?;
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

/// True for a step about the texts of a file.
const fn speaks_about_file(action: &Action) -> bool {
    matches!(
        action,
        Action::Clean { .. }
            | Action::Missing { .. }
            | Action::Replace { .. }
            | Action::Fill { .. }
    )
}

/// The first place where a new step can work and where the steps that are there keep their meaning.
fn place_of(steps: &[Step], action: &Action) -> usize {
    let used = columns_of(action);
    let speaks_about_file = speaks_about_file(action);
    // They need the text of the file, which the rows after a new shape do not have. A cleaned text can be a new one.
    let needs_file = speaks_about_file && !matches!(action, Action::Clean { .. });
    let first = if speaks_about_file {
        let typed = |step: &Step| matches!(step.action, Action::SetType { column, .. } if used.contains(&column));
        let shapes = used
            .iter()
            .filter_map(|column| before_shape(steps, *column));
        let shape = shapes.min().filter(|_| needs_file);
        // A split compares the values, so they are ready before it.
        let split = |step: &Step| {
            let takes = |id| used.contains(id);
            matches!(step.action, Action::Split { .. })
                && columns_of(&step.action).iter().any(takes)
        };
        let first = steps.iter().position(typed).or(shape);
        let split = steps.iter().position(split);
        first.into_iter().chain(split).min()
    } else {
        // A split takes its columns to another table.
        let split = |step: &Step| matches!(step.action, Action::Split { .. });
        steps.iter().position(split)
    };
    let made = used.iter().map(|column| after_maker(steps, *column)).max();
    first.unwrap_or(steps.len()).max(made.unwrap_or(0))
}

/// The place before the step that gives a column its type.
fn before_type(steps: &[Step], column: ColumnId) -> usize {
    let typed = steps.iter().position(
        |step| matches!(step.action, Action::SetType { column: known, .. } if known == column),
    );
    typed.unwrap_or_else(|| preparation(steps, column))
}

/// The place after the step that makes a column. It is the start for a column of the table.
fn after_maker(steps: &[Step], column: ColumnId) -> usize {
    let makes = |step: &Step| made_by(&step.action).iter().any(|new| new.id == column);
    steps.iter().position(makes).map_or(0, |place| place + 1)
}

/// The place of the first step after the maker of a column that gives the table other rows.
fn before_shape(steps: &[Step], column: ColumnId) -> Option<usize> {
    let start = after_maker(steps, column);
    let mut rest = steps.get(start..)?.iter();
    let place = rest.position(|step| step.action.changes_shape())?;
    Some(start + place)
}

/// The ids of the columns that an action makes.
fn ids_of(action: &Action) -> HashSet<ColumnId> {
    made_by(action).into_iter().map(|new| new.id).collect()
}

/// Takes columns out of an action. False when nothing useful is left of it.
fn keep_without(action: &mut Action, gone: &HashSet<ColumnId>) -> bool {
    let mut used = columns_of(action).into_iter().chain(read_there(action));
    if !used.any(|column| gone.contains(&column)) {
        return true;
    }
    match action {
        // With fewer pairs a row would find another partner.
        Action::Lookup { pairs, take, .. } => {
            take.retain(|taken| !gone.contains(&taken.from));
            let is_whole = |pair: &Match| !gone.contains(&pair.own) && !gone.contains(&pair.other);
            pairs.iter().all(is_whole) && !take.is_empty()
        }
        Action::Remove { columns }
        | Action::Clean { columns, .. }
        | Action::Fill { columns }
        | Action::Unpivot { columns, .. } => {
            columns.retain(|column| !gone.contains(column));
            !columns.is_empty()
        }
        Action::Join { columns, .. } => {
            columns.retain(|column| !gone.contains(column));
            columns.len() > 1
        }
        Action::Split { columns, .. } => {
            columns.retain(|column| !gone.contains(column));
            true
        }
        // Without one of its columns, a group would have other rows.
        Action::Group { columns, figures } => {
            let is_there = |column: &ColumnId| !gone.contains(column);
            figures.retain(|figure| figure.column.as_ref().is_none_or(is_there));
            columns.iter().all(is_there) && !figures.is_empty()
        }
        // A condition without one of its parts would have another meaning, and with fewer columns more rows are the same.
        // A rule would be stricter.
        Action::Rename { .. }
        | Action::Missing { .. }
        | Action::Replace { .. }
        | Action::SetType { .. }
        | Action::Copy { .. }
        | Action::Cut { .. }
        | Action::Formula { .. }
        | Action::Filter { .. }
        | Action::Duplicates { .. }
        | Action::Rule { .. }
        | Action::Pivot { .. } => false,
    }
}

/// The place after the steps that only prepare columns. They are at the start, or after the step that makes the column.
/// A new type goes there, before the other steps, which can need it.
fn preparation(steps: &[Step], column: ColumnId) -> usize {
    let start = after_maker(steps, column);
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
    let rest = steps.get(start..).unwrap_or_default();
    start + rest.iter().take_while(|step| prepares(step)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::about::About;
    use crate::ids::ProjectId;
    use crate::reading::number::Mark;
    use crate::recipe::{Condition, Existing, Input, NewColumn, NoValue, Rule, Separator, Side};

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
            refused: Vec::new(),
            existing: Existing::default(),
            about: About::default(),
        });
        recipe
    }

    #[test]
    fn a_step_goes_with_the_columns_of_the_other_table() {
        let mut recipe = crate::check::tests::with_cities();
        let cut = Action::Copy {
            column: ColumnId(51),
            to: NewColumn {
                id: ColumnId(60),
                name: "again".to_owned(),
            },
        };
        let copy = recipe.add_step(TableId(50), cut).unwrap();
        let (orders, step) = (TableId(10), StepId(40));
        if let Action::Lookup { take, .. } = &mut recipe.step_mut(orders, step).unwrap().action {
            take.push(crate::recipe::Taken {
                from: ColumnId(60),
                to: NewColumn {
                    id: ColumnId(61),
                    name: "again".to_owned(),
                },
            });
        }
        let missing = Action::Copy {
            column: ColumnId(61),
            to: NewColumn {
                id: ColumnId(62),
                name: "more".to_owned(),
            },
        };
        let after = recipe.add_step(orders, missing).unwrap();
        assert_eq!(recipe.remove_step(TableId(50), copy).unwrap(), [after]);
        let action = recipe.step_mut(orders, step).unwrap().action.clone();
        assert_eq!(made_by(&action).len(), 1, "the other column stays");
        assert!(crate::check::check(&recipe).is_ok());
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
        assert_eq!(recipe.remove_step(TABLE, StepId(11)), Ok(Vec::new()));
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
    fn a_step_about_the_file_comes_before_the_table_gets_other_rows() {
        let shape = Action::Unpivot {
            columns: vec![ColumnId(3)],
            label: NewColumn {
                id: ColumnId(30),
                name: "what".to_owned(),
            },
            value: NewColumn {
                id: ColumnId(31),
                name: "how much".to_owned(),
            },
            missing: NoValue::Keep,
        };
        let mut recipe = recipe(vec![shape]);
        recipe.next_id = 40;
        // The column of the file has its text only before the new shape, and the new column has it only after.
        recipe.add_step(TABLE, missing(1)).unwrap();
        recipe
            .set_type(TABLE, COLUMN, INTEGER, Misfits::SetAside)
            .unwrap();
        recipe.add_step(TABLE, filter()).unwrap();
        recipe
            .set_type(TABLE, ColumnId(31), INTEGER, Misfits::SetAside)
            .unwrap();
        assert_eq!(ids(&recipe), [40, 41, 10, 43, 42]);
    }

    fn ids(recipe: &Recipe) -> Vec<u32> {
        steps(recipe).iter().map(|step| step.0).collect()
    }

    fn cut(to: &[u32]) -> Action {
        let to = to.iter().map(|id| NewColumn {
            id: ColumnId(*id),
            name: format!("part {id}"),
        });
        Action::Cut {
            column: COLUMN,
            at: Separator::Space,
            from: Side::Start,
            to: to.collect(),
        }
    }

    #[test]
    fn the_place_of_other_values_is_known_before_they_are_there() {
        for before in [
            vec![],
            vec![missing(1), typed(TypeChoice::Text {}), filter()],
            vec![filter(), cut(&[50])],
        ] {
            let mut recipe = recipe(before);
            let place = recipe.place_of_replace(TABLE, COLUMN).unwrap();
            let replace = Action::Replace {
                column: COLUMN,
                pairs: ValueId(9),
            };
            let step = recipe.add_step(TABLE, replace).unwrap();
            assert_eq!(recipe.tables[0].steps[place].id, step);
        }
        let recipe = recipe(Vec::new());
        assert_eq!(recipe.place_of_replace(TableId(99), COLUMN), None);
    }

    #[test]
    fn a_new_step_goes_before_the_type_only_when_it_is_about_the_file() {
        let mut recipe = recipe(vec![typed(INTEGER), filter()]);
        let columns = vec![COLUMN];
        recipe.add_step(TABLE, Action::Fill { columns }).unwrap();
        recipe.add_step(TABLE, filter()).unwrap();
        assert_eq!(ids(&recipe), [12, 10, 11, 13]);
        recipe.add_step(TABLE, cut(&[50, 51])).unwrap();
        // What is about a new column goes after the step that makes it.
        let part = ColumnId(51);
        let words = Some(ValueId(5));
        recipe
            .set_type(TABLE, part, INTEGER, Misfits::Stop)
            .unwrap();
        recipe.set_missing(TABLE, part, words).unwrap();
        recipe.rename(TABLE, part, "b".to_owned()).unwrap();
        assert_eq!(ids(&recipe), [12, 10, 11, 13, 14, 16, 15, 17]);
        recipe.move_step(TABLE, StepId(13), 0).unwrap();
        recipe.move_step(TABLE, StepId(12), 99).unwrap();
        assert_eq!(ids(&recipe), [13, 10, 11, 14, 16, 15, 17, 12]);
    }

    #[test]
    fn a_step_takes_what_is_about_its_columns_with_it() {
        let parts = [50, 51].map(ColumnId);
        let copy = Action::Copy {
            column: parts[1],
            to: NewColumn {
                id: ColumnId(60),
                name: "copy".to_owned(),
            },
        };
        let remove = |columns: &[ColumnId]| Action::Remove {
            columns: columns.to_vec(),
        };
        let empty = Action::Filter {
            keep: false,
            condition: Condition::Empty { column: parts[0] },
        };
        let actions = vec![cut(&[50, 51]), copy, remove(&[COLUMN, ColumnId(60)]), empty];
        // With one column less, more rows would be the same, so the step goes.
        let mut compared = recipe(vec![
            cut(&[50, 51]),
            Action::Duplicates {
                columns: vec![COLUMN, parts[1]],
                keep: crate::recipe::Kept::First {},
            },
        ]);
        let removed = compared.remove_step(TABLE, StepId(10));
        assert_eq!(removed, Ok(vec![StepId(11)]));
        let mut recipe = recipe(actions);
        recipe.tables[0].required = vec![COLUMN, parts[1]];
        let mut other = recipe.clone();
        let removed = recipe.change_step(TABLE, StepId(10), cut(&[50, 52]));
        assert_eq!(removed, Ok(vec![StepId(11)]));
        assert_eq!(ids(&recipe), [10, 12, 13]);
        assert_eq!(steps(&recipe)[1].2, remove(&[COLUMN]));
        assert_eq!(recipe.tables[0].required, [COLUMN]);
        let removed = other.remove_step(TABLE, StepId(10));
        assert_eq!(removed, Ok(vec![StepId(11), StepId(13)]));
        assert_eq!(steps(&other)[0].2, remove(&[COLUMN]));
    }

    #[test]
    fn a_rule_goes_with_any_of_its_columns() {
        let rule = Action::Rule {
            rule: Rule::Unique {
                columns: vec![ColumnId(4), ColumnId(5)],
            },
            otherwise: Misfits::Stop,
        };
        let mut recipe = recipe(vec![cut(&[4, 5]), rule]);
        let removed = recipe.remove_step(TABLE, StepId(10));
        assert_eq!(removed, Ok(vec![StepId(11)]));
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

    #[test]
    fn a_refusal_goes_away_with_its_column() {
        let mut recipe = recipe(vec![cut(&[4, 5])]);
        let of = |column| Refused::Spaces {
            column: ColumnId(column),
        };
        let all = [of(4), of(2), Refused::Copies {}, of(2)];
        recipe.refuse(TABLE, &all).unwrap();
        assert_eq!(recipe.tables[0].refused, all[..3]);
        recipe.remove_step(TABLE, StepId(10)).unwrap();
        assert_eq!(recipe.tables[0].refused, all[1..3]);
        assert_eq!(recipe.refuse(TableId(9), &all), Err(NotThere));
    }
}
