//! The rows of a copy, in the working data. Nothing here goes to a destination.

use crate::RunError;
use crate::prepare::Snapshot;
use crate::protect::plan::{Calculated, Column, CopiedKey, Plan, Planned, Someone};
use crate::relations::key;
use ds_engine::Work;
use ds_engine::copied::{self, CopiedRow, CopyWriter};
use ds_engine::export::{texts, with_people};
use ds_engine::facts::spread;
use ds_engine::who::{self, Hop};
use ds_protect::change::{Shift, period, range, start};
use ds_protect::invent::invented;
use ds_protect::key::{Key, Purpose};
use ds_protect::links::calculate;
use ds_protect::number::Exact;
use ds_recipe::check::ColumnType;
use ds_recipe::copies::{Language, Method, ProtectedCopy};
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::rules::Promise;
use std::collections::{BTreeMap, BTreeSet};

/// The start of the names of the copied tables.
const COPIED: &str = "c";
/// The first part of the name of a row that has no person. No space of identifiers has this name.
const ROW: &str = "row";

/// A finished table of the project.
#[derive(Clone, Copy, Debug)]
pub struct Original<'a> {
    /// The working table.
    pub name: &'a str,
    /// Its rows.
    pub rows: u64,
}

/// The finished tables of a project.
pub type Originals<'a> = BTreeMap<TableId, Original<'a>>;

/// What the copy cannot say as it should. Each one has the number of its rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    /// Values that a method cannot change, such as a date that would be after the year 9999.
    pub without_value: Vec<(ColumnId, u64)>,
    /// Values that kept a rule of the project and do not keep it anymore.
    pub rules: Vec<(ColumnId, u64)>,
    /// Rows with the same key as another one.
    pub key: u64,
    /// Rows where a value that must be unique is there again.
    pub repeated: Vec<(ColumnId, u64)>,
}

/// The first value of a column, before and after. It is only for the screen: it never goes into a file or a record.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Example {
    /// The original.
    pub before: String,
    /// The value in the copy.
    pub after: Option<String>,
}

impl std::fmt::Debug for Example {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Example")
    }
}

/// A copied table in the working data.
#[derive(Clone, Debug)]
pub struct Copied {
    /// The table in the order of the original, for the measurement.
    pub name: String,
    /// Its rows.
    pub rows: u64,
    /// What is wrong.
    pub faults: Faults,
    /// An example of each column that has a value.
    pub examples: BTreeMap<ColumnId, Example>,
}

/// Makes all tables of a copy. A table that stays at home only gets the people of its rows, because its identifiers can
/// be inside the texts of other tables.
///
/// # Errors
///
/// When the snapshot is not whole, the engine fails or the work was stopped.
pub fn make(
    work: &Work,
    snapshot: &Snapshot,
    (copy, key): (&ProtectedCopy, &Key),
    plan: &Plan,
    originals: &Originals<'_>,
) -> Result<BTreeMap<TableId, Copied>, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let mut made = BTreeMap::new();
    for table in plan.tables.iter().chain(&plan.at_home) {
        let original = *originals.get(&table.id).ok_or(RunError::Unknown)?;
        let states = snapshot.checked.tables.get(&table.id);
        let states = states.ok_or(RunError::Unknown)?;
        let known = recipe.tables.iter().find(|known| known.id == table.id);
        let known = known.ok_or(RunError::Unknown)?;
        let people = match &table.person {
            Some(someone) => Some(people(
                work,
                snapshot,
                (table.id, original),
                someone,
                originals,
            )?),
            None => None,
        };
        let copy_rows = || {
            let promises = Promise::of_table(known, &states.found, &snapshot.private);
            let mut rows = Rows::new((copy, key), table, promises);
            for column in &table.columns {
                if column.method == (Method::Common {}) {
                    let (name, place) = (original.name, column.place);
                    let found = who::common(work, name, people.as_deref(), place, copy.group)?;
                    rows.common.insert(place, found);
                }
            }
            let kinds: Vec<ColumnType> = states.last.iter().map(|column| column.kind).collect();
            let after: Vec<ColumnType> = table.columns.iter().map(|column| column.kind).collect();
            let name = name(table.id);
            // The rows come from one connection while they go out through the other.
            let beside = work.helper()?;
            let mut writer = CopyWriter::new(&beside, &name, &after)?;
            let mut see = |cells: &[Option<&str>], person: Option<&str>| {
                let (row, cells) = rows.next(cells, person)?;
                writer.add(row, &cells).map_err(RunError::from)
            };
            match &people {
                Some(people) => with_people(work, (original.name, people), &kinds, see)?,
                None => texts(work, original.name, &kinds, |cells| see(cells, None))?,
            }
            if writer.finish()? != original.rows {
                return Err(RunError::Unknown);
            }
            let Rows {
                faults, examples, ..
            } = rows;
            let mut copied = Copied {
                name,
                rows: original.rows,
                faults,
                examples: examples
                    .into_iter()
                    .map(|(place, (_, example))| (place, example))
                    .collect(),
            };
            finish(work, copy, table, &mut copied)?;
            Ok(copied)
        };
        let copied: Result<Copied, RunError> = copy_rows();
        // The table of the people has original identifiers, so it also leaves after a problem or a stop.
        let removed = people
            .as_deref()
            .map_or(Ok(()), |people| work.remove(people));
        made.insert(table.id, copied?);
        removed?;
    }
    Ok(made)
}

/// The name of a copied table in the working data.
pub fn name(table: TableId) -> String {
    format!("{COPIED}_{table}")
}

/// Removes everything that a copy left in the working data.
///
/// # Errors
///
/// When the engine fails.
pub fn remove(work: &Work, plan: &Plan) -> Result<(), RunError> {
    for table in plan.tables.iter().chain(&plan.at_home) {
        copied::remove(work, &name(table.id))?;
    }
    Ok(())
}

/// Exchanges values, and counts the ones that are there two times.
fn finish(
    work: &Work,
    copy: &ProtectedCopy,
    table: &Planned,
    copied: &mut Copied,
) -> Result<(), RunError> {
    let columns = || table.columns.iter().enumerate();
    for (place, column) in columns() {
        if column.method != (Method::Exchange {}) {
            continue;
        }
        copied::exchange(work, &copied.name, place, copy.group)?;
        // The value of the example is at another person now.
        copied.examples.remove(&column.id);
    }
    if let CopiedKey::Columns(places) = &table.key {
        let found = spread(work, &copied.name, places)?;
        copied.faults.key = found.filled - found.different;
    }
    for (place, column) in columns() {
        let is_key = table.key == CopiedKey::Columns(vec![place]);
        let is_new = matches!(column.method, Method::Token {} | Method::Invented {});
        if column.is_own && column.is_unique && is_new && !is_key {
            let found = spread(work, &copied.name, &[place])?;
            if found.filled > found.different {
                let rows = found.filled - found.different;
                copied.faults.repeated.push((column.id, rows));
            }
        }
    }
    Ok(())
}

/// Finds the person of each row through the relations of the project.
fn people(
    work: &Work,
    snapshot: &Snapshot,
    (table, original): (TableId, Original<'_>),
    someone: &Someone,
    originals: &Originals<'_>,
) -> Result<String, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let last = |table: TableId| {
        let states = snapshot.checked.tables.get(&table);
        states
            .map(|states| states.last.as_slice())
            .ok_or(RunError::Unknown)
    };
    let places = |table: TableId, columns: &[ColumnId]| {
        let last = last(table)?;
        let place = |id: &ColumnId| last.iter().position(|column| column.id == *id);
        let places: Option<Vec<usize>> = columns.iter().map(place).collect();
        places.ok_or(RunError::Unknown)
    };
    let mut hops = Vec::with_capacity(someone.way.len());
    let mut from = table;
    for id in &someone.way {
        let relation = recipe.relations.iter().find(|known| known.id == *id);
        let relation = relation.ok_or(RunError::Unknown)?;
        let target = originals.get(&relation.to).ok_or(RunError::Unknown)?;
        let key = key(recipe, relation.to).ok_or(RunError::Unknown)?;
        hops.push(Hop {
            columns: places(from, &relation.columns)?,
            table: target.name,
            key: places(relation.to, key)?,
        });
        from = relation.to;
    }
    let last = last(someone.table)?;
    let place = last.iter().position(|column| column.id == someone.column);
    let place = place.ok_or(RunError::Unknown)?;
    let kind = last.get(place).ok_or(RunError::Unknown)?.kind;
    let rows = (original.name, original.rows);
    Ok(who::people(work, rows, &hops, (place, kind))?)
}

/// Changes the rows of one table.
struct Rows<'a> {
    copy: &'a ProtectedCopy,
    key: &'a Key,
    table: &'a Planned,
    promises: Vec<Promise>,
    /// The values that enough people have, by the place of the column.
    common: BTreeMap<usize, BTreeSet<String>>,
    position: u64,
    faults: Faults,
    examples: BTreeMap<ColumnId, (u64, Example)>,
}

impl<'a> Rows<'a> {
    const fn new(
        (copy, key): (&'a ProtectedCopy, &'a Key),
        table: &'a Planned,
        promises: Vec<Promise>,
    ) -> Self {
        Self {
            copy,
            key,
            table,
            promises,
            common: BTreeMap::new(),
            position: 0,
            faults: Faults {
                without_value: Vec::new(),
                rules: Vec::new(),
                key: 0,
                repeated: Vec::new(),
            },
            examples: BTreeMap::new(),
        }
    }

    /// The next row of the copy. `cells` has the exact texts of the original.
    fn next(
        &mut self,
        cells: &[Option<&str>],
        person: Option<&str>,
    ) -> Result<(CopiedRow, Vec<Option<String>>), RunError> {
        let (table, position) = (self.table.id.to_string(), self.position.to_string());
        let someone = self.table.person.as_ref().zip(person);
        let someone = someone.map(|(someone, value)| {
            let space = someone.space;
            [space.name(), space.normal(value)]
        });
        let parts: Vec<&str> = match &someone {
            Some(parts) => parts.iter().map(String::as_str).collect(),
            // Nobody knows whose row it is, so it is a person of its own.
            None => vec![ROW, &table, &position],
        };
        let shift = Shift::of(self.key, &parts);
        let number = self.key.number(Purpose::Person, &parts);
        let half = number.iter().take(16);
        let row = CopiedRow {
            person: half.fold(0, |all, &byte| (all << 8) | u128::from(byte)),
            order: self.key.short(Purpose::Order, &[&table, &position]),
        };
        let mut after = Vec::with_capacity(self.table.columns.len());
        for column in &self.table.columns {
            let cell = *cells.get(column.place).ok_or(RunError::Unknown)?;
            after.push(cell.and_then(|cell| self.changed(column, shift, cell)));
        }
        // Before the calculation, so that a sum uses the values of the copy.
        for (column, value) in self.table.columns.iter().zip(&mut after) {
            let before = cells.get(column.place).copied().flatten();
            if let (Some(before), Some(after)) = (before, value) {
                self.raise(column, before, after);
            }
        }
        for link in &self.table.calculated {
            if let Some(result) = self.calculated(link, cells, &after) {
                let place = after.get_mut(link.result).ok_or(RunError::Unknown)?;
                *place = result;
            }
        }
        for (column, value) in self.table.columns.iter().zip(&mut after) {
            let Some(before) = cells.get(column.place).copied().flatten() else {
                continue;
            };
            let Some(after) = value else {
                count(&mut self.faults.without_value, column.id);
                continue;
            };
            if changes_inside_its_type(&column.method) || column.is_calculated {
                let own = self.promises.iter();
                let own = own.filter(|promise| promise.column == column.id);
                let broken = own.filter(|promise| promise.holds(before) && !promise.holds(after));
                if broken.count() > 0 {
                    count(&mut self.faults.rules, column.id);
                }
            }
            self.examples.entry(column.id).or_insert_with(|| {
                let example = Example {
                    before: before.to_owned(),
                    after: Some(after.clone()),
                };
                (self.position, example)
            });
        }
        self.position += 1;
        Ok((row, after))
    }

    /// The start of a group can be under the least value that the project allows. Then it becomes that value.
    fn raise(&self, column: &Column, before: &str, after: &mut String) {
        if !matches!(column.method, Method::Period { .. } | Method::Range { .. }) {
            return;
        }
        let own = self.promises.iter();
        for promise in own.filter(|promise| promise.column == column.id) {
            if promise.holds(before)
                && !promise.holds(after)
                && let Some(least) = promise.least()
                && promise.holds(least)
            {
                least.clone_into(after);
            }
        }
    }

    /// The value of a cell after the method of its column, or `None` when the method has none for it.
    fn changed(&self, column: &Column, shift: Shift, cell: &str) -> Option<String> {
        match &column.method {
            // The exchange comes when all rows are there.
            Method::Keep {} | Method::Exchange {} => Some(cell.to_owned()),
            Method::Remove {} => None,
            Method::Token {} => Some(column.space.token(self.key, cell)),
            Method::Invented {} => {
                let language = self.copy.language;
                invented(
                    self.key,
                    column.identifier?,
                    language,
                    column.is_unique,
                    cell,
                )
            }
            Method::Period { to } => period(cell, *to),
            Method::Range { size, least, most } => {
                let limit = |limit: &Option<String>| limit.as_deref().and_then(Exact::read);
                let size = Exact::read(size)?;
                range(cell, size, limit(least), limit(most), scale(column.from)?)
            }
            Method::Start { letters } => Some(start(cell, *letters)),
            Method::Common {} => {
                let known = self.common.get(&column.place)?;
                Some(if known.contains(cell) {
                    cell.to_owned()
                } else {
                    other(self.copy.language).to_owned()
                })
            }
            Method::MoveDates {} => shift.date(cell),
            Method::ChangeAmounts {} => {
                let changed = shift.amount(Exact::read(cell)?, scale(column.from)?)?;
                Some(changed.text())
            }
        }
    }

    /// The result of linked columns, from their values in the copy. `None` when the original does not have the relation
    /// in this row, so only the own method of the column counts.
    fn calculated(
        &self,
        link: &Calculated,
        cells: &[Option<&str>],
        after: &[Option<String>],
    ) -> Option<Option<String>> {
        let column = |place: usize| self.table.columns.get(place);
        let before = |place: usize| cells.get(column(place)?.place).copied().flatten();
        let result = column(link.result)?;
        let scale = scale(result.from)?;
        let parts: Vec<Option<Exact>> = link
            .parts
            .iter()
            .map(|part| before(*part).and_then(Exact::read))
            .collect();
        let original = Exact::read(before(link.result)?)?;
        if !calculate(link.how, &parts, scale)?.is(original) {
            return None;
        }
        let parts: Vec<Option<Exact>> = link
            .parts
            .iter()
            .map(|part| after.get(*part)?.as_deref().and_then(Exact::read))
            .collect();
        Some(calculate(link.how, &parts, scale).map(Exact::text))
    }
}

/// One more row for a column.
fn count(all: &mut Vec<(ColumnId, u64)>, column: ColumnId) {
    if let Some((_, rows)) = all.iter_mut().find(|(known, _)| *known == column) {
        *rows += 1;
    } else {
        all.push((column, 1));
    }
}

/// The value in place of the rare ones.
#[must_use]
pub const fn other(language: Language) -> &'static str {
    match language {
        Language::Es => "Otro",
        Language::En => "Other",
    }
}

/// The decimals of a number column.
pub(super) fn scale(kind: ColumnType) -> Option<u32> {
    match kind {
        ColumnType::Integer => Some(0),
        ColumnType::Decimal { scale } => Some(u32::from(scale)),
        _ => None,
    }
}

/// True for a method that writes another value of the same type, so the rules of the project still have a meaning.
const fn changes_inside_its_type(method: &Method) -> bool {
    matches!(
        method,
        Method::Period { .. }
            | Method::Range { .. }
            | Method::MoveDates {}
            | Method::ChangeAmounts {}
    )
}
