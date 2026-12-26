//! Finds columns that a careful person probably wants to clean.
//!
//! These rules look at headers and counts. Some of their answers need a look at the rows before a person sees them.

use crate::ColumnSummary;
use crate::spellings::{Alike, Group, groups};
use ds_recipe::cells::clean;
use ds_recipe::check::ColumnType;
use ds_recipe::reading::date::month_number;
use ds_recipe::recipe::Clean;
use ds_recipe::words::plain;
use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};

/// Months, quarters or years side by side that look like one column.
const FEWEST_PERIODS: usize = 3;
/// Years that a header can mean.
const YEARS: RangeInclusive<u32> = 1900..=2100;
/// One of this many rows has no value, or more, when a column has a value only at the start of each group.
const BLANK_OF: u64 = 3;
/// A list of names has this many cells for each value, or more, when it is worth looking for other spellings.
const CELLS_OF_A_VALUE: (u64, u64) = (3, 2);
/// Letters that a name has. Codes such as `A-101` have fewer.
const FEWEST_LETTERS: usize = 3;

/// A column as these rules see it.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    /// The present name.
    pub name: &'a str,
    /// The present type.
    pub kind: ColumnType,
    /// What its values show, or `None` when nobody studied them.
    pub summary: Option<&'a ColumnSummary>,
}

impl Seen<'_> {
    const fn is_text(&self) -> bool {
        matches!(self.kind, ColumnType::Raw | ColumnType::Text)
    }

    fn is_empty(&self) -> bool {
        self.summary.is_some_and(ColumnSummary::is_empty)
    }
}

/// True when values have extra spaces, or characters that nobody sees. Cleaning them would also join the lines of a
/// cell, so a column with several lines in a cell is not proposed.
#[must_use]
pub fn has_spaces(column: &Seen<'_>) -> bool {
    let can_clean = |summary: &ColumnSummary| summary.spaces > 0 && summary.lines == 0;
    column.is_text() && column.summary.is_some_and(can_clean)
}

/// True when no file has a value for the column.
#[must_use]
pub fn has_nothing(column: &Seen<'_>) -> bool {
    column.is_empty()
}

/// A part of a year that a header names. The number of a quarter can be in the next word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Period {
    Month(u32),
    Quarter(Option<u32>),
}

/// The time of a header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Time {
    year: Option<u32>,
    period: Option<Period>,
}

impl Time {
    /// Months, quarters and years are never mixed in one group.
    const fn unit(self) -> u8 {
        match self.period {
            Some(Period::Month(_)) => 0,
            Some(Period::Quarter(_)) => 1,
            None => 2,
        }
    }
}

/// The number of a year with four digits.
fn year(word: &str) -> Option<u32> {
    let number = word.parse().ok().filter(|_| word.len() == 4)?;
    YEARS.contains(&number).then_some(number)
}

/// A word that names a month or a quarter, such as `ene`, `March`, `Q1`, `1T` or `trimestre`.
fn period(word: &str) -> Option<Period> {
    if let Some(month) = month_number(word) {
        return Some(Period::Month(month));
    }
    if matches!(word, "trimestre" | "trim" | "quarter") {
        return Some(Period::Quarter(None));
    }
    let mut letters = word.chars();
    let digit = match (letters.next()?, letters.next()?, letters.next()) {
        ('q' | 't', digit, None) | (digit, 'q' | 't', None) => digit,
        _ => return None,
    };
    let number = digit.to_digit(10).filter(|number| (1..=4).contains(number));
    number.map(|number| Period::Quarter(Some(number)))
}

/// What time a header names, and its other words. A number that can mean several things gives nothing: `2025_011` is
/// more often a code than a month.
fn named(header: &str) -> Option<(Time, String)> {
    let header = plain(header);
    let words = header.split(|letter: char| !letter.is_alphanumeric());
    let mut time = Time {
        year: None,
        period: None,
    };
    let mut numbers = Vec::new();
    let mut others = Vec::new();
    for word in words.filter(|word| !word.is_empty()) {
        if let Some(found) = year(word) {
            if time.year.replace(found).is_some() {
                return None;
            }
        } else if let Some(found) = period(word) {
            if time.period.replace(found).is_some() {
                return None;
            }
        } else if word.len() <= 2 && word.chars().all(|letter| letter.is_ascii_digit()) {
            numbers.push(word);
        } else {
            others.push(word);
        }
    }
    let number = match numbers.as_slice() {
        [] => None,
        [word] => Some((word.parse::<u32>().ok()?, word.len())),
        _ => return None,
    };
    time = match (time.period, time.year, number) {
        (Some(Period::Quarter(None)), year, Some((quarter @ 1..=4, 1))) => Time {
            year,
            period: Some(Period::Quarter(Some(quarter))),
        },
        (Some(Period::Quarter(None)), _, _) => return None,
        // `Ene-24` has a short year.
        (Some(period), None, Some((short, 2))) => Time {
            year: Some(2000 + short),
            period: Some(period),
        },
        (None, Some(year), Some((month @ 1..=12, 2))) if others.is_empty() => Time {
            year: Some(year),
            period: Some(Period::Month(month)),
        },
        (Some(_), _, None) | (None, Some(_), None) => time,
        _ => return None,
    };
    Some((time, others.join(" ")))
}

/// The columns side by side that are months, quarters or years of the same thing, such as `January`, `February` and
/// `March`. The largest group wins.
#[must_use]
pub fn periods(columns: &[Seen<'_>]) -> Option<Range<usize>> {
    let of = |column: &Seen<'_>| {
        let has_numbers = matches!(
            column.kind,
            ColumnType::Integer | ColumnType::Decimal { .. }
        );
        let is_good = column.summary.is_some() && (has_numbers || column.is_empty());
        named(column.name).filter(|_| is_good)
    };
    let mut best: Option<Range<usize>> = None;
    let mut start = 0;
    let mut seen = BTreeSet::new();
    let mut last = None;
    for (place, column) in columns.iter().enumerate() {
        let Some((time, others)) = of(column) else {
            last = None;
            continue;
        };
        let group = Some((time.unit(), others));
        if group != last || seen.contains(&time) {
            seen.clear();
            start = place;
            last = group;
        }
        seen.insert(time);
        let length = place + 1 - start;
        if length >= FEWEST_PERIODS && best.as_ref().is_none_or(|best| length > best.len()) {
            best = Some(start..place + 1);
        }
    }
    let best = best?;
    let has_numbers = columns.get(best.clone())?.iter().any(|one| !one.is_empty());
    has_numbers.then_some(best)
}

/// The first columns of a table that can have a value only at the start of each group of rows. The order of the rows
/// must show the same before a person sees it.
#[must_use]
pub fn groups_of_rows(columns: &[Seen<'_>]) -> Vec<usize> {
    let has_gaps = |column: &Seen<'_>| {
        let is_good = column.is_text() || column.kind == ColumnType::Date;
        is_good
            && column.summary.is_some_and(|summary| {
                summary.values > 1 && summary.blank.saturating_mul(BLANK_OF) >= summary.rows
            })
    };
    let count = columns.iter().take_while(|column| has_gaps(column)).count();
    let is_full = |column: &Seen<'_>| {
        (column.summary).is_some_and(|summary| summary.blank == 0 && summary.rows > 0)
    };
    let has_rows = columns.iter().skip(count).any(is_full);
    if has_rows {
        (0..count).collect()
    } else {
        Vec::new()
    }
}

/// True when a column looks like a list of names that come again and again, so other spellings are mistakes.
#[must_use]
pub fn has_names(column: &Seen<'_>) -> bool {
    let (cells, values) = CELLS_OF_A_VALUE;
    column.is_text()
        && column.summary.is_some_and(|summary| {
            let different = summary.different_at_most.map(|all| all as u64);
            different.is_some_and(|different| {
                different > 1
                    && different.saturating_mul(cells) <= summary.values.saturating_mul(values)
            })
        })
}

/// True when a group has another spelling of a name for sure. Other letters can be another name, and spaces are
/// another suggestion.
#[must_use]
pub fn is_name_with_spellings(values: &[(&str, u64)], group: &Group) -> bool {
    let spaces = Clean {
        spaces: true,
        accents: false,
        case: None,
    };
    let text = |place: usize| values.get(place).map_or("", |(text, _)| *text);
    let main = clean(text(group.main), spaces);
    let letters = main.chars().filter(|letter| letter.is_alphabetic());
    letters.count() >= FEWEST_LETTERS
        && group
            .others
            .iter()
            .any(|other| other.alike != Alike::Letters && clean(text(other.value), spaces) != main)
}

/// The number of names with more than one spelling.
#[must_use]
pub fn names_with_spellings(values: &[(&str, u64)]) -> usize {
    let groups = groups(values);
    let names = groups.iter();
    names
        .filter(|group| is_name_with_spellings(values, group))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTEGER: ColumnType = ColumnType::Integer;

    fn summary(rows: u64, blank: u64, different: usize, spaces: u64) -> ColumnSummary {
        ColumnSummary {
            rows,
            blank,
            values: rows - blank,
            different: Some(different),
            different_at_most: Some(different),
            spaces,
            lines: 0,
            ..ColumnSummary::default()
        }
    }

    fn seen<'a>(name: &'a str, kind: ColumnType, summary: &'a ColumnSummary) -> Seen<'a> {
        Seen {
            name,
            kind,
            summary: Some(summary),
        }
    }

    /// The headers that become rows, when each column has numbers.
    fn found<'a>(headers: &[&'a str]) -> Vec<&'a str> {
        let full = summary(10, 0, 8, 0);
        let columns: Vec<_> = headers
            .iter()
            .map(|name| seen(name, INTEGER, &full))
            .collect();
        periods(&columns).map_or_else(Vec::new, |range| headers[range].to_vec())
    }

    #[test]
    fn months_quarters_and_years_side_by_side_are_one_column() {
        let all: [&[&str]; 9] = [
            &["Enero", "Febrero", "Marzo"],
            &["Jan", "Feb", "Mar.", "Apr"],
            &["Ene 2024", "Feb 2024", "Mar 2024", "Ene 2025"],
            &["Ene-24", "Feb-24", "Mar-24"],
            &["2024-01", "2024-02", "2024-03"],
            &["Q1", "Q2", "Q3", "Q4"],
            &["Trimestre 1", "Trimestre 2", "Trimestre 3"],
            &["1T 2024", "2T 2024", "3T 2024"],
            &["2022", "2023", "2024"],
        ];
        for headers in all {
            assert_eq!(found(headers), headers);
        }
        let headers = [
            "Producto",
            "Ventas enero",
            "Ventas febrero",
            "Ventas marzo",
            "Total",
        ];
        assert_eq!(found(&headers), &headers[1..4]);
    }

    #[test]
    fn other_headers_are_not_a_time() {
        let all: [&[&str]; 9] = [
            &["2025_011", "2025_012", "2025_013"],
            &["01-02", "01-03", "01-04"],
            &["1", "2", "3"],
            &["Enero", "Febrero"],
            &["Enero", "Q1", "2024"],
            &["Enero", "Enero", "Enero"],
            &["Ventas enero", "Costo febrero", "Meta marzo"],
            &["2023-2024", "2024-2025", "2025-2026"],
            &["Trimestre", "Trimestre 9", "Trimestre 12"],
        ];
        for headers in all {
            assert_eq!(found(headers), [""; 0], "{headers:?}");
        }
    }

    #[test]
    fn a_repeated_month_starts_a_new_group_and_the_largest_group_wins() {
        let headers = ["Jan", "Feb", "Jan", "Feb", "Mar", "Apr"];
        assert_eq!(found(&headers), &headers[2..]);
        let headers = ["Jan", "Feb", "Mar", "Name", "Jan", "Feb", "Mar"];
        assert_eq!(found(&headers), &headers[..3]);
    }

    #[test]
    fn periods_need_numbers_and_an_empty_month_is_one_of_them() {
        let full = summary(10, 0, 8, 0);
        let empty = summary(10, 10, 0, 0);
        let with_empty = [
            seen("Jan", INTEGER, &full),
            seen("Feb", INTEGER, &full),
            seen("Mar", ColumnType::Raw, &empty),
        ];
        assert_eq!(periods(&with_empty), Some(0..3));
        let words = ["Jan", "Feb", "Mar"].map(|name| seen(name, ColumnType::Raw, &full));
        assert_eq!(periods(&words), None);
        let nothing = ["Jan", "Feb", "Mar"].map(|name| seen(name, ColumnType::Raw, &empty));
        assert_eq!(periods(&nothing), None);
    }

    #[test]
    fn the_first_columns_with_gaps_can_be_groups_of_rows() {
        let gaps = summary(9, 6, 3, 0);
        let few = summary(9, 2, 7, 0);
        let full = summary(9, 0, 9, 0);
        let empty = summary(9, 9, 0, 0);
        let raw = |summary| seen("Name", ColumnType::Raw, summary);
        assert_eq!(groups_of_rows(&[raw(&gaps), raw(&full)]), [0]);
        assert_eq!(
            groups_of_rows(&[raw(&gaps), raw(&gaps), raw(&full)]),
            [0, 1]
        );
        assert_eq!(groups_of_rows(&[raw(&few), raw(&gaps), raw(&full)]), [0; 0]);
        assert_eq!(groups_of_rows(&[raw(&gaps), raw(&few)]), [0; 0]);
        assert_eq!(groups_of_rows(&[raw(&empty), raw(&full)]), [0; 0]);
        let amounts = seen("Amount", INTEGER, &gaps);
        assert_eq!(groups_of_rows(&[amounts, raw(&full)]), [0; 0]);
    }

    #[test]
    fn names_come_again_and_again() {
        let names = summary(100, 0, 12, 0);
        let each_other = summary(100, 0, 98, 0);
        let unknown = ColumnSummary {
            different_at_most: None,
            ..names.clone()
        };
        assert!(has_names(&seen("Supplier", ColumnType::Raw, &names)));
        assert!(!has_names(&seen("Supplier", INTEGER, &names)));
        assert!(!has_names(&seen("Note", ColumnType::Raw, &each_other)));
        assert!(!has_names(&seen("Note", ColumnType::Raw, &unknown)));
    }

    #[test]
    fn only_sure_spellings_count_and_spaces_and_codes_do_not() {
        let count = |values: &[&str]| {
            let values: Vec<_> = values.iter().map(|value| (*value, 5)).collect();
            names_with_spellings(&values)
        };
        assert_eq!(count(&["Ruiz SA", "RUIZ SA", "Ruiz S.A."]), 1);
        assert_eq!(count(&["Ana Ruiz", "Ruiz, Ana", "Luis", "LUIS"]), 2);
        assert_eq!(count(&["Ana Ruiz", " Ana  Ruiz"]), 0);
        assert_eq!(count(&["Gonzalez Perez", "Gonzales Perez"]), 0);
        assert_eq!(count(&["A-101", "A101", "a 101"]), 0);
    }

    #[test]
    fn spaces_and_emptiness_come_from_the_counts() {
        let clean = summary(5, 0, 5, 0);
        let spaces = summary(5, 0, 5, 1);
        let empty = summary(5, 5, 0, 0);
        assert!(has_spaces(&seen("a", ColumnType::Raw, &spaces)));
        assert!(!has_spaces(&seen("a", INTEGER, &spaces)));
        let lines = ColumnSummary {
            lines: 1,
            ..summary(5, 0, 5, 1)
        };
        assert!(!has_spaces(&seen("a", ColumnType::Raw, &lines)));
        assert!(!has_spaces(&seen("a", ColumnType::Raw, &clean)));
        assert!(has_nothing(&seen("a", ColumnType::Raw, &empty)));
        assert!(!has_nothing(&seen("a", ColumnType::Raw, &clean)));
        let made = Seen {
            name: "a",
            kind: ColumnType::Raw,
            summary: None,
        };
        assert!(!has_nothing(&made) && !has_spaces(&made) && !has_names(&made));
    }
}
