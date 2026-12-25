//! Checks a recipe, and says which columns each table has after each step.
//!
//! The engine, the interface and the dictionary of a database all use this answer, so they never disagree.

use crate::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId, ValueId};
use crate::names::is_good;
use crate::private::{Private, Value, ValueKind};
use crate::reading::date::ShortYears;
use crate::recipe::{Action, Condition, FORMAT, Input, Key, Recipe, Relation, Table, TypeChoice};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Limits of a recipe. A recipe can come from another person, so everything has one.
pub mod limits {
    /// Bytes of the file.
    pub const FILE: usize = 16 * 1024 * 1024;
    /// Sources, tables and relations, each.
    pub const PARTS: usize = 500;
    /// Columns of a table.
    pub const COLUMNS: usize = 4_000;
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
    /// Digits of an exact number.
    pub const DIGITS: u8 = 18;
    /// Rows of a header.
    pub const HEADER: u8 = 2;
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

    /// True for values with a smallest and a largest one that a person expects.
    const fn has_order(self) -> bool {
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

/// The columns of a table at its start and at its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct States {
    /// The columns at the start.
    pub start: Vec<Column>,
    /// The columns of the result.
    pub last: Vec<Column>,
}

impl States {
    /// The columns after the first steps of the table. They are not kept for each step, because a wide table with a
    /// type for each column would need the square of its columns.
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
            apply(&step.action, &mut columns);
        }
        Cow::Owned(columns)
    }
}

/// Changes the columns as a step does.
fn apply(action: &Action, columns: &mut Vec<Column>) {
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
        Action::Clean { .. }
        | Action::Missing { .. }
        | Action::Replace { .. }
        | Action::Filter { .. } => {}
    }
}

/// A recipe without faults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// The columns of each table.
    pub tables: BTreeMap<TableId, States>,
    /// The tables in an order where each one comes after the tables that it needs.
    pub order: Vec<TableId>,
}

/// Where a fault is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Conditions are too deep.
    TooDeep,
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

/// The first part with more than its limit.
fn too_large(recipe: &Recipe) -> Option<Place> {
    let parts = [
        recipe.sources.len(),
        recipe.tables.len(),
        recipe.relations.len(),
    ];
    if parts.iter().any(|&count| count > limits::PARTS) {
        return Some(Place::Recipe);
    }
    for source in &recipe.sources {
        if source.areas.len() > limits::PARTS {
            return Some(Place::Source(source.id));
        }
        for area in &source.areas {
            if area.columns.len() > limits::COLUMNS || area.header_rows > limits::HEADER {
                return Some(Place::Area(area.id));
            }
        }
    }
    let mut work = 0_usize;
    for table in &recipe.tables {
        let columns = match &table.input {
            Input::Areas { columns, .. } => columns.len(),
            // It has at most the columns of the other table.
            Input::Split { .. } => limits::COLUMNS,
        };
        if columns > limits::COLUMNS || table.steps.len() > limits::STEPS {
            return Some(Place::Table(table.id));
        }
        for step in &table.steps {
            work = work.saturating_add(columns * (1 + columns_of(&step.action).len()));
            if work > limits::WORK {
                return Some(Place::Step(step.id));
            }
        }
    }
    None
}

/// Checks everything that does not need the private part.
///
/// # Errors
///
/// All faults that were found.
pub fn check(recipe: &Recipe) -> Result<Checked, Vec<Fault>> {
    let mut checker = Checker {
        recipe,
        faults: Vec::new(),
        ids: HashSet::new(),
        columns: HashSet::new(),
        areas: HashSet::new(),
        homes: HashMap::new(),
        done: Checked::default(),
    };
    // Nothing else looks at a recipe that is too large, because the work grows with all sizes together.
    match too_large(recipe) {
        Some(place) => checker.fault(place, Reason::TooMany),
        None => checker.recipe(),
    }
    if checker.faults.is_empty() {
        Ok(checker.done)
    } else {
        Err(checker.faults)
    }
}

struct Checker<'a> {
    recipe: &'a Recipe,
    faults: Vec<Fault>,
    /// Numbers of ids that are used by parts which are not columns.
    ids: HashSet<u32>,
    /// Ids of columns that were created somewhere.
    columns: HashSet<ColumnId>,
    areas: HashSet<AreaId>,
    /// The table of a file that has each column.
    homes: HashMap<ColumnId, AreaId>,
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
    }

    fn sources(&mut self) {
        for source in &self.recipe.sources {
            let place = Place::Source(source.id);
            self.id(source.id.0, place);
            self.need(is_good(&source.name), place, Reason::Name);
            for area in &source.areas {
                let place = Place::Area(area.id);
                self.id(area.id.0, place);
                self.areas.insert(area.id);
                self.need(!area.columns.is_empty(), place, Reason::List);
                for column in &area.columns {
                    self.new_column(column.id, place);
                    self.homes.insert(column.id, area.id);
                    let short = column.header.chars().count() <= limits::TEXT;
                    self.need(short, place, Reason::Name);
                }
            }
        }
    }

    /// Checks each table after the tables that it needs.
    fn tables(&mut self) {
        let mut open: Vec<&'a Table> = self.recipe.tables.iter().collect();
        while !open.is_empty() {
            let before = open.len();
            open.retain(|table| {
                let ready = match &table.input {
                    Input::Areas { .. } => true,
                    Input::Split { table, .. } => self.done.tables.contains_key(table),
                };
                if ready {
                    let states = self.table(table);
                    self.done.tables.insert(table.id, states);
                    self.done.order.push(table.id);
                }
                !ready
            });
            if open.len() == before {
                for table in open {
                    let reason = match &table.input {
                        Input::Split { table: other, .. }
                            if !self.recipe.tables.iter().any(|table| table.id == *other) =>
                        {
                            Reason::Unknown
                        }
                        _ => Reason::Circle,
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
        let mut last = start.clone();
        for step in &table.steps {
            self.id(step.id.0, Place::Step(step.id));
            if !step.off {
                self.action(table, step.id, &step.action, &last);
                apply(&step.action, &mut last);
                self.need(!last.is_empty(), Place::Step(step.id), Reason::List);
                if matches!(step.action, Action::Rename { .. }) {
                    self.names(&last, Place::Step(step.id));
                }
            }
        }
        let states = States {
            start,
            last: last.clone(),
        };
        match &table.key {
            Some(Key::Columns { columns }) => {
                self.need(good_list(columns), place, Reason::List);
                self.known(columns, &last, place);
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
        self.known(&table.required, &last, place);
        for note in &table.notes {
            self.known(note.column.as_slice(), &last, place);
            let short = note.text.chars().count() <= limits::TEXT;
            self.need(short, place, Reason::Name);
        }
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
                let found = parent.and_then(|parent| {
                    let place = parent.steps.iter().position(|found| found.id == *step)?;
                    let before = self.done.tables.get(other)?.after(parent, place);
                    let step = parent.steps.get(place).filter(|step| !step.off)?;
                    Some((&step.action, before))
                });
                let Some((
                    Action::Split {
                        into, key, columns, ..
                    },
                    before,
                )) = found
                else {
                    self.fault(place, Reason::Unknown);
                    return Vec::new();
                };
                let moved = key
                    .iter()
                    .chain(columns)
                    .filter_map(|id| before.iter().find(|column| column.id == *id).cloned())
                    .collect();
                self.need(*into == table.id, place, Reason::Unknown);
                moved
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

    /// Checks that the columns are there.
    fn known(&mut self, ids: &[ColumnId], columns: &[Column], place: Place) {
        let there: HashSet<ColumnId> = columns.iter().map(|column| column.id).collect();
        let known = ids.iter().all(|id| there.contains(id));
        self.need(known, place, Reason::Unknown);
    }

    /// Checks a step with the columns before it.
    fn action(&mut self, table: &Table, step: StepId, action: &Action, columns: &[Column]) {
        let place = Place::Step(step);
        let used = columns_of(action);
        self.need(used.is_empty() || good_list(&used), place, Reason::List);
        self.known(&used, columns, place);
        let raw = |id: &ColumnId| {
            columns
                .iter()
                .find(|column| column.id == *id)
                .is_none_or(|column| column.kind == ColumnType::Raw)
        };
        match action {
            Action::Rename { .. } => {}
            Action::Remove { columns: removed } => {
                self.need(!removed.is_empty(), place, Reason::List);
            }
            Action::Clean {
                columns: cleaned, ..
            } => {
                self.need(!cleaned.is_empty(), place, Reason::List);
                let text = cleaned.iter().all(|id| {
                    columns
                        .iter()
                        .find(|column| column.id == *id)
                        .is_none_or(|column| column.kind.is_text())
                });
                self.need(text, place, Reason::Type);
            }
            // They speak about what the file says, so they come before the type.
            Action::Missing { column, .. } | Action::Replace { column, .. } => {
                let good = raw(column);
                self.need(good, place, Reason::Type);
            }
            Action::SetType { column, to, .. } => {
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
                let good = good && raw(column);
                self.need(good, place, Reason::Type);
            }
            Action::Filter { condition, .. } => self.condition(condition, columns, place, 0),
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

    fn condition(&mut self, condition: &Condition, columns: &[Column], place: Place, depth: usize) {
        if depth > limits::DEPTH {
            self.fault(place, Reason::TooDeep);
            return;
        }
        let kind = |id: &ColumnId| {
            columns
                .iter()
                .find(|column| column.id == *id)
                .map(|column| column.kind)
        };
        match condition {
            Condition::All { of } | Condition::Any { of } => {
                self.need(!of.is_empty(), place, Reason::List);
                for part in of {
                    self.condition(part, columns, place, depth + 1);
                }
            }
            Condition::Contains { column, .. } => {
                let good = kind(column).is_none_or(ColumnType::is_text);
                self.need(good, place, Reason::Type);
            }
            Condition::AtLeast { column, .. } | Condition::AtMost { column, .. } => {
                let good = kind(column).is_none_or(ColumnType::has_order);
                self.need(good, place, Reason::Type);
            }
            Condition::Empty { .. }
            | Condition::NotEmpty { .. }
            | Condition::OneOf { .. }
            | Condition::NotOneOf { .. } => {}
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
        self.known(&relation.columns, &from, place);
        self.need(good_list(&relation.columns), place, Reason::List);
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
                .map(|column| column.kind)
        };
        let same = key.len() == relation.columns.len()
            && relation
                .columns
                .iter()
                .zip(&key)
                .all(|(from_id, to_id)| kind(&from, from_id) == kind(&to, to_id));
        self.need(same, place, Reason::Key);
    }
}

/// The columns that an action uses. A condition can use one of them many times.
#[must_use]
pub fn columns_of(action: &Action) -> Vec<ColumnId> {
    match action {
        Action::Rename { column, .. }
        | Action::Missing { column, .. }
        | Action::Replace { column, .. }
        | Action::SetType { column, .. } => vec![*column],
        Action::Remove { columns } | Action::Clean { columns, .. } => columns.clone(),
        Action::Filter { condition, .. } => {
            let mut found = BTreeSet::new();
            visit(condition, 0, &mut |condition| {
                found.extend(column_of(condition));
            });
            found.into_iter().collect()
        }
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
        Action::SetType {
            to: TypeChoice::Boolean { words: Some(words) },
            ..
        } => vec![(*words, ValueKind::Texts)],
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
        _ => Vec::new(),
    }
}

/// True when a condition looks for this value inside of texts.
fn searches(action: &Action, value: ValueId) -> bool {
    let mut found = false;
    if let Action::Filter { condition, .. } = action {
        visit(condition, 0, &mut |condition| {
            found |= matches!(condition, Condition::Contains { text, .. } if *text == value);
        });
    }
    found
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

/// The steps that cannot work, because the private part does not have their values, or has an empty text to look for. A recipe of another person
/// arrives like this. Such a step must stop, because doing nothing would give a wrong result without a sign.
#[must_use]
pub fn steps_without_values(recipe: &Recipe, private: &Private) -> Vec<(TableId, StepId, ValueId)> {
    let mut found = Vec::new();
    for table in &recipe.tables {
        for step in table.steps.iter().filter(|step| !step.off) {
            for (id, kind) in values_of(&step.action) {
                let value = private.values.get(&id);
                let good = value.is_some_and(|value| value.kind() == kind);
                let searched = searches(&step.action, id);
                if !good || (searched && !value.is_some_and(Value::can_be_searched)) {
                    found.push((table.id, step.id, id));
                }
            }
        }
    }
    found
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{ColumnType, Fault, Place, Reason, check, steps_without_values, used_values};
    use crate::ids::{AreaId, ColumnId, ProjectId, RelationId, SourceId, StepId, TableId, ValueId};
    use crate::private::{Private, Value};
    use crate::reading::Reading;
    use crate::reading::number::Mark;
    use crate::recipe::{
        Action, Area, AreaColumn, Condition, Conflicts, FORMAT, FileFormat, Input, InputColumn,
        Key, Misfits, Recipe, Relation, RowChoice, RowChoices, Source, Step, Table, TypeChoice,
        WithoutPartner,
    };

    fn step(id: u32, action: Action) -> Step {
        Step {
            id: StepId(id),
            off: false,
            open: false,
            action,
        }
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
            sources: vec![Source {
                id: SourceId(1),
                name: "orders".to_owned(),
                format: FileFormat::Book {},
                areas: vec![Area {
                    id: AreaId(2),
                    sheet: Some("Sheet".to_owned()),
                    header_rows: 1,
                    columns: columns(3)
                        .map(|(id, name)| AreaColumn {
                            id,
                            header: name.to_uppercase(),
                        })
                        .collect(),
                    rows: RowChoices {
                        hidden_rows: RowChoice::Keep,
                        doubtful_totals: RowChoice::Keep,
                        single_cells: RowChoice::SetAside,
                    },
                    open: Vec::new(),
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
                                conflicts: Conflicts::MostCommon,
                            },
                        ),
                    ],
                    key: Some(Key::Columns {
                        columns: vec![ColumnId(11)],
                    }),
                    required: Vec::new(),
                    notes: Vec::new(),
                },
            ],
            relations: vec![Relation {
                id: RelationId(30),
                from: TableId(10),
                columns: vec![ColumnId(12)],
                to: TableId(20),
                without_partner: WithoutPartner::SetAside,
            }],
        }
    }

    fn faults(change: impl FnOnce(&mut Recipe)) -> Vec<Fault> {
        let mut recipe = orders();
        change(&mut recipe);
        check(&recipe).err().unwrap_or_default()
    }

    fn fault(place: Place, reason: Reason) -> Fault {
        Fault { place, reason }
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

    #[test]
    fn a_recipe_that_asks_for_too_much_work_is_refused_at_once() {
        let many = |count: u32| (100..100 + count).map(ColumnId).collect::<Vec<_>>();
        let wide = |recipe: &mut Recipe, count: u32| {
            recipe.next_id = 1_000_000;
            for id in many(count) {
                recipe.sources[0].areas[0].columns.push(AreaColumn {
                    id,
                    header: String::new(),
                });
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
            assert_eq!(steps_without_values(&recipe, &private).len(), missing);
        }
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
        assert!(
            faults(|recipe| recipe.tables[1].steps[1].off = true)
                .contains(&fault(Place::Table(TableId(20)), Reason::Unknown))
        );
        assert!(
            faults(|recipe| recipe.relations[0].columns = vec![ColumnId(11), ColumnId(12)])
                .contains(&fault(Place::Relation(RelationId(30)), Reason::Key))
        );
    }

    #[test]
    fn a_step_needs_columns_of_the_right_type() {
        let at = |reason| fault(Place::Step(StepId(40)), reason);
        // The column already has a type, so its text is gone.
        assert_eq!(
            faults(|recipe| add(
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
        assert_eq!(faults(|recipe| add(recipe, limit(11))), [at(Reason::Type)]);
        assert_eq!(faults(|recipe| add(recipe, limit(14))), []);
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
        let missing = [(TableId(10), StepId(40), words)];
        let mut private = Private::default();
        assert_eq!(steps_without_values(&recipe, &private), missing);
        assert_eq!(Reading::of(&to, &private), None);
        private.values.insert(words, Value::Text("x".to_owned()));
        assert_eq!(steps_without_values(&recipe, &private), missing);
        private
            .values
            .insert(words, Value::Texts(vec!["x".to_owned()]));
        assert_eq!(steps_without_values(&recipe, &private), []);
        assert!(Reading::of(&to, &private).is_some());
    }
}
