//! Guesses about people: what each column says, who the rows are about, and which columns are calculated from others.

use crate::RunError;
use crate::prepare::Snapshot;
use crate::protect::make::{Example, Original, Originals};
use ds_engine::Work;
use ds_engine::export::sample;
use ds_engine::facts::spread;
use ds_engine::risk::FIXED;
use ds_engine::who::{people, with_one_value};
use ds_protect::guess::{Evidence, Guess, Kind, Reason, guess};
use ds_protect::links;
use ds_protect::number::Exact;
use ds_recipe::about::{Class, Identifier, Linked, Who};
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::ids::{ColumnId, RelationId, TableId};
use ds_recipe::recipe::{Input, Key, Recipe, Table};
use std::collections::{BTreeMap, BTreeSet};

/// Under this percent of different values, a number that belongs to one person stands in several rows.
const OWN: u64 = 98;
/// The same for what several people can share, such as a name.
const SHARED: u64 = 80;
/// The rows that a guess looks at.
const ROWS: u64 = 2_000;
/// The different values of a column that a guess looks at.
const VALUES: usize = 300;

/// The guesses about one table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guessed {
    /// What each column is.
    pub columns: BTreeMap<ColumnId, Guess>,
    /// Who the rows are about.
    pub who: Option<Who>,
    /// The columns where nearly every person has only one value, when a column says who the rows are about.
    pub fixed: BTreeSet<ColumnId>,
    /// The columns that are calculated from others, with the rows of the sample where it is true and all rows with
    /// numbers.
    pub links: Vec<(Linked, (usize, usize))>,
    /// A value of each column, only for the screen.
    pub examples: BTreeMap<ColumnId, Example>,
}

/// Looks at all tables. The tables that others refer to come first, so that a row can be about a person of another
/// table.
///
/// # Errors
///
/// When the snapshot is not whole, the engine fails or the work was stopped.
pub fn guesses(
    work: &Work,
    snapshot: &Snapshot,
    originals: &Originals<'_>,
) -> Result<BTreeMap<TableId, Guessed>, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let mut found: BTreeMap<TableId, Guessed> = BTreeMap::new();
    for id in &snapshot.checked.by_relation {
        let Some(table) = recipe.tables.iter().find(|table| table.id == *id) else {
            continue;
        };
        let original = originals.get(id).ok_or(RunError::Unknown)?;
        let states = snapshot.checked.tables.get(id).ok_or(RunError::Unknown)?;
        let kinds: Vec<ColumnType> = states.last.iter().map(|column| column.kind).collect();
        let rows = sample(work, original.name, &kinds, ROWS)?;
        let mut guessed = Guessed::default();
        let mut repeated = BTreeSet::new();
        for (place, column) in states.last.iter().enumerate() {
            let count = spread(work, original.name, &[place])?;
            let values: Vec<String> = different(&rows, place);
            let is_key = is_key(recipe, table, column.id);
            let evidence = Evidence {
                name: &column.name,
                kind: kind(column.kind),
                filled: count.filled,
                different: count.different,
                values: &values,
                is_key,
            };
            let guess = if is_file_name(recipe, column.id) {
                Guess {
                    class: Class::FreeText,
                    identifier: None,
                    reason: Reason::File,
                }
            } else {
                match guess(&evidence) {
                    // One row of a list of products is not one person, and its date or amount describes nobody.
                    guess if is_about_nobody(table) && says_nothing_of_a_person(&guess) => Guess {
                        class: Class::Other,
                        identifier: None,
                        reason: Reason::Nothing,
                    },
                    guess => guess,
                }
            };
            if repeats(guess.identifier, count.filled, count.different) {
                repeated.insert(column.id);
            }
            guessed.columns.insert(column.id, guess);
            if let Some(before) = values.into_iter().next() {
                let example = Example {
                    before,
                    after: None,
                };
                guessed.examples.insert(column.id, example);
            }
        }
        guessed.who = who(recipe, table, (&guessed.columns, &repeated), &found);
        // What a person said about the rows goes before the guess.
        if let Some(Who::Column { column }) = table.about.who.or(guessed.who)
            && let Some(person) = states.last.iter().position(|own| own.id == column)
        {
            let fixed = fixed(work, original, &kinds, person)?;
            for (own, _) in states
                .last
                .iter()
                .zip(fixed)
                .filter(|(_, is_fixed)| *is_fixed)
            {
                guessed.fixed.insert(own.id);
                let guess = guessed.columns.get_mut(&own.id);
                if let Some(guess) = guess.filter(|guess| guess.reason == Reason::Nothing) {
                    guess.class = Class::Describes;
                    guess.reason = Reason::OnePerPerson;
                }
            }
        }
        guessed.links = linked(&states.last, &rows);
        found.insert(*id, guessed);
    }
    Ok(found)
}

/// For each column, whether nearly every person has only one value there.
fn fixed(
    work: &Work,
    original: &Original<'_>,
    kinds: &[ColumnType],
    person: usize,
) -> Result<Vec<bool>, RunError> {
    let kind = kinds.get(person).ok_or(RunError::Unknown)?;
    let rows = (original.name, original.rows);
    let names = people(work, rows, &[], (person, *kind))?;
    let places: Vec<usize> = (0..kinds.len()).collect();
    let counted = with_one_value(work, original.name, &names, &places);
    work.remove(&names)?;
    let (all, with_one) = counted?;
    let is_fixed = |with_one: u64| all > 0 && with_one * 100 >= all * FIXED;
    Ok(with_one.into_iter().map(is_fixed).collect())
}

/// What a column is: the answer of a person, or else the guess.
#[must_use]
pub fn class_of(
    recipe: &Recipe,
    guesses: &BTreeMap<TableId, Guessed>,
    table: TableId,
    column: ColumnId,
) -> Class {
    let known = recipe.tables.iter().find(|known| known.id == table);
    let confirmed = known.and_then(|table| table.about.of(column));
    let guess = || guesses.get(&table)?.columns.get(&column);
    confirmed
        .map(|about| about.class)
        .or_else(|| guess().map(|guess| guess.class))
        .unwrap_or(Class::Other)
}

/// Some different values of a column.
fn different(rows: &[Vec<Option<String>>], place: usize) -> Vec<String> {
    let cells = rows.iter().filter_map(|row| row.get(place)?.as_ref());
    let mut known = BTreeSet::new();
    let new = cells.filter(|cell| known.insert(cell.as_str()));
    new.take(VALUES).cloned().collect()
}

const fn kind(kind: ColumnType) -> Kind {
    match kind {
        ColumnType::Raw | ColumnType::Text => Kind::Text,
        ColumnType::Integer => Kind::Integer,
        ColumnType::Decimal { .. } => Kind::Decimal,
        ColumnType::Date | ColumnType::DateTime => Kind::Date,
        ColumnType::Time | ColumnType::Boolean => Kind::Small,
    }
}

/// True for a guess that only holds when the rows of the table are about people. An identifier and a free text can be
/// about a person in every table.
fn says_nothing_of_a_person(guess: &Guess) -> bool {
    guess.reason == Reason::AllDifferent
        || matches!(guess.class, Class::Describes | Class::Sensitive)
}

/// True for a table where a person said that its rows are about nobody.
fn is_about_nobody(table: &Table) -> bool {
    table.about.who == Some(Who::Nobody {})
}

/// True for the column that has the name of the file of each row.
fn is_file_name(recipe: &Recipe, column: ColumnId) -> bool {
    let areas = recipe.sources.iter().flat_map(|source| &source.areas);
    let mut names = areas.filter_map(|area| area.file);
    let mut inputs = recipe.tables.iter().flat_map(|table| match &table.input {
        Input::Areas { columns, .. } => columns.as_slice(),
        Input::Split { .. } => &[],
    });
    let from = inputs.find(|input| input.id == column);
    from.is_some_and(|input| names.any(|name| input.from.contains(&name)))
}

/// True for a column of the key, or one that refers to another table. The key of a table about nobody says nothing of a
/// person.
fn is_key(recipe: &Recipe, table: &Table, column: ColumnId) -> bool {
    let is_own = matches!(&table.key, Some(Key::Columns { columns }) if columns.contains(&column));
    let about_nobody = |id: TableId| {
        let mut tables = recipe.tables.iter();
        tables.any(|table| table.id == id && is_about_nobody(table))
    };
    let mut relations = recipe.relations.iter();
    (is_own && !is_about_nobody(table))
        || relations.any(|relation| {
            relation.from == table.id
                && relation.columns.contains(&column)
                && !about_nobody(relation.to)
        })
}

/// Which identifier says best who somebody is. A name is the last one, because two people can have the same.
const fn rank(identifier: Option<Identifier>) -> u8 {
    match identifier {
        Some(Identifier::Curp) => 0,
        Some(Identifier::Rfc) => 1,
        Some(Identifier::Nss) => 2,
        Some(Identifier::Code) => 3,
        Some(Identifier::Card) => 4,
        Some(Identifier::Email) => 5,
        Some(Identifier::Phone) => 6,
        Some(Identifier::Clabe | Identifier::Iban) => 7,
        Some(Identifier::Name) => 8,
        Some(
            Identifier::Ip
            | Identifier::Coordinates
            | Identifier::FirstName
            | Identifier::Surname
            | Identifier::Company
            | Identifier::Address,
        )
        | None => 9,
    }
}

/// True when the same people are in several rows. Two people can have the same name, and a family can share its phone or
/// email, so these need more repeated values than a number that belongs to one person.
const fn repeats(identifier: Option<Identifier>, filled: u64, different: u64) -> bool {
    let limit = match identifier {
        Some(Identifier::Curp | Identifier::Rfc | Identifier::Nss | Identifier::Code) => OWN,
        _ => SHARED,
    };
    different * 100 < filled * limit
}

/// The most probable person of the rows: the key when it identifies, then the person of a table that the rows refer to,
/// and then the best identifier of the row. A code can also be the number of a sale or of a product, so it only counts
/// when its name says a person, or when the rows have something else of one and nobody is in several rows. Without any
/// sign, the app asks.
fn who(
    recipe: &Recipe,
    table: &Table,
    (columns, repeated): (&BTreeMap<ColumnId, Guess>, &BTreeSet<ColumnId>),
    before: &BTreeMap<TableId, Guessed>,
) -> Option<Who> {
    let identifies = |column: &ColumnId| {
        let guess = columns.get(column)?;
        (guess.class == Class::Identifies && rank(guess.identifier) < 9)
            .then_some((rank(guess.identifier), *column))
    };
    let key = match &table.key {
        Some(Key::Columns { columns: key }) => match key[..] {
            [key] => identifies(&key),
            _ => None,
        },
        _ => None,
    };
    let is_code = |rank: u8| rank == self::rank(Some(Identifier::Code));
    let is_sign = |(rank, column): &(u8, ColumnId)| {
        let guess = columns.get(column);
        !is_code(*rank) || guess.is_some_and(|guess| guess.reason == Reason::Name)
    };
    let own = || columns.keys().filter_map(identifies);
    let has_person = own().any(|(rank, _)| !is_code(rank));
    let is_one_each = !own()
        .filter(is_sign)
        .any(|(_, column)| repeated.contains(&column));
    let is_person = |known: &(u8, ColumnId)| is_sign(known) || (has_person && is_one_each);
    if let Some((_, column)) = key.filter(is_person) {
        return Some(Who::Column { column });
    }
    let relations = recipe.relations.iter();
    let mut to_people = relations.filter(|relation| {
        let about = |table: &TableId| before.get(table).and_then(|guessed| guessed.who);
        let is_about = about(&relation.to).is_some_and(|who| who != Who::Nobody {});
        relation.from == table.id && is_about
    });
    let relation: Option<RelationId> = to_people.next().map(|relation| relation.id);
    if let Some(relation) = relation {
        return Some(Who::Through { relation });
    }
    let best = own().filter(is_person).min();
    best.map(|(_, column)| Who::Column { column })
}

/// The relations between the number columns of a table.
fn linked(columns: &[Column], rows: &[Vec<Option<String>>]) -> Vec<(Linked, (usize, usize))> {
    let numbers = columns.iter().enumerate();
    let numbers: Vec<(usize, ColumnId, u32)> = numbers
        .filter_map(|(place, column)| match column.kind {
            ColumnType::Integer => Some((place, column.id, 0)),
            ColumnType::Decimal { scale } => Some((place, column.id, u32::from(scale))),
            _ => None,
        })
        .collect();
    let scales: Vec<u32> = numbers.iter().map(|(_, _, scale)| *scale).collect();
    let read = |row: &Vec<Option<String>>| -> Vec<Option<Exact>> {
        let cell = |place: usize| row.get(place)?.as_deref().and_then(Exact::read);
        numbers.iter().map(|(place, ..)| cell(*place)).collect()
    };
    let rows: Vec<Vec<Option<Exact>>> = rows.iter().map(read).collect();
    let id = |place: &usize| numbers.get(*place).map(|(_, id, _)| *id);
    let found = links::find(&scales, &rows).into_iter();
    found
        .filter_map(|found| {
            let linked = Linked {
                result: id(&found.result)?,
                parts: found.parts.iter().filter_map(id).collect(),
                how: found.how,
            };
            Some((linked, found.rows))
        })
        .collect()
}
