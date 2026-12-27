//! Proposes relations between tables.

use super::{
    ColumnFacts, EMPTY_WORDS, Evidence, Key, Overlap, Place, Relation, TableFacts, can_name,
};
use ds_recipe::reading::Reading;
use ds_recipe::words::{plain, words};
use std::cmp::Reverse;
use std::collections::BTreeSet;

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

/// A relation without a name is offered when chance gives it less than one time in this many looks at a database.
const RARE: f64 = 100.0;
/// Pairs of a column and a key that are compared in a database. After them, only the ones with the same name are.
const MOST_OVERLAPS: usize = 10_000;
/// Groups of columns that are compared with one key of several columns.
const MOST_GROUPS: usize = 16;

/// A relation that the values allow.
struct Candidate {
    relation: Relation,
    /// True when only chance speaks for it, and neither a name nor the form of the values.
    is_guess: bool,
}

/// Proposes relations between tables with these keys.
///
/// The names and the form of the values decide what is clear. Chance only decides what is worth a question: when a list
/// has a few of the numbers of its range, another list with the same ones is no accident.
///
/// # Errors
///
/// When a count cannot be made.
pub fn relations<E: Evidence>(
    tables: &[TableFacts],
    keys: &[Option<Key>],
    evidence: &mut E,
) -> Result<Vec<Relation>, E::Error> {
    let mut found = Vec::new();
    let mut weak = Vec::new();
    let pairs = pairs(tables, keys);
    for (compared, (from, to)) in pairs.iter().enumerate() {
        let (Some(table), Some(target)) = (tables.get(from.table), tables.get(to.table)) else {
            continue;
        };
        let own = keys.get(from.table).and_then(Option::as_ref);
        let is_own = own.is_some_and(|own| own.columns == from.columns);
        let name = name((table, &from.columns), (target, &to.columns));
        // Two tables that count their own rows both have a "Number", with the same values. Only chance can say more.
        let counts = is_own && matches!(name, Name::Equal | Name::None);
        let named = name != Name::None && !counts;
        if compared >= MOST_OVERLAPS && !named {
            continue;
        }
        let overlap = evidence.overlap(from, to)?;
        let has_letters = has_letters(table, &from.columns);
        let fits = is_relation(table, &from.columns, overlap, named);
        let is_guess = counts || !fits;
        let is_found = if is_guess && are_most(overlap) {
            match list(to, evidence)? {
                Some((has, fit)) => is_rare(overlap, (has, fit), pairs.len()),
                None => fits && has_letters,
            }
        } else {
            !is_guess
        };
        let is_clear = match name {
            Name::Thing => true,
            Name::Part | Name::Equal => false,
            Name::None => has_letters,
        };
        let is_weak = !counts
            && is_special(table, &from.columns)
            && overlap.different >= 2
            && overlap.without_partner == 0;
        let relation = Relation {
            from: from.clone(),
            to: to.clone(),
            overlap,
            is_clear: is_clear && is_found && !is_guess,
        };
        if is_found {
            found.push(Candidate { relation, is_guess });
        } else if is_weak {
            weak.push(relation);
        }
    }
    let mut found = best(tables, found, weak);
    let groups = groups(tables, keys, &found, evidence)?;
    found.extend(best(tables, groups, Vec::new()));
    Ok(found)
}

/// Each key of one column, with the columns of the other tables that can have its values.
fn pairs(tables: &[TableFacts], keys: &[Option<Key>]) -> Vec<(Place, Place)> {
    let mut pairs = Vec::new();
    for (to_table, (key, target)) in keys.iter().zip(tables).enumerate() {
        let Some([key]) = key.as_ref().map(|key| key.columns.as_slice()) else {
            continue;
        };
        let Some(to) = target.columns.get(*key) else {
            continue;
        };
        for (from_table, table) in tables.iter().enumerate() {
            let columns = table.columns.iter().enumerate();
            let columns = columns.filter(|(_, from)| from_table != to_table && fits(from, to));
            pairs.extend(columns.map(|(column, _)| {
                let place = |table, column| Place {
                    table,
                    columns: vec![column],
                };
                (place(from_table, column), place(to_table, *key))
            }));
        }
    }
    pairs
}

/// Keeps one target for the columns of each relation.
fn best(
    tables: &[TableFacts],
    mut found: Vec<Candidate>,
    mut weak: Vec<Relation>,
) -> Vec<Relation> {
    // Two tables with the same key: the one with more things is the target, and never in both directions.
    let size = |place: &Place| tables.get(place.table).map_or(0, |table| table.rows);
    let is_back = |one: &Relation| {
        found.iter().any(
            |Candidate {
                 relation: other, ..
             }| {
                other.from == one.to
                    && other.to == one.from
                    && (size(&one.to), one.to.table) < (size(&other.to), other.to.table)
            },
        )
    };
    let back: Vec<bool> = found.iter().map(|one| is_back(&one.relation)).collect();
    let mut back = back.into_iter();
    found.retain(|_| !back.next().unwrap_or(false));
    // The same columns refer to one thing: the table that has the most of their values, and then the longest list.
    let order = |relation: &Relation| {
        let missing = relation.overlap.without_partner;
        (missing, Reverse(size(&relation.to)), relation.to.table)
    };
    let mut found: Vec<Relation> = {
        found.sort_by_key(|one| {
            let from = one.relation.from.clone();
            (from, one.is_guess, order(&one.relation))
        });
        found.into_iter().map(|one| one.relation).collect()
    };
    found.dedup_by(|next, first| next.from == first.from);
    // The person who approves is in the same list as the person who asks, also when there are only a few of them.
    weak.retain(|weak| {
        let is_free = !found.iter().any(|found| found.from == weak.from);
        let mut found = found.iter();
        is_free && found.any(|found| found.from.table == weak.from.table && found.to == weak.to)
    });
    weak.sort_by_key(|weak| (weak.from.clone(), order(weak)));
    weak.dedup_by(|next, first| next.from == first.from);
    found.append(&mut weak);
    found
}

/// Why a column can be a part of a key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    /// The headers are the same or name the same thing.
    Name,
    /// The values have letters and exist there, or both columns refer to the same table.
    Values,
    /// The values are numbers that exist there, as they do almost everywhere.
    Number,
}

/// Relations to the keys with several columns. `known` has the ones with one column.
fn groups<E: Evidence>(
    tables: &[TableFacts],
    keys: &[Option<Key>],
    known: &[Relation],
    evidence: &mut E,
) -> Result<Vec<Candidate>, E::Error> {
    let mut found = Vec::new();
    for (to_table, (key, target)) in keys.iter().zip(tables).enumerate() {
        let Some(key) = key.as_ref().filter(|key| key.columns.len() > 1) else {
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
            let mut groups: Vec<(Vec<usize>, Vec<Link>)> = vec![(Vec::new(), Vec::new())];
            for &part in &key.columns {
                let part = (to_table, part);
                let links = links(tables, from_table, part, known, evidence)?;
                groups = groups
                    .iter()
                    .flat_map(|(columns, before)| {
                        let free = links.iter().filter(|(place, _)| !columns.contains(place));
                        free.map(|&(place, link)| {
                            let columns = columns.iter().copied().chain([place]).collect();
                            (columns, before.iter().copied().chain([link]).collect())
                        })
                    })
                    .take(MOST_GROUPS)
                    .collect();
            }
            let tries = groups.len();
            let own = keys.get(from_table).and_then(Option::as_ref);
            for (columns, links) in groups {
                let name = name((table, &columns), (target, &key.columns));
                let is_own = own.is_some_and(|own| own.columns == columns);
                let is_number = |link: &Link| *link == Link::Number;
                if links.iter().all(is_number) || (is_own && name == Name::Equal) {
                    continue;
                }
                let from = Place {
                    table: from_table,
                    columns,
                };
                let overlap = evidence.overlap(&from, &to)?;
                let named = links.iter().all(|link| *link == Link::Name);
                let is_found = if named {
                    is_relation(table, &from.columns, overlap, true)
                } else if links.iter().any(is_number) {
                    is_rare(overlap, group(&to, evidence)?, tries)
                } else {
                    are_most(overlap)
                };
                if is_found {
                    let relation = Relation {
                        from,
                        to: to.clone(),
                        overlap,
                        is_clear: named && name == Name::Thing,
                    };
                    let is_guess = !named;
                    found.push(Candidate { relation, is_guess });
                }
            }
        }
    }
    Ok(found)
}

/// The columns of a table that can be this part of a key. When one has its name, the others cannot.
fn links<E: Evidence>(
    tables: &[TableFacts],
    from_table: usize,
    (to_table, part): (usize, usize),
    known: &[Relation],
    evidence: &mut E,
) -> Result<Vec<(usize, Link)>, E::Error> {
    let table = tables.get(from_table).map(|table| table.columns.as_slice());
    let to = tables.get(to_table).and_then(|to| to.columns.get(part));
    let (Some(table), Some(to)) = (table, to) else {
        return Ok(Vec::new());
    };
    let columns = || table.iter().enumerate().filter(|(_, from)| fits(from, to));
    let named = columns().find(|(_, from)| {
        plain(&from.header) == plain(&to.header) || same_thing(&from.header, &to.header)
    });
    if let Some((place, _)) = named {
        return Ok(vec![(place, Link::Name)]);
    }
    let there = Place {
        table: to_table,
        columns: vec![part],
    };
    let target = |place: &Place| {
        let mut known = known.iter().filter(|known| known.from == *place);
        known.next().map(|known| &known.to)
    };
    let mut links = Vec::new();
    for (place, column) in columns() {
        let here = Place {
            table: from_table,
            columns: vec![place],
        };
        if target(&here).is_some() && target(&here) == target(&there) {
            links.push((place, Link::Values));
            continue;
        }
        let overlap = evidence.overlap(&here, &there)?;
        if column.has_letters && are_most(overlap) {
            links.push((place, Link::Values));
        } else if !column.has_letters && overlap.different > 1 && overlap.without_partner == 0 {
            links.push((place, Link::Number));
        }
    }
    Ok(links)
}

/// The values of a key, and how many fit between its smallest and its largest one. Nothing for a key without numbers.
fn list<E: Evidence>(key: &Place, evidence: &mut E) -> Result<Option<(u64, u64)>, E::Error> {
    let [column] = key.columns.as_slice() else {
        return Ok(None);
    };
    let Some(fit) = evidence.range(key.table, *column)? else {
        return Ok(None);
    };
    Ok(Some((evidence.spread(key)?.different, fit)))
}

/// The groups of values of a key with several columns, and how many there would be if every value came with every other.
fn group<E: Evidence>(key: &Place, evidence: &mut E) -> Result<(u64, u64), E::Error> {
    let mut all = 1_u64;
    for &column in &key.columns {
        let part = Place {
            table: key.table,
            columns: vec![column],
        };
        all = all.saturating_mul(evidence.spread(&part)?.different);
    }
    Ok((evidence.spread(key)?.different, all))
}

/// True when almost all values have a partner, and there are enough of them.
const fn are_most(overlap: Overlap) -> bool {
    let partners = overlap.different.saturating_sub(overlap.without_partner);
    partners >= 5 && partners * 10 >= overlap.different * 9
}

/// True when so many partners are not an accident. The key has `has` of the `fit` values that it could have, so this is
/// how often any value has a partner. `tries` says how many times somebody looked.
fn is_rare(overlap: Overlap, (has, fit): (u64, u64), tries: usize) -> bool {
    if !are_most(overlap) || has >= fit {
        return false;
    }
    let missing = overlap.without_partner;
    let partners = overlap.different.saturating_sub(missing);
    // The ways to choose the ones without a partner. In logarithms, because the numbers are too small for anything else.
    let ways: f64 = (1..=missing)
        .map(|place| ((partners + place) as f64 / place as f64).ln())
        .sum();
    let chance = ways + partners as f64 * (has as f64 / fit as f64).ln();
    chance + (tries.max(1) as f64).ln() + RARE.ln() <= 0.0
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

/// True when a relation still has a reason after its columns became texts. A name says more than chance.
#[must_use]
pub const fn still_holds(overlap: Overlap, is_clear: bool) -> bool {
    let partners = overlap.different.saturating_sub(overlap.without_partner);
    let least = if is_clear { 50 } else { 90 };
    partners > 0 && partners * 100 >= overlap.different * least
}

/// True when a column can have the values of a part of a key. One header can say that its numbers are names, and the
/// other one not, so whole numbers can be the same as texts.
fn fits(from: &ColumnFacts, to: &ColumnFacts) -> bool {
    let is_same = match (&from.reading, &to.reading) {
        (Reading::Integer { .. }, Reading::Text) => !to.has_letters,
        (Reading::Text, Reading::Integer { .. }) => !from.has_letters,
        (from, to) => std::mem::discriminant(from) == std::mem::discriminant(to),
    };
    can_name(from) && is_same
}

/// True when a column has more than numbers in every value.
fn has_letters(table: &TableFacts, from: &[usize]) -> bool {
    let mut columns = from.iter().filter_map(|&place| table.columns.get(place));
    columns.any(|column| column.has_letters)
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
    // Numbers meet by accident more often than words and codes, so a short list of them needs more partners.
    let least = if partners >= 20 || has_letters(table, from) {
        80
    } else {
        90
    };
    is_special(table, from) && partners >= 5 && partners * 100 >= overlap.different * least
}
