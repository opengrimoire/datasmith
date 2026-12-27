//! Proposes keys, tables and relations.
//!
//! The rules ask for counts through [`Evidence`]. The engine answers with queries, and tests answer from memory. So
//! no value comes here, only how many there are.

use crate::names::{Hint, hint};
use ds_recipe::reading::Reading;
use ds_recipe::words::{plain, words};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// What the rules know about a column before they ask for counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnFacts {
    /// The header.
    pub header: String,
    /// How its values are read.
    pub reading: Reading,
    /// Letters of the longest value.
    pub longest: usize,
    /// True when every value has a digit, as codes and numbers of things do.
    pub has_digits: bool,
    /// True when every value has something else than digits. A number of a list, such as `0012`, says little.
    pub has_letters: bool,
}

/// What the rules know about a table before they ask for counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableFacts {
    /// Its name, which often says what each row is.
    pub name: String,
    /// Rows of the table.
    pub rows: u64,
    /// The columns.
    pub columns: Vec<ColumnFacts>,
}

/// Columns of a table: the place of the table, and the places of its columns.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The table.
    pub table: usize,
    /// The columns, at least one.
    pub columns: Vec<usize>,
}

/// The different values of some columns together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spread {
    /// Rows where no column is empty.
    pub filled: u64,
    /// Different values in these rows.
    pub different: u64,
}

/// How well one column decides another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repetition {
    /// Rows after the first one of each value of the deciding column.
    pub repeated: u64,
    /// Rows whose second value is not the most common one for their first value.
    pub exceptions: u64,
    /// Exceptions that a column without any connection would have, more or less.
    pub by_chance: u64,
}

/// How many values of one place exist in another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlap {
    /// Different values, without the empty ones.
    pub different: u64,
    /// Different values that the other place does not have.
    pub without_partner: u64,
    /// Rows with such a value.
    pub rows_without_partner: u64,
}

/// Counts that the rules need. Every answer is about converted values, where a missing value is empty.
pub trait Evidence {
    /// Why a count could not be made.
    type Error;

    /// Counts the different values of a place.
    ///
    /// # Errors
    ///
    /// When the count cannot be made.
    fn spread(&mut self, place: &Place) -> Result<Spread, Self::Error>;

    /// Counts how often `decided` changes while `by` stays the same.
    ///
    /// # Errors
    ///
    /// When the count cannot be made.
    fn repetition(
        &mut self,
        table: usize,
        by: usize,
        decided: usize,
    ) -> Result<Repetition, Self::Error>;

    /// Looks for the values of a place in another one.
    ///
    /// # Errors
    ///
    /// When the count cannot be made.
    fn overlap(&mut self, from: &Place, to: &Place) -> Result<Overlap, Self::Error>;
}

/// The columns that name each row of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    /// The columns.
    pub columns: Vec<usize>,
    /// Rows that have the name of an earlier row. They need a decision before the key can be used.
    pub repeated: u64,
}

/// Columns that repeat together and can be their own table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The table with the columns now.
    pub table: usize,
    /// The column that names each thing. It stays in the old table too.
    pub key: usize,
    /// Columns that move, with the rows that do not agree.
    pub columns: Vec<(usize, u64)>,
    /// Different things, which are the rows of the new table.
    pub things: u64,
    /// True when the column is the usual name of a thing. A phone or a free text can hide that the rows do not agree
    /// about the real name.
    pub is_clear: bool,
}

/// Values of a place that exist in the key of another table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    /// The columns with the values.
    pub from: Place,
    /// The key, in the same order.
    pub to: Place,
    /// The counts, with the values that have no partner.
    pub overlap: Overlap,
    /// True when the names or the values say it without a doubt. Counts alone do not, because two lists that count
    /// their own rows have the same numbers.
    pub is_clear: bool,
}

/// Columns that a key can have, at most.
const LONGEST_KEY: usize = 3;
/// Columns that are tried together. More would ask for thousands of counts.
const MOST_TRIED: usize = 8;
/// Dates that are tried as a part of a key.
const MOST_DATES: usize = 2;
/// Pairs of equal rows that chance must give, before their absence says something about a key with a date. More groups
/// of columns give more chances to find one without repeated rows, so they add to it.
const LEAST_REPEATED: u32 = 3;

/// Finds tables with the same columns, such as the files of three months. Each group has two tables or more.
#[must_use]
pub fn same_tables(tables: &[TableFacts]) -> Vec<Vec<usize>> {
    let mut groups: BTreeMap<BTreeSet<String>, Vec<usize>> = BTreeMap::new();
    for (place, table) in tables.iter().enumerate() {
        let headers: BTreeSet<String> = table
            .columns
            .iter()
            .map(|column| plain(&column.header))
            .collect();
        if headers.len() > 1 && headers.len() == table.columns.len() {
            groups.entry(headers).or_default().push(place);
        }
    }
    let mut groups: Vec<Vec<usize>> = groups
        .into_values()
        .filter(|group| group.len() > 1)
        .collect();
    groups.sort();
    groups
}

/// True for a column that can name something. Amounts, dates and long notes cannot.
fn can_name(column: &ColumnFacts) -> bool {
    let hint = hint(&column.header);
    let kind = matches!(column.reading, Reading::Text)
        || (matches!(column.reading, Reading::Integer { .. }) && hint != Hint::Year);
    kind && !matches!(hint, Hint::Quantity | Hint::Date) && column.longest <= 64
}

/// How good a column is as the name of a thing. A smaller number is better.
fn rank(place: usize, column: &ColumnFacts) -> (bool, bool, usize) {
    let named = hint(&column.header) == Hint::Identifier || column.has_digits;
    // Phones and mails change, and two people can have the same one.
    let words = words(&column.header);
    let contact = [
        "phone",
        "telefono",
        "tel",
        "celular",
        "movil",
        "mobile",
        "fax",
        "whatsapp",
        "mail",
        "email",
        "correo",
        "cp",
        "zip",
        "postcode",
        "postal",
        "ext",
        "extension",
    ];
    let changes = words.iter().any(|word| contact.contains(&word.as_str()));
    (changes, !named, place)
}

/// Proposes the key of a table: one column if possible, and three at most.
///
/// # Errors
///
/// When a count cannot be made.
pub fn key<E: Evidence>(
    table_place: usize,
    table: &TableFacts,
    evidence: &mut E,
) -> Result<Option<Key>, E::Error> {
    if table.rows < 2 {
        return Ok(None);
    }
    let mut candidates = Vec::new();
    for (place, column) in table.columns.iter().enumerate() {
        if !can_name(column) {
            continue;
        }
        let spread = evidence.spread(&Place {
            table: table_place,
            columns: vec![place],
        })?;
        if spread.filled == table.rows && spread.different > 1 {
            candidates.push((rank(place, column), place, spread.different));
        }
    }
    candidates.sort_unstable();
    let whole = candidates
        .iter()
        .find(|(_, _, different)| *different == table.rows);
    if let Some(((_, true, _), place, _)) = whole
        && let Some(columns) = first_columns(table_place, table, *place, &candidates, evidence)?
    {
        return Ok(Some(Key {
            columns,
            repeated: 0,
        }));
    }
    let single = whole
        .or_else(|| {
            // The best name with a few repeated rows: the same thing is there two times.
            let best = candidates.first();
            best.filter(|((changes, unnamed, _), _, different)| {
                !changes && !unnamed && different * 10 >= table.rows * 9
            })
        })
        .map(|&(_, place, different)| Key {
            columns: vec![place],
            repeated: table.rows - different,
        });
    if single.is_some() {
        return Ok(single);
    }
    // A free text or a contact never helps to name a row.
    let parts: Vec<(usize, u64)> = candidates
        .iter()
        .filter(|((changes, unnamed, _), place, _)| {
            let short = table
                .columns
                .get(*place)
                .is_some_and(|column| column.longest <= 24);
            !changes && (!unnamed || short)
        })
        .map(|&(_, place, different)| (place, different))
        .take(MOST_TRIED)
        .collect();
    if let Some(key) = together(table_place, table, &parts, &[], evidence)? {
        return Ok(Some(key));
    }
    // The hours of a person in a week: a date names a row only together with a thing.
    let mut dates = Vec::new();
    for (place, column) in table.columns.iter().enumerate() {
        if !matches!(column.reading, Reading::Date { .. }) || dates.len() == MOST_DATES {
            continue;
        }
        let spread = evidence.spread(&Place {
            table: table_place,
            columns: vec![place],
        })?;
        if spread.filled == table.rows && spread.different > 1 {
            dates.push((place, spread.different));
        }
    }
    together(table_place, table, &parts, &dates, evidence)
}

/// The fewest columns that name each row together. With `dates`, one of them is a date, and it is not a key when the
/// rows would probably be different by chance too.
fn together<E: Evidence>(
    table_place: usize,
    table: &TableFacts,
    parts: &[(usize, u64)],
    dates: &[(usize, u64)],
    evidence: &mut E,
) -> Result<Option<Key>, E::Error> {
    let all: Vec<(usize, u64)> = parts.iter().chain(dates).copied().collect();
    let is_date = |place: &usize| dates.iter().any(|(date, _)| date == place);
    let product = |columns: &[usize]| {
        let sizes = all.iter().filter(|(place, _)| columns.contains(place));
        sizes.fold(1_u64, |product, (_, size)| product.saturating_mul(*size))
    };
    let groups: Vec<Vec<usize>> = (2..=LONGEST_KEY)
        .flat_map(|size| combinations(&all, size, table.rows))
        .filter(|columns| {
            dates.is_empty() || columns.iter().filter(|one| is_date(one)).count() == 1
        })
        .collect();
    let least = LEAST_REPEATED + groups.len().checked_ilog2().unwrap_or(0);
    let pairs = table.rows.saturating_mul(table.rows.saturating_sub(1)) / 2;
    for mut columns in groups {
        if !dates.is_empty() && pairs < product(&columns).saturating_mul(u64::from(least)) {
            continue;
        }
        columns.sort_unstable();
        let spread = evidence.spread(&Place {
            table: table_place,
            columns: columns.clone(),
        })?;
        if spread.different == table.rows {
            return Ok(Some(Key {
                columns,
                repeated: 0,
            }));
        }
    }
    Ok(None)
}

/// The columns before a text that never repeats, when they name each row too: "Tower" and "Flat" before the owner. People
/// write the name of a thing first, and two owners can have the same name next month.
fn first_columns<E: Evidence>(
    table_place: usize,
    table: &TableFacts,
    text: usize,
    candidates: &[((bool, bool, usize), usize, u64)],
    evidence: &mut E,
) -> Result<Option<Vec<usize>>, E::Error> {
    if !(2..=LONGEST_KEY).contains(&text) {
        return Ok(None);
    }
    let before = || candidates.iter().filter(|(_, place, _)| *place < text);
    let has_code = before().any(|((changes, unnamed, _), _, _)| !changes && !unnamed);
    if before().count() < text || !has_code {
        return Ok(None);
    }
    let columns: Vec<usize> = (0..text).collect();
    let spread = evidence.spread(&Place {
        table: table_place,
        columns: columns.clone(),
    })?;
    Ok((spread.different == table.rows).then_some(columns))
}

/// Rows that say what the same things were at different times.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Versions {
    /// The column that names each thing.
    pub key: usize,
    /// The column with the time of each change.
    pub date: usize,
    /// Rows after the first one of each thing.
    pub repeated: u64,
}

/// Words of a header for the time of the last change.
const CHANGES: [&str; 18] = [
    "update",
    "updated",
    "modified",
    "modification",
    "change",
    "changed",
    "revised",
    "revision",
    "version",
    "actualizado",
    "actualizada",
    "actualizacion",
    "modificado",
    "modificada",
    "modificacion",
    "cambio",
    "revisado",
    "revisada",
];

/// Finds a table with several versions of the same things, such as customers with the date of their last change. Many
/// tables have a customer and a date, for example sales, so the header of the only date must say it.
///
/// # Errors
///
/// When a count cannot be made.
pub fn versions<E: Evidence>(
    table_place: usize,
    table: &TableFacts,
    evidence: &mut E,
) -> Result<Option<Versions>, E::Error> {
    let columns = || table.columns.iter().enumerate();
    let mut dates = columns().filter(|(_, column)| matches!(column.reading, Reading::Date { .. }));
    let (Some((date, column)), None) = (dates.next(), dates.next()) else {
        return Ok(None);
    };
    let words = words(&column.header);
    if !words.iter().any(|word| CHANGES.contains(&word.as_str())) {
        return Ok(None);
    }
    let names = columns().filter(|(_, column)| can_name(column));
    let names = names.map(|(place, column)| (rank(place, column), place));
    let Some((_, key)) = names
        .min()
        .filter(|((changes, unnamed, _), _)| !changes && !unnamed)
    else {
        return Ok(None);
    };
    let spread = evidence.spread(&Place {
        table: table_place,
        columns: vec![key],
    })?;
    // With many rows for each thing it is a history, and every row of it matters.
    let is_list = spread.filled == table.rows && spread.different * 2 >= table.rows;
    let repeated = table.rows.saturating_sub(spread.different);
    Ok((is_list && repeated > 0).then_some(Versions {
        key,
        date,
        repeated,
    }))
}

/// Groups of columns that have enough different values to name every row.
fn combinations(parts: &[(usize, u64)], size: usize, rows: u64) -> Vec<Vec<usize>> {
    let mut groups: Vec<(usize, u64, Vec<usize>)> = vec![(0, 1, Vec::new())];
    for _ in 0..size {
        groups = groups
            .iter()
            .flat_map(|(next, product, columns)| {
                parts
                    .iter()
                    .enumerate()
                    .skip(*next)
                    .map(move |(index, (place, different))| {
                        let mut columns = columns.clone();
                        columns.push(*place);
                        (index + 1, product.saturating_mul(*different), columns)
                    })
            })
            .collect();
    }
    groups
        .into_iter()
        .filter(|(_, product, _)| *product >= rows)
        .map(|(_, _, columns)| columns)
        .collect()
}

/// Exceptions that still allow a proposal: one of fifty rows, and always one.
const fn few(exceptions: u64, rows: u64) -> bool {
    exceptions * 50 <= rows || (exceptions == 1 && rows >= 10)
}

/// Pairs of a column and a key that are compared in a database. After them, only the ones with the same name are.
const MOST_OVERLAPS: usize = 10_000;
/// Pairs of columns that are compared in one table. With 50 columns, it is every pair.
const MOST_PAIRS: usize = 2_500;

/// Proposes tables to take out of a table, because their columns repeat together. `without` has the columns that name no
/// new table, such as the ones that a person refused. Another name of the same thing does not take their place.
///
/// # Errors
///
/// When a count cannot be made.
pub fn splits<E: Evidence>(
    table_place: usize,
    table: &TableFacts,
    without: &[usize],
    evidence: &mut E,
) -> Result<Vec<Split>, E::Error> {
    // The best names come first, so a very wide table only loses the ones that nobody would choose.
    let mut names: Vec<usize> = (0..table.columns.len())
        .filter(|&place| table.columns.get(place).is_some_and(can_name))
        .collect();
    names.sort_by_key(|&place| table.columns.get(place).map(|column| rank(place, column)));
    names.truncate((MOST_PAIRS / table.columns.len().max(1)).max(1));
    names.sort_unstable();
    // For each column that repeats: the columns that it decides.
    let mut deciding: Vec<(usize, u64, BTreeMap<usize, u64>)> = Vec::new();
    for by in names {
        let spread = evidence.spread(&Place {
            table: table_place,
            columns: vec![by],
        })?;
        // Few things that repeat often enough. Otherwise nothing is saved.
        if spread.different < 3 || spread.filled * 10 < spread.different * 13 {
            continue;
        }
        let mut decided = BTreeMap::new();
        for (other, _) in table.columns.iter().enumerate() {
            if other == by {
                continue;
            }
            let found = evidence.repetition(table_place, by, other)?;
            let surprising = found.by_chance >= 8 && found.exceptions * 10 <= found.by_chance;
            if surprising && few(found.exceptions, found.repeated) {
                decided.insert(other, found.exceptions);
            }
        }
        if !decided.is_empty() {
            deciding.push((by, spread.different, decided));
        }
    }
    // Two columns that decide each other are two names of the same thing. The better name stays.
    let better = |one: usize, other: usize| {
        let rank = |place: usize| table.columns.get(place).map(|column| rank(place, column));
        rank(one) < rank(other)
    };
    let names: Vec<usize> = deciding
        .iter()
        .filter(|(by, _, decided)| {
            !deciding.iter().any(|(other, _, back)| {
                decided.contains_key(other) && back.contains_key(by) && better(*other, *by)
            })
        })
        .map(|(by, _, _)| *by)
        .collect();
    deciding.retain(|(by, _, _)| names.contains(by) && !without.contains(by));
    // The nearest thing owns a column: the customer owns its city, and not each order of the customer.
    deciding.sort_by_key(|(by, things, _)| (*things, *by));
    let mut owned = BTreeSet::new();
    let mut splits = Vec::new();
    for (by, things, decided) in deciding {
        let columns: Vec<(usize, u64)> = decided
            .into_iter()
            .filter(|(column, _)| !owned.contains(column))
            .collect();
        let named = table
            .columns
            .get(by)
            .is_some_and(|column| hint(&column.header) == Hint::Identifier);
        // One date or one amount can repeat by chance, and it is not a thing of its own.
        let describes = columns.iter().any(|(column, _)| {
            let reading = table.columns.get(*column).map(|column| &column.reading);
            reading == Some(&Reading::Text)
        });
        if columns.is_empty() || (columns.len() < 2 && !(named && describes)) {
            continue;
        }
        let rank = table.columns.get(by).map(|column| rank(by, column));
        owned.extend(columns.iter().map(|(column, _)| *column));
        splits.push(Split {
            table: table_place,
            key: by,
            columns,
            things,
            is_clear: matches!(rank, Some((false, false, _))),
        });
    }
    Ok(splits)
}

/// A name for the table of the things that a column names: "Doctor" for "Doctor ID". When the header only says that it is
/// a code, the first text about the thing gives the name.
#[must_use]
pub fn name_of_things(key: &str, texts: &[&str]) -> String {
    let mut headers = std::iter::once(&key).chain(texts);
    let named = headers.find_map(|header| {
        let is_word = |word: &&str| {
            let word = plain(word.trim_matches(|letter: char| !letter.is_alphanumeric()));
            !word.is_empty() && !EMPTY_WORDS.contains(&word.as_str())
        };
        let mut words: Vec<&str> = header.split_whitespace().collect();
        let start = words.iter().position(is_word)?;
        let end = words.iter().rposition(is_word)?;
        words.truncate(end + 1);
        Some(words.split_off(start).join(" "))
    });
    named.unwrap_or_else(|| key.trim().to_owned())
}

/// Words that say that a column names something, and not what it names.
const EMPTY_WORDS: [&str; 18] = [
    "id", "no", "num", "numero", "number", "nro", "clave", "codigo", "code", "key", "folio", "ref",
    "de", "del", "of", "the", "el", "la",
];

/// The words of a name that say what a thing is, in the same form for one and for many.
fn things(name: &str) -> BTreeSet<String> {
    let is_empty = |word: &String| EMPTY_WORDS.contains(&word.as_str());
    let words = words(name).into_iter().filter(|word| !is_empty(word));
    let single = |word: String| {
        let word = word.trim_end_matches('s').trim_end_matches('e');
        word.strip_suffix('y')
            .map_or_else(|| word.to_owned(), |start| format!("{start}i"))
    };
    words.map(single).collect()
}

/// True when two headers name the same thing: `Cliente` and `No. de cliente`.
fn same_thing(one: &str, other: &str) -> bool {
    let (one, other) = (things(one), things(other));
    !one.is_empty() && one == other
}

/// True when a header has the name of a table: `Project` for the table `projects`.
fn names_table(header: &str, table: &str) -> bool {
    let is_number = |word: &String| word.bytes().all(|byte| byte.is_ascii_digit());
    let (thing, mut table) = (things(header), things(table));
    table.retain(|word| !is_number(word));
    !thing.is_empty() && thing == table
}

/// Proposes relations between tables with these keys.
///
/// # Errors
///
/// When a count cannot be made.
pub fn relations<E: Evidence>(
    tables: &[TableFacts],
    keys: &[Option<Key>],
    evidence: &mut E,
) -> Result<Vec<Relation>, E::Error> {
    let mut found: Vec<Relation> = Vec::new();
    let mut weak: Vec<Relation> = Vec::new();
    let mut compared = 0;
    for (to_table, key) in keys.iter().enumerate() {
        let (Some(key), Some(target)) = (key, tables.get(to_table)) else {
            continue;
        };
        let to = Place {
            table: to_table,
            columns: key.columns.clone(),
        };
        for (from_table, table) in tables.iter().enumerate() {
            if from_table == to_table {
                continue;
            }
            let own = keys.get(from_table).and_then(Option::as_ref);
            for columns in partners(table, target, &key.columns) {
                let is_own = own.is_some_and(|own| own.columns == columns);
                let name = name((table, &columns), (target, &key.columns));
                // Two tables that count their own rows both have a "Number", with the same values.
                if is_own && matches!(name, Name::Equal | Name::None) {
                    continue;
                }
                let named = name != Name::None;
                compared += 1;
                if compared > MOST_OVERLAPS && !named {
                    continue;
                }
                let from = Place {
                    table: from_table,
                    columns,
                };
                let overlap = evidence.overlap(&from, &to)?;
                let is_found = is_relation(table, &from.columns, overlap, named);
                let mut texts = from.columns.iter().filter_map(|&at| table.columns.get(at));
                let is_clear = match name {
                    Name::Thing => true,
                    Name::Part | Name::Equal => false,
                    Name::None => texts.any(|column| column.has_letters),
                };
                let is_weak = is_special(table, &from.columns)
                    && overlap.different >= 2
                    && overlap.without_partner == 0;
                let relation = Relation {
                    from,
                    to: to.clone(),
                    overlap,
                    is_clear: is_clear && is_found,
                };
                if is_found {
                    found.push(relation);
                } else if is_weak {
                    weak.push(relation);
                }
            }
        }
    }

    // Two tables with the same key: the one with more things is the target, and never in both directions.
    let both_ways: Vec<Relation> = found
        .iter()
        .filter(|one| {
            found.iter().any(|other| {
                other.from == one.to && other.to == one.from && {
                    let size = |place: &Place| tables.get(place.table).map(|table| table.rows);
                    (size(&one.to), one.to.table) < (size(&other.to), other.to.table)
                }
            })
        })
        .cloned()
        .collect();
    found.retain(|relation| !both_ways.contains(relation));
    // The same columns refer to one thing: the table that has the most of their values, and then the longest list.
    let order = |relation: &Relation| {
        let size = tables.get(relation.to.table).map_or(0, |table| table.rows);
        let missing = relation.overlap.without_partner;
        (missing, Reverse(size), relation.to.table)
    };
    let best: Vec<bool> = found
        .iter()
        .map(|one| {
            let mut others = found.iter().filter(|other| other.from == one.from);
            others.all(|other| order(one) <= order(other))
        })
        .collect();
    let mut best = best.into_iter();
    found.retain(|_| best.next().unwrap_or(false));
    // The person who approves is in the same list as the person who asks, also when there are only a few of them.
    weak.retain(|weak| {
        let is_free = !found.iter().any(|found| found.from == weak.from);
        let mut found = found.iter();
        is_free && found.any(|found| found.from.table == weak.from.table && found.to == weak.to)
    });
    weak.sort_by_key(|weak| (weak.from.clone(), order(weak)));
    weak.dedup_by(|next, first| next.from == first.from);
    found.append(&mut weak);
    Ok(found)
}

/// What the headers say about some columns and the key of another table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    /// Every header names the same thing, or the table itself.
    Thing,
    /// Some do, and the others are only equal, as in `Branch` and `Number`.
    Part,
    /// They are equal, but `Number` is the number of anything.
    Equal,
    /// Another name.
    None,
}

fn name((table, from): (&TableFacts, &[usize]), (target, key): (&TableFacts, &[usize])) -> Name {
    let header = |table: &TableFacts, place: usize| {
        let column = table.columns.get(place);
        column
            .map(|column| column.header.clone())
            .unwrap_or_default()
    };
    if let ([from], [_]) = (from, key)
        && names_table(&header(table, *from), &target.name)
    {
        return Name::Thing;
    }
    let mut things = 0;
    for (&from, &to) in from.iter().zip(key) {
        let (from, to) = (header(table, from), header(target, to));
        if same_thing(&from, &to) {
            things += 1;
        } else if plain(&from) != plain(&to) {
            return Name::None;
        }
    }
    match things {
        0 => Name::Equal,
        all if all == key.len() => Name::Thing,
        _ => Name::Part,
    }
}

/// Columns of a table that can have the values of a key of another one.
fn partners(table: &TableFacts, target: &TableFacts, key: &[usize]) -> Vec<Vec<usize>> {
    let fits = |from: &ColumnFacts, to: &ColumnFacts| {
        can_name(from)
            && std::mem::discriminant(&from.reading) == std::mem::discriminant(&to.reading)
    };
    if let [key] = key {
        let Some(to) = target.columns.get(*key) else {
            return Vec::new();
        };
        return (0..table.columns.len())
            .filter(|&from| table.columns.get(from).is_some_and(|from| fits(from, to)))
            .map(|from| vec![from])
            .collect();
    }
    // With several columns, only the names can say which one belongs to which.
    let columns: Option<Vec<usize>> = key
        .iter()
        .map(|&key| {
            let to = target.columns.get(key)?;
            table.columns.iter().position(|from| {
                let is_equal = plain(&from.header) == plain(&to.header);
                fits(from, to) && (is_equal || same_thing(&from.header, &to.header))
            })
        })
        .collect();
    columns.into_iter().collect()
}

/// True when a value says more than a short whole number, because those are everywhere.
fn is_special(table: &TableFacts, from: &[usize]) -> bool {
    let mut columns = from.iter().filter_map(|&place| table.columns.get(place));
    columns.any(|column| matches!(column.reading, Reading::Text) && column.longest >= 4)
}

/// Decides with the values first. A name alone is never enough, and neither are small numbers alone.
fn is_relation(table: &TableFacts, from: &[usize], overlap: Overlap, named: bool) -> bool {
    let partners = overlap.different - overlap.without_partner.min(overlap.different);
    if partners == 0 {
        return false;
    }
    if named {
        return partners * 2 >= overlap.different;
    }
    let share = |percent: u64| partners * 100 >= overlap.different * percent;
    is_special(table, from) && ((partners >= 5 && share(90)) || (partners >= 20 && share(80)))
}
