//! The cases about people: what the app guesses about each column, what its measurement finds, and whether it finds the
//! failures of an older protection when it has the original.

use super::Run;
use crate::truth::{self, PlantedFailure};
use ds_engine::copied::{CopiedRow, CopyWriter};
use ds_engine::export::texts;
use ds_protect::key::Key;
use ds_protect::method::proposed;
use ds_recipe::about::{Class, ColumnAbout, Identifier, Who};
use ds_recipe::check::{ColumnType, check_with};
use ds_recipe::copies::{CopiedColumn, CopyKey, Language, Method, ProtectedCopy, Receiver};
use ds_recipe::ids::{ColumnId, CopyId, TableId};
use ds_recipe::recipe::{Destination, Way};
use ds_run::RunError;
use ds_run::prepare::Snapshot;
use ds_run::protect::about::{Guessed, class_of, guesses};
use ds_run::protect::improve::improve;
use ds_run::protect::make::{Copied, Faults, Originals, name};
use ds_run::protect::measure::{Block, Sides, measure as remains};
use ds_run::protect::plan::Plan;
use ds_run::protect::{Finished, try_copy};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// The smallest group of the copies of the lab: the one that the app proposes for another organization.
const GROUP: u32 = 5;
/// The sign of the key of the lab. It protects nothing, because the files are invented.
const KEY: u8 = 0x5a;

/// What the app does with a case about people.
#[derive(Clone, Debug, Default)]
pub struct People {
    /// Tables whose person the app guesses, and all tables about people.
    pub person: (usize, usize),
    /// Columns with the right class.
    pub right: usize,
    /// Headers with a guess that protects more than the truth.
    pub careful: Vec<String>,
    /// Headers with a guess that protects less than the truth, or in another way.
    pub open: Vec<String>,
    /// The people who are alone in their group: measured, and known by calculation.
    pub alone: (u64, u64),
    /// Each failure of an older protection: its name, whether the measurement finds it, and whether the app proposes
    /// the right method.
    pub failures: Vec<(&'static str, bool, bool)>,
}

/// A column of the project with what the truth says about it.
struct Known {
    table: TableId,
    column: ColumnId,
    /// Its place in the finished table.
    place: usize,
    header: String,
    class: Class,
    kind: ColumnType,
    is_person: bool,
}

const fn class(known: truth::Class) -> Class {
    match known {
        truth::Class::Identifies => Class::Identifies,
        truth::Class::Describes => Class::Describes,
        truth::Class::Sensitive => Class::Sensitive,
        truth::Class::FreeText => Class::FreeText,
        truth::Class::Other => Class::Other,
    }
}

fn known(
    run: &Run<'_>,
    people: &truth::People,
    snapshot: &Snapshot,
) -> Result<Vec<Known>, RunError> {
    let mut all = Vec::new();
    for (id, name, headers) in &run.named {
        let states = snapshot.checked.tables.get(id).ok_or(RunError::Unknown)?;
        for (place, (column, header)) in states.last.iter().zip(headers).enumerate() {
            let is_this = |table: &String, own: &String| table == name && own == header;
            let mut said = people.classes.iter();
            let said = said.find(|one| is_this(&one.table, &one.header));
            let mut persons = people.person_columns.iter();
            all.push(Known {
                table: *id,
                column: column.id,
                place,
                header: header.clone(),
                class: said.map_or(Class::Other, |one| class(one.class)),
                kind: column.kind,
                is_person: persons.any(|(table, own)| is_this(table, own)),
            });
        }
    }
    Ok(all)
}

/// The project after a careful person said who the rows are about and what each column is, with the number of a new
/// copy.
fn confirmed(run: &Run<'_>, columns: &[Known]) -> Result<(Snapshot, CopyId), RunError> {
    let mut recipe = run.recipe.clone();
    for known in columns {
        if known.is_person {
            let who = Who::Column {
                column: known.column,
            };
            let set = recipe.set_who(known.table, Some(who));
            set.map_err(|_| RunError::Unknown)?;
        }
        let about = ColumnAbout {
            column: known.column,
            class: known.class,
            identifier: (known.class == Class::Identifies).then_some(Identifier::Code),
        };
        let confirmed = recipe.confirm(known.table, about);
        confirmed.map_err(|_| RunError::Unknown)?;
    }
    let id = CopyId(recipe.take_id());
    let checked = check_with(&recipe, &run.private).map_err(|_| RunError::Unknown)?;
    let snapshot = Snapshot {
        recipe: Arc::new(recipe),
        checked: Arc::new(checked),
        private: Arc::new(run.private.clone()),
    };
    Ok((snapshot, id))
}

/// A copy where each column has the method that a function gives.
fn copy(id: CopyId, columns: &[Known], method: impl Fn(&Known) -> Method) -> ProtectedCopy {
    let copied = columns.iter().map(|known| CopiedColumn {
        table: known.table,
        column: known.column,
        method: method(known),
    });
    ProtectedCopy {
        id,
        name: "copy".to_owned(),
        receiver: Receiver::Organization,
        group: GROUP,
        language: Language::En,
        key: CopyKey::Once {},
        columns: copied.collect(),
        destination: Destination::Sqlite { way: Way::Replace },
        leaves_out: false,
        accepted: None,
    }
}

/// The copy that shows the most: identifiers are tokens, free texts leave, and everything else stays as it is.
const fn open(known: &Known) -> Method {
    match known.class {
        Class::Identifies => Method::Token {},
        Class::FreeText => Method::Remove {},
        Class::Describes | Class::Sensitive | Class::Other => Method::Keep {},
    }
}

/// A table with its name in the measurement and its headers.
type Named = (TableId, String, Vec<String>);

/// The rows of each table, by the name of the measurement.
type Rows = BTreeMap<String, Vec<Vec<Option<String>>>>;

/// The rows of each finished table.
fn rows(run: &Run<'_>, snapshot: &Snapshot, originals: &Originals<'_>) -> Result<Rows, RunError> {
    let mut all = BTreeMap::new();
    for (id, name, _) in &run.named {
        let original = originals.get(id).ok_or(RunError::Unknown)?;
        let states = snapshot.checked.tables.get(id).ok_or(RunError::Unknown)?;
        let kinds: Vec<ColumnType> = states.last.iter().map(|column| column.kind).collect();
        let mut found = Vec::new();
        texts::<RunError>(&run.work, original.name, &kinds, |cells| {
            let cells = cells.iter().map(|cell| cell.map(str::to_owned));
            found.push(cells.collect());
            Ok(())
        })?;
        all.insert(name.clone(), found);
    }
    Ok(all)
}

impl People {
    /// Compares the guesses with the truth.
    fn guesses(
        &mut self,
        people: &truth::People,
        columns: &[Known],
        guessed: &BTreeMap<TableId, Guessed>,
        (names, rows): (&[Named], &Rows),
    ) {
        self.person.1 = people.person_columns.len();
        for known in columns {
            let of_table = guessed.get(&known.table);
            // Another column is also right when it says the same person in each row.
            let says_the_same = |who: &Who| match who {
                Who::Column { column } => {
                    let mut others = columns.iter();
                    let other =
                        others.find(|other| (other.table, other.column) == (known.table, *column));
                    let mut names = names.iter();
                    let name = names.find(|(table, ..)| *table == known.table);
                    let rows = name.and_then(|(_, name, _)| rows.get(name));
                    other.zip(rows).is_some_and(|(other, rows)| {
                        other.place == known.place || is_one_to_one(rows, known.place, other.place)
                    })
                }
                _ => false,
            };
            let who = of_table.and_then(|table| table.who.as_ref());
            if known.is_person && who.is_some_and(says_the_same) {
                self.person.0 += 1;
            }
            let guess = of_table.and_then(|table| table.columns.get(&known.column));
            let guess = guess.map_or(Class::Other, |guess| guess.class);
            // A token and a removed text both take the whole value away.
            let takes_all = matches!(guess, Class::Identifies | Class::FreeText);
            let said = format!("{} ({guess:?} for {:?})", known.header, known.class);
            if guess == known.class {
                self.right += 1;
            } else if takes_all || known.class == Class::Other {
                self.careful.push(said);
            } else {
                self.open.push(said);
            }
        }
    }
}

/// True when each value of one column always comes with the same value of the other, in both directions.
fn is_one_to_one(rows: &[Vec<Option<String>>], one: usize, other: usize) -> bool {
    let mut there: BTreeMap<&str, &str> = BTreeMap::new();
    let mut back: BTreeMap<&str, &str> = BTreeMap::new();
    rows.iter().all(|row| {
        let (Some(Some(first)), Some(Some(second))) = (row.get(one), row.get(other)) else {
            return false;
        };
        *there.entry(first).or_insert(second) == second.as_str()
            && *back.entry(second).or_insert(first) == first.as_str()
    })
}

/// The method that the app proposes for a column, from its own guess.
fn proposal(
    columns: &[Known],
    guessed: &BTreeMap<TableId, Guessed>,
    header: &str,
) -> Option<Method> {
    let known = columns.iter().find(|known| known.header == header)?;
    let of_table = guessed.get(&known.table)?;
    let guess = of_table.columns.get(&known.column)?;
    let is_fixed = of_table.fixed.contains(&known.column);
    Some(proposed(guess.class, known.kind, is_fixed))
}

/// True when every description of these columns is in enough rows, so a count by row says that the file is safe.
fn is_safe_by_row(
    columns: &[Known],
    rows: &BTreeMap<String, Vec<Vec<Option<String>>>>,
    headers: &[String],
) -> bool {
    let places: Vec<usize> = columns
        .iter()
        .filter(|known| headers.contains(&known.header))
        .map(|known| known.place)
        .collect();
    let mut groups: BTreeMap<Vec<Option<&String>>, u32> = BTreeMap::new();
    for row in rows.values().flatten() {
        let description = places.iter().map(|place| row.get(*place)?.as_ref());
        *groups.entry(description.collect()).or_default() += 1;
    }
    places.len() == headers.len()
        && !groups.is_empty()
        && groups.values().all(|rows| *rows >= GROUP)
}

/// What the app says about a case with people.
pub(super) fn measure(run: &Run<'_>, folder: &Path) -> Result<Option<People>, RunError> {
    let Some(people) = &run.truth.people else {
        return Ok(None);
    };
    let first = run.snapshot()?;
    let columns = known(run, people, &first)?;
    let mut areas = run.areas.clone();
    let guessed = {
        let finished = Finished::new(&run.work, &first, &mut areas)?;
        guesses(&run.work, &first, &finished.originals())?
    };
    let (snapshot, id) = confirmed(run, &columns)?;
    let finished = Finished::new(&run.work, &snapshot, &mut areas)?;
    let originals = finished.originals();
    let mut found = People::default();
    let old = rows(run, &snapshot, &originals)?;
    found.guesses(people, &columns, &guessed, (&run.named, &old));
    let key = Key::new(&[KEY; 32]).ok_or(RunError::Unknown)?;
    let mut copy = copy(id, &columns, open);
    let made = try_copy(&run.work, &snapshot, (&copy, &key), &originals, &guessed)?;
    let alone = made.remains.risk.alone;
    found.alone = (alone, u64::try_from(people.alone).unwrap_or(u64::MAX));
    if people.failures.is_empty() {
        made.remove(&run.work)?;
        return Ok(Some(found));
    }
    // The search for a better copy, and the copy that it offers.
    let better = improve(&run.work, &snapshot, &copy, (&made, &originals), &guessed)?;
    made.remove(&run.work)?;
    let way = better
        .as_ref()
        .and_then(|better| Some((better, better.whole.as_ref()?)));
    let mut is_better = false;
    if let Some((better, way)) = way.filter(|(_, way)| !way.is_heavy) {
        for (choice, step) in better.columns.iter().zip(&way.steps) {
            let mut own = copy.columns.iter_mut();
            let own = own.find(|own| (own.table, own.column) == (choice.table, choice.column));
            if let (Some(own), Some(step)) = (own, choice.steps.get(*step)) {
                own.method = step.method.clone();
            }
        }
        let made = try_copy(&run.work, &snapshot, (&copy, &key), &originals, &guessed)?;
        is_better = made.remains.risk.few == 0;
        made.remove(&run.work)?;
    }
    let (leftovers, patterns) = old_copy(run, folder, people, &old)?;
    for failure in &people.failures {
        let is =
            |method: Method, column: &str| proposal(&columns, &guessed, column) == Some(method);
        found.failures.push(match failure {
            PlantedFailure::PartOfIdentifier { column } => (
                "a part of an identifier stayed",
                leftovers.contains(column),
                is(Method::Token {}, column),
            ),
            PlantedFailure::OneOffset { column, .. } => (
                "all dates moved by the same days",
                patterns.contains(column),
                is(Method::MoveDates {}, column),
            ),
            PlantedFailure::SafeOnlyByRow { columns: headers } => (
                "safe by row, alone by person",
                is_safe_by_row(&columns, &old, headers)
                    && alone > 0
                    && found.alone.0 == found.alone.1,
                is_better,
            ),
        });
    }
    Ok(Some(found))
}

/// A number for the person of each row of a finished table. A row without a person is a person of its own.
fn persons(
    run: &Run<'_>,
    snapshot: &Snapshot,
    originals: &Originals<'_>,
    (table, columns): (TableId, &[Known]),
) -> Result<Vec<u128>, RunError> {
    let original = originals.get(&table).ok_or(RunError::Unknown)?;
    let states = snapshot
        .checked
        .tables
        .get(&table)
        .ok_or(RunError::Unknown)?;
    let kinds: Vec<ColumnType> = states.last.iter().map(|column| column.kind).collect();
    let mut all = columns.iter();
    let person = all.find(|known| known.table == table && known.is_person);
    let place = person.map(|known| known.place);
    let mut numbers: BTreeMap<String, u128> = BTreeMap::new();
    let mut found = Vec::new();
    texts::<RunError>(&run.work, original.name, &kinds, |cells| {
        let own = place.and_then(|place| cells.get(place).copied().flatten());
        let count = u128::try_from(found.len()).unwrap_or(u128::MAX);
        let next = u128::try_from(numbers.len()).unwrap_or(u128::MAX);
        found.push(match own {
            Some(own) => *numbers.entry(own.to_owned()).or_insert(next),
            None => u128::MAX - count,
        });
        Ok(())
    })?;
    Ok(found)
}

/// What the measurement says when the copy is the file that an older protection wrote, and the project is its
/// original: the headers with a piece of an identifier, and the headers that changed by the same amount everywhere.
///
/// The older protection showed all its values, so each column is open. Only the dates that it moved are compared as
/// moved dates.
fn old_copy(
    run: &Run<'_>,
    folder: &Path,
    people: &truth::People,
    old: &Rows,
) -> Result<(Vec<String>, Vec<String>), RunError> {
    let working = tempfile::tempdir().map_err(|_| RunError::Unknown)?;
    let mut before = Run::new(run.truth, working.path())?;
    for file in &run.truth.files {
        before.file(&folder.join("original").join(file), file)?;
    }
    let first = before.snapshot()?;
    let columns = known(&before, people, &first)?;
    let (snapshot, id) = confirmed(&before, &columns)?;
    let mut areas = before.areas.clone();
    let finished = Finished::new(&before.work, &snapshot, &mut areas)?;
    let originals = finished.originals();
    let is_moved = |header: &String| {
        let mut failures = people.failures.iter();
        failures.any(|failure| {
            matches!(failure, PlantedFailure::OneOffset { column, .. } if column == header)
        })
    };
    let copy = copy(id, &columns, |known| match is_moved(&known.header) {
        true => Method::MoveDates {},
        false => Method::Keep {},
    });
    let plan = Plan::new(&snapshot, &copy)?;
    let mut made = BTreeMap::new();
    for table in &plan.tables {
        let named = before.named.iter().find(|(id, _, _)| *id == table.id);
        let (_, own, _) = named.ok_or(RunError::Unknown)?;
        let old = old.get(own).ok_or(RunError::Unknown)?;
        let persons = persons(&before, &snapshot, &originals, (table.id, &columns))?;
        if persons.len() != old.len() {
            return Err(RunError::Unknown);
        }
        let after: Vec<ColumnType> = table.columns.iter().map(|column| column.kind).collect();
        let name = name(table.id);
        let beside = before.work.helper()?;
        let mut writer = CopyWriter::new(&beside, &name, &after)?;
        for ((order, cells), person) in (0..).zip(old).zip(persons) {
            let own = table.columns.iter();
            let own: Vec<Option<String>> = own
                .map(|column| cells.get(column.place).cloned().flatten())
                .collect();
            writer.add(CopiedRow { person, order }, &own)?;
        }
        let rows = writer.finish()?;
        let copied = Copied {
            name,
            rows,
            faults: Faults::default(),
            examples: BTreeMap::new(),
        };
        made.insert(table.id, copied);
    }
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let nothing = BTreeMap::new();
    let class = |table: TableId, column: ColumnId| class_of(recipe, &nothing, table, column);
    let sides = Sides::new(&snapshot, (&plan, &originals), &made, class)?;
    let remains = remains(&before.work, &snapshot, &copy, &plan, &made, &sides)?;
    let header = |table: TableId, column: ColumnId| {
        let mut all = columns.iter();
        let known = all.find(|known| (known.table, known.column) == (table, column));
        known.map(|known| known.header.clone())
    };
    let (mut leftovers, mut patterns) = (Vec::new(), Vec::new());
    for block in &remains.blocks {
        match block {
            Block::Leftover { table, column, .. } => leftovers.extend(header(*table, *column)),
            Block::Pattern { table, column } => patterns.extend(header(*table, *column)),
            _ => {}
        }
    }
    Ok((leftovers, patterns))
}

#[cfg(test)]
mod tests {
    use crate::SEED;
    use crate::cases::all;
    use crate::measure::measure;

    #[test]
    fn each_older_failure_of_protection_is_found_with_its_method() {
        let folder = tempfile::tempdir().unwrap();
        let cases = all(SEED);
        let about_people = cases.iter().filter(|case| case.truth.people.is_some());
        let mut failures = Vec::new();
        for case in about_people {
            case.save(folder.path()).unwrap();
            let measured = measure(&folder.path().join(&case.truth.id)).unwrap();
            let people = measured.people.unwrap();
            assert_eq!(people.person.0, people.person.1, "{}", case.truth.id);
            assert_eq!(people.alone.0, people.alone.1, "{}", case.truth.id);
            assert!(people.alone.0 > 0, "{}", case.truth.id);
            assert_eq!(people.open, Vec::<String>::new(), "{}", case.truth.id);
            failures.extend(people.failures);
        }
        assert_eq!(
            failures,
            [
                ("a part of an identifier stayed", true, true),
                ("all dates moved by the same days", true, true),
                ("safe by row, alone by person", true, true),
            ]
        );
    }
}
