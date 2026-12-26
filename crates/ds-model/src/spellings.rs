//! Finds spellings of the same thing in the values of a column.
//!
//! It only proposes. Two names of two people can look alike, so a person accepts each group.

use ds_recipe::words::plain;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// Letters that a value needs before one other letter can be a mistake. `Junio` and `Julio` are shorter.
const ONE_MISTAKE: usize = 6;
/// Letters that a value needs before two other letters can be mistakes.
const TWO_MISTAKES: usize = 12;
/// Groups of letters that are counted together.
const COUNTS: usize = 32;
/// The most letters that can be mistakes.
const MOST_MISTAKES: usize = 2;
/// Longer values are sentences and not names.
const LONGEST: usize = 200;

/// Why two values look like the same thing. The surest one comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alike {
    /// Only the case, the accents, the spaces or the signs are different.
    Writing,
    /// The words have another order.
    Order,
    /// One or two letters are different.
    Letters,
}

/// Another spelling of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Other {
    /// The place of the value.
    pub value: usize,
    /// How it is like the main one.
    pub alike: Alike,
}

/// Values that look like the same thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// The place of the value that is proposed for all.
    pub main: usize,
    /// The other ones. The surest and most common ones come first.
    pub others: Vec<Other>,
    /// The cells of the complete group.
    pub cells: u64,
}

/// The letters and digits of a value, with one space between words. It also has the signs that make another thing.
fn letters(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    let text = plain(text);
    let mut before = None;
    let mut rest = text.chars().peekable();
    while let Some(letter) = rest.next() {
        let last = before.replace(letter);
        let is_digit = |letter: Option<char>| letter.is_some_and(char::is_numeric);
        let is_part = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
        let next = rest.peek().copied();
        if letter.is_alphanumeric() {
            found.push(letter);
        // `1.5 L` is not `15 L`.
        } else if matches!(letter, '.' | ',') && is_digit(last) && is_digit(next) {
            found.push('.');
        // `A+` is not `A-`, and `-5` is not `5`. A sign between two words only joins them.
        } else if matches!(letter, '+' | '-' | '\u{2212}')
            && (is_part(last) && !is_part(next) || !is_part(last) && is_digit(next))
        {
            found.push(if letter == '+' { '+' } else { '-' });
        // `S.A.` and `SA` are the same.
        } else if !matches!(letter, '.' | '\'' | '\u{2019}') && !found.ends_with(' ') {
            found.push(' ');
        }
    }
    found.trim().to_owned()
}

/// A way to write that several values share.
struct Key {
    /// The letters, with the words in the order of the alphabet.
    letters: Vec<char>,
    /// One bit for each letter that it has. Two keys with many other letters are never alike.
    bits: u64,
    /// How often it has each letter. It is cheaper to compare than the places of the letters.
    counts: [u8; COUNTS],
    digits: String,
    values: Vec<usize>,
    cells: u64,
}

impl Key {
    /// `digits` are the ones of the value in their order, with the signs that belong to them.
    fn new(key: &str, digits: String) -> Self {
        let letters: Vec<char> = key.chars().collect();
        let mut counts = [0_u8; COUNTS];
        for letter in &letters {
            if let Some(count) = counts.get_mut(u32::from(*letter) as usize % COUNTS) {
                *count = count.saturating_add(1);
            }
        }
        let bit = |letter: &char| 1_u64 << (u32::from(*letter) % 64);
        Self {
            bits: letters.iter().fold(0, |bits, letter| bits | bit(letter)),
            counts,
            digits,
            letters,
            values: Vec::new(),
            cells: 0,
        }
    }

    /// How many letters one of them has and the other one does not.
    fn other_letters(&self, other: &Self) -> usize {
        let pairs = self.counts.iter().zip(&other.counts);
        pairs
            .map(|(left, right)| usize::from(left.abs_diff(*right)))
            .sum()
    }

    /// True when a few mistakes explain the difference.
    fn is_near(&self, other: &Self) -> bool {
        let shortest = self.letters.len().min(other.letters.len());
        let mistakes = match shortest {
            0..ONE_MISTAKE => return false,
            ONE_MISTAKE..TWO_MISTAKES => 1,
            _ => MOST_MISTAKES,
        };
        // Another number is another thing: `Calle 5` and `Calle 6`.
        self.letters.len().abs_diff(other.letters.len()) <= mistakes
            && (self.bits ^ other.bits).count_ones() as usize <= mistakes * 2
            && self.other_letters(other) <= mistakes * 2
            && self.digits == other.digits
            && is_within(&self.letters, &other.letters, mistakes)
    }
}

/// True when at most some letters are other ones, are missing, or changed their place with the next one.
fn is_within(left: &[char], right: &[char], most: usize) -> bool {
    let far = most + 1;
    let mut before_last: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=right.len()).collect();
    for (row, letter) in left.iter().enumerate() {
        let mut line = Vec::with_capacity(last.len());
        line.push(row + 1);
        for (place, other) in right.iter().enumerate() {
            let at = |line: &[usize], place: usize| line.get(place).copied().unwrap_or(far);
            let mut cost = (at(&last, place) + usize::from(letter != other))
                .min(at(&last, place + 1) + 1)
                .min(at(&line, place) + 1);
            let turned = row > 0
                && place > 0
                && left.get(row - 1) == Some(other)
                && right.get(place - 1) == Some(letter);
            if turned {
                cost = cost.min(at(&before_last, place - 1) + 1);
            }
            line.push(cost);
        }
        if line.iter().all(|&cost| cost > most) {
            return false;
        }
        before_last = std::mem::replace(&mut last, line);
    }
    last.last().is_some_and(|&cost| cost <= most)
}

/// Finds the groups of values that look like the same thing. Each value has the number of its cells. The groups with
/// the most cells come first.
#[must_use]
pub fn groups(values: &[(&str, u64)]) -> Vec<Group> {
    let mut keys: BTreeMap<(String, String), Key> = BTreeMap::new();
    let mut written = Vec::with_capacity(values.len());
    for (place, (text, cells)) in values.iter().enumerate() {
        let letters = if text.len() > LONGEST {
            String::new()
        } else {
            letters(text)
        };
        // A value without letters is a number, and another number is another thing.
        if letters.chars().any(char::is_alphabetic) {
            let mut words: Vec<&str> = letters.split(' ').collect();
            // `Local 3 planta 5` is not `Local 5 planta 3`.
            let has_digits = |word: &&&str| word.chars().any(|one| !one.is_alphabetic());
            let digits: Vec<String> = words
                .iter()
                .filter(has_digits)
                .map(|word| word.chars().filter(|one| !one.is_alphabetic()).collect())
                .collect();
            words.sort_unstable();
            let key = keys
                .entry((words.join(" "), digits.join(" ")))
                .or_insert_with_key(|(key, digits)| Key::new(key, digits.clone()));
            key.values.push(place);
            key.cells += cells;
        }
        written.push(letters);
    }
    let mut keys: Vec<Key> = keys.into_values().collect();
    // The most common way to write is the center of a group, so a chain of small mistakes never joins two names.
    keys.sort_by_key(|key| Reverse(key.cells));
    let mut alike: BTreeMap<(&str, usize), Vec<usize>> = BTreeMap::new();
    for (place, key) in keys.iter().enumerate() {
        let same = alike.entry((&key.digits, key.letters.len()));
        same.or_default().push(place);
    }
    let mut taken = BTreeSet::new();
    let mut found = Vec::new();
    for (place, key) in keys.iter().enumerate() {
        if !taken.insert(place) {
            continue;
        }
        let mut members = key.values.clone();
        let mut cells = key.cells;
        let length = key.letters.len();
        let lengths = length.saturating_sub(MOST_MISTAKES)..=length + MOST_MISTAKES;
        for other_place in lengths
            .filter_map(|length| alike.get(&(&key.digits, length)))
            .flatten()
        {
            let Some(other) = keys.get(*other_place) else {
                continue;
            };
            if *other_place > place && !taken.contains(other_place) && key.is_near(other) {
                taken.insert(*other_place);
                members.extend(&other.values);
                cells += other.cells;
            }
        }
        if let Some(group) = group(&members, key.values.len(), cells, values, &written) {
            found.push(group);
        }
    }
    found.sort_by_key(|group| Reverse(group.cells));
    found
}

/// Chooses the main spelling. The first members have the key of the center.
fn group(
    members: &[usize],
    center: usize,
    cells: u64,
    values: &[(&str, u64)],
    written: &[String],
) -> Option<Group> {
    if members.len() < 2 {
        return None;
    }
    let rank = |place: &usize| {
        values.get(*place).map(|(text, cells)| {
            // With the same count, a name with accents and small letters says more than one in capitals.
            let marks = text.chars().filter(|letter| !letter.is_ascii()).count();
            let one_case = text.to_uppercase() == *text || text.to_lowercase() == *text;
            (Reverse(*cells), one_case, Reverse(marks), *text)
        })
    };
    let (centers, near) = members.split_at_checked(center)?;
    let main = *centers.iter().min_by_key(|place| rank(place))?;
    let alike = |place: usize| {
        if near.contains(&place) {
            Alike::Letters
        } else if written.get(place) == written.get(main) {
            Alike::Writing
        } else {
            Alike::Order
        }
    };
    let mut others: Vec<Other> = members
        .iter()
        .filter(|place| **place != main)
        .map(|&value| Other {
            value,
            alike: alike(value),
        })
        .collect();
    others.sort_by_key(|other| (other.alike, rank(&other.value)));
    Some(Group {
        main,
        others,
        cells,
    })
}

#[cfg(test)]
mod tests {
    use super::{Alike, groups};

    /// The groups as texts, with the main spelling first.
    fn see<'a>(values: &[(&'a str, u64)]) -> Vec<Vec<&'a str>> {
        groups(values)
            .iter()
            .map(|group| {
                let others = group.others.iter().map(|other| other.value);
                std::iter::once(group.main)
                    .chain(others)
                    .map(|place| values[place].0)
                    .collect()
            })
            .collect()
    }

    #[test]
    fn five_spellings_of_a_name_are_one_group() {
        let values = [
            ("María Pérez", 12),
            ("MARIA PEREZ", 5),
            ("Pérez, María", 3),
            ("maria  perez", 2),
            ("Maria Peres", 1),
            ("Jorge Luna", 9),
        ];
        let found = groups(&values);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].main, found[0].cells), (0, 23));
        let others: Vec<_> = found[0].others.iter().map(|o| (o.value, o.alike)).collect();
        assert_eq!(
            others,
            [
                (1, Alike::Writing),
                (3, Alike::Writing),
                (2, Alike::Order),
                (4, Alike::Letters)
            ]
        );
    }

    #[test]
    fn another_number_or_a_short_word_is_another_thing() {
        let values = [
            ("Calle Reforma 5", 9),
            ("Calle Reforma 6", 9),
            ("Junio", 9),
            ("Julio", 9),
            ("MX", 4),
            ("MXN", 4),
            ("1001", 1),
            ("1002", 1),
            ("Bodega norte", 3),
            ("Bodega sur", 3),
        ];
        assert!(see(&values).is_empty());
        assert_eq!(see(&[("mx", 4), ("MX", 4)]), [["MX", "mx"]]);
    }

    #[test]
    fn a_number_or_a_sign_that_changes_the_meaning_is_another_thing() {
        let pairs = [
            ("Vino 1.5 L", "Vino 15 L"),
            ("Grupo A+", "Grupo A-"),
            ("Local 3 planta 5", "Local 5 planta 3"),
            ("Ajuste de -5 grados", "Ajuste de 5 grados"),
        ];
        for (one, other) in pairs {
            assert!(see(&[(one, 5), (other, 3)]).is_empty(), "{one}, {other}");
        }
        for (one, other) in [
            ("Vino 1.5 L", "VINO 1,5 L."),
            ("Coca-Cola", "Coca Cola"),
            ("Grupo A+", "grupo  a+"),
            ("Local 3 planta 5", "planta local 3 5"),
        ] {
            assert_eq!(see(&[(one, 5), (other, 3)]), [[one, other]]);
        }
    }

    #[test]
    fn signs_do_not_matter_but_the_most_common_one_wins() {
        let values = [
            ("Aceros SA de CV", 2),
            ("Aceros, S.A. de C.V.", 7),
            ("ACEROS SA DE CV", 2),
        ];
        assert_eq!(
            see(&values),
            [["Aceros, S.A. de C.V.", "Aceros SA de CV", "ACEROS SA DE CV"]]
        );
    }

    #[test]
    fn letters_that_changed_places_are_one_mistake() {
        assert_eq!(see(&[("Monterrey", 8), ("Monterery", 1)]).len(), 1);
        assert_eq!(see(&[("Monterrey", 8), ("Mnterery", 1)]).len(), 0);
    }

    #[test]
    fn letters_that_are_missing_or_too_many_are_mistakes_too() {
        for other in [
            "Distribuidor",
            "Distribuido",
            "Distribuidorass",
            "Distribuidorssss",
        ] {
            let near = other.len().abs_diff("Distribuidora".len()) <= 2;
            let found = see(&[("Distribuidora", 8), (other, 1)]);
            assert_eq!(
                found.len(),
                usize::from(near && other.len() >= 12),
                "{other}"
            );
        }
    }

    #[test]
    fn a_chain_of_small_mistakes_does_not_join_everything() {
        let values = [
            ("Martina", 5),
            ("Martino", 9),
            ("Martini", 4),
            ("Martin", 1),
        ];
        assert_eq!(see(&values), [["Martino", "Martina", "Martini", "Martin"]]);
        let chain = [("abcdefgh", 9), ("abcdefgx", 5), ("abcdefyx", 3)];
        assert_eq!(see(&chain), [["abcdefgh", "abcdefgx"]]);
    }

    #[test]
    fn the_result_does_not_depend_on_the_order() {
        let values = [
            ("Ana Ruiz", 2),
            ("ANA RUIZ", 2),
            ("Ana Ruíz", 2),
            ("Ana Ruis", 1),
        ];
        let mut other = values;
        other.reverse();
        assert_eq!(see(&values), see(&other));
        assert_eq!(see(&values)[0][0], "Ana Ruíz");
    }

    #[test]
    fn many_names_with_the_same_letters_are_fast() {
        let names: Vec<String> = (0..2000_u32)
            .map(|number| {
                let letter = |place: u32| char::from_u32(97 + (number / 26_u32.pow(place)) % 26);
                let word: String = (0..3).filter_map(letter).collect();
                format!("{word}{word}{word} {word}")
            })
            .collect();
        let values: Vec<(&str, u64)> = names.iter().map(|name| (name.as_str(), 1)).collect();
        let started = std::time::Instant::now();
        assert!(see(&values).is_empty());
        assert!(started.elapsed().as_secs() < 20);
    }
}
