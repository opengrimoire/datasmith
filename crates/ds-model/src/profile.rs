//! What the values of a column show. A profile is built value by value and stays small.

use crate::checks::{self, Identifier};
use ds_recipe::reading::date::{self, Shape};
use ds_recipe::reading::number;
use ds_recipe::reading::{Stored, common_yes_no};
use ds_recipe::words::{is_hidden, plain, trimmed};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Different values that a profile remembers. After this, only the counts go on.
pub const MOST_DISTINCT: usize = 5_000;
/// Errors of formulas that a column remembers. Spreadsheets only have a few.
const MOST_ERRORS: usize = 20;
const LONGEST_ERROR: usize = 40;

/// Counts of the numbers of a column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Numbers {
    /// Values that are numbers with at least one of the marks.
    pub all: u64,
    /// Numbers that can only have a decimal point.
    pub only_point: u64,
    /// Numbers that can only have a decimal comma.
    pub only_comma: u64,
    /// Numbers with a mark that can be read in two ways, such as `1.234`.
    pub with_point_like_group: u64,
    /// The same with a comma, such as `1,234`.
    pub with_comma_like_group: u64,
    /// Whole numbers with four digits or more, without groups.
    pub long_without_groups: u64,
    /// Decimals with a point, at most.
    pub point_scale: usize,
    /// Decimals with a comma, at most.
    pub comma_scale: usize,
    /// Decimals of the numbers that a spreadsheet stored, at most. They always have a point, and say nothing about how
    /// people write the other values of the column.
    pub stored_scale: usize,
    /// Digits of the longest number.
    pub most_digits: usize,
    /// Digits of the shortest number.
    pub fewest_digits: usize,
    /// Numbers of more than one digit that start with zero.
    pub leading_zero: u64,
    /// Numbers with a percent sign.
    pub percent: u64,
    /// Decimals that end with zero, such as `1.10`.
    pub trailing_zero: u64,
    /// Decimals of one digit, such as `1.9`.
    pub one_decimal: u64,
    /// Numbers with a sign below zero.
    pub negative: u64,
    /// The currencies, with how often each one is there.
    pub currencies: BTreeMap<String, u64>,
}

/// Counts of the dates of a column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dates {
    /// Values that are dates.
    pub all: u64,
    /// Written with the year first.
    pub year_first: u64,
    /// Year first and without separators, such as `20260301`.
    pub compact: u64,
    /// Written with the name of the month.
    pub named: u64,
    /// Two numbers and a year, where only the first one can be the day.
    pub only_day_first: u64,
    /// Two numbers and a year, where only the second one can be the day.
    pub only_month_first: u64,
    /// Two numbers and a year that have sense in both orders, and are different days.
    pub two_ways: u64,
    /// Two equal numbers and a year.
    pub same_both_ways: u64,
    /// Dates with a time that is not midnight.
    pub with_time: u64,
    /// Dates with a point as separator and a short year, which can be a version or a section.
    pub like_a_version: u64,
}

/// What the values of a column show.
#[derive(Clone, Debug, Default)]
pub struct ColumnProfile {
    /// Rows of the table.
    pub rows: u64,
    /// Rows without a visible value.
    pub blank: u64,
    /// Words that can mean a missing value, as they are written, with their counts.
    pub missing_words: BTreeMap<String, u64>,
    /// Errors of formulas, such as `#REF!`, with their counts. Only the first texts are remembered.
    pub errors: BTreeMap<String, u64>,
    /// All the errors of formulas, also the ones that are not remembered.
    pub all_errors: u64,
    /// Other values. The counts below are about them.
    pub values: u64,
    /// Values that were a number of a spreadsheet.
    pub stored_numbers: u64,
    /// The numbers.
    pub numbers: Numbers,
    /// The dates.
    pub dates: Dates,
    /// Times of the day.
    pub times: u64,
    /// Common words for yes and no, and values that a spreadsheet stored as yes or no.
    pub yes_no: u64,
    /// Lists of whole numbers, such as `1,3,5`. Then `1,3` is also a list, and not a decimal.
    pub lists: u64,
    /// Numbers that a spreadsheet already damaged.
    pub damaged_numbers: u64,
    /// Numbers with more than 15 digits.
    pub long_numbers: u64,
    /// The part of them that only has zeros after 15 digits.
    pub rounded_numbers: u64,
    /// Whole or decimal numbers that can be a day of a spreadsheet.
    pub serial_days: u64,
    /// Values with a character that was destroyed earlier.
    pub damaged_text: u64,
    /// Values with spaces at the ends, or characters that nobody sees.
    pub spaces: u64,
    /// Values with the form of a known identifier, and how many have a wrong check digit.
    pub identifiers: BTreeMap<Identifier, (u64, u64)>,
    /// Letters of the longest value.
    pub longest: usize,
    /// Different values with their counts, while they are few.
    pub distinct: HashMap<String, u64>,
    /// True when there are more different values than the profile remembers.
    pub many_distinct: bool,
}

/// Words that mean a missing value, unless the column shows something else. Some databases export an empty date as
/// `0000-00-00`.
fn is_missing_word(text: &str) -> bool {
    if text.len() > 20 {
        return false;
    }
    matches!(
        plain(text).as_str(),
        "-" | "--"
            | "---"
            | "."
            | ".."
            | "..."
            | "?"
            | "n/a"
            | "na"
            | "n.a."
            | "#n/a"
            | "null"
            | "(null)"
            | "none"
            | "nan"
            | "nil"
            | "nd"
            | "n/d"
            | "n.d."
            | "s/d"
            | "sin dato"
            | "sin datos"
            | "no aplica"
            | "no data"
            | "missing"
            | "unknown"
            | "desconocido"
            | "no disponible"
            | "not available"
            | "pendiente"
            | "0000-00-00"
            | "0000-00-00 00:00:00"
            | "00/00/0000"
            | "00-00-0000"
    )
}

impl ColumnProfile {
    /// Adds a value.
    pub fn add(&mut self, text: &str, stored: Stored) {
        self.rows += 1;
        let trimmed = trimmed(text);
        if trimmed.is_empty() {
            self.blank += 1;
            return;
        }
        if trimmed.len() != text.len() || trimmed.contains(is_hidden) || trimmed.contains("  ") {
            self.spaces += 1;
        }
        if stored == Stored::Error {
            self.all_errors += 1;
            if self.errors.contains_key(trimmed)
                || (self.errors.len() < MOST_ERRORS && trimmed.len() <= LONGEST_ERROR)
            {
                *self.errors.entry(trimmed.to_owned()).or_default() += 1;
            }
            return;
        }
        if stored == Stored::Text && is_missing_word(trimmed) {
            *self.missing_words.entry(trimmed.to_owned()).or_default() += 1;
            return;
        }
        self.add_value(trimmed, stored);
    }

    fn add_value(&mut self, text: &str, stored: Stored) {
        self.values += 1;
        self.longest = self.longest.max(text.chars().count());
        if let Some(count) = self.distinct.get_mut(text) {
            *count += 1;
        } else if self.distinct.len() < MOST_DISTINCT && text.len() <= 200 {
            self.distinct.insert(text.to_owned(), 1);
        } else {
            self.many_distinct = true;
        }
        if checks::is_broken_text(text) {
            self.damaged_text += 1;
        }
        if text.len() > 15 && text.bytes().all(|byte| byte.is_ascii_digit()) {
            self.long_numbers += 1;
            self.rounded_numbers += u64::from(checks::is_rounded(text));
        }
        match stored {
            Stored::Boolean => self.yes_no += 1,
            Stored::Time => self.times += 1,
            Stored::Number => {
                self.stored_numbers += 1;
                self.add_number(text, true);
            }
            Stored::Date | Stored::DateTime => self.add_date(text),
            Stored::Text | Stored::Error => self.add_text(text),
        }
    }

    fn add_text(&mut self, text: &str) {
        if common_yes_no(text).is_some() {
            self.yes_no += 1;
            return;
        }
        if !text.bytes().any(|byte| byte.is_ascii_digit()) {
            return;
        }
        if number::is_damaged(text) {
            self.damaged_numbers += 1;
            return;
        }
        if let Some((identifier, right)) = checks::check(text) {
            let counts = self.identifiers.entry(identifier).or_default();
            counts.0 += 1;
            counts.1 += u64::from(!right);
        }
        self.lists += u64::from(number::is_list(text));
        self.add_number(text, false);
        self.add_date(text);
        self.times += u64::from(text.len() <= 20 && date::time(text).is_some());
    }

    fn add_number(&mut self, text: &str, stored: bool) {
        self.serial_days += u64::from(date::is_serial(text));
        let Some(written) = number::written(text) else {
            return;
        };
        let allowed = written.allowed();
        self.numbers.percent += u64::from(written.percent);
        if let Some((_, end)) = written.body.rsplit_once(['.', ',']) {
            self.numbers.trailing_zero += u64::from(end.len() > 1 && end.ends_with('0'));
            self.numbers.one_decimal += u64::from(end.len() == 1);
        }
        let digits = written.body.bytes().filter(u8::is_ascii_digit).count();
        let numbers = &mut self.numbers;
        match (allowed.point, allowed.comma) {
            (None, None) => return,
            (point, _) if stored => {
                numbers.stored_scale = numbers.stored_scale.max(point.unwrap_or_default());
            }
            (Some(scale), None) => {
                numbers.only_point += 1;
                numbers.point_scale = numbers.point_scale.max(scale);
            }
            (None, Some(scale)) => {
                numbers.only_comma += 1;
                numbers.comma_scale = numbers.comma_scale.max(scale);
            }
            (Some(point), Some(comma)) if point > 0 || comma > 0 => {
                if point > 0 {
                    numbers.with_point_like_group += 1;
                } else {
                    numbers.with_comma_like_group += 1;
                }
                numbers.point_scale = numbers.point_scale.max(point);
                numbers.comma_scale = numbers.comma_scale.max(comma);
            }
            _ if digits == written.body.len() => {
                numbers.long_without_groups += u64::from(digits > 3);
                numbers.leading_zero += u64::from(digits > 1 && written.body.starts_with('0'));
            }
            _ => {}
        }
        numbers.fewest_digits = if numbers.all == 0 {
            digits
        } else {
            numbers.fewest_digits.min(digits)
        };
        numbers.most_digits = numbers.most_digits.max(digits);
        numbers.all += 1;
        numbers.negative += u64::from(written.negative);
        if let Some(currency) = written.currency {
            *numbers
                .currencies
                .entry(currency.to_uppercase())
                .or_default() += 1;
        }
    }

    fn add_date(&mut self, text: &str) {
        let Some(written) = date::written(text) else {
            return;
        };
        let dates = &mut self.dates;
        dates.all += 1;
        dates.with_time += u64::from(written.time.is_some_and(|time| time.text() != "00:00:00"));
        match written.shape {
            Shape::YearFirst => {
                dates.year_first += 1;
                dates.compact +=
                    u64::from(text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_digit()));
            }
            Shape::Named => dates.named += 1,
            Shape::Numbers => {
                let (first, second) = written.parts;
                match (
                    date::is_day(written.year, second, first),
                    date::is_day(written.year, first, second),
                ) {
                    (true, true) if first == second => dates.same_both_ways += 1,
                    (true, true) => dates.two_ways += 1,
                    (true, false) => dates.only_day_first += 1,
                    _ => dates.only_month_first += 1,
                }
                dates.like_a_version += u64::from(written.short_year && text.contains('.'));
            }
        }
    }

    /// Different values, or `None` when there are too many to remember.
    #[must_use]
    pub fn different(&self) -> Option<usize> {
        (!self.many_distinct).then_some(self.distinct.len())
    }

    /// The different values without case and accents, while they are few.
    #[must_use]
    pub fn plain_values(&self) -> HashSet<String> {
        self.distinct.keys().map(|text| plain(text)).collect()
    }
}
