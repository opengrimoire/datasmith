//! What the values of a column show. A profile is built value by value and stays small.

use crate::checks::{self, Identifier};
use ds_recipe::reading::date::{self, Shape};
use ds_recipe::reading::number::{self, Unit};
use ds_recipe::reading::{Stored, common_yes_no};
use ds_recipe::words::{is_hidden, plain, trimmed};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{self, Debug, Formatter};

/// Different values that a profile remembers. After this, only the counts go on.
pub const MOST_DISTINCT: usize = 5_000;
/// Bytes for the different values of one column, and of all columns of a table.
const COLUMN_ROOM: usize = 1024 * 1024;
const TABLE_ROOM: usize = 64 * 1024 * 1024;
/// Bytes that a value needs beside its text.
const ENTRY: usize = 64;
/// Errors of formulas that a column remembers. Spreadsheets only have a few.
const MOST_ERRORS: usize = 20;
const LONGEST_ERROR: usize = 40;
/// A binary number has every whole number up to this one, which is 2 to the power of 53.
const LARGEST_EXACT: u64 = 1 << 53;

/// Counts of the numbers of a column.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Whole numbers of three digits, without a mark.
    pub hundreds: u64,
    /// Numbers whose decimal mark can only be a point, and that have groups too or a currency.
    pub sure_point: u64,
    /// The same with a comma.
    pub sure_comma: u64,
    /// Decimals with a point, at most.
    pub point_scale: usize,
    /// Decimals with a comma, at most.
    pub comma_scale: usize,
    /// Decimals of the numbers that a spreadsheet stored, at most. They always have a point, and say nothing about how
    /// people write the other values of the column.
    pub stored_scale: usize,
    /// Decimals that the format of most cells shows, also when every number is whole.
    #[serde(default)]
    pub shown_scale: usize,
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
    pub currencies: BTreeMap<Unit, u64>,
}

/// Counts of the dates of a column.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Years with two digits, with their counts.
    pub short_years: BTreeMap<u32, u64>,
}

impl Numbers {
    /// Adds the counts of other values.
    pub fn join(&mut self, other: &Self) {
        self.fewest_digits = match (self.all, other.all) {
            (0, _) => other.fewest_digits,
            (_, 0) => self.fewest_digits,
            _ => self.fewest_digits.min(other.fewest_digits),
        };
        self.all += other.all;
        self.only_point += other.only_point;
        self.only_comma += other.only_comma;
        self.with_point_like_group += other.with_point_like_group;
        self.with_comma_like_group += other.with_comma_like_group;
        self.long_without_groups += other.long_without_groups;
        self.hundreds += other.hundreds;
        self.sure_point += other.sure_point;
        self.sure_comma += other.sure_comma;
        self.point_scale = self.point_scale.max(other.point_scale);
        self.comma_scale = self.comma_scale.max(other.comma_scale);
        self.stored_scale = self.stored_scale.max(other.stored_scale);
        self.shown_scale = self.shown_scale.max(other.shown_scale);
        self.most_digits = self.most_digits.max(other.most_digits);
        self.leading_zero += other.leading_zero;
        self.percent += other.percent;
        self.trailing_zero += other.trailing_zero;
        self.one_decimal += other.one_decimal;
        self.negative += other.negative;
        for (currency, count) in &other.currencies {
            *self.currencies.entry(*currency).or_default() += count;
        }
    }
}

impl Dates {
    /// Adds the counts of other values.
    pub fn join(&mut self, other: &Self) {
        self.all += other.all;
        self.year_first += other.year_first;
        self.compact += other.compact;
        self.named += other.named;
        self.only_day_first += other.only_day_first;
        self.only_month_first += other.only_month_first;
        self.two_ways += other.two_ways;
        self.same_both_ways += other.same_both_ways;
        self.with_time += other.with_time;
        self.like_a_version += other.like_a_version;
        for (year, count) in &other.short_years {
            *self.short_years.entry(*year).or_default() += count;
        }
    }
}

/// What the values of a column show.
#[derive(Clone, Default, PartialEq, Eq)]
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
    /// The part of the rounded numbers that a spreadsheet stored as a number.
    pub rounded_stored: u64,
    /// Whole or decimal numbers that can be a day of a spreadsheet.
    pub serial_days: u64,
    /// Values with a character that was destroyed earlier.
    pub damaged_text: u64,
    /// Values with spaces at the ends, or characters that nobody sees.
    pub spaces: u64,
    /// Values with several lines.
    pub lines: u64,
    /// Values with the form of a known identifier, and how many have a wrong check digit.
    pub identifiers: BTreeMap<Identifier, (u64, u64)>,
    /// Letters of the longest value.
    pub longest: usize,
    /// Different values with their counts, while they are few.
    pub distinct: HashMap<String, u64>,
    /// True when there are more different values than the profile remembers.
    pub many_distinct: bool,
    room: Room,
}

/// The bytes that the different values of a column can still use.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Room(usize);

impl Default for Room {
    fn default() -> Self {
        Self(COLUMN_ROOM)
    }
}

/// It says the counts, and never a value.
impl Debug for ColumnProfile {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ColumnProfile")
            .field("rows", &self.rows)
            .field("blank", &self.blank)
            .field("values", &self.values)
            .field("different", &self.different())
            .field("numbers", &self.numbers)
            .field("dates", &self.dates)
            .finish_non_exhaustive()
    }
}

/// What ends a line inside a cell.
const LINE_ENDS: [char; 2] = ['\n', '\r'];

/// True for a letter that cleaning takes away or changes into a space.
fn is_odd(letter: char) -> bool {
    is_hidden(letter) || (letter != ' ' && letter.is_whitespace() && !LINE_ENDS.contains(&letter))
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
    /// Creates the profile of a column in a table with this number of columns. All profiles of a table share one
    /// amount of memory, so a very wide table remembers fewer values of each column.
    #[must_use]
    pub fn of_table(columns: usize) -> Self {
        Self {
            room: Room(COLUMN_ROOM.min(TABLE_ROOM / columns.max(1))),
            ..Self::default()
        }
    }

    /// Adds a cell.
    pub fn add(&mut self, text: &str, stored: Stored) {
        self.add_many(text, stored, 1);
    }

    /// Adds a number of equal cells.
    pub fn add_many(&mut self, text: &str, stored: Stored, rows: u64) {
        self.rows += rows;
        let trimmed = trimmed(text);
        if trimmed.is_empty() {
            self.blank += rows;
            return;
        }
        if trimmed.len() != text.len() || trimmed.contains("  ") || trimmed.contains(is_odd) {
            self.spaces += rows;
        }
        if trimmed.contains(LINE_ENDS) {
            self.lines += rows;
        }
        if stored == Stored::Error {
            self.all_errors += rows;
            if self.errors.contains_key(trimmed)
                || (self.errors.len() < MOST_ERRORS && trimmed.len() <= LONGEST_ERROR)
            {
                *self.errors.entry(trimmed.to_owned()).or_default() += rows;
            }
            return;
        }
        if stored == Stored::Text && is_missing_word(trimmed) {
            *self.missing_words.entry(trimmed.to_owned()).or_default() += rows;
            return;
        }
        self.add_value(trimmed, stored, rows);
    }

    fn add_value(&mut self, text: &str, stored: Stored, rows: u64) {
        self.values += rows;
        self.longest = self.longest.max(text.chars().count());
        if let Some(count) = self.distinct.get_mut(text) {
            *count += rows;
        } else if self.distinct.len() < MOST_DISTINCT
            && let Some(room) = self.room.0.checked_sub(text.len() + ENTRY)
        {
            self.room = Room(room);
            self.distinct.insert(text.to_owned(), rows);
        } else {
            self.many_distinct = true;
        }
        if checks::is_broken_text(text) {
            self.damaged_text += rows;
        }
        if text.len() > 15 && text.bytes().all(|byte| byte.is_ascii_digit()) {
            self.long_numbers += rows;
            let rounded = rows * u64::from(checks::is_rounded(text));
            self.rounded_numbers += rounded;
            if stored == Stored::Number {
                self.rounded_stored += rounded;
                // A spreadsheet cannot store all the digits of a number above this one.
                if text
                    .parse::<u64>()
                    .is_ok_and(|number| number > LARGEST_EXACT)
                {
                    self.damaged_numbers += rows;
                }
            }
        }
        match stored {
            Stored::Boolean => self.yes_no += rows,
            Stored::Time => self.times += rows,
            Stored::Number => {
                self.stored_numbers += rows;
                self.add_number(text, true, rows);
            }
            Stored::Date | Stored::DateTime => self.add_date(text, rows),
            Stored::Text | Stored::Error => self.add_text(text, rows),
        }
    }

    fn add_text(&mut self, text: &str, rows: u64) {
        if common_yes_no(text).is_some() {
            self.yes_no += rows;
            return;
        }
        if !text.bytes().any(|byte| byte.is_ascii_digit()) {
            return;
        }
        if number::is_damaged(text) {
            self.damaged_numbers += rows;
            return;
        }
        if let Some((identifier, right)) = checks::check(text) {
            let counts = self.identifiers.entry(identifier).or_default();
            counts.0 += rows;
            counts.1 += rows * u64::from(!right);
        }
        self.lists += rows * u64::from(number::is_list(text));
        self.add_number(text, false, rows);
        self.add_date(text, rows);
        self.times += rows * u64::from(text.len() <= 20 && date::time(text).is_some());
    }

    fn add_number(&mut self, text: &str, stored: bool, rows: u64) {
        self.serial_days += rows * u64::from(date::is_serial(text));
        let Some(written) = number::written(text) else {
            return;
        };
        let allowed = written.allowed();
        self.numbers.percent += rows * u64::from(written.unit.is_some_and(Unit::is_percent));
        if let Some((_, end)) = written.body.rsplit_once(['.', ',']) {
            self.numbers.trailing_zero += rows * u64::from(end.len() > 1 && end.ends_with('0'));
            self.numbers.one_decimal += rows * u64::from(end.len() == 1);
        }
        let digits = written.body.bytes().filter(u8::is_ascii_digit).count();
        let both = written.body.contains('.') && written.body.contains(',');
        let sure = both || written.unit.is_some_and(|unit| !unit.is_percent());
        let numbers = &mut self.numbers;
        match (allowed.point, allowed.comma) {
            (None, None) => return,
            (point, _) if stored => {
                numbers.stored_scale = numbers.stored_scale.max(point.unwrap_or_default());
            }
            (Some(scale), None) => {
                numbers.only_point += rows;
                numbers.sure_point += rows * u64::from(sure);
                numbers.point_scale = numbers.point_scale.max(scale);
            }
            (None, Some(scale)) => {
                numbers.only_comma += rows;
                numbers.sure_comma += rows * u64::from(sure);
                numbers.comma_scale = numbers.comma_scale.max(scale);
            }
            (Some(point), Some(comma)) if point > 0 || comma > 0 => {
                if point > 0 {
                    numbers.with_point_like_group += rows;
                } else {
                    numbers.with_comma_like_group += rows;
                }
                numbers.point_scale = numbers.point_scale.max(point);
                numbers.comma_scale = numbers.comma_scale.max(comma);
            }
            _ if digits == written.body.len() => {
                numbers.long_without_groups += rows * u64::from(digits > 3);
                numbers.hundreds += rows * u64::from(digits == 3);
                numbers.leading_zero +=
                    rows * u64::from(digits > 1 && written.body.starts_with('0'));
            }
            _ => {}
        }
        numbers.fewest_digits = if numbers.all == 0 {
            digits
        } else {
            numbers.fewest_digits.min(digits)
        };
        numbers.most_digits = numbers.most_digits.max(digits);
        numbers.all += rows;
        numbers.negative += rows * u64::from(written.negative);
        if let Some(currency) = written.unit.filter(|unit| !unit.is_percent()) {
            *numbers.currencies.entry(currency).or_default() += rows;
        }
    }

    fn add_date(&mut self, text: &str, rows: u64) {
        let Some(written) = date::written(text) else {
            return;
        };
        let dates = &mut self.dates;
        dates.all += rows;
        if written.short_year {
            *dates.short_years.entry(written.year).or_default() += rows;
        }
        dates.with_time +=
            rows * u64::from(written.time.is_some_and(|time| time.text() != "00:00:00"));
        match written.shape {
            Shape::YearFirst => {
                dates.year_first += rows;
                dates.compact += rows
                    * u64::from(text.len() == 8 && text.bytes().all(|byte| byte.is_ascii_digit()));
            }
            Shape::Named => dates.named += rows,
            Shape::Numbers => {
                let (first, second) = written.parts;
                match (
                    date::is_day(written.year, second, first),
                    date::is_day(written.year, first, second),
                ) {
                    (true, true) if first == second => dates.same_both_ways += rows,
                    (true, true) => dates.two_ways += rows,
                    (true, false) => dates.only_day_first += rows,
                    _ => dates.only_month_first += rows,
                }
                dates.like_a_version += rows * u64::from(written.short_year && text.contains('.'));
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

#[cfg(test)]
mod tests {
    use super::ColumnProfile;
    use ds_recipe::reading::Stored;

    #[test]
    fn extra_spaces_are_counted_and_the_lines_of_a_cell_are_not() {
        let mut profile = ColumnProfile::default();
        for text in [
            "Ana Ruiz",
            " Ana",
            "Ana  Ruiz",
            "Ana\u{a0}Ruiz",
            "Ana\u{200b}",
        ] {
            profile.add(text, Stored::Text);
        }
        assert_eq!((profile.spaces, profile.lines), (4, 0));
        profile.add("Main street 5\r\nLima", Stored::Text);
        assert_eq!((profile.spaces, profile.lines), (4, 1));
    }

    #[test]
    fn a_very_wide_table_remembers_less_and_says_it() {
        let mut profile = ColumnProfile::of_table(2_000);
        for number in 0..5_000 {
            profile.add(
                &format!("planted {number} {}", "x".repeat(150)),
                Stored::Text,
            );
        }
        assert!(profile.distinct.len() < 1_000);
        assert_eq!((profile.different(), profile.values), (None, 5_000));
        assert!(!format!("{profile:?}").contains("planted"));
    }

    #[test]
    fn equal_cells_count_the_same_together_and_alone() {
        let cells = [
            ("", Stored::Text),
            (" N/A", Stored::Text),
            ("#REF!", Stored::Error),
            ("1.234,50", Stored::Text),
            ("1,234", Stored::Text),
            ("00042", Stored::Text),
            ("12.5", Stored::Number),
            ("$ 15%", Stored::Text),
            ("1.23E+15", Stored::Text),
            ("12345678901234567000", Stored::Text),
            ("1,3,7", Stored::Text),
            ("03/04/2026", Stored::Text),
            ("25/04/2026", Stored::Text),
            ("04/25/2026", Stored::Text),
            ("03/03/2026", Stored::Text),
            ("3.4.26", Stored::Text),
            ("20260403", Stored::Text),
            ("3 abr 2026", Stored::Text),
            ("2026-04-03 10:30", Stored::DateTime),
            ("10:30", Stored::Time),
            ("true", Stored::Boolean),
            ("no", Stored::Text),
            ("MarÃ\u{ad}a", Stored::Text),
        ];
        let (mut together, mut alone) = (ColumnProfile::default(), ColumnProfile::default());
        for (text, stored) in cells {
            together.add_many(text, stored, 3);
            (0..3).for_each(|_| alone.add(text, stored));
        }
        assert_eq!(together, alone);
    }
}
