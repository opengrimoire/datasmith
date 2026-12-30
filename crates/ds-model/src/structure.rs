//! Proposes keys, tables and relations.
//!
//! The rules ask for counts through [`Evidence`]. The engine answers with queries, and tests answer from memory. So
//! no value comes here, only how many there are.

mod relations;

pub use relations::{relations, still_holds};

use crate::names::{Hint, hint};
use ds_recipe::reading::Reading;
use ds_recipe::words::{plain, words};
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
    /// True when a person already said how the table names its rows.
    pub is_decided: bool,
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

    /// Counts how often `decided` changes while `by` stays the same. With `among`, each thing that this column names
    /// counts one time, and not each of its rows.
    ///
    /// # Errors
    ///
    /// When the count cannot be made.
    fn repetition(
        &mut self,
        table: usize,
        by: usize,
        decided: usize,
        among: Option<usize>,
    ) -> Result<Repetition, Self::Error>;

    /// Counts how many values fit between the smallest and the largest one of a column: the days of a date, or the
    /// numbers after the same letters, for all beginnings together. Nothing when a value is something else.
    ///
    /// # Errors
    ///
    /// When the count cannot be made.
    fn range(&mut self, table: usize, column: usize) -> Result<Option<u64>, Self::Error>;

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
    // The hours of a person in a week: a date names a row together with a thing. Alone it does when there is one row for
    // each day.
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
        if spread.different == table.rows
            && let Some(days) = evidence.range(table_place, place)?
            && pairs(table.rows) >= days.saturating_mul(u64::from(LEAST_REPEATED))
        {
            return Ok(Some(Key {
                columns: vec![place],
                repeated: 0,
            }));
        }
    }
    together(table_place, table, &parts, &dates, evidence)
}

/// Pairs that some rows have.
const fn pairs(rows: u64) -> u64 {
    rows.saturating_mul(rows.saturating_sub(1)) / 2
}

/// The columns that name each row together. The ones with the fewest possible groups come first, because chance explains
/// them the least: a shirt number and the name of a player are different anyway. With `dates`, one of them is a date, and
/// it is not a key when the rows would probably be different by chance too.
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
    let mut groups: Vec<Vec<usize>> = (2..=LONGEST_KEY)
        .flat_map(|size| combinations(&all, size, table.rows))
        .filter(|columns| {
            dates.is_empty() || columns.iter().filter(|one| is_date(one)).count() == 1
        })
        .collect();
    groups.sort_by_key(|columns| product(columns));
    let least = LEAST_REPEATED + groups.len().checked_ilog2().unwrap_or(0);
    let pairs = pairs(table.rows);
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
            let found = evidence.repetition(table_place, by, other, None)?;
            if is_surprising(found) {
                decided.insert(other, found.exceptions);
            }
        }
        if !decided.is_empty() {
            deciding.push((by, spread.different, decided));
        }
    }
    // Two columns that decide each other are two names of the same thing. The better name stays.
    let decides = |by: usize, other: usize| {
        let mut deciding = deciding.iter();
        deciding.any(|(known, _, decided)| *known == by && decided.contains_key(&other))
    };
    let twins: BTreeSet<(usize, usize)> = deciding
        .iter()
        .flat_map(|(by, _, decided)| decided.keys().map(|other| (*by, *other)))
        .filter(|&(by, other)| decides(other, by))
        .collect();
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
    for (place, (by, things, decided)) in deciding.iter().enumerate() {
        let columns: Vec<(usize, u64)> = decided
            .iter()
            .filter(|(column, _)| !owned.contains(*column))
            .map(|(&column, &exceptions)| (column, exceptions))
            .collect();
        let named = table
            .columns
            .get(*by)
            .is_some_and(|column| hint(&column.header) == Hint::Identifier);
        // One date or one amount can repeat by chance, so a person says if it is a thing of its own. One text can be a
        // detail of something else, such as the state of a city. It is not when the name of the column says so, or when
        // it is another name of the same thing, such as the code and the name of a club.
        let is_text = |(column, _): &(usize, u64)| {
            let reading = table.columns.get(*column).map(|column| &column.reading);
            reading == Some(&Reading::Text)
        };
        let is_alone = columns.len() < 2;
        let is_detail = |column: &(usize, u64)| {
            is_alone && !named && is_text(column) && !twins.contains(&(*by, column.0))
        };
        if columns.first().is_none_or(is_detail) {
            continue;
        }
        // Each member has one fee and one category, so all payments of a member agree about both. Only the members say
        // if the category decides the fee.
        let inner = deciding.iter().skip(place + 1);
        let inner = inner.filter(|(_, _, decided)| decided.contains_key(by));
        let mut holds = true;
        if let Some((inner, _, both)) = inner.min_by_key(|(_, things, _)| *things) {
            for (column, _) in columns
                .iter()
                .filter(|(column, _)| both.contains_key(column))
            {
                let found = evidence.repetition(table_place, *by, *column, Some(*inner))?;
                holds &= is_surprising(found);
            }
        }
        if is_alone && !holds {
            continue;
        }
        let rank = table.columns.get(*by).map(|column| rank(*by, column));
        let is_clear = matches!(rank, Some((false, false, _)))
            && holds
            && (!is_alone || (named && is_text(&columns[0])));
        owned.extend(columns.iter().map(|(column, _)| *column));
        splits.push(Split {
            table: table_place,
            key: *by,
            columns,
            things: *things,
            is_clear,
        });
    }
    Ok(splits)
}

/// True when a column repeats with another one more than chance explains.
const fn is_surprising(found: Repetition) -> bool {
    found.by_chance >= 8
        && found.exceptions * 10 <= found.by_chance
        && few(found.exceptions, found.repeated)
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
