//! Checks a recipe, and says which columns each table has after each step.
//!
//! The engine, the interface and the dictionary of a database all use this answer, so they never disagree.

use crate::cells::value_of;
use crate::copies::{Accepted, Method, ProtectedCopy};
use crate::formula::number::DECIMALS;
use crate::formula::{Formula, kinds};
use crate::ids::{AreaId, ColumnId, CopyId, RelationId, SourceId, StepId, TableId, ValueId};
use crate::names::is_good;
use crate::private::{Private, Value, ValueKind};
use crate::reading::RowName;
use crate::reading::date::ShortYears;
use crate::reading::number;
use crate::recipe::{
    Action, Area, Condition, FORMAT, Figure, FileFormat, Input, Key, Misfits, NewColumn, Question,
    Recipe, Relation, Rule, Separator, Step, Summary, Table, Taken, TypeChoice, WithoutPartner,
};
use crate::rules;
use crate::stages::{Stage, stages};
use crate::words::plain;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;

/// Limits of a recipe. A recipe can come from another person, so everything has one.
pub mod limits {
    use super::RangeInclusive;

    /// Bytes of the file.
    pub const FILE: usize = 16 * 1024 * 1024;
    /// Sources, tables and relations, each.
    pub const PARTS: usize = 500;
    /// Lists of a JSON file.
    pub const LISTS: usize = 1_000;
    /// Columns of a table.
    pub const COLUMNS: usize = 4_000;
    /// Refused suggestions of one table. Each column can have one of each kind.
    pub const REFUSED: usize = 8 * COLUMNS;
    /// Steps of a table.
    pub const STEPS: usize = 5_000;
    /// Looks at a column, for all steps together. A small file could ask for hours of work otherwise.
    pub const WORK: usize = 100_000_000;
    /// Letters of a name.
    pub const NAME: usize = 200;
    /// Letters of a header or a note.
    pub const TEXT: usize = 4_000;
    /// Conditions inside conditions.
    pub const DEPTH: usize = 8;
    /// Bytes of a text that a step makes. A cell of a file has the same limit.
    pub const CELL: usize = 1024 * 1024;
    /// New columns of one cut.
    pub const CUTS: usize = 20;
    /// Steps of a table that give it other rows. Each one is a new copy of the table in the working data.
    pub const SHAPES: usize = 10;
    /// Digits of an exact number.
    pub const DIGITS: u8 = 18;
    /// Rows of a header.
    pub const HEADER: u8 = 2;
    /// Columns of a protected copy, in all tables together.
    pub const COPIED: usize = 100_000;
    /// The sizes that a group of people in a protected copy can have. One person is not a group.
    pub const GROUP: RangeInclusive<u32> = 2..=1_000_000;
    /// The characters of a code that a protected copy can keep.
    pub const LETTERS: RangeInclusive<u32> = 1..=20;
    /// The digits of a limit in a protected copy.
    pub const LIMIT: usize = 38;
}

/// The type of a column at some step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ColumnType {
    /// What the file says. It has no type until a step gives one.
    Raw,
    /// Text.
    Text,
    /// A whole number.
    Integer,
    /// An exact number.
    Decimal {
        /// The number of decimals.
        scale: u8,
    },
    /// A day.
    Date,
    /// A day with a time.
    DateTime,
    /// A time of the day.
    Time,
    /// Yes or no.
    Boolean,
}

impl ColumnType {
    /// True for a column whose values are still text.
    #[must_use]
    pub const fn is_text(self) -> bool {
        matches!(self, Self::Raw | Self::Text)
    }

    /// True for a column without a type.
    #[must_use]
    pub const fn is_raw(self) -> bool {
        matches!(self, Self::Raw)
    }

    /// True when the values of two columns can say the same. A column without a type is text.
    #[must_use]
    pub const fn says_as(self, other: Self) -> bool {
        match self {
            Self::Raw | Self::Text => other.is_text(),
            Self::Integer | Self::Decimal { .. } => {
                matches!(other, Self::Integer | Self::Decimal { .. })
            }
            Self::Date => matches!(other, Self::Date),
            Self::DateTime => matches!(other, Self::DateTime),
            Self::Time => matches!(other, Self::Time),
            Self::Boolean => matches!(other, Self::Boolean),
        }
    }

    /// True for values with a smallest and a largest one that a person expects.
    #[must_use]
    pub const fn has_order(self) -> bool {
        matches!(
            self,
            Self::Integer | Self::Decimal { .. } | Self::Date | Self::DateTime | Self::Time
        )
    }
}

impl From<&TypeChoice> for ColumnType {
    fn from(choice: &TypeChoice) -> Self {
        match choice {
            TypeChoice::Text {} => Self::Text,
            TypeChoice::Integer { .. } => Self::Integer,
            TypeChoice::Decimal { scale, .. } => Self::Decimal { scale: *scale },
            TypeChoice::Date { .. } => Self::Date,
            TypeChoice::DateTime { .. } => Self::DateTime,
            TypeChoice::Time {} => Self::Time,
            TypeChoice::Boolean { .. } => Self::Boolean,
        }
    }
}

/// A column at some step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// Its id.
    pub id: ColumnId,
    /// Its name in the database.
    pub name: String,
    /// Its type.
    pub kind: ColumnType,
}

impl Column {
    fn new(column: &NewColumn, kind: ColumnType) -> Self {
        Self {
            id: column.id,
            name: column.name.clone(),
            kind,
        }
    }
}

/// The types that a list of steps does not say: the ones of columns that come from other tables, and of the results of
/// formulas and the columns that they read. A column keeps its type once it has one.
pub type Found = BTreeMap<ColumnId, ColumnType>;

/// The columns of a table at its start and at its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct States {
    /// The columns at the start.
    pub start: Vec<Column>,
    /// The columns of the result.
    pub last: Vec<Column>,
    /// The types of the columns that its steps bring from other tables or use in formulas.
    pub found: Found,
}

impl States {
    /// The columns after the first steps of the table. They are not kept for each step, because a wide table with a
    /// type for each column would need the square of its columns. The table is the one of [`Checked::usable`].
    #[must_use]
    pub fn after(&self, table: &Table, steps: usize) -> Cow<'_, [Column]> {
        if steps == 0 {
            return Cow::Borrowed(&self.start);
        }
        let Some(first) = table
            .steps
            .get(..steps)
            .filter(|_| steps < table.steps.len())
        else {
            return Cow::Borrowed(&self.last);
        };
        let mut columns = self.start.clone();
        for step in first.iter().filter(|step| !step.off) {
            apply(&step.action, &mut columns, &self.found);
        }
        Cow::Owned(columns)
    }
}

/// The columns of a table while the check goes over its steps. A wide table can have thousands of columns and a step for
/// each one, so a step never looks at all of them.
struct Live {
    columns: Vec<Column>,
    kinds: HashMap<ColumnId, ColumnType>,
    /// The names in small letters.
    names: HashSet<String>,
}

impl Live {
    fn new(columns: Vec<Column>) -> Self {
        Self {
            kinds: columns.iter().map(|known| (known.id, known.kind)).collect(),
            names: columns
                .iter()
                .map(|known| known.name.to_lowercase())
                .collect(),
            columns,
        }
    }

    /// True when a step gives names that no other column has.
    fn has_place(&self, action: &Action) -> bool {
        match action {
            // The columns that go away leave their names.
            Action::Unpivot {
                columns,
                label,
                value,
                ..
            } => {
                let gone: HashSet<&ColumnId> = columns.iter().collect();
                let stay = self
                    .columns
                    .iter()
                    .filter(|known| !gone.contains(&known.id));
                let stay = stay.map(|known| known.name.to_lowercase());
                let new = [label, value].map(|new| new.name.to_lowercase());
                good_list(&stay.chain(new).collect::<Vec<_>>())
            }
            Action::Group { columns, .. } | Action::Pivot { columns, .. } => {
                let keys: HashSet<&ColumnId> = columns.iter().collect();
                let stay = self.columns.iter().filter(|known| keys.contains(&known.id));
                let stay = stay.map(|known| known.name.to_lowercase());
                let new = made_by(action).into_iter();
                let new = new.map(|new| new.name.to_lowercase());
                good_list(&stay.chain(new).collect::<Vec<_>>())
            }
            Action::Rename { column, name } => {
                let new = name.to_lowercase();
                let same = |known: &Column| known.id == *column && known.name.to_lowercase() == new;
                !self.names.contains(&new) || self.columns.iter().any(same)
            }
            _ => {
                let new: Vec<String> = made_by(action)
                    .iter()
                    .map(|column| column.name.to_lowercase())
                    .collect();
                new.is_empty()
                    || (good_list(&new) && new.iter().all(|name| !self.names.contains(name)))
            }
        }
    }

    /// Does a step that fits.
    fn apply(&mut self, action: &Action, found: &Found) {
        match action {
            Action::Rename { column, name } => {
                if let Some(known) = self.columns.iter().find(|known| known.id == *column) {
                    self.names.remove(&known.name.to_lowercase());
                }
                self.names.insert(name.to_lowercase());
            }
            Action::Remove { columns } | Action::Split { columns, .. } => {
                let gone: HashSet<&ColumnId> = columns.iter().collect();
                for known in self.columns.iter().filter(|known| gone.contains(&known.id)) {
                    self.kinds.remove(&known.id);
                    self.names.remove(&known.name.to_lowercase());
                }
            }
            Action::SetType { column, to, .. } => {
                self.kinds.insert(*column, to.into());
            }
            _ => {}
        }
        apply(action, &mut self.columns, found);
        if action.changes_shape() {
            *self = Self::new(std::mem::take(&mut self.columns));
            return;
        }
        for new in made_by(action) {
            self.names.insert(new.name.to_lowercase());
            let kind = self.columns.iter().find(|known| known.id == new.id);
            self.kinds
                .insert(new.id, kind.map_or(ColumnType::Raw, |known| known.kind));
        }
    }
}

/// The type of a column that gets the cells of all these columns. `None` when nobody could read them as one.
///
/// Without a type for all of them, the new column has the text of every cell, and a person gives it one type.
fn together(kinds: impl IntoIterator<Item = ColumnType>) -> Option<ColumnType> {
    let mut all: Option<ColumnType> = None;
    let mut has_raw = false;
    for kind in kinds {
        if kind.is_raw() {
            has_raw = true;
            continue;
        }
        all = Some(match (all, kind) {
            (None, kind) => kind,
            (Some(known), kind) if known == kind => kind,
            (Some(ColumnType::Decimal { scale }), ColumnType::Integer)
            | (Some(ColumnType::Integer), ColumnType::Decimal { scale }) => {
                ColumnType::Decimal { scale }
            }
            (Some(ColumnType::Decimal { scale: one }), ColumnType::Decimal { scale: other }) => {
                ColumnType::Decimal {
                    scale: one.max(other),
                }
            }
            _ => return None,
        });
    }
    match all {
        // A person writes a number in many ways, and a typed one has only one. Together nobody could read them.
        Some(kind) if has_raw && !kind.is_text() => None,
        Some(kind) if !has_raw => Some(kind),
        _ => Some(ColumnType::Raw),
    }
}

/// The type of what a group says about a column of this type. `None` when nobody can calculate it.
#[must_use]
pub fn summarized(what: Summary, from: Option<ColumnType>) -> Option<ColumnType> {
    if what == Summary::Count {
        return Some(ColumnType::Integer);
    }
    let from = from?;
    match (what, from) {
        (Summary::First | Summary::Last, _) => Some(from),
        (Summary::Smallest | Summary::Largest, _) => from.has_order().then_some(from),
        (Summary::Sum, ColumnType::Integer | ColumnType::Decimal { .. }) => Some(from),
        (Summary::Average, ColumnType::Integer) => Some(ColumnType::Decimal { scale: DECIMALS }),
        (Summary::Average, ColumnType::Decimal { scale }) => Some(ColumnType::Decimal {
            scale: scale.max(DECIMALS),
        }),
        _ => None,
    }
}

/// Gives a table with other rows its columns. The new ones stand in the place of those that go away. Without a type, a
/// column that stays is text from here on, because the new rows do not know how a file stored their cells.
fn reshape(columns: &mut Vec<Column>, gone: &[ColumnId], new: impl IntoIterator<Item = Column>) {
    let gone: HashSet<&ColumnId> = gone.iter().collect();
    let place = columns.iter().position(|known| gone.contains(&known.id));
    let place = place.unwrap_or(columns.len());
    columns.retain(|known| !gone.contains(&known.id));
    for known in columns.iter_mut().filter(|known| known.kind.is_raw()) {
        known.kind = ColumnType::Text;
    }
    columns.splice(place..place, new);
}

/// Changes the columns as a step does.
pub(crate) fn apply(action: &Action, columns: &mut Vec<Column>, found: &Found) {
    match action {
        Action::Rename { column, name } => {
            for found in columns.iter_mut().filter(|found| found.id == *column) {
                found.name.clone_from(name);
            }
        }
        Action::Remove { columns: gone } | Action::Split { columns: gone, .. } => {
            columns.retain(|column| !gone.contains(&column.id));
        }
        Action::SetType { column, to, .. } => {
            for found in columns.iter_mut().filter(|found| found.id == *column) {
                found.kind = to.into();
            }
        }
        Action::Copy { column, to } => {
            let from = columns.iter().find(|known| known.id == *column);
            let kind = from.map_or(ColumnType::Raw, |from| from.kind);
            insert(columns, &[*column], [Column::new(to, kind)]);
        }
        Action::Join {
            columns: from, to, ..
        } => insert(columns, from, [Column::new(to, ColumnType::Raw)]),
        Action::Cut { column, to, .. } => {
            let new = to.iter().map(|to| Column::new(to, ColumnType::Raw));
            insert(columns, &[*column], new);
        }
        Action::Lookup { pairs, take, .. } => {
            let from: Vec<ColumnId> = pairs.iter().map(|pair| pair.own).collect();
            let new = take.iter().map(|Taken { to, .. }| {
                let kind = found.get(&to.id).copied();
                Column::new(to, kind.unwrap_or(ColumnType::Text))
            });
            insert(columns, &from, new);
        }
        Action::Formula { formula, to } => {
            let kind = found.get(&to.id).copied().unwrap_or(ColumnType::Text);
            insert(columns, &formula.columns(), [Column::new(to, kind)]);
        }
        Action::Unpivot {
            columns: from,
            label,
            value,
            ..
        } => {
            let used: HashSet<&ColumnId> = from.iter().collect();
            let used = columns.iter().filter(|known| used.contains(&known.id));
            let kind = together(used.map(|known| known.kind)).unwrap_or(ColumnType::Raw);
            let new = [
                Column::new(label, ColumnType::Raw),
                Column::new(value, kind),
            ];
            reshape(columns, from, new);
        }
        Action::Group {
            columns: keys,
            figures,
        } => {
            let kinds: HashMap<ColumnId, ColumnType> =
                columns.iter().map(|known| (known.id, known.kind)).collect();
            let new: Vec<Column> = figures
                .iter()
                .map(|figure| {
                    let from = figure.column.and_then(|id| kinds.get(&id).copied());
                    let kind = summarized(figure.what, from);
                    Column::new(&figure.to, kind.unwrap_or(ColumnType::Text))
                })
                .collect();
            regroup(columns, keys, new);
        }
        Action::Pivot {
            columns: keys,
            value,
            to,
            several,
            ..
        } => {
            let from = columns.iter().find(|known| known.id == *value);
            let kind = summarized(one_of(*several), from.map(|known| known.kind));
            let kind = kind.unwrap_or(ColumnType::Text);
            regroup(columns, keys, to.iter().map(|new| Column::new(new, kind)));
        }
        Action::Clean { .. }
        | Action::Missing { .. }
        | Action::Replace { .. }
        | Action::Fill { .. }
        | Action::Filter { .. }
        | Action::Duplicates { .. }
        | Action::Rule { .. } => {}
    }
}

/// What the cell of a new column says about the values for it. With only one value, that is the first one.
#[must_use]
pub fn one_of(several: Option<Summary>) -> Summary {
    several.unwrap_or(Summary::First)
}

/// Gives a table with a row for each group its columns: the ones that name a group, and then the new ones.
fn regroup(columns: &mut Vec<Column>, keys: &[ColumnId], new: impl IntoIterator<Item = Column>) {
    let keys: HashSet<&ColumnId> = keys.iter().collect();
    let gone = columns.iter().filter(|known| !keys.contains(&known.id));
    let gone: Vec<ColumnId> = gone.map(|known| known.id).collect();
    reshape(columns, &gone, []);
    columns.extend(new);
}

/// Puts new columns after the last one of the columns that they come from.
fn insert(columns: &mut Vec<Column>, from: &[ColumnId], new: impl IntoIterator<Item = Column>) {
    let last = columns.iter().rposition(|known| from.contains(&known.id));
    let place = last.map_or(columns.len(), |place| place + 1);
    columns.splice(place..place, new);
}

/// The columns that an action makes.
#[must_use]
pub fn made_by(action: &Action) -> Vec<&NewColumn> {
    match action {
        Action::Copy { to, .. } | Action::Join { to, .. } | Action::Formula { to, .. } => vec![to],
        Action::Cut { to, .. } | Action::Pivot { to, .. } => to.iter().collect(),
        Action::Lookup { take, .. } => take.iter().map(|taken| &taken.to).collect(),
        Action::Unpivot { label, value, .. } => vec![label, value],
        Action::Group { figures, .. } => figures.iter().map(|figure| &figure.to).collect(),
        Action::Rename { .. }
        | Action::Remove { .. }
        | Action::Clean { .. }
        | Action::Missing { .. }
        | Action::Replace { .. }
        | Action::SetType { .. }
        | Action::Fill { .. }
        | Action::Filter { .. }
        | Action::Duplicates { .. }
        | Action::Rule { .. }
        | Action::Split { .. } => Vec::new(),
    }
}

/// The table whose rows an action reads.
#[must_use]
pub const fn table_there(action: &Action) -> Option<TableId> {
    match action {
        Action::Lookup { table, .. }
        | Action::Rule {
            rule: Rule::Exists { table, .. },
            ..
        } => Some(*table),
        _ => None,
    }
}

/// The tables whose rows a table reads. A step that is off reads nothing.
#[must_use]
pub fn read_by(table: &Table) -> BTreeSet<TableId> {
    let steps = table.steps.iter().filter(|step| !step.off);
    steps.filter_map(|step| table_there(&step.action)).collect()
}

/// The tables that must be known before a table.
#[must_use]
pub fn needed_by(table: &Table) -> BTreeSet<TableId> {
    let mut needed = read_by(table);
    if let Input::Split { table: other, .. } = &table.input {
        needed.insert(*other);
    }
    needed
}

/// The tables that a step of this table can read, in the order of the recipe. The ones that need this table are not
/// there, because then each one would wait for the other.
#[must_use]
pub fn readable(recipe: &Recipe, table: TableId) -> Vec<TableId> {
    let mut waiting = BTreeSet::from([table]);
    loop {
        let before = waiting.len();
        for other in &recipe.tables {
            if !needed_by(other).is_disjoint(&waiting) {
                waiting.insert(other.id);
            }
        }
        if waiting.len() == before {
            break;
        }
    }
    let tables = recipe.tables.iter().map(|table| table.id);
    tables.filter(|table| !waiting.contains(table)).collect()
}

/// A recipe without faults.
///
/// A step can be broken: a column that it needs is not there any more, or has another type. This is not a fault, because
/// a person can change something and then repair the steps after it. A broken step does nothing, and a run waits for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// What is broken, and why. Each one needs a person before a run.
    pub broken: Vec<Fault>,
    /// The recipe without its broken parts, when it has some.
    mended: Option<Box<Recipe>>,
    /// The columns of each table.
    pub tables: BTreeMap<TableId, States>,
    /// The tables in an order where each one comes after the tables that it needs.
    pub order: Vec<TableId>,
    /// The tables in an order where each one comes after the tables that its relations refer to.
    pub by_relation: Vec<TableId>,
    /// The stages of the tables that have more than one, or that a split made.
    stages: BTreeMap<TableId, Vec<Stage>>,
}

impl Checked {
    /// The stages of a table. The list is empty for a table of files whose steps keep its rows, because it is its own
    /// stage. It is also empty for a table that waits for the split which makes it.
    #[must_use]
    pub fn stages(&self, table: TableId) -> &[Stage] {
        self.stages.get(&table).map_or(&[], Vec::as_slice)
    }

    /// The place of the last stage of a table, from 0.
    #[must_use]
    pub fn last_stage(&self, table: TableId) -> usize {
        self.stages(table).len().saturating_sub(1)
    }

    /// The stage of a table after its first steps, and how many of the steps are in that stage. After a step that gives
    /// other rows, this is the start of the next stage.
    #[must_use]
    pub fn stage_after(&self, table: TableId, steps: usize) -> (usize, usize) {
        let mut stages = self.stages(table).iter().enumerate().rev();
        let own = stages.find(|(_, stage)| stage.first <= steps);
        own.map_or((0, steps), |(place, stage)| (place, steps - stage.first))
    }

    /// The stage that has a step at a place of the table, and the place of the step there. Both start from 0.
    #[must_use]
    pub fn stage_of(&self, table: TableId, step: usize) -> (usize, usize) {
        let (stage, steps) = self.stage_after(table, step + 1);
        match steps.checked_sub(1) {
            Some(place) => (stage, place),
            // The step is the last one of the stage before.
            None => self.stage_after(table, step),
        }
    }

    /// The recipe that can be calculated: the same one, where the broken parts do nothing.
    #[must_use]
    pub fn usable<'a>(&'a self, recipe: &'a Recipe) -> &'a Recipe {
        self.mended.as_deref().unwrap_or(recipe)
    }

    /// How many questions and broken parts wait for a person before a run.
    #[must_use]
    pub fn waiting(&self, recipe: &Recipe) -> usize {
        let is_broken = |question: &Question| match question {
            Question::Step(_, step) => {
                let mut broken = self.broken.iter();
                broken.any(|fault| fault.place == Place::Step(*step))
            }
            Question::Area(..) => false,
        };
        let open = recipe.questions().filter(|question| !is_broken(question));
        open.count() + self.broken.len()
    }
}

/// Where a fault is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "id",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Place {
    /// The recipe itself.
    Recipe,
    /// A source.
    Source(SourceId),
    /// A table inside a file.
    Area(AreaId),
    /// A table of the result.
    Table(TableId),
    /// A step.
    Step(StepId),
    /// A relation.
    Relation(RelationId),
    /// A protected copy.
    Copy(CopyId),
}

/// What is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The format has another number.
    Format,
    /// There are more parts than the limit.
    TooMany,
    /// An id is there twice, or is larger than the next one.
    Id,
    /// A name is empty, too long or has characters that nobody sees.
    Name,
    /// Two tables, or two columns of a table, have the same name.
    SameName,
    /// Nothing has this id.
    Unknown,
    /// A list has no parts, or has one of them twice.
    List,
    /// Two tables need each other.
    Circle,
    /// The step does not work with the type of its column.
    Type,
    /// The columns of a relation are not the ones of the key.
    Key,
    /// What a relation does with rows that refer to nothing does not work with the columns of its tables.
    Partner,
    /// Conditions are too deep.
    TooDeep,
    /// The column already has values from the rows above.
    Filled,
    /// The values of the step are not on this computer.
    NoValues,
    /// A value of the step is not one of the type of its column.
    Value,
}

/// A fault of a recipe. It never has a value or a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fault {
    /// Where.
    pub place: Place,
    /// What.
    pub reason: Reason,
}

/// True for a list with at least one part and without repeated ones.
fn good_list<T: std::hash::Hash + Eq>(list: &[T]) -> bool {
    let mut seen = HashSet::new();
    !list.is_empty() && list.iter().all(|part| seen.insert(part))
}

/// True when a header that a person added to a table of a file says nothing, or when two things of the table have it.
/// The main headers come from the file as they are.
fn has_two_owners(area: &Area) -> bool {
    let main = area.columns.iter().map(|column| plain(&column.header));
    let mut seen: HashSet<String> = main.collect();
    let also = area.columns.iter().flat_map(|column| &column.also);
    also.chain(&area.ignored).any(|header| {
        let header = plain(header);
        header.is_empty() || !seen.insert(header)
    })
}

/// True when a text is not longer than a cell of a header can be.
fn is_short(text: &str) -> bool {
    text.chars().count() <= limits::TEXT
}

/// The first part with more than its limit.
fn too_large(recipe: &Recipe) -> Option<Place> {
    let parts = [
        recipe.sources.len(),
        recipe.tables.len(),
        recipe.relations.len(),
        recipe.copies.len(),
    ];
    if parts.iter().any(|&count| count > limits::PARTS) {
        return Some(Place::Recipe);
    }
    for source in &recipe.sources {
        if let FileFormat::Json { read } = &source.format
            && read.tables.len() > limits::LISTS
        {
            return Some(Place::Source(source.id));
        }
        if source.areas.len() > limits::PARTS {
            return Some(Place::Source(source.id));
        }
        for area in &source.areas {
            let others = area.columns.iter().map(|column| column.also.len());
            let headers = area.ids().count() + others.sum::<usize>();
            let never = area.columns.iter().map(|column| column.never.len());
            if headers > limits::COLUMNS
                || never.sum::<usize>() > limits::COLUMNS
                || area.ignored.len().max(area.positions.len()) > limits::COLUMNS
                || area.header_rows > limits::HEADER
            {
                return Some(Place::Area(area.id));
            }
        }
    }
    for copy in &recipe.copies {
        if copy.columns.len() > limits::COPIED {
            return Some(Place::Copy(copy.id));
        }
    }
    let mut work = 0_usize;
    for table in &recipe.tables {
        let start = match &table.input {
            Input::Areas { columns, .. } => columns.len(),
            // It has at most the columns of the other table.
            Input::Split { .. } => limits::COLUMNS,
        };
        if table.steps.len() > limits::STEPS {
            return Some(Place::Table(table.id));
        }
        // An answer about a column that is gone does nothing, so only their number counts.
        let about = [table.about.columns.len(), table.about.links.len()];
        if about.iter().any(|&count| count > limits::COLUMNS) {
            return Some(Place::Table(table.id));
        }
        let shapes = table
            .steps
            .iter()
            .filter(|step| step.action.changes_shape());
        if shapes.count() > limits::SHAPES {
            return Some(Place::Table(table.id));
        }
        let made = |step: &Step| made_by(&step.action).len();
        let columns = start.saturating_add(table.steps.iter().map(made).sum());
        // A split table starts with the most columns, so that its new ones do not count as too many.
        let most = match &table.input {
            Input::Areas { .. } => limits::COLUMNS,
            Input::Split { .. } => 2 * limits::COLUMNS,
        };
        if columns > most {
            return Some(Place::Table(table.id));
        }
        for (place, step) in table.steps.iter().enumerate() {
            let used = columns_of(&step.action).len();
            work = work.saturating_add(columns * (1 + used));
            if matches!(step.action, Action::Fill { .. }) {
                // Each filled column has its own copy of the steps before it.
                work = work.saturating_add(used * place * 16);
            }
            let is_cut = matches!(step.action, Action::Cut { .. });
            if is_cut && made(step) > limits::CUTS || work > limits::WORK {
                return Some(Place::Step(step.id));
            }
        }
    }
    None
}

/// The step of another table that gives a table its columns.
#[must_use]
pub fn maker<'a>(recipe: &'a Recipe, input: &Input) -> Option<&'a Step> {
    let Input::Split { table, step } = input else {
        return None;
    };
    let parent = recipe.tables.iter().find(|known| known.id == *table)?;
    parent.steps.iter().find(|known| known.id == *step)
}

/// True when the numbers of a method are ones that the app writes.
fn is_method(method: &Method) -> bool {
    let is_number = |text: &String| {
        let known = || number::stored(text).as_deref() == Some(text);
        text.len() <= limits::LIMIT && known()
    };
    match method {
        Method::Range { size, least, most } => {
            is_number(size)
                && !size.starts_with('-')
                && size != "0"
                && least.iter().chain(most).all(is_number)
        }
        Method::Start { letters } => limits::LETTERS.contains(letters),
        _ => true,
    }
}

/// The recipe without the broken parts.
fn mend(recipe: &Recipe, broken: &[Fault], tables: &BTreeMap<TableId, States>) -> Recipe {
    let places: HashSet<Place> = broken.iter().map(|fault| fault.place).collect();
    let mut recipe = recipe.clone();
    for table in &mut recipe.tables {
        for step in &mut table.steps {
            step.off |= places.contains(&Place::Step(step.id));
        }
        if places.contains(&Place::Table(table.id)) {
            let last = tables.get(&table.id).map(|states| &states.last);
            let there: HashSet<ColumnId> =
                last.into_iter().flatten().map(|known| known.id).collect();
            if let Some(Key::Columns { columns }) = &table.key
                && !columns.iter().all(|column| there.contains(column))
            {
                table.key = None;
            }
            table.required.retain(|column| there.contains(column));
        }
    }
    let good = |relation: &Relation| !places.contains(&Place::Relation(relation.id));
    recipe.relations.retain(good);
    recipe
}

/// Checks everything that does not need the private part.
///
/// # Errors
///
/// All faults that were found. A broken step is not one of them.
pub fn check(recipe: &Recipe) -> Result<Checked, Vec<Fault>> {
    run(recipe, None)
}

/// Checks a recipe together with its private part. A step without its values is broken, also when a value is not of
/// the type of its column.
///
/// # Errors
///
/// All faults that were found. A broken step is not one of them.
pub fn check_with(recipe: &Recipe, private: &Private) -> Result<Checked, Vec<Fault>> {
    run(recipe, Some(private))
}

fn run(recipe: &Recipe, private: Option<&Private>) -> Result<Checked, Vec<Fault>> {
    let mut checker = Checker {
        recipe,
        private,
        faults: Vec::new(),
        ids: HashSet::new(),
        columns: HashSet::new(),
        areas: HashSet::new(),
        homes: HashMap::new(),
        every: HashMap::new(),
        filled: HashSet::new(),
        broken: HashSet::new(),
        done: Checked::default(),
    };
    // Nothing else looks at a recipe that is too large, because the work grows with all sizes together.
    match too_large(recipe) {
        Some(place) => checker.fault(place, Reason::TooMany),
        None => checker.recipe(),
    }
    if checker.faults.is_empty() {
        let mut done = checker.done;
        if !done.broken.is_empty() {
            done.mended = Some(Box::new(mend(recipe, &done.broken, &done.tables)));
        }
        let usable = done.mended.as_deref().unwrap_or(recipe);
        for table in &usable.tables {
            // Without its step, a table has no rows.
            if maker(usable, &table.input).is_some_and(|step| step.off) {
                continue;
            }
            let stages = done
                .tables
                .get(&table.id)
                .map(|states| stages(table, states));
            if let Some(stages) = stages.filter(|stages| !stages.is_empty()) {
                done.stages.insert(table.id, stages);
            }
        }
        Ok(done)
    } else {
        Err(checker.faults)
    }
}

struct Checker<'a> {
    recipe: &'a Recipe,
    /// The values of the steps, when they are checked too.
    private: Option<&'a Private>,
    faults: Vec<Fault>,
    /// Numbers of ids that are used by parts which are not columns.
    ids: HashSet<u32>,
    /// Ids of columns that were created somewhere.
    columns: HashSet<ColumnId>,
    areas: HashSet<AreaId>,
    /// The table of a file that has each column.
    homes: HashMap<ColumnId, AreaId>,
    /// All columns that each table has at some step.
    every: HashMap<TableId, HashSet<ColumnId>>,
    /// Columns that have something of a column that a step filled.
    filled: HashSet<ColumnId>,
    /// Steps that do nothing.
    broken: HashSet<StepId>,
    done: Checked,
}

impl<'a> Checker<'a> {
    fn fault(&mut self, place: Place, reason: Reason) {
        self.faults.push(Fault { place, reason });
    }

    fn need(&mut self, good: bool, place: Place, reason: Reason) {
        if !good {
            self.fault(place, reason);
        }
    }

    fn id(&mut self, number: u32, place: Place) {
        let new = self.ids.insert(number) && number < self.recipe.next_id;
        self.need(new, place, Reason::Id);
    }

    fn new_column(&mut self, id: ColumnId, place: Place) {
        let new = self.columns.insert(id);
        self.id(id.0, place);
        self.need(new, place, Reason::Id);
    }

    fn recipe(&mut self) {
        let recipe = self.recipe;
        self.need(recipe.format == FORMAT, Place::Recipe, Reason::Format);
        self.need(is_good(&recipe.name), Place::Recipe, Reason::Name);
        self.sources();
        let mut names = HashSet::new();
        for table in &recipe.tables {
            let place = Place::Table(table.id);
            self.id(table.id.0, place);
            self.need(is_good(&table.name), place, Reason::Name);
            let new = names.insert(table.name.to_lowercase());
            self.need(new, place, Reason::SameName);
        }
        self.tables();
        for relation in &recipe.relations {
            self.relation(relation);
        }
        self.done.by_relation = self.by_relation();
        let mut names = HashSet::new();
        for copy in &recipe.copies {
            let new = names.insert(copy.name.to_lowercase());
            self.need(new, Place::Copy(copy.id), Reason::SameName);
            self.copy(copy);
        }
    }

    /// Checks a protected copy. A column that is gone does nothing.
    fn copy(&mut self, copy: &ProtectedCopy) {
        let place = Place::Copy(copy.id);
        self.id(copy.id.0, place);
        self.need(is_good(&copy.name), place, Reason::Name);
        self.need(limits::GROUP.contains(&copy.group), place, Reason::Value);
        let mut known = HashSet::new();
        let mut columns = copy
            .columns
            .iter()
            .map(|copied| (copied.table, copied.column));
        let once = columns.all(|column| known.insert(column));
        self.need(once, place, Reason::List);
        let good = copy.columns.iter().all(|copied| is_method(&copied.method));
        self.need(good, place, Reason::Value);
        let shares = copy.accepted.iter().flat_map(Accepted::shares);
        let good = shares.into_iter().all(|share| share <= Accepted::ALL);
        self.need(good, place, Reason::Value);
    }

    /// The tables in an order where each one comes after the tables that it refers to.
    fn by_relation(&mut self) -> Vec<TableId> {
        let mut open: Vec<TableId> = self.recipe.tables.iter().map(|table| table.id).collect();
        let mut order = Vec::with_capacity(open.len());
        while !open.is_empty() {
            let is_ready = |table: &TableId| {
                let mut own = self.recipe.relations.iter();
                !own.any(|relation| relation.from == *table && open.contains(&relation.to))
            };
            let (ready, rest): (Vec<_>, Vec<_>) = open.iter().partition(|table| is_ready(table));
            if ready.is_empty() {
                let relations = self.recipe.relations.iter();
                let circle = relations.filter(|known| rest.contains(&known.from));
                let circle = circle.filter(|known| rest.contains(&known.to));
                let circle: Vec<RelationId> = circle.map(|known| known.id).collect();
                for id in circle {
                    self.fault(Place::Relation(id), Reason::Circle);
                }
                return order;
            }
            order.extend(ready);
            open = rest;
        }
        order
    }

    fn sources(&mut self) {
        for source in &self.recipe.sources {
            let place = Place::Source(source.id);
            self.id(source.id.0, place);
            self.need(is_good(&source.name), place, Reason::Name);
            if let FileFormat::Json { read } = &source.format {
                let mut seen = HashSet::new();
                let is_new = read.tables.iter().all(|table| seen.insert(&table.path));
                self.need(is_new, place, Reason::SameName);
                let is_good = read.tables.iter().all(|table| {
                    let is_name = match &table.name {
                        RowName::Column { column } => is_short(column),
                        RowName::None {} | RowName::Position {} => true,
                    };
                    is_name && is_short(&table.path)
                });
                self.need(is_good, place, Reason::Name);
            }
            for area in &source.areas {
                let place = Place::Area(area.id);
                self.id(area.id.0, place);
                self.areas.insert(area.id);
                self.need(!area.columns.is_empty(), place, Reason::List);
                for column in &area.columns {
                    self.new_column(column.id, place);
                    self.homes.insert(column.id, area.id);
                    let mut never = column.never.iter().map(String::as_str);
                    let is_good = column.headers().all(is_short) && never.all(is_short);
                    self.need(is_good, place, Reason::Name);
                }
                let mut ignored = area.ignored.iter().map(String::as_str);
                self.need(ignored.all(is_short), place, Reason::Name);
                self.need(!has_two_owners(area), place, Reason::SameName);
                if let Some(file) = area.file {
                    self.new_column(file, place);
                    self.homes.insert(file, area.id);
                }
                self.need(area.file.is_some() == source.folder, place, Reason::List);
                let is_own = |id: &ColumnId| area.columns.iter().any(|column| column.id == *id);
                let has_positions = area.positions.iter().all(is_own);
                self.need(has_positions, place, Reason::Unknown);
            }
        }
    }

    /// Checks each table after the tables that it needs.
    fn tables(&mut self) {
        let mut open: Vec<&'a Table> = self.recipe.tables.iter().collect();
        while !open.is_empty() {
            let before = open.len();
            open.retain(|table| {
                let mut needed = needed_by(table).into_iter();
                let ready = needed.all(|other| self.done.tables.contains_key(&other));
                if ready {
                    let states = self.table(table);
                    self.done.tables.insert(table.id, states);
                    self.done.order.push(table.id);
                }
                !ready
            });
            if open.len() == before {
                for table in open {
                    let known = |other: &TableId| {
                        let mut tables = self.recipe.tables.iter();
                        tables.any(|table| table.id == *other)
                    };
                    let reason = if needed_by(table).iter().all(known) {
                        Reason::Circle
                    } else {
                        Reason::Unknown
                    };
                    self.fault(Place::Table(table.id), reason);
                }
                return;
            }
        }
    }

    fn table(&mut self, table: &'a Table) -> States {
        let place = Place::Table(table.id);
        let start = self.input(table);
        let mut live = Live::new(start.clone());
        let mut found = Found::new();
        // All columns that this table can have at some step, also when the step that gives them to it is broken.
        let mut all: HashSet<ColumnId> = start.iter().map(|column| column.id).collect();
        all.extend(
            maker(self.recipe, &table.input)
                .into_iter()
                .flat_map(|step| columns_of(&step.action)),
        );
        for step in &table.steps {
            let place = Place::Step(step.id);
            self.id(step.id.0, place);
            for new in made_by(&step.action) {
                self.new_column(new.id, place);
                self.need(is_good(&new.name), place, Reason::Name);
                all.insert(new.id);
            }
        }
        for step in table.steps.iter().filter(|step| !step.off) {
            let place = Place::Step(step.id);
            self.action(table, step.id, &step.action);
            self.exist(&columns_of(&step.action), &all, place);
            self.partner(&step.action, place);
            let private = self.private;
            let values =
                private.and_then(|private| bad_value(&step.action, &live.columns, private));
            // The step is not applied when its values are not good.
            if let Some(reason) = values.or_else(|| self.step(&step.action, &mut live, &mut found))
            {
                self.done.broken.push(Fault { place, reason });
                self.broken.insert(step.id);
            }
        }
        let mut last = live.columns;
        let states = States {
            start,
            last: last.clone(),
            found,
        };
        let there: HashSet<ColumnId> = last.iter().map(|column| column.id).collect();
        match &table.key {
            Some(Key::Columns { columns }) => {
                self.need(good_list(columns), place, Reason::List);
                self.exist(columns, &all, place);
            }
            Some(Key::Generated { column }) => {
                self.new_column(column.id, place);
                last.push(Column {
                    id: column.id,
                    name: column.name.clone(),
                    kind: ColumnType::Integer,
                });
                self.names(&last, place);
            }
            None => {}
        }
        if let Some(Key::Generated { column }) = &table.key {
            all.insert(column.id);
        }
        self.exist(&table.required, &all, place);
        self.every.insert(table.id, all.clone());
        // The columns of the key are required too, so this also finds a broken key.
        let needed = match &table.key {
            Some(Key::Columns { columns }) => columns.as_slice(),
            _ => &[],
        };
        let lost = |column: &ColumnId| {
            !there.contains(column)
                && !matches!(&table.key, Some(Key::Generated { column: key }) if key.id == *column)
        };
        if needed.iter().chain(&table.required).any(lost) {
            let reason = Reason::Unknown;
            self.done.broken.push(Fault { place, reason });
        }
        for note in &table.notes {
            self.exist(note.column.as_slice(), &all, place);
            let short = note.text.chars().count() <= limits::TEXT;
            self.need(short, place, Reason::Name);
        }
        // A refusal about a column that is gone does nothing, so only their number counts.
        let few = table.refused.len() <= limits::REFUSED;
        self.need(few, place, Reason::TooMany);
        states
    }

    fn input(&mut self, table: &'a Table) -> Vec<Column> {
        let place = Place::Table(table.id);
        match &table.input {
            Input::Areas { areas, columns } => {
                self.need(good_list(areas), place, Reason::List);
                let known = areas.iter().all(|area| self.areas.contains(area));
                self.need(known, place, Reason::Unknown);
                let areas: HashSet<AreaId> = areas.iter().copied().collect();
                for column in columns {
                    self.new_column(column.id, place);
                    self.need(good_list(&column.from), place, Reason::List);
                    let homes: Vec<AreaId> = column
                        .from
                        .iter()
                        .filter_map(|from| self.homes.get(from).copied())
                        .filter(|area| areas.contains(area))
                        .collect();
                    self.need(homes.len() == column.from.len(), place, Reason::Unknown);
                    // Two columns of the same area cannot fill one column.
                    let one = homes.is_empty() || good_list(&homes);
                    self.need(one, place, Reason::List);
                }
                let columns: Vec<Column> = columns
                    .iter()
                    .map(|column| Column {
                        id: column.id,
                        name: column.name.clone(),
                        kind: ColumnType::Raw,
                    })
                    .collect();
                self.names(&columns, place);
                columns
            }
            Input::Split { table: other, step } => {
                let parent = self.recipe.tables.iter().find(|table| table.id == *other);
                let works = |step: &&Step| !step.off && !self.broken.contains(&step.id);
                let found = parent.and_then(|parent| {
                    let place = parent.steps.iter().position(|found| found.id == *step)?;
                    let states = self.done.tables.get(other)?;
                    let mut before = states.start.clone();
                    for step in parent.steps.get(..place)?.iter().filter(works) {
                        apply(&step.action, &mut before, &states.found);
                    }
                    Some((parent.steps.get(place)?, before))
                });
                let Some((step, before)) = found else {
                    self.fault(place, Reason::Unknown);
                    return Vec::new();
                };
                let Action::Split { into, .. } = &step.action else {
                    self.fault(place, Reason::Unknown);
                    return Vec::new();
                };
                let works = works(&step);
                self.need(*into == table.id, place, Reason::Unknown);
                // The table waits for its step, as a step waits for its columns.
                if !works {
                    let reason = Reason::Unknown;
                    self.done.broken.push(Fault { place, reason });
                }
                columns_of(&step.action)
                    .iter()
                    .filter_map(|id| before.iter().find(|column| column.id == *id).cloned())
                    .collect()
            }
        }
    }

    /// Checks the names of the columns of a table together.
    fn names(&mut self, columns: &[Column], place: Place) {
        let good = columns.iter().all(|column| is_good(&column.name));
        self.need(good, place, Reason::Name);
        let names: Vec<String> = columns
            .iter()
            .map(|column| column.name.to_lowercase())
            .collect();
        self.need(
            names.is_empty() || good_list(&names),
            place,
            Reason::SameName,
        );
    }

    /// Checks that some part of the table has these columns.
    fn exist(&mut self, ids: &[ColumnId], all: &HashSet<ColumnId>, place: Place) {
        let known = ids.iter().all(|id| all.contains(id));
        self.need(known, place, Reason::Unknown);
    }

    /// Checks that some part of the other table has the columns that a step reads there.
    fn partner(&mut self, action: &Action, place: Place) {
        let (Some(table), read) = (table_there(action), read_there(action)) else {
            return;
        };
        let every = self.every.get(&table);
        let known = every.is_some_and(|every| read.iter().all(|column| every.contains(column)));
        self.need(known, place, Reason::Unknown);
    }

    /// Finds the types of the columns that a step brings from another table, or says why it cannot.
    fn bring(&self, action: &Action, live: &Live, found: &mut Found) -> Option<Reason> {
        let states = self.done.tables.get(&table_there(action)?);
        let there: HashMap<ColumnId, ColumnType> = states
            .into_iter()
            .flat_map(|states| &states.last)
            .map(|column| (column.id, column.kind))
            .collect();
        if !read_there(action).iter().all(|id| there.contains_key(id)) {
            return Some(Reason::Unknown);
        }
        let same = |own: &ColumnId, other: &ColumnId| {
            let kinds = live.kinds.get(own).zip(there.get(other));
            kinds.is_some_and(|(own, other)| own.says_as(*other))
        };
        let (good, take) = match action {
            Action::Lookup { pairs, take, .. } => {
                let good = pairs.iter().all(|pair| same(&pair.own, &pair.other));
                (good, take.as_slice())
            }
            Action::Rule {
                rule: Rule::Exists { column, there, .. },
                ..
            } => (same(column, there), &[][..]),
            _ => return None,
        };
        if !good {
            return Some(Reason::Type);
        }
        for Taken { from, to } in take {
            if let Some(kind) = there.get(from) {
                // At the end of its table, a column without a type is text.
                let kind = if kind.is_raw() {
                    ColumnType::Text
                } else {
                    *kind
                };
                found.insert(to.id, kind);
            }
        }
        None
    }

    /// Does a step, or says why it does not work with the columns before it.
    fn step(&mut self, action: &Action, live: &mut Live, found: &mut Found) -> Option<Reason> {
        let kinds = &live.kinds;
        let used = columns_of(action);
        if !used.iter().all(|id| kinds.contains_key(id)) {
            return Some(Reason::Unknown);
        }
        let all = |ids: &[ColumnId], good: fn(ColumnType) -> bool| {
            ids.iter()
                .all(|id| kinds.get(id).is_some_and(|kind| good(*kind)))
        };
        let good = match action {
            Action::Clean { columns, .. } => all(columns, ColumnType::is_text),
            Action::Cut { column, .. } => all(&[*column], ColumnType::is_text),
            // They speak about what the file says, so they come before the type.
            Action::Missing { column, .. }
            | Action::Replace { column, .. }
            | Action::SetType { column, .. } => all(&[*column], ColumnType::is_raw),
            Action::Fill { columns } => all(columns, ColumnType::is_raw),
            // A number of a spreadsheet does not say how a person writes it until it has a type.
            Action::Join { columns, .. } => all(columns, |kind| !kind.is_raw()),
            Action::Formula { formula, to } => {
                let kind = calculated(formula, kinds);
                if let Some(kind) = kind {
                    let known = used.iter().filter_map(|id| Some((*id, *kinds.get(id)?)));
                    found.extend(known);
                    found.insert(to.id, kind);
                }
                kind.is_some()
            }
            Action::Filter { condition, .. } => fits(condition, kinds, 0),
            Action::Duplicates { keep, .. } => keep
                .column()
                .is_none_or(|column| all(&[column], ColumnType::has_order)),
            Action::Rule { rule, .. } => {
                let good: fn(ColumnType) -> bool = match rule {
                    Rule::NotEmpty { .. } | Rule::Unique { .. } => |_| true,
                    Rule::Range { .. } => ColumnType::has_order,
                    Rule::Like { .. } | Rule::Email { .. } => |kind| kind == ColumnType::Text,
                    // How a value of a file is written is not known before it has a type.
                    Rule::List { .. } | Rule::Exists { .. } => |kind| !kind.is_raw(),
                };
                // The type says how to compare the values.
                let known = used.iter().filter_map(|id| Some((*id, *kinds.get(id)?)));
                found.extend(known);
                all(&used, good)
            }
            Action::Unpivot { columns, .. } => {
                together(columns.iter().filter_map(|id| kinds.get(id).copied())).is_some()
            }
            Action::Group { figures, .. } => figures.iter().all(|figure| {
                let from = figure.column.and_then(|id| kinds.get(&id).copied());
                summarized(figure.what, from).is_some()
            }),
            Action::Pivot { value, several, .. } => {
                summarized(one_of(*several), kinds.get(value).copied()).is_some()
            }
            Action::Rename { .. }
            | Action::Remove { .. }
            | Action::Copy { .. }
            | Action::Lookup { .. }
            | Action::Split { .. } => true,
        };
        if !good {
            return Some(Reason::Type);
        }
        if let Some(reason) = self.bring(action, live, found) {
            return Some(reason);
        }
        let gone = match action {
            Action::Remove { columns } | Action::Split { columns, .. } => columns.len(),
            _ => 0,
        };
        if gone == live.columns.len() {
            return Some(Reason::List);
        }
        if !live.has_place(action) {
            return Some(Reason::SameName);
        }
        let is_filled = used.iter().any(|id| self.filled.contains(id));
        if matches!(action, Action::Fill { .. }) {
            if is_filled {
                return Some(Reason::Filled);
            }
            self.filled.extend(used);
        } else if is_filled && !action.changes_shape() {
            self.filled.extend(made_by(action).iter().map(|new| new.id));
        }
        live.apply(action, found);
        None
    }

    /// Checks what a step says, without the columns before it.
    fn action(&mut self, table: &Table, step: StepId, action: &Action) {
        let place = Place::Step(step);
        let used = columns_of(action);
        self.need(used.is_empty() || good_list(&used), place, Reason::List);
        match action {
            Action::Rename { name, .. } => self.need(is_good(name), place, Reason::Name),
            Action::Remove { columns }
            | Action::Clean { columns, .. }
            | Action::Fill { columns }
            | Action::Unpivot { columns, .. } => {
                self.need(!columns.is_empty(), place, Reason::List);
            }
            Action::Missing { .. } | Action::Replace { .. } | Action::Copy { .. } => {}
            Action::Join { columns, .. } => self.need(columns.len() > 1, place, Reason::List),
            Action::Formula { formula, .. } => {
                self.need(!formula.is_too_large(), place, Reason::TooDeep);
            }
            Action::Cut { at, to, .. } => {
                let good = to.len() > 1 && *at != Separator::Nothing;
                self.need(good, place, Reason::List);
            }
            Action::SetType { to, .. } => {
                let good = match to {
                    TypeChoice::Decimal { scale, .. } => (1..=limits::DIGITS).contains(scale),
                    TypeChoice::Date {
                        formats,
                        short_years,
                    }
                    | TypeChoice::DateTime {
                        formats,
                        short_years,
                    } => good_list(formats) && short_years.is_none_or(ShortYears::is_valid),
                    _ => true,
                };
                self.need(good, place, Reason::Type);
            }
            Action::Filter { condition, .. } => self.condition(condition, place, 0),
            // Rows that say the same in every column have no largest value.
            Action::Duplicates { columns, keep } => {
                let good = !columns.is_empty() || keep.column().is_none();
                self.need(good, place, Reason::List);
            }
            Action::Rule { rule, otherwise } => {
                let good = match rule {
                    Rule::Unique { columns } => !columns.is_empty(),
                    Rule::Range { least, most, .. } => least.is_some() || most.is_some(),
                    _ => true,
                };
                // There is no value to take away from a row that has none, or that says the same as another one.
                let can = rule.value_column().is_some() || *otherwise != Misfits::Empty;
                self.need(good && can, place, Reason::List);
            }
            Action::Lookup { pairs, take, .. } => {
                let others: Vec<ColumnId> = pairs.iter().map(|pair| pair.other).collect();
                let from: Vec<ColumnId> = take.iter().map(|taken| taken.from).collect();
                self.need(good_list(&others) && good_list(&from), place, Reason::List);
            }
            Action::Group { columns, figures } => {
                let speaks =
                    |figure: &Figure| figure.column.is_some() || figure.what == Summary::Count;
                let good = good_list(columns) && !figures.is_empty() && figures.iter().all(speaks);
                self.need(good, place, Reason::List);
            }
            Action::Pivot { columns, to, .. } => {
                self.need(!columns.is_empty() && !to.is_empty(), place, Reason::List);
            }
            Action::Split {
                into,
                key,
                columns: moved,
                ..
            } => {
                let good = !key.is_empty() && !moved.is_empty();
                self.need(good, place, Reason::List);
                let other = self.recipe.tables.iter().find(|other| other.id == *into);
                let linked = other.is_some_and(|other| {
                    other.input
                        == Input::Split {
                            table: table.id,
                            step,
                        }
                });
                self.need(linked, place, Reason::Unknown);
            }
        }
    }

    fn condition(&mut self, condition: &Condition, place: Place, depth: usize) {
        if depth > limits::DEPTH {
            self.fault(place, Reason::TooDeep);
            return;
        }
        if let Condition::All { of } | Condition::Any { of } = condition {
            self.need(!of.is_empty(), place, Reason::List);
            for part in of {
                self.condition(part, place, depth + 1);
            }
        }
    }

    fn relation(&mut self, relation: &Relation) {
        let place = Place::Relation(relation.id);
        self.id(relation.id.0, place);
        let last = |id: &TableId| self.done.tables.get(id).map(|states| states.last.clone());
        let (Some(from), Some(to)) = (last(&relation.from), last(&relation.to)) else {
            self.fault(place, Reason::Unknown);
            return;
        };
        self.need(good_list(&relation.columns), place, Reason::List);
        if !relation.columns.iter().all(|id| self.columns.contains(id)) {
            self.fault(place, Reason::Unknown);
            return;
        }
        let there = |id: &ColumnId| from.iter().any(|known| known.id == *id);
        if !relation.columns.iter().all(there) {
            let reason = Reason::Unknown;
            self.done.broken.push(Fault { place, reason });
            return;
        }
        let key = self
            .recipe
            .tables
            .iter()
            .find(|table| table.id == relation.to)
            .and_then(|table| match &table.key {
                Some(Key::Columns { columns }) => Some(columns.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let kind = |columns: &[Column], id: &ColumnId| {
            columns
                .iter()
                .find(|column| column.id == *id)
                .map(|column| match column.kind {
                    // A column that nobody gave a type is a text in the result.
                    ColumnType::Raw => ColumnType::Text,
                    kind => kind,
                })
        };
        let same = key.len() == relation.columns.len()
            && relation
                .columns
                .iter()
                .zip(&key)
                .all(|(from_id, to_id)| kind(&from, from_id) == kind(&to, to_id));
        if !same {
            let reason = Reason::Key;
            self.done.broken.push(Fault { place, reason });
        } else if !can_choose(self.recipe, relation) {
            let reason = Reason::Partner;
            self.done.broken.push(Fault { place, reason });
        }
    }
}

/// True when a relation can do what it says with rows that refer to nothing.
///
/// A reference that names the row, or that must have a value, cannot become empty. A new row of the other table only has
/// its key, so nothing else there can need a value, and its key cannot refer to one more table.
#[must_use]
pub fn can_choose(recipe: &Recipe, relation: &Relation) -> bool {
    let table = |id: TableId| recipe.tables.iter().find(|table| table.id == id);
    match relation.without_partner {
        None | Some(WithoutPartner::SetAside) => true,
        Some(WithoutPartner::Empty) => table(relation.from).is_some_and(|from| {
            let key = match &from.key {
                Some(Key::Columns { columns }) => columns.as_slice(),
                _ => &[],
            };
            let mut needed = key.iter().chain(&from.required);
            !needed.any(|column| relation.columns.contains(column))
        }),
        Some(WithoutPartner::Add) => table(relation.to).is_some_and(|to| {
            let Some(Key::Columns { columns }) = &to.key else {
                return false;
            };
            let mut others = recipe.relations.iter().filter(|other| other.from == to.id);
            to.required.iter().all(|column| columns.contains(column))
                && !others.any(|other| other.columns.iter().any(|id| columns.contains(id)))
        }),
    }
}

/// True when the columns of a condition have types that it can compare.
fn fits(condition: &Condition, kinds: &HashMap<ColumnId, ColumnType>, depth: usize) -> bool {
    let is = |column: &ColumnId, good: fn(ColumnType) -> bool| {
        kinds.get(column).is_some_and(|kind| good(*kind))
    };
    match condition {
        Condition::All { of } | Condition::Any { of } => {
            depth <= limits::DEPTH && of.iter().all(|part| fits(part, kinds, depth + 1))
        }
        Condition::Contains { column, .. } => is(column, ColumnType::is_text),
        Condition::AtLeast { column, .. } | Condition::AtMost { column, .. } => {
            is(column, ColumnType::has_order)
        }
        Condition::Empty { .. }
        | Condition::NotEmpty { .. }
        | Condition::OneOf { .. }
        | Condition::NotOneOf { .. } => true,
    }
}

/// The columns of another table that an action reads.
#[must_use]
pub fn read_there(action: &Action) -> Vec<ColumnId> {
    match action {
        Action::Lookup { pairs, take, .. } => {
            let pairs = pairs.iter().map(|pair| pair.other);
            pairs.chain(take.iter().map(|taken| taken.from)).collect()
        }
        Action::Rule {
            rule: Rule::Exists { there, .. },
            ..
        } => vec![*there],
        _ => Vec::new(),
    }
}

/// The type of the result of a formula. `None` when it does not work with the types of its columns.
fn calculated(formula: &Formula, kinds: &HashMap<ColumnId, ColumnType>) -> Option<ColumnType> {
    // How a value of a file is written is not known before it has a type.
    let typed = |id: ColumnId| kinds.get(&id).copied().filter(|kind| !kind.is_raw());
    kinds::check(formula, &typed).ok()
}

/// The columns of its own table that an action uses. A condition can use one of them many times.
#[must_use]
pub fn columns_of(action: &Action) -> Vec<ColumnId> {
    match action {
        Action::Rename { column, .. }
        | Action::Missing { column, .. }
        | Action::Replace { column, .. }
        | Action::SetType { column, .. }
        | Action::Copy { column, .. }
        | Action::Cut { column, .. } => vec![*column],
        Action::Remove { columns }
        | Action::Clean { columns, .. }
        | Action::Join { columns, .. }
        | Action::Fill { columns }
        | Action::Unpivot { columns, .. } => columns.clone(),
        Action::Filter { condition, .. } => {
            let mut found = BTreeSet::new();
            visit(condition, 0, &mut |condition| {
                found.extend(column_of(condition));
            });
            found.into_iter().collect()
        }
        Action::Duplicates { columns, keep } => {
            columns.iter().copied().chain(keep.column()).collect()
        }
        Action::Rule { rule, .. } => rule.columns(),
        Action::Lookup { pairs, .. } => pairs.iter().map(|pair| pair.own).collect(),
        Action::Formula { formula, .. } => formula.columns(),
        Action::Group { columns, figures } => {
            let mut seen: HashSet<ColumnId> = columns.iter().copied().collect();
            let from = figures.iter().filter_map(|figure| figure.column);
            let from = from.filter(|column| seen.insert(*column));
            let from: Vec<ColumnId> = from.collect();
            columns.iter().copied().chain(from).collect()
        }
        Action::Pivot {
            columns,
            label,
            value,
            ..
        } => columns.iter().chain([label, value]).copied().collect(),
        Action::Split { key, columns, .. } => key.iter().chain(columns).copied().collect(),
    }
}

const fn column_of(condition: &Condition) -> Option<ColumnId> {
    match condition {
        Condition::All { .. } | Condition::Any { .. } => None,
        Condition::Empty { column }
        | Condition::NotEmpty { column }
        | Condition::OneOf { column, .. }
        | Condition::NotOneOf { column, .. }
        | Condition::Contains { column, .. }
        | Condition::AtLeast { column, .. }
        | Condition::AtMost { column, .. } => Some(*column),
    }
}

/// Visits a condition and its parts. Parts that are too deep are a fault, so they are left out here.
fn visit(condition: &Condition, depth: usize, see: &mut impl FnMut(&Condition)) {
    see(condition);
    if let Condition::All { of } | Condition::Any { of } = condition {
        for part in of.iter().take_while(|_| depth <= limits::DEPTH) {
            visit(part, depth + 1, see);
        }
    }
}

/// The values that an action needs.
#[must_use]
pub fn values_of(action: &Action) -> Vec<(ValueId, ValueKind)> {
    match action {
        Action::Missing { words, .. } => vec![(*words, ValueKind::Texts)],
        Action::Replace { pairs, .. } => vec![(*pairs, ValueKind::Pairs)],
        Action::Pivot { labels, .. } => vec![(*labels, ValueKind::Texts)],
        Action::Rule { rule, .. } => rules::values_of(rule),
        Action::Formula { formula, .. } => {
            let values = formula.values().into_iter();
            values.map(|value| (value, ValueKind::Text)).collect()
        }
        Action::SetType { to, .. } => match to {
            TypeChoice::Boolean { words: Some(words) } => vec![(*words, ValueKind::Texts)],
            _ => Vec::new(),
        },
        Action::Filter { condition, .. } => {
            let mut found = Vec::new();
            visit(condition, 0, &mut |condition| match condition {
                Condition::OneOf { values, .. } | Condition::NotOneOf { values, .. } => {
                    found.push((*values, ValueKind::Texts));
                }
                Condition::Contains { text, .. } => found.push((*text, ValueKind::Text)),
                Condition::AtLeast { limit, .. } | Condition::AtMost { limit, .. } => {
                    found.push((*limit, ValueKind::Text));
                }
                _ => {}
            });
            found
        }
        Action::Rename { .. }
        | Action::Remove { .. }
        | Action::Clean { .. }
        | Action::Copy { .. }
        | Action::Join { .. }
        | Action::Cut { .. }
        | Action::Fill { .. }
        | Action::Duplicates { .. }
        | Action::Lookup { .. }
        | Action::Unpivot { .. }
        | Action::Group { .. }
        | Action::Split { .. } => Vec::new(),
    }
}

/// What is wrong with the values of a step, for columns as they are before it.
fn bad_value(action: &Action, columns: &[Column], private: &Private) -> Option<Reason> {
    let there = |(id, kind): (ValueId, ValueKind)| {
        let value = private.values.get(&id);
        value.is_some_and(|value| value.kind() == kind)
    };
    if !values_of(action).into_iter().all(there) {
        return Some(Reason::NoValues);
    }
    let fits = |column: &ColumnId, texts: &[String]| {
        let known = columns.iter().find(|known| known.id == *column);
        // A column that is not there is another fault.
        known.is_none_or(|known| {
            let mut texts = texts.iter();
            texts.all(|text| value_of(known.kind, text).as_ref() == Some(text))
        })
    };
    let texts = |id: &ValueId| match private.values.get(id) {
        Some(Value::Texts(texts)) => texts.as_slice(),
        Some(Value::Text(text)) => std::slice::from_ref(text),
        _ => &[],
    };
    let condition = match action {
        Action::Filter { condition, .. } => condition,
        Action::Rule { rule, .. } => {
            let good = match rule {
                Rule::Range {
                    column,
                    least,
                    most,
                } => {
                    let mut limits = least.iter().chain(most);
                    limits.all(|limit| fits(column, texts(limit)))
                }
                Rule::List { column, values } => {
                    !texts(values).is_empty() && fits(column, texts(values))
                }
                Rule::Like { shapes, .. } => {
                    let shapes = texts(shapes);
                    let is_shape = |text: &String| *text == rules::shape(text);
                    !shapes.is_empty() && shapes.iter().all(is_shape)
                }
                _ => true,
            };
            return (!good).then_some(Reason::Value);
        }
        Action::Pivot {
            label, to, labels, ..
        } => {
            let Some(Value::Texts(texts)) = private.values.get(labels) else {
                return Some(Reason::NoValues);
            };
            let good = texts.len() == to.len() && good_list(texts) && fits(label, texts);
            return (!good).then_some(Reason::Value);
        }
        Action::Formula { formula, .. } => {
            return (!formula.has_good_values(private)).then_some(Reason::Value);
        }
        _ => return None,
    };
    let mut wrong = None;
    visit(condition, 0, &mut |condition| {
        let (column, values) = match condition {
            Condition::OneOf { column, values } | Condition::NotOneOf { column, values } => {
                (column, values)
            }
            Condition::AtLeast { column, limit } | Condition::AtMost { column, limit } => {
                (column, limit)
            }
            Condition::Contains { text, .. } => {
                if !private.values.get(text).is_some_and(Value::can_be_searched) {
                    wrong = Some(Reason::NoValues);
                }
                return;
            }
            _ => return,
        };
        if !fits(column, texts(values)) {
            wrong = Some(Reason::Value);
        }
    });
    wrong
}

/// All values that a recipe uses, also in steps that are off.
#[must_use]
pub fn used_values(recipe: &Recipe) -> BTreeSet<ValueId> {
    recipe
        .tables
        .iter()
        .flat_map(|table| &table.steps)
        .flat_map(|step| values_of(&step.action))
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        ColumnType, Fault, Place, Reason, bad_value, check, check_with, limits, readable,
        used_values,
    };
    use crate::about::About;
    use crate::formula::{Formula, Function, Literal};
    use crate::ids::{AreaId, ColumnId, ProjectId, RelationId, SourceId, StepId, TableId, ValueId};
    use crate::private::{Private, Value};
    use crate::reading::number::Mark;
    use crate::reading::{JsonFormat, JsonTable, Reading, RowName};
    use crate::recipe::{
        Action, Area, AreaColumn, Clean, Condition, Conflicts, Existing, FORMAT, FileFormat, Input,
        InputColumn, Key, Match, Misfits, NewColumn, Recipe, Relation, RowChoice, RowChoices, Rule,
        Separator, Side, Source, Step, Table, Taken, TypeChoice, WithoutPartner,
    };

    fn step(id: u32, action: Action) -> Step {
        Step {
            id: StepId(id),
            off: false,
            open: false,
            action,
        }
    }

    #[test]
    fn a_header_names_one_column_of_its_table() {
        let double = Reason::SameName;
        let of_area = |change: &dyn Fn(&mut Area)| {
            let mut recipe = orders();
            change(&mut recipe.sources[0].areas[0]);
            check(&recipe).err().unwrap_or_default()
        };
        let area = |reason| [fault(Place::Area(AreaId(2)), reason)];
        let also = |name: &str| vec![name.to_owned()];
        assert!(of_area(&|area| area.columns[0].also = also("Number")).is_empty());
        assert_eq!(
            of_area(&|area| area.columns[0].also = also("Amount")),
            area(double)
        );
        assert_eq!(
            of_area(&|area| area.columns[0].also = also("order ")),
            area(double)
        );
        assert_eq!(
            of_area(&|area| area.columns[0].also = also(" ")),
            area(double)
        );
        assert_eq!(of_area(&|area| area.ignored = also("CITY")), area(double));
        let long = "x".repeat(limits::TEXT + 1);
        assert!(!of_area(&|area| area.ignored = also(&long)).is_empty());
        assert!(!of_area(&|area| area.columns[0].never = also(&long)).is_empty());
        assert!(of_area(&|area| area.columns[0].never = also("Amount")).is_empty());
        let many = vec!["Total".to_owned(); limits::COLUMNS + 1];
        assert!(!of_area(&|area| area.columns[0].never.clone_from(&many)).is_empty());
    }

    #[test]
    fn a_table_is_found_by_its_first_headers_before_the_other_ones() {
        let mut recipe = orders();
        let area = &mut recipe.sources[0].areas[0];
        area.columns[0].also = vec!["Number".to_owned()];
        area.columns[1].also = vec!["Client".to_owned()];
        let places = |headers: &[&str]| {
            let headers: Vec<String> = headers.iter().map(|&one| one.to_owned()).collect();
            area.places(&headers)
        };
        assert_eq!(
            places(&["client", "NUMBER", "amount", "city"]),
            [Some(1), Some(0), Some(3), Some(2)]
        );
        assert_eq!(
            places(&["Number", "Order", "Client"]),
            [Some(1), Some(2), None, None]
        );
    }

    #[test]
    fn a_header_in_another_writing_is_only_taken_when_no_other_one_fits() {
        let mut recipe = orders();
        let area = &mut recipe.sources[0].areas[0];
        for (column, header) in
            area.columns
                .iter_mut()
                .zip(["Order ID", "Order date", "Total", "Total %"])
        {
            column.header = header.to_owned();
        }
        let places = |area: &Area, headers: &[&str]| {
            let headers: Vec<String> = headers.iter().map(|&one| one.to_owned()).collect();
            area.places(&headers)
        };
        let other = ["total", "order_date", "OrderID", "Total_%"];
        assert_eq!(places(area, &other), [Some(2), Some(1), Some(0), Some(3)]);
        // Two of them can be the column, so nobody knows which one.
        let two = ["order_id", "OrderID", "Order date", "Total"];
        assert_eq!(places(area, &two), [None, Some(2), Some(3), None]);
        area.ignored = vec!["order_id".to_owned()];
        assert_eq!(places(area, &two), [Some(1), Some(2), Some(3), None]);
    }

    /// Orders whose customers move to their own table.
    pub(crate) fn orders() -> Recipe {
        let names = ["order", "customer", "city", "amount"];
        let columns = |first: u32| (first..).map(ColumnId).zip(names);
        Recipe {
            format: FORMAT,
            id: ProjectId(7),
            name: "Orders".to_owned(),
            next_id: 100,
            destination: None,
            copies: Vec::new(),
            sources: vec![Source {
                id: SourceId(1),
                name: "orders".to_owned(),
                format: FileFormat::Book {},
                folder: false,
                areas: vec![Area {
                    id: AreaId(2),
                    sheet: Some("Sheet".to_owned()),
                    header_rows: 1,
                    columns: columns(3)
                        .map(|(id, name)| AreaColumn::new(id, name.to_uppercase()))
                        .collect(),
                    rows: RowChoices {
                        hidden_rows: RowChoice::Keep,
                        doubtful_totals: RowChoice::Keep,
                        single_cells: RowChoice::SetAside,
                    },
                    file: None,
                    open: Vec::new(),
                    ignored: Vec::new(),
                    positions: Vec::new(),
                }],
            }],
            tables: vec![
                Table {
                    id: TableId(20),
                    name: "customers".to_owned(),
                    input: Input::Split {
                        table: TableId(10),
                        step: StepId(16),
                    },
                    steps: vec![step(
                        21,
                        Action::Rename {
                            column: ColumnId(13),
                            name: "town".to_owned(),
                        },
                    )],
                    key: Some(Key::Columns {
                        columns: vec![ColumnId(12)],
                    }),
                    required: Vec::new(),
                    notes: Vec::new(),
                    refused: Vec::new(),
                    existing: Existing::default(),
                    about: About::default(),
                },
                Table {
                    id: TableId(10),
                    name: "orders".to_owned(),
                    input: Input::Areas {
                        areas: vec![AreaId(2)],
                        columns: columns(11)
                            .map(|(id, name)| InputColumn {
                                id,
                                name: name.to_owned(),
                                from: vec![ColumnId(id.0 - 8)],
                            })
                            .collect(),
                    },
                    steps: vec![
                        step(
                            15,
                            Action::SetType {
                                column: ColumnId(14),
                                to: TypeChoice::Decimal {
                                    mark: Mark::Comma,
                                    scale: 2,
                                    unit: None,
                                },
                                misfits: Misfits::SetAside,
                            },
                        ),
                        step(
                            16,
                            Action::Split {
                                into: TableId(20),
                                key: vec![ColumnId(12)],
                                columns: vec![ColumnId(13)],
                                conflicts: Some(Conflicts::MostCommon),
                            },
                        ),
                    ],
                    key: Some(Key::Columns {
                        columns: vec![ColumnId(11)],
                    }),
                    required: Vec::new(),
                    notes: Vec::new(),
                    refused: Vec::new(),
                    existing: Existing::default(),
                    about: About::default(),
                },
            ],
            relations: vec![Relation {
                id: RelationId(30),
                from: TableId(10),
                columns: vec![ColumnId(12)],
                to: TableId(20),
                without_partner: Some(WithoutPartner::SetAside),
            }],
        }
    }

    fn faults(change: impl FnOnce(&mut Recipe)) -> Vec<Fault> {
        let mut recipe = orders();
        change(&mut recipe);
        check(&recipe).err().unwrap_or_default()
    }

    /// What is broken in a recipe without faults.
    fn broken(change: impl FnOnce(&mut Recipe)) -> Vec<Fault> {
        let mut recipe = orders();
        change(&mut recipe);
        check(&recipe).expect("the recipe has no faults").broken
    }

    fn fault(place: Place, reason: Reason) -> Fault {
        Fault { place, reason }
    }

    fn new(id: u32, name: &str) -> NewColumn {
        NewColumn {
            id: ColumnId(id),
            name: name.to_owned(),
        }
    }

    /// The columns of the orders at the end, in one line.
    fn line(recipe: &Recipe) -> String {
        let checked = check(recipe).expect("the recipe has no faults");
        let columns = &checked.tables[&TableId(10)].last;
        let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
        names.join(" ")
    }

    fn add(recipe: &mut Recipe, action: Action) {
        recipe.tables[1].steps.insert(1, step(40, action));
    }

    #[test]
    fn the_columns_follow_the_steps() {
        let checked = check(&orders()).expect("the recipe is good");
        assert_eq!(checked.order, [TableId(10), TableId(20)]);
        let names = |table| {
            let columns = &checked.tables[&TableId(table)].last;
            let names: Vec<&str> = columns.iter().map(|column| column.name.as_str()).collect();
            names.join(" ")
        };
        assert_eq!(names(10), "order customer amount");
        assert_eq!(names(20), "customer town");
        let states = &checked.tables[&TableId(10)];
        assert_eq!(states.start[3].kind, ColumnType::Raw);
        let table = &orders().tables[1];
        assert_eq!(states.after(table, 0), states.start);
        assert_eq!(
            states.after(table, 1)[3].kind,
            ColumnType::Decimal { scale: 2 }
        );
        assert_eq!(states.after(table, table.steps.len()), states.last);
    }

    /// Makes a column from a function and some columns.
    fn calculate(function: Function, columns: &[u32]) -> Action {
        let of = columns.iter().map(|&column| Formula::Column {
            column: ColumnId(column),
        });
        Action::Formula {
            formula: Formula::Call {
                function,
                of: of.collect(),
            },
            to: new(41, "result"),
        }
    }

    #[test]
    fn a_formula_makes_a_column_with_its_type() {
        let mut recipe = orders();
        let amount = orders().tables[1].input.clone();
        let Input::Areas { columns, .. } = amount else {
            panic!("the orders come from a file");
        };
        let (amount, city) = (columns[3].id.0, columns[2].id.0);
        add(
            &mut recipe,
            calculate(Function::Multiply, &[amount, amount]),
        );
        let checked = check(&recipe).expect("the recipe has no faults");
        assert_eq!(checked.broken, []);
        let last = &checked.tables[&TableId(10)].last;
        let made = last.iter().find(|column| column.id == ColumnId(41));
        assert_eq!(made.unwrap().kind, ColumnType::Decimal { scale: 4 });
        let broken_type = [fault(Place::Step(StepId(40)), Reason::Type)];
        // A column without a type, and one that is not a number.
        for column in [city, 0] {
            let of = if column == 0 {
                vec![]
            } else {
                vec![amount, column]
            };
            let found = broken(|recipe| add(recipe, calculate(Function::Add, &of)));
            assert_eq!(found, broken_type);
        }
    }

    #[test]
    fn a_formula_with_a_bad_private_value_does_nothing() {
        let compare = |kind| Action::Formula {
            formula: Formula::Value {
                value: ValueId(9),
                kind,
                scale: 1,
            },
            to: new(41, "result"),
        };
        for (kind, text, good) in [
            (Literal::Number, "12.5", true),
            (Literal::Number, "twelve", false),
            (Literal::Text, "twelve", true),
        ] {
            let mut private = Private::default();
            private
                .values
                .insert(ValueId(9), Value::Text(text.to_owned()));
            let before = bad_value(&compare(kind), &[], &private);
            assert_eq!(before.is_none(), good, "{text}");
        }
        let missing = bad_value(&compare(Literal::Text), &[], &Private::default());
        assert_eq!(missing, Some(Reason::NoValues));
    }

    #[test]
    fn a_formula_that_is_too_deep_is_refused() {
        let mut formula = Formula::Number {
            digits: "1".to_owned(),
        };
        for _ in 0..60 {
            formula = Formula::Call {
                function: Function::Abs,
                of: vec![formula],
            };
        }
        let to = new(41, "result");
        let found = faults(|recipe| add(recipe, Action::Formula { formula, to }));
        assert!(found.contains(&fault(Place::Step(StepId(40)), Reason::TooDeep)));
    }

    #[test]
    fn only_the_tables_of_a_folder_have_the_name_of_the_file() {
        let list = [fault(Place::Area(AreaId(2)), Reason::List)];
        assert_eq!(faults(|recipe| recipe.sources[0].folder = true), list);
        let file = Some(ColumnId(50));
        assert_eq!(
            faults(|recipe| recipe.sources[0].areas[0].file = file),
            list
        );
        let as_column = |recipe: &mut Recipe| {
            recipe.sources[0].folder = true;
            recipe.sources[0].areas[0].file = file;
            if let Input::Areas { columns, .. } = &mut recipe.tables[0].input {
                columns.push(InputColumn {
                    id: ColumnId(51),
                    name: "File".to_owned(),
                    from: vec![ColumnId(50)],
                });
            }
        };
        assert_eq!(faults(as_column), []);
        let twice = |recipe: &mut Recipe| {
            recipe.sources[0].folder = true;
            recipe.sources[0].areas[0].file = Some(ColumnId(3));
        };
        assert!(faults(twice).contains(&fault(Place::Area(AreaId(2)), Reason::Id)));
    }

    #[test]
    fn a_recipe_that_asks_for_too_much_work_is_refused_at_once() {
        let many = |count: u32| (100..100 + count).map(ColumnId).collect::<Vec<_>>();
        let wide = |recipe: &mut Recipe, count: u32| {
            recipe.next_id = 1_000_000;
            for id in many(count) {
                let column = AreaColumn::new(id, String::new());
                recipe.sources[0].areas[0].columns.push(column);
            }
        };
        let place = orders().sources[0].areas[0].id;
        assert_eq!(
            faults(|recipe| wide(recipe, 5_000)),
            [fault(Place::Area(place), Reason::TooMany)]
        );
        let found = faults(|recipe| {
            for id in 0..5_000 {
                let columns = many(5_000);
                let action = Action::Remove { columns };
                recipe.tables[1].steps.push(step(10_000 + id, action));
            }
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].reason, Reason::TooMany);
    }

    #[test]
    fn a_text_without_letters_is_not_searched() {
        let mut recipe = orders();
        let text = ValueId(41);
        let column = ColumnId(11);
        let condition = Condition::Contains { column, text };
        let keep = true;
        add(&mut recipe, Action::Filter { keep, condition });
        let mut private = Private::default();
        for (value, missing) in [(" \u{301} ", 1), ("a", 0)] {
            private.values.insert(text, Value::Text(value.to_owned()));
            let checked = check_with(&recipe, &private).expect("no faults");
            assert_eq!(checked.broken.len(), missing);
        }
    }

    #[test]
    fn a_limit_that_is_not_of_the_type_breaks_only_its_step() {
        let mut recipe = orders();
        let limit = ValueId(41);
        let column = ColumnId(14);
        let condition = Condition::AtLeast { column, limit };
        let keep = true;
        add(&mut recipe, Action::Filter { keep, condition });
        let mut private = Private::default();
        let mut reasons = |limit_text: &str| {
            let text = Value::Text(limit_text.to_owned());
            private.values.insert(limit, text);
            let checked = check_with(&recipe, &private).expect("no faults");
            let mut steps = checked.usable(&recipe).tables[1].steps.iter();
            let off = steps.any(|step| step.off);
            assert_eq!(off, !checked.broken.is_empty());
            checked.broken.first().map(|fault| fault.reason)
        };
        assert_eq!(reasons("12"), None);
        assert_eq!(reasons("0.0000000000000000001"), Some(Reason::Value));
        assert_eq!(reasons("many"), Some(Reason::Value));
    }

    #[test]
    fn parts_that_do_not_fit_are_faults() {
        assert_eq!(
            faults(|recipe| recipe.format = 9),
            [fault(Place::Recipe, Reason::Format)]
        );
        assert_eq!(
            faults(|recipe| recipe.name = "a\u{202e}b".to_owned()),
            [fault(Place::Recipe, Reason::Name)]
        );
        assert_eq!(
            faults(|recipe| recipe.tables[0].name = "ORDERS".to_owned()),
            [fault(Place::Table(TableId(10)), Reason::SameName)]
        );
        assert_eq!(
            faults(|recipe| recipe.next_id = 30),
            [fault(Place::Relation(RelationId(30)), Reason::Id)]
        );
        // A split that is off gives no rows to the other table, and its columns stay.
        assert_eq!(
            broken(|recipe| recipe.tables[1].steps[1].off = true),
            [fault(Place::Table(TableId(20)), Reason::Unknown)]
        );
        assert_eq!(
            broken(|recipe| recipe.relations[0].columns = vec![ColumnId(11), ColumnId(12)]),
            [fault(Place::Relation(RelationId(30)), Reason::Key)]
        );
    }

    #[test]
    fn a_new_column_without_a_type_can_refer_to_a_text() {
        let first = |recipe: &mut Recipe| {
            let action = Action::Cut {
                column: ColumnId(12),
                at: Separator::Dash,
                from: Side::Start,
                to: vec![new(41, "first"), new(42, "second")],
            };
            recipe.tables[1].steps.insert(0, step(40, action));
            recipe.relations[0].columns = vec![ColumnId(41)];
        };
        assert_eq!(broken(first), []);
    }

    #[test]
    fn new_columns_are_beside_the_ones_they_come_from() {
        let mut recipe = orders();
        let steps = [
            Action::Copy {
                column: ColumnId(14),
                to: new(41, "copy"),
            },
            Action::Cut {
                column: ColumnId(11),
                at: Separator::Dash,
                from: Side::Start,
                to: vec![new(42, "year"), new(43, "number")],
            },
            Action::Join {
                columns: vec![ColumnId(14), ColumnId(41)],
                between: Separator::Space,
                to: new(44, "both"),
            },
        ];
        let place = recipe.tables[1].steps.len() - 1;
        for (id, action) in (50..).zip(steps) {
            recipe.tables[1].steps.insert(place, step(id, action));
        }
        // They were added at the same place, so the last one is the first step.
        assert_eq!(line(&recipe), "order year number customer amount copy");
        let checked = check(&recipe).expect("good");
        let at = fault(Place::Step(StepId(52)), Reason::Unknown);
        assert_eq!(checked.broken, [at]);
        recipe.tables[1].steps[place..place + 3].reverse();
        assert_eq!(line(&recipe), "order year number customer amount copy both");
        let checked = check(&recipe).expect("good");
        let kinds = checked.tables[&TableId(10)].last.iter();
        let kinds: Vec<_> = kinds.map(|column| column.kind).skip(4).collect();
        let decimal = ColumnType::Decimal { scale: 2 };
        assert_eq!(kinds, [decimal, decimal, ColumnType::Raw]);
        assert_eq!(checked.usable(&recipe), &recipe);
    }

    #[test]
    fn a_step_that_lost_its_column_does_nothing_and_waits() {
        let mut recipe = orders();
        let remove = Action::Remove {
            columns: vec![ColumnId(14), ColumnId(11)],
        };
        add(&mut recipe, remove);
        let after = Action::Rename {
            column: ColumnId(14),
            name: "price".to_owned(),
        };
        recipe.tables[1].steps.insert(2, step(41, after));
        recipe.tables[1].required = vec![ColumnId(12), ColumnId(14)];
        let checked = check(&recipe).expect("the recipe has no faults");
        let table = fault(Place::Table(TableId(10)), Reason::Unknown);
        let at = fault(Place::Step(StepId(41)), Reason::Unknown);
        assert_eq!(checked.broken, [at, table]);
        let usable = checked.usable(&recipe);
        let table = &usable.tables[1];
        let off: Vec<bool> = table.steps.iter().map(|step| step.off).collect();
        assert_eq!(off, [false, false, true, false]);
        assert_eq!((&table.key, &table.required), (&None, &vec![ColumnId(12)]));
        // What is left has nothing broken, and the same columns.
        let again = check(usable).expect("the recipe has no faults");
        assert_eq!((again.broken, again.tables), (Vec::new(), checked.tables));
    }

    #[test]
    fn two_columns_never_have_the_same_name() {
        let at = |reason| [fault(Place::Step(StepId(40)), reason)];
        let copy = |id, name| Action::Copy {
            column: ColumnId(11),
            to: new(id, name),
        };
        assert_eq!(broken(|recipe| add(recipe, copy(41, "copy"))), []);
        let same = broken(|recipe| add(recipe, copy(41, "CITY")));
        assert_eq!(same, at(Reason::SameName));
        let rename = |name: &str| Action::Rename {
            column: ColumnId(11),
            name: name.to_owned(),
        };
        assert_eq!(broken(|recipe| add(recipe, rename("ORDER"))), []);
        let same = broken(|recipe| add(recipe, rename("City")));
        assert_eq!(same, at(Reason::SameName));
        // The name is free after the column that had it is gone.
        let free = broken(|recipe| {
            recipe.tables[1].steps.push(step(40, rename("City")));
        });
        assert_eq!(free, []);
        // The ids and the names count also in a step that does nothing.
        for (id, name, reason) in [(200, "copy", Reason::Id), (41, " ", Reason::Name)] {
            let found = faults(|recipe| {
                add(recipe, copy(id, name));
                recipe.tables[1].steps[1].off = true;
            });
            assert_eq!(found, at(reason));
        }
    }

    fn rule(rule: Rule, otherwise: Misfits) -> Action {
        Action::Rule { rule, otherwise }
    }

    fn exists(column: u32, there: u32) -> Rule {
        Rule::Exists {
            column: ColumnId(column),
            table: TableId(50),
            there: ColumnId(there),
        }
    }

    #[test]
    fn a_json_file_has_short_and_different_paths() {
        let with = |tables: Vec<JsonTable>| {
            faults(|recipe| {
                let read = JsonFormat { tables };
                recipe.sources[0].format = FileFormat::Json { read };
            })
        };
        let of = |path: &str, name: RowName| JsonTable {
            path: path.to_owned(),
            name,
        };
        let named = |column: &str| RowName::Column {
            column: column.to_owned(),
        };
        let place = Place::Source(orders().sources[0].id);
        let good = vec![
            of("", RowName::Position {}),
            of("lines", named("id")),
            of("tags", RowName::None {}),
        ];
        assert_eq!(with(good), []);
        let twice = vec![of("lines", named("id")), of("lines", RowName::None {})];
        assert_eq!(with(twice), [fault(place, Reason::SameName)]);
        let long = "a".repeat(limits::TEXT + 1);
        for table in [of(&long, RowName::None {}), of("lines", named(&long))] {
            assert_eq!(with(vec![table]), [fault(place, Reason::Name)]);
        }
        let many = 0..=limits::LISTS;
        let many = many.map(|number| of(&number.to_string(), RowName::None {}));
        assert_eq!(with(many.collect()), [fault(place, Reason::TooMany)]);
    }

    #[test]
    fn a_position_is_a_column_of_its_own_table() {
        let with = |id: ColumnId| {
            faults(|recipe| {
                recipe.sources[0].areas[0].positions = vec![id];
            })
        };
        let area = orders().sources[0].areas[0].clone();
        assert_eq!(with(area.columns[0].id), []);
        let place = Place::Area(area.id);
        assert_eq!(with(ColumnId(999)), [fault(place, Reason::Unknown)]);
    }

    #[test]
    fn a_rule_needs_a_column_whose_values_it_can_read() {
        let limit = |column| Rule::Range {
            column: ColumnId(column),
            least: Some(ValueId(9)),
            most: None,
        };
        let list = |column| Rule::List {
            column: ColumnId(column),
            values: ValueId(9),
        };
        let email = |column| Rule::Email {
            column: ColumnId(column),
        };
        let filled = |column| Rule::NotEmpty {
            column: ColumnId(column),
        };
        let once = |columns: &[u32]| Rule::Unique {
            columns: columns.iter().copied().map(ColumnId).collect(),
        };
        // The column 14 has a type after the first step, and the column 13 never has one.
        for (then, reason) in [
            (limit(14), None),
            (limit(13), Some(Reason::Type)),
            (list(14), None),
            (list(13), Some(Reason::Type)),
            (email(14), Some(Reason::Type)),
            (filled(13), None),
            (once(&[13, 14]), None),
        ] {
            let found = broken(|recipe| {
                let step = step(40, rule(then.clone(), Misfits::SetAside));
                recipe.tables[1].steps.insert(1, step);
            });
            let wanted: Vec<_> = reason
                .map(|reason| fault(Place::Step(StepId(40)), reason))
                .into_iter()
                .collect();
            assert_eq!(found, wanted, "{then:?}");
        }
        let nobody = faults(|recipe| add(recipe, rule(filled(99), Misfits::SetAside)));
        assert_eq!(nobody, [fault(Place::Step(StepId(40)), Reason::Unknown)]);
    }

    #[test]
    fn a_rule_without_a_limit_or_a_column_is_refused() {
        let nothing = Rule::Range {
            column: ColumnId(14),
            least: None,
            most: None,
        };
        let filled = Rule::NotEmpty {
            column: ColumnId(13),
        };
        let none = Rule::Unique {
            columns: Vec::new(),
        };
        for (then, otherwise) in [
            (nothing, Misfits::SetAside),
            (none, Misfits::SetAside),
            // A missing value cannot be made empty.
            (filled, Misfits::Empty),
        ] {
            let found = faults(|recipe| add(recipe, rule(then.clone(), otherwise)));
            let wanted = fault(Place::Step(StepId(40)), Reason::List);
            assert!(found.contains(&wanted), "{then:?}");
        }
    }

    #[test]
    fn a_rule_can_look_in_another_table() {
        let with = |then: Rule| {
            let mut recipe = with_cities();
            recipe.tables[1].steps[1].action = rule(then, Misfits::Empty);
            recipe
        };
        let recipe = with(exists(13, 51));
        let checked = check(&recipe).expect("the recipe has no faults");
        // Texts of files are compared only after the person said that they are texts.
        let at = |reason| [fault(Place::Step(StepId(40)), reason)];
        assert_eq!(checked.broken, at(Reason::Type));
        assert_eq!(readable(&recipe, TableId(10)), [TableId(50)]);
        let typed = |id, column| {
            let to = TypeChoice::Text {};
            let misfits = Misfits::SetAside;
            let column = ColumnId(column);
            step(
                id,
                Action::SetType {
                    column,
                    to,
                    misfits,
                },
            )
        };
        let mut good = recipe;
        good.tables[1].steps.insert(1, typed(60, 13));
        let checked = check(&good).expect("the recipe has no faults");
        assert_eq!(checked.broken, []);
        assert_eq!(checked.order[0], TableId(50));
        let mut other = good.clone();
        other.tables[1].steps[2].action = rule(exists(13, 52), Misfits::Empty);
        let checked = check(&other).expect("the recipe has no faults");
        assert_eq!(checked.broken, at(Reason::Type));
        let columns = vec![ColumnId(51)];
        let gone = step(61, Action::Remove { columns });
        good.tables[2].steps.push(gone);
        let checked = check(&good).expect("the recipe has no faults");
        assert_eq!(checked.broken, at(Reason::Unknown));
    }

    #[test]
    fn a_rule_has_values_that_can_be_right() {
        let amount = super::Column {
            id: ColumnId(14),
            name: "amount".to_owned(),
            kind: ColumnType::Decimal { scale: 2 },
        };
        let name = super::Column {
            id: ColumnId(13),
            name: "name".to_owned(),
            kind: ColumnType::Text,
        };
        let good = |then: Rule, value: Value| {
            let mut private = Private::default();
            private.values.insert(ValueId(9), value);
            let action = rule(then, Misfits::Stop);
            let columns = [amount.clone(), name.clone()];
            bad_value(&action, &columns, &private).is_none()
        };
        let text = |text: &str| Value::Text(text.to_owned());
        let texts = |texts: &[&str]| Value::Texts(texts.iter().map(ToString::to_string).collect());
        let most = || Rule::Range {
            column: ColumnId(14),
            least: None,
            most: Some(ValueId(9)),
        };
        assert!(good(most(), text("12.5")));
        assert!(!good(most(), text("twelve")));
        let list = |column| Rule::List {
            column: ColumnId(column),
            values: ValueId(9),
        };
        assert!(good(list(14), texts(&["1", "2.5"])));
        assert!(!good(list(14), texts(&["1", "a"])));
        assert!(good(list(13), texts(&["1", "a"])));
        assert!(!good(list(13), texts(&[])));
        let like = || Rule::Like {
            column: ColumnId(13),
            shapes: ValueId(9),
        };
        assert!(good(like(), texts(&["A-0000"])));
        assert!(
            !good(like(), texts(&["B-1234"])),
            "an example is not a shape"
        );
        assert!(!good(like(), texts(&[])));
    }

    #[test]
    fn a_column_gets_the_values_from_above_one_time() {
        let fill = |column| Action::Fill {
            columns: vec![ColumnId(column)],
        };
        let copy = Action::Copy {
            column: ColumnId(11),
            to: new(41, "copy"),
        };
        let with = |second: Action| {
            let copy = copy.clone();
            move |recipe: &mut Recipe| {
                for (id, action) in (50..).zip([fill(11), copy, second]) {
                    recipe.tables[1].steps.push(step(id, action));
                }
            }
        };
        assert_eq!(broken(with(fill(12))), []);
        for column in [11, 41] {
            let at = fault(Place::Step(StepId(52)), Reason::Filled);
            assert_eq!(broken(with(fill(column))), [at]);
        }
        // It works with what the file says, so it comes before the type.
        let at = fault(Place::Step(StepId(40)), Reason::Type);
        assert_eq!(broken(|recipe| add(recipe, fill(14))), [at]);
    }

    #[test]
    fn a_cut_needs_a_place_and_several_columns() {
        let cut = |at, count: u32| Action::Cut {
            column: ColumnId(11),
            at,
            from: Side::Start,
            to: (41..41 + count)
                .map(|id| new(id, &format!("part {id}")))
                .collect(),
        };
        let at = |reason| vec![fault(Place::Step(StepId(40)), reason)];
        for (at, count, found) in [
            (Separator::Comma, 2, Vec::new()),
            (Separator::Comma, 1, at(Reason::List)),
            (Separator::Nothing, 2, at(Reason::List)),
            (Separator::Comma, 21, at(Reason::TooMany)),
        ] {
            assert_eq!(faults(|recipe| add(recipe, cut(at, count))), found);
        }
    }

    #[test]
    fn many_steps_over_a_wide_table_are_checked_quickly() {
        let mut recipe = orders();
        recipe.next_id = 100_000;
        let ids = || (1_000..4_900).map(ColumnId);
        let area = &mut recipe.sources[0].areas[0].columns;
        area.extend(ids().map(|id| AreaColumn::new(ColumnId(id.0 + 10_000), String::new())));
        if let Input::Areas { columns, .. } = &mut recipe.tables[1].input {
            columns.extend(ids().map(|id| InputColumn {
                id,
                name: format!("column {}", id.0),
                from: vec![ColumnId(id.0 + 10_000)],
            }));
        }
        for id in ids() {
            let action = Action::Clean {
                columns: vec![id],
                how: Clean {
                    spaces: true,
                    accents: false,
                    case: None,
                },
            };
            recipe.tables[1].steps.push(step(20_000 + id.0, action));
        }
        let start = std::time::Instant::now();
        assert_eq!(check(&recipe).expect("good").broken, []);
        assert!(start.elapsed().as_secs() < 5);
    }

    #[test]
    fn a_step_needs_columns_of_the_right_type() {
        let at = |reason| fault(Place::Step(StepId(40)), reason);
        // The column already has a type, so its text is gone.
        assert_eq!(
            broken(|recipe| add(
                recipe,
                Action::Missing {
                    column: ColumnId(14),
                    words: ValueId(41)
                }
            )),
            [at(Reason::Type)]
        );
        assert_eq!(
            faults(|recipe| add(
                recipe,
                Action::Remove {
                    columns: vec![ColumnId(5)]
                }
            )),
            [at(Reason::Unknown)]
        );
        let limit = |column| Action::Filter {
            keep: true,
            condition: Condition::AtLeast {
                column: ColumnId(column),
                limit: ValueId(41),
            },
        };
        assert_eq!(broken(|recipe| add(recipe, limit(11))), [at(Reason::Type)]);
        assert_eq!(broken(|recipe| add(recipe, limit(14))), []);
        let duplicates = |columns: &[u32], column| Action::Duplicates {
            columns: columns.iter().copied().map(ColumnId).collect(),
            keep: crate::recipe::Kept::Largest {
                column: ColumnId(column),
            },
        };
        let text = broken(|recipe| add(recipe, duplicates(&[11], 13)));
        assert_eq!(text, [at(Reason::Type)]);
        // Equal rows have the same value, so it cannot decide.
        for columns in [&[][..], &[14]] {
            let found = faults(|recipe| add(recipe, duplicates(columns, 14)));
            assert_eq!(found, [at(Reason::List)], "{columns:?}");
        }
        assert_eq!(broken(|recipe| add(recipe, duplicates(&[11, 12], 14))), []);
        let mut deep = Condition::Empty {
            column: ColumnId(11),
        };
        for _ in 0..20 {
            deep = Condition::All { of: vec![deep] };
        }
        assert_eq!(
            faults(|recipe| add(
                recipe,
                Action::Filter {
                    keep: true,
                    condition: deep
                }
            )),
            [at(Reason::TooDeep)]
        );
    }

    /// The orders with a table of cities (50 to 52), and a step that brings its last column to the orders.
    pub(crate) fn with_cities() -> Recipe {
        let mut recipe = orders();
        let column = |id: u32, name: &str, from| InputColumn {
            id: ColumnId(id),
            name: name.to_owned(),
            from: vec![ColumnId(from)],
        };
        recipe.tables.push(Table {
            id: TableId(50),
            name: "cities".to_owned(),
            input: Input::Areas {
                areas: vec![AreaId(2)],
                columns: vec![column(51, "city", 5), column(52, "people", 6)],
            },
            steps: vec![step(
                53,
                Action::SetType {
                    column: ColumnId(52),
                    to: TypeChoice::Integer {
                        mark: Mark::Point,
                        unit: None,
                    },
                    misfits: Misfits::SetAside,
                },
            )],
            key: None,
            required: Vec::new(),
            notes: Vec::new(),
            refused: Vec::new(),
            existing: Existing::default(),
            about: About::default(),
        });
        add(&mut recipe, lookup(13, 51, 52));
        recipe
    }

    /// Finds the partner by one pair, and brings one column as the new column 41.
    fn lookup(own: u32, other: u32, from: u32) -> Action {
        Action::Lookup {
            table: TableId(50),
            pairs: vec![Match {
                own: ColumnId(own),
                other: ColumnId(other),
            }],
            take: vec![Taken {
                from: ColumnId(from),
                to: new(41, "people"),
            }],
        }
    }

    #[test]
    fn a_column_of_another_table_comes_with_its_type() {
        let recipe = with_cities();
        let checked = check(&recipe).expect("the recipe has no faults");
        assert!(checked.broken.is_empty());
        assert_eq!(
            checked.order,
            [TableId(50), TableId(10), TableId(20)],
            "a table comes after the one that it reads"
        );
        assert_eq!(line(&recipe), "order customer people amount");
        let states = &checked.tables[&TableId(10)];
        let kind = |columns: &[super::Column]| {
            let found = columns.iter().find(|column| column.id == ColumnId(41));
            found.map(|column| column.kind)
        };
        assert_eq!(kind(&states.last), Some(ColumnType::Integer));
        assert_eq!(
            kind(&states.after(&recipe.tables[1], 2)),
            Some(ColumnType::Integer)
        );
        assert_eq!(kind(&states.after(&recipe.tables[1], 1)), None);
    }

    #[test]
    fn a_change_in_the_other_table_can_break_the_step() {
        let broken = |change: fn(&mut Recipe)| {
            let mut recipe = with_cities();
            change(&mut recipe);
            check(&recipe).expect("the recipe has no faults").broken
        };
        let at = |reason| fault(Place::Step(StepId(40)), reason);
        let gone = broken(|recipe| {
            let columns = vec![ColumnId(52)];
            recipe.tables[2]
                .steps
                .push(step(54, Action::Remove { columns }));
        });
        assert_eq!(gone, [at(Reason::Unknown)]);
        let typed = broken(|recipe| {
            recipe.tables[1].steps[1].action = lookup(13, 52, 51);
        });
        assert_eq!(typed, [at(Reason::Type)]);
        let named = broken(|recipe| {
            if let Action::Lookup { take, .. } = &mut recipe.tables[1].steps[1].action {
                take[0].to.name = "Customer".to_owned();
            }
        });
        assert_eq!(named, [at(Reason::SameName)]);
    }

    #[test]
    fn a_table_reads_only_what_does_not_wait_for_it() {
        let recipe = with_cities();
        assert_eq!(readable(&recipe, TableId(10)), [TableId(50)]);
        assert_eq!(
            readable(&recipe, TableId(20)),
            [TableId(10), TableId(50)],
            "a table of a split can read the table that it comes from"
        );
        assert_eq!(readable(&recipe, TableId(50)), []);
        let mut circle = with_cities();
        let back = Action::Lookup {
            table: TableId(20),
            pairs: vec![Match {
                own: ColumnId(51),
                other: ColumnId(12),
            }],
            take: vec![Taken {
                from: ColumnId(13),
                to: new(56, "town"),
            }],
        };
        circle.tables[2].steps.push(step(55, back));
        let found = check(&circle).err().unwrap_or_default();
        assert!(found.contains(&fault(Place::Table(TableId(50)), Reason::Circle)));
        let mut off = circle;
        off.tables[2].steps[1].off = true;
        assert!(check(&off).is_ok(), "a step that is off reads nothing");
    }

    #[test]
    fn a_step_cannot_read_what_no_table_has() {
        let faults = |change: fn(&mut Action)| {
            let mut recipe = with_cities();
            change(&mut recipe.tables[1].steps[1].action);
            check(&recipe).err().unwrap_or_default()
        };
        let step = Place::Step(StepId(40));
        let other = |action: &mut Action, id| {
            if let Action::Lookup { table, .. } = action {
                *table = id;
            }
        };
        assert!(
            faults(|action| *action = lookup(13, 51, 14)).contains(&fault(step, Reason::Unknown))
        );
        assert!(
            faults(|action| {
                if let Action::Lookup { take, .. } = action {
                    take.clear();
                }
            })
            .contains(&fault(step, Reason::List))
        );
        let mut gone = with_cities();
        other(&mut gone.tables[1].steps[1].action, TableId(99));
        let table = Place::Table(TableId(10));
        let found = check(&gone).err().unwrap_or_default();
        assert!(found.contains(&fault(table, Reason::Unknown)));
        let mut own = with_cities();
        other(&mut own.tables[1].steps[1].action, TableId(10));
        let found = check(&own).err().unwrap_or_default();
        assert!(found.contains(&fault(table, Reason::Circle)));
    }

    #[test]
    fn two_tables_cannot_need_each_other() {
        let found = faults(|recipe| {
            recipe.tables[1].input = Input::Split {
                table: TableId(20),
                step: StepId(21),
            };
        });
        assert!(found.contains(&fault(Place::Table(TableId(10)), Reason::Circle)));
    }

    #[test]
    fn a_step_without_its_values_is_found() {
        let mut recipe = orders();
        let words = ValueId(41);
        let to = TypeChoice::Boolean { words: Some(words) };
        add(
            &mut recipe,
            Action::SetType {
                column: ColumnId(13),
                to: to.clone(),
                misfits: Misfits::Stop,
            },
        );
        assert!(check(&recipe).is_ok());
        assert_eq!(
            used_values(&recipe).into_iter().collect::<Vec<_>>(),
            [words]
        );
        let broken = |private: &Private| check_with(&recipe, private).expect("no faults").broken;
        let missing = [fault(Place::Step(StepId(40)), Reason::NoValues)];
        let mut private = Private::default();
        assert_eq!(broken(&private), missing);
        assert_eq!(Reading::of(&to, &private), None);
        private.values.insert(words, Value::Text("x".to_owned()));
        assert_eq!(broken(&private), missing);
        private
            .values
            .insert(words, Value::Texts(vec!["x".to_owned()]));
        assert_eq!(broken(&private), []);
        assert!(Reading::of(&to, &private).is_some());
    }
}
