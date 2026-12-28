//! What a copy does with each table and column, before it looks at a value.

use crate::RunError;
use crate::prepare::Snapshot;
use ds_protect::space::Space;
use ds_recipe::about::{Class, How, Identifier, Person, Who};
use ds_recipe::check::ColumnType;
use ds_recipe::copies::{Method, ProtectedCopy};
use ds_recipe::ids::{ColumnId, RelationId, TableId};
use ds_recipe::recipe::Action;
use ds_recipe::recipe::{Key, Recipe, Rule, Table};
use std::collections::BTreeMap;

/// A column that goes into the copy.
#[derive(Clone, Debug)]
pub struct Column {
    /// Its place in the finished table.
    pub place: usize,
    /// The column.
    pub id: ColumnId,
    /// What it says about a person.
    pub class: Class,
    /// The kind of identifier, when it is one.
    pub identifier: Option<Identifier>,
    /// The method. It can be another one than the person chose, because a column that refers to a key changes like the
    /// key, and linked amounts change together.
    pub method: Method,
    /// The type of the original.
    pub from: ColumnType,
    /// The type in the copy.
    pub kind: ColumnType,
    /// The space of its secret codes.
    pub space: Space,
    /// True when two originals can never get the same value.
    pub is_unique: bool,
    /// True when its values are its own, and do not refer to another table.
    pub is_own: bool,
    /// True when it is calculated again from other columns.
    pub is_calculated: bool,
}

/// A column that is calculated again from others, by the places in [`Planned::columns`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calculated {
    /// The result.
    pub result: usize,
    /// The columns that it comes from.
    pub parts: Vec<usize>,
    /// How.
    pub how: How,
}

/// The key of a table of the copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CopiedKey {
    /// The copy has no key there.
    None,
    /// Each row gets a number in the order of the copy.
    Generated,
    /// Columns, by the places in [`Planned::columns`].
    Columns(Vec<usize>),
}

/// The person of the rows of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Someone {
    /// The relations that lead to the table with the identifier.
    pub way: Vec<RelationId>,
    /// That table.
    pub table: TableId,
    /// The identifier.
    pub column: ColumnId,
    /// The space where the identifier is normal.
    pub space: Space,
}

/// A table of the copy.
#[derive(Clone, Debug)]
pub struct Planned {
    /// The table.
    pub id: TableId,
    /// Its columns.
    pub columns: Vec<Column>,
    /// The person of its rows. `None` when they are not about people.
    pub person: Option<Someone>,
    /// The columns that are calculated again, in the order of the work.
    pub calculated: Vec<Calculated>,
    /// Its key.
    pub key: CopiedKey,
    /// The relations that stay.
    pub relations: Vec<RelationId>,
}

/// All tables of a copy.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// The tables with at least one column in the copy, in the order of the recipe.
    pub tables: Vec<Planned>,
    /// The other tables about people. The copy does not have them, but its texts can have their identifiers inside.
    pub at_home: Vec<Planned>,
    /// The tables of the copy where nobody said who their rows are about.
    pub without_answer: Vec<TableId>,
}

impl Plan {
    /// Decides what the copy does with each column.
    ///
    /// # Errors
    ///
    /// When the snapshot is not whole.
    pub fn new(snapshot: &Snapshot, copy: &ProtectedCopy) -> Result<Self, RunError> {
        let recipe = snapshot.checked.usable(&snapshot.recipe);
        let own = |table: TableId, column: ColumnId| {
            let mut columns = copy.columns.iter();
            let found = columns.find(|copied| (copied.table, copied.column) == (table, column));
            let about = recipe.tables.iter().find(|known| known.id == table);
            // Only a confirmed column can leave.
            about.and_then(|table| table.about.of(column))?;
            found
                .map(|copied| copied.method.clone())
                .filter(|method| *method != Method::Remove {})
        };
        let mut plan = Self::default();
        for table in &recipe.tables {
            let states = snapshot.checked.tables.get(&table.id);
            let states = states.ok_or(RunError::Unknown)?;
            let mut columns = Vec::new();
            for (place, column) in states.last.iter().enumerate() {
                let Some(method) = own(table.id, column.id) else {
                    continue;
                };
                let Some(about) = table.about.of(column.id) else {
                    continue;
                };
                let home = recipe.home_of_key(table.id, column.id);
                let of_home = recipe.tables.iter().find(|known| known.id == home.0);
                let of_home = of_home.and_then(|table| table.about.of(home.1));
                let identifier = of_home.map_or(about.identifier, |about| about.identifier);
                // The key decides, because a reference that changes in another way refers to nothing.
                let method = own(home.0, home.1).unwrap_or(method);
                columns.push(Column {
                    place,
                    id: column.id,
                    class: about.class,
                    identifier,
                    kind: kind_after(column.kind, &method),
                    method,
                    from: column.kind,
                    space: Space::of(identifier, home.1),
                    is_unique: is_unique(recipe, home),
                    is_own: home == (table.id, column.id),
                    is_calculated: false,
                });
            }
            let answer = recipe.person_of(table.id);
            if answer.is_none() && !columns.is_empty() {
                plan.without_answer.push(table.id);
            }
            let calculated = link(table, &mut columns);
            let planned = Planned {
                id: table.id,
                key: key(table, &columns),
                columns,
                person: answer.and_then(|answer| someone(recipe, answer)),
                calculated,
                relations: Vec::new(),
            };
            if !planned.columns.is_empty() {
                plan.tables.push(planned);
            } else if planned.person.is_some() {
                plan.at_home.push(planned);
            }
        }
        plan.relate(recipe);
        Ok(plan)
    }

    /// Finds the relations that the copy can keep.
    fn relate(&mut self, recipe: &Recipe) {
        let keys: BTreeMap<TableId, (Vec<ColumnId>, bool)> = self
            .tables
            .iter()
            .filter_map(|table| {
                let CopiedKey::Columns(places) = &table.key else {
                    return None;
                };
                let columns = places.iter().filter_map(|place| table.columns.get(*place));
                let moves = columns
                    .clone()
                    .any(|column| column.method == Method::MoveDates {});
                Some((table.id, (columns.map(|column| column.id).collect(), moves)))
            })
            .collect();
        for table in &mut self.tables {
            let has = |id: &ColumnId| table.columns.iter().any(|column| column.id == *id);
            let who = recipe.tables.iter().find(|known| known.id == table.id);
            let who = who.and_then(|table| table.about.who);
            let stays = recipe.relations.iter().filter(|relation| {
                let Some((_, moves)) = keys.get(&relation.to) else {
                    return false;
                };
                // Dates move with the person, so both rows must be about the same one.
                let is_same = who
                    == Some(Who::Through {
                        relation: relation.id,
                    });
                relation.from == table.id && relation.columns.iter().all(has) && (!moves || is_same)
            });
            table.relations = stays.map(|relation| relation.id).collect();
        }
    }

    /// The table with this id.
    #[must_use]
    pub fn table(&self, id: TableId) -> Option<&Planned> {
        self.tables.iter().find(|table| table.id == id)
    }
}

/// The person of a table, with the space where their identifier is normal.
fn someone(recipe: &Recipe, person: Person) -> Option<Someone> {
    let Person::Known { way, table, column } = person else {
        return None;
    };
    let home = recipe.home_of_key(table, column);
    let about = recipe.tables.iter().find(|known| known.id == home.0);
    let about = about.and_then(|table| table.about.of(home.1));
    let identifier = about.and_then(|about| about.identifier);
    Some(Someone {
        way,
        table,
        column,
        space: Space::of(identifier, home.1),
    })
}

/// The type of a column after its method.
const fn kind_after(kind: ColumnType, method: &Method) -> ColumnType {
    match method {
        Method::Token {} | Method::Invented {} | Method::Start { .. } | Method::Common {} => {
            ColumnType::Text
        }
        Method::Keep {}
        | Method::Remove {}
        | Method::Period { .. }
        | Method::Range { .. }
        | Method::MoveDates {}
        | Method::ChangeAmounts {}
        | Method::Exchange {} => kind,
    }
}

/// True when the project says that no value of the column repeats.
fn is_unique(recipe: &Recipe, (table, column): (TableId, ColumnId)) -> bool {
    let Some(table) = recipe.tables.iter().find(|known| known.id == table) else {
        return false;
    };
    let is_key = matches!(&table.key, Some(Key::Columns { columns }) if **columns == [column]);
    let steps = table.steps.iter().filter(|step| !step.off);
    let mut rules = steps.filter_map(|step| match &step.action {
        Action::Rule { rule, .. } => Some(rule),
        _ => None,
    });
    is_key || rules.any(|rule| matches!(rule, Rule::Unique { columns } if **columns == [column]))
}

/// The key that stays: its columns are all there, and two different values stay different.
fn key(table: &Table, columns: &[Column]) -> CopiedKey {
    let key = match &table.key {
        None => return CopiedKey::None,
        Some(Key::Generated { .. }) => return CopiedKey::Generated,
        Some(Key::Columns { columns }) => columns,
    };
    let has_person = |person: ColumnId| key.contains(&person);
    let is_of_person =
        matches!(table.about.who, Some(Who::Column { column }) if has_person(column));
    let places = key.iter().map(|id| {
        let place = columns.iter().position(|column| column.id == *id)?;
        let stays = match columns.get(place)?.method {
            Method::Keep {} | Method::Token {} | Method::Invented {} => true,
            Method::MoveDates {} => is_of_person,
            _ => false,
        };
        stays.then_some(place)
    });
    let places: Option<Vec<usize>> = places.collect();
    places.map_or(CopiedKey::None, CopiedKey::Columns)
}

/// Makes linked amounts change together, and says which ones are calculated again.
fn link(table: &Table, columns: &mut [Column]) -> Vec<Calculated> {
    let place = |columns: &[Column], id: ColumnId| columns.iter().position(|one| one.id == id);
    let has = |columns: &[Column], place: usize, method: &Method| {
        columns.get(place).is_some_and(|one| one.method == *method)
    };
    let change = |columns: &mut [Column], place: usize| {
        if let Some(column) = columns.get_mut(place) {
            column.method = Method::ChangeAmounts {};
        }
    };
    let (kept, changed) = (Method::Keep {}, Method::ChangeAmounts {});
    // Each turn changes at least one column or ends.
    for _ in 0..=columns.len() {
        let before: Vec<Method> = columns.iter().map(|column| column.method.clone()).collect();
        for link in &table.about.links {
            let result = place(columns, link.result);
            let parts = link.parts.iter().filter_map(|part| place(columns, *part));
            let parts: Vec<usize> = parts.collect();
            let part_changes = parts.iter().any(|part| has(columns, *part, &changed));
            let result_changes = result.is_some_and(|result| has(columns, result, &changed));
            match link.how {
                How::Sum if part_changes || result_changes => {
                    for one in result.iter().chain(&parts) {
                        if has(columns, *one, &kept) {
                            change(columns, *one);
                        }
                    }
                }
                How::Product if part_changes => {
                    if let Some(result) = result.filter(|result| has(columns, *result, &kept)) {
                        change(columns, result);
                    }
                }
                How::Product if result_changes => {
                    let scale = |part: &usize| match columns.get(*part).map(|one| one.from) {
                        Some(ColumnType::Decimal { scale }) => scale,
                        _ => 0,
                    };
                    // The part with the most decimals is the money, and the others are counts.
                    let open = parts.iter().filter(|part| has(columns, **part, &kept));
                    if let Some(part) = open.copied().max_by_key(scale) {
                        change(columns, part);
                    }
                }
                How::Sum | How::Product => {}
            }
        }
        if columns.iter().map(|column| &column.method).eq(&before) {
            break;
        }
    }
    let ordered = order(table, columns);
    for link in &ordered {
        if let Some(column) = columns.get_mut(link.result) {
            column.is_calculated = true;
        }
    }
    ordered
}

/// The relations whose result is calculated again. One that needs the result of another comes after it.
fn order(table: &Table, columns: &[Column]) -> Vec<Calculated> {
    let place = |id: ColumnId| columns.iter().position(|column| column.id == id);
    let mut open: Vec<Calculated> = Vec::new();
    for link in &table.about.links {
        let parts: Option<Vec<usize>> = link.parts.iter().map(|part| place(*part)).collect();
        let (Some(result), Some(parts)) = (place(link.result), parts) else {
            continue;
        };
        let method = |place: usize| columns.get(place).map(|column| &column.method);
        let can_be_result = matches!(
            method(result),
            Some(Method::Keep {} | Method::ChangeAmounts {})
        );
        let are_numbers = parts.iter().all(|part| {
            matches!(
                method(*part),
                Some(Method::Keep {} | Method::ChangeAmounts {} | Method::Range { .. })
            )
        });
        let changes = parts
            .iter()
            .any(|part| method(*part) != Some(&Method::Keep {}));
        let is_new = open.iter().all(|known| known.result != result);
        if can_be_result && are_numbers && changes && is_new {
            open.push(Calculated {
                result,
                parts,
                how: link.how,
            });
        }
    }
    let mut ordered = Vec::with_capacity(open.len());
    loop {
        let waits = |one: &Calculated| {
            let mut others = open.iter();
            others.any(|other| one.parts.contains(&other.result))
        };
        let Some(next) = open.iter().position(|one| !waits(one)) else {
            // The rest goes in a circle, so its columns only change by their own method.
            return ordered;
        };
        ordered.push(open.remove(next));
    }
}
