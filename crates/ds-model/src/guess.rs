//! The type of a column, from its profile.
//!
//! A guess without a question must be right. When the values allow two readings, the guess has a question, and its
//! reading is only the first proposal.

use crate::checks::Identifier;
use crate::names::{Hint, When, hint, when};
use crate::profile::{ColumnProfile, Dates, Numbers};
use ds_recipe::reading::date::{DateFormat, ShortYears};
use ds_recipe::reading::number::{Mark, Unit};
use ds_recipe::reading::{Reading, YesNo};
use ds_recipe::words::{plain, words};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Debug, Formatter};

/// A question about a column.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnQuestion {
    /// Does the day or the month come first?
    DateOrder,
    /// Is this mark the decimal mark, or does it group thousands?
    DecimalMark,
    /// The values have several formats of dates. The second part is true when one of them can be read in two ways.
    MixedFormats {
        /// True when one group can be read in two ways.
        two_ways: bool,
    },
    /// Does this word mean that the value is missing?
    MissingWord(String),
    /// Most values are numbers or dates, but this many are not. Is it text?
    Mostly(u64),
    /// Some numbers have a percent sign and others do not.
    Percentages,
    /// Are these numbers the days of a spreadsheet?
    SerialDates,
    /// Is a year with two digits of the last century, or did it not arrive yet?
    Century,
    /// Do the two values mean yes and no?
    YesNo,
    /// Is it an identifier, or a number?
    Identifier,
    /// Some values do not fit the type of the others.
    Misfits(u64),
    /// The numbers have several currencies, so they cannot be added.
    Currencies,
}

/// It never says a word of the file.
impl Debug for ColumnQuestion {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::DateOrder => "DateOrder",
            Self::DecimalMark => "DecimalMark",
            Self::MixedFormats { two_ways: true } => "MixedFormats(two ways)",
            Self::MixedFormats { two_ways: false } => "MixedFormats",
            Self::MissingWord(_) => "MissingWord",
            Self::Mostly(count) => return write!(formatter, "Mostly({count})"),
            Self::Percentages => "Percentages",
            Self::SerialDates => "SerialDates",
            Self::Century => "Century",
            Self::YesNo => "YesNo",
            Self::Identifier => "Identifier",
            Self::Misfits(count) => return write!(formatter, "Misfits({count})"),
            Self::Currencies => "Currencies",
        })
    }
}

/// Something that cannot be repaired, and that a person must know.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnWarning {
    /// A spreadsheet already lost digits.
    DamagedNumbers(u64),
    /// Characters were destroyed earlier.
    DamagedText(u64),
    /// Check digits are wrong.
    WrongCheckDigits(Identifier, u64),
    /// Errors of formulas, which are read as missing values.
    FormulaErrors(u64),
}

impl ColumnWarning {
    /// Adds the rows of the same warning in another file.
    pub const fn add(&mut self, other: Self) {
        match (self, other) {
            (Self::DamagedNumbers(rows), Self::DamagedNumbers(more))
            | (Self::DamagedText(rows), Self::DamagedText(more))
            | (Self::WrongCheckDigits(_, rows), Self::WrongCheckDigits(_, more))
            | (Self::FormulaErrors(rows), Self::FormulaErrors(more)) => *rows += more,
            _ => {}
        }
    }
}

/// The proposal for a column.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnGuess {
    /// The type.
    pub reading: Reading,
    /// Words that mean a missing value, as they are written.
    pub missing: Vec<String>,
    /// What needs a person. Without a question, the guess is sure.
    pub questions: Vec<ColumnQuestion>,
    /// What a person must know.
    pub warnings: Vec<ColumnWarning>,
}

/// It says how many words there are, and never the words.
impl Debug for ColumnGuess {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ColumnGuess")
            .field("reading", &self.reading)
            .field("missing", &self.missing.len())
            .field("questions", &self.questions)
            .field("warnings", &self.warnings)
            .finish()
    }
}

/// The reading of a column of numbers after a person chose the decimal mark.
#[must_use]
pub fn reading_with_mark(numbers: &Numbers, mark: Mark) -> Reading {
    let (scale, unit) = (scale(numbers, mark) + percent_scale(numbers), unit(numbers));
    match u8::try_from(scale) {
        Ok(0) | Err(_) => Reading::Integer { mark, unit },
        Ok(scale) => Reading::Decimal { mark, scale, unit },
    }
}

/// The reading of a column of dates after a person chose the order of day and month.
#[must_use]
pub fn reading_with_order(reading: &Reading, day_first: bool) -> Reading {
    let order = if day_first {
        DateFormat::DayFirst
    } else {
        DateFormat::MonthFirst
    };
    let change = |formats: &[DateFormat]| {
        let mut changed: Vec<DateFormat> = formats
            .iter()
            .copied()
            .filter(|format| !matches!(format, DateFormat::DayFirst | DateFormat::MonthFirst))
            .collect();
        changed.push(order);
        changed
    };
    match reading {
        Reading::Date {
            formats,
            short_years,
        } => Reading::Date {
            formats: change(formats),
            short_years: *short_years,
        },
        Reading::DateTime {
            formats,
            short_years,
        } => Reading::DateTime {
            formats: change(formats),
            short_years: *short_years,
        },
        other => other.clone(),
    }
}

/// What the other columns of the same file show. A file usually has one way to write numbers and dates, but it can have
/// data of two places. So a habit is the first proposal, and it only decides alone when its proof is strong.
#[derive(Clone, Copy, Debug, Default)]
struct Habits {
    mark: Option<(Mark, Proof)>,
    order: Option<(DateFormat, Proof)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Proof {
    Weak,
    Strong,
}

impl Proof {
    fn of(strong: bool) -> Self {
        if strong { Self::Strong } else { Self::Weak }
    }
}

/// Values that make a proof strong. One or two can be a mistake.
const STRONG_PROOF: u64 = 3;

/// The choice that all columns show, when no column shows the other one. Each column gives its counts for both.
fn habit<T: Copy>(
    choices: (T, T),
    columns: impl Iterator<Item = (u64, u64)>,
) -> Option<(T, Proof)> {
    let (first, second) = columns.fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
    match (first, second) {
        (0, 0) => None,
        (count, 0) => Some((choices.0, Proof::of(count >= STRONG_PROOF))),
        (0, count) => Some((choices.1, Proof::of(count >= STRONG_PROOF))),
        _ => None,
    }
}

/// Guesses all columns of a table together, because one column can explain another one. A year with two digits needs to
/// know which year it is now.
#[must_use]
pub fn guess_columns(columns: &[(&str, &ColumnProfile)], this_year: u16) -> Vec<ColumnGuess> {
    // A mark says something about the file when it is in a column of numbers. `1.10` can be a version, so only numbers
    // with groups and decimals, such as `1.234,50`, or with a currency are a proof.
    let marks = columns.iter().map(|(_, profile)| {
        let numbers = &profile.numbers;
        if numbers.all == profile.values && profile.stored_numbers == 0 {
            (numbers.sure_point, numbers.sure_comma)
        } else {
            (0, 0)
        }
    });
    let orders = columns.iter().map(|(_, profile)| {
        let dates = &profile.dates;
        if dates.all * 10 >= profile.values * 9 {
            (dates.only_day_first, dates.only_month_first)
        } else {
            (0, 0)
        }
    });
    let habits = Habits {
        mark: habit((Mark::Point, Mark::Comma), marks),
        order: habit((DateFormat::DayFirst, DateFormat::MonthFirst), orders),
    };
    columns
        .iter()
        .map(|(header, profile)| guess(header, profile, habits, this_year))
        .collect()
}

fn guess(header: &str, profile: &ColumnProfile, habits: Habits, this_year: u16) -> ColumnGuess {
    let hint = hint(header);
    let mut guess = ColumnGuess {
        warnings: warnings(header, profile),
        ..ColumnGuess::default()
    };
    choose(&mut guess, hint, profile, habits);
    if let Reading::Date { short_years, .. } | Reading::DateTime { short_years, .. } =
        &mut guess.reading
    {
        let (years, is_sure) = short_years_of(&profile.dates, when(header), this_year);
        *short_years = years;
        if !is_sure {
            guess.questions.push(ColumnQuestion::Century);
        }
    }
    missing_words(&mut guess, profile);
    guess
}

/// The years that the two digits of a column mean, and if they are sure. `None` when all years have four digits.
///
/// The years do not reach a complete century, so that a later value near the limit does not fit and a person sees it.
pub(crate) fn short_years_of(
    dates: &Dates,
    when: When,
    this_year: u16,
) -> (Option<ShortYears>, bool) {
    /// The next years are normal in a file of the next months, also below a header such as "Alta".
    const SOON: u16 = 3;
    /// Plans and contracts.
    const AHEAD: u16 = 20;
    /// Mortgages and passports.
    const FAR_AHEAD: u16 = 50;
    /// Years that fit no value.
    const GAP: u16 = 10;
    if dates.short_years.is_empty() {
        return (None, true);
    }
    // How many years after this one each value would be, and the first one that did not arrive yet.
    let now = u32::from(this_year) % 100;
    let ahead = |digits: &u32| u16::try_from((digits + 100 - now) % 100).unwrap_or(0);
    let next = dates
        .short_years
        .keys()
        .map(ahead)
        .filter(|&years| years > 0)
        .min();
    let near = next.filter(|&years| years <= FAR_AHEAD);
    // All values with more years ahead than these are of the last century.
    let until = |last: u16| {
        let taken = dates
            .short_years
            .keys()
            .map(ahead)
            .filter(|&years| years > last)
            .min();
        let free = taken.map_or(GAP, |years| (years - last - 1).min(GAP));
        ShortYears {
            first: (this_year + last + free).saturating_sub(99),
            last: this_year + last,
        }
    };
    match (when, near) {
        (When::Past, near) => (
            Some(until(near.map_or(SOON, |years| (years - 1).min(SOON)))),
            true,
        ),
        (When::Future, _) => (Some(until(FAR_AHEAD)), true),
        (When::Unknown, None) => (Some(until(AHEAD)), true),
        // A few years ahead are a plan. Many can also be a birth of the last century.
        (When::Unknown, Some(years)) => {
            let most = dates.short_years.keys().map(ahead);
            let most = most
                .filter(|&years| years <= FAR_AHEAD)
                .max()
                .unwrap_or(years);
            let is_soon = most <= SOON;
            let last = if is_soon { AHEAD } else { FAR_AHEAD };
            (Some(until(last)), is_soon)
        }
    }
}

/// Numbers that a spreadsheet damaged. Zeros after 15 digits are damage only when most long numbers have them.
/// One is enough when a spreadsheet stored it as a number, because it never has more digits.
const fn damaged_numbers(profile: &ColumnProfile) -> u64 {
    let rounded = profile.rounded_numbers;
    let few = rounded < 2 && profile.rounded_stored == 0;
    let by_chance = few || rounded * 2 <= profile.long_numbers;
    profile.damaged_numbers + if by_chance { 0 } else { rounded }
}

fn warnings(header: &str, profile: &ColumnProfile) -> Vec<ColumnWarning> {
    let mut warnings = Vec::new();
    let damaged = damaged_numbers(profile);
    if damaged > 0 {
        warnings.push(ColumnWarning::DamagedNumbers(damaged));
    }
    if profile.damaged_text > 0 {
        warnings.push(ColumnWarning::DamagedText(profile.damaged_text));
    }
    if profile.all_errors > 0 {
        warnings.push(ColumnWarning::FormulaErrors(profile.all_errors));
    }
    for (&identifier, &(all, wrong)) in &profile.identifiers {
        let name = match identifier {
            Identifier::Curp => "curp",
            Identifier::Rfc => "rfc",
            Identifier::Clabe => "clabe",
        };
        // Without the name in the header, other long codes can have the same form by chance.
        let named = words(header).iter().any(|word| word == name);
        let likely = all * 5 >= profile.values * 4 && wrong * 2 < all;
        if wrong > 0 && (named || likely) && !(damaged > 0 && identifier == Identifier::Clabe) {
            warnings.push(ColumnWarning::WrongCheckDigits(identifier, wrong));
        }
    }
    warnings
}

fn choose(guess: &mut ColumnGuess, hint: Hint, profile: &ColumnProfile, habits: Habits) {
    let values = profile.values;
    // A damaged number was a long identifier or a large number. Its digits are gone, so it stays text.
    if values == 0 || damaged_numbers(profile) > 0 {
        return;
    }
    if profile.yes_no == values {
        guess.reading = Reading::Boolean { values: None };
        return;
    }
    // Nine of ten values show the type, or half of them when the header says the same. The others need a person.
    let most = |count: u64| count * 10 >= values * 9 && count > 0;
    let half = |count: u64, named: bool| most(count) || (named && count > 1 && count * 2 >= values);
    let serial = profile.serial_days;
    let dates = &profile.dates;
    let numbers = &profile.numbers;
    // `20260301` and `18-08-18` can also be the code that the header names.
    let like_a_code = dates.compact + dates.short_years.values().sum::<u64>();
    if half(dates.all, hint == Hint::Date)
        && !(like_a_code * 2 > dates.all && matches!(hint, Hint::Identifier | Hint::Quantity))
    {
        choose_date(guess, hint, profile, habits);
        misfits(guess, values - dates.all);
    } else if hint == Hint::Date && serial > 0 && half(dates.all + serial, true) {
        choose_date(guess, hint, profile, habits);
        misfits(guess, values - dates.all - serial);
    } else if most(profile.times) {
        guess.reading = Reading::Time;
        misfits(guess, values - profile.times);
    } else if two_values(guess, profile) || numbers.leading_zero > 0 || profile.lists > 1 {
        // Text, or already decided.
    } else if hint == Hint::Identifier && numbers.currencies.is_empty() {
        // Money can stand below any name. Other decimals below a name are a doubt: "1.10" can be a section.
        let decimals = numbers.only_point + numbers.only_comma > 0 || numbers.stored_scale > 0;
        if most(numbers.all) && decimals {
            guess.questions.push(ColumnQuestion::Identifier);
        }
    } else if half(numbers.all, hint == Hint::Quantity) {
        choose_number(guess, hint, profile, habits);
        if guess.reading != Reading::Text {
            misfits(guess, values - numbers.all);
        }
    } else if hint == Hint::None && numbers.leading_zero == 0 && values >= 5 {
        // Not enough for a type, and too much for silence.
        let likely = numbers.all.max(dates.all);
        if likely * 10 >= values * 7 {
            guess
                .questions
                .push(ColumnQuestion::Mostly(values - likely));
        }
    }
}

fn misfits(guess: &mut ColumnGuess, count: u64) {
    if count > 0 {
        guess.questions.push(ColumnQuestion::Misfits(count));
    }
}

fn choose_date(guess: &mut ColumnGuess, hint: Hint, profile: &ColumnProfile, habits: Habits) {
    let dates = &profile.dates;
    let small =
        dates.only_day_first + dates.only_month_first + dates.two_ways + dates.same_both_ways;
    let order = match (dates.only_day_first > 0, dates.only_month_first > 0) {
        (true, false) => Some(DateFormat::DayFirst),
        (false, true) => Some(DateFormat::MonthFirst),
        (true, true) => None,
        (false, false) => habits.order.map(|(order, _)| order),
    };
    let proved = dates.only_day_first + dates.only_month_first > 0
        || matches!(habits.order, Some((_, Proof::Strong)));
    let both = dates.only_day_first > 0 && dates.only_month_first > 0;
    let mut formats = Vec::new();
    if dates.year_first > 0 {
        formats.push(DateFormat::YearFirst);
    }
    if dates.named > 0 {
        formats.push(DateFormat::Named);
    }
    if small > 0 {
        formats.push(order.unwrap_or(DateFormat::DayFirst));
    }
    if both {
        formats.push(DateFormat::MonthFirst);
    }
    if hint == Hint::Date && profile.serial_days > 0 {
        formats.push(DateFormat::Serial);
        if formats.len() == 1 {
            guess.questions.push(ColumnQuestion::SerialDates);
        }
    }
    if formats.len() > 1 {
        // Another part of the file came from another place, so its order can also be different.
        let two_ways = dates.two_ways > 0;
        guess
            .questions
            .push(ColumnQuestion::MixedFormats { two_ways });
    } else if small > 0 && !proved && dates.two_ways > 0 {
        guess.questions.push(ColumnQuestion::DateOrder);
    }
    let doubtful = dates.compact * 2 > dates.all || dates.like_a_version > 0;
    if doubtful && hint != Hint::Date {
        guess.questions.push(ColumnQuestion::Identifier);
    }
    let serial_time =
        formats.contains(&DateFormat::Serial) && scale(&profile.numbers, Mark::Point) > 0;
    guess.reading = if dates.with_time > 0 || serial_time {
        Reading::DateTime {
            formats,
            short_years: None,
        }
    } else {
        Reading::Date {
            formats,
            short_years: None,
        }
    };
}

/// Decides columns with only two values. Returns true when the column is decided.
fn two_values(guess: &mut ColumnGuess, profile: &ColumnProfile) -> bool {
    const PAIRS: [(&str, &str); 6] = [
        ("1", "0"),
        ("s", "n"),
        ("y", "n"),
        ("v", "f"),
        ("t", "f"),
        ("x", ""),
    ];
    if profile.different().is_none_or(|different| different > 4) {
        return false;
    }
    let values = profile.plain_values();
    let pair = PAIRS.iter().find(|(yes, no)| {
        let all = values.iter().all(|value| value == yes || value == no);
        all && values.contains(*yes)
            && (values.contains(*no) || (no.is_empty() && profile.blank > 0))
    });
    let Some(&(yes, no)) = pair else { return false };
    let written = |plain_text: &str| {
        profile
            .distinct
            .keys()
            .find(|value| plain(value) == plain_text)
            .cloned()
            .unwrap_or_default()
    };
    guess.questions.push(ColumnQuestion::YesNo);
    guess.reading = Reading::Boolean {
        values: Some(YesNo {
            yes: written(yes),
            no: (!no.is_empty()).then(|| written(no)),
        }),
    };
    true
}

fn choose_number(guess: &mut ColumnGuess, hint: Hint, profile: &ColumnProfile, habits: Habits) {
    let numbers = &profile.numbers;
    if numbers.currencies.len() > 1 {
        guess.questions.push(ColumnQuestion::Currencies);
        return;
    }
    // The value of `15%` can be 15 or 0.15, so it stays as it is written until a person wants a number.
    if numbers.percent > 0 {
        if numbers.percent < numbers.all {
            guess.questions.push(ColumnQuestion::Percentages);
        }
        return;
    }
    let groups = numbers.with_point_like_group + numbers.with_comma_like_group;
    let mark = match (numbers.only_point > 0, numbers.only_comma > 0) {
        (true, false) => Mark::Point,
        (false, true) => Mark::Comma,
        // Both marks are there, so some values would change their meaning.
        (true, true) => {
            guess.questions.push(ColumnQuestion::DecimalMark);
            return;
        }
        (false, false) if groups == 0 => Mark::Point,
        (false, false) => two_ways_mark(guess, profile, habits),
    };
    // Somebody who shows `150.00` expects cents, also when this month has none. The name of a thing has no decimals.
    let shown = if matches!(hint, Hint::Identifier | Hint::Year) {
        0
    } else {
        numbers.shown_scale
    };
    let scale = scale(&profile.numbers, mark).max(shown);
    let unit = unit(numbers);

    // More digits than an exact decimal can hold.
    if numbers.most_digits > 38 || scale > 18 {
        return;
    }
    if scale > 0 {
        // `1.10` beside `1.9` is a version or a section, unless the header speaks of an amount.
        let like_a_version = numbers.trailing_zero > 0 && numbers.one_decimal > 0;
        if hint != Hint::Quantity && like_a_version && numbers.currencies.is_empty() {
            guess.questions.push(ColumnQuestion::Identifier);
        }
        guess.reading = Reading::Decimal {
            mark,
            scale: u8::try_from(scale).unwrap_or(18),
            unit,
        };
        return;
    }
    if numbers.most_digits > 18 {
        return;
    }
    guess.reading = Reading::Integer { mark, unit };
    let doubtful = match hint {
        Hint::None => looks_like_identifier(profile),
        Hint::IdentifierOrQuantity => numbers.currencies.is_empty() && numbers.negative == 0,
        _ => false,
    };
    if doubtful {
        guess.reading = Reading::Text;
        guess.questions.push(ColumnQuestion::Identifier);
    }
}

/// `1.234` can be one and something, or more than one thousand.
fn two_ways_mark(guess: &mut ColumnGuess, profile: &ColumnProfile, habits: Habits) -> Mark {
    let numbers = &profile.numbers;
    let point = numbers.with_point_like_group > 0;
    let comma = numbers.with_comma_like_group > 0;
    let decimal = if point { Mark::Point } else { Mark::Comma };
    if point && comma {
        guess.questions.push(ColumnQuestion::DecimalMark);
        return Mark::Point;
    }
    let money = !numbers.currencies.is_empty();
    // `$950` beside `$1,200` has no decimals, so the other one has none either. The price of a liter of fuel has three
    // decimals in every row.
    if money && numbers.hundreds > 0 && numbers.long_without_groups == 0 {
        return decimal.other();
    }
    if let Some((mark, Proof::Strong)) = habits.mark {
        return mark;
    }
    guess.questions.push(ColumnQuestion::DecimalMark);
    // Somebody who groups thousands does not write 1500 in the same column, and money seldom has three decimals.
    if numbers.long_without_groups > 0 {
        decimal
    } else if money {
        decimal.other()
    } else {
        habits.mark.map_or(decimal, |(mark, _)| mark)
    }
}

/// Whole numbers of the same length that never repeat are usually names of things, and not amounts.
fn looks_like_identifier(profile: &ColumnProfile) -> bool {
    let numbers = &profile.numbers;
    let same_length = numbers.fewest_digits == numbers.most_digits && numbers.most_digits >= 4;
    let never_repeats = profile
        .different()
        .is_none_or(|different| different as u64 == profile.values);
    let year = numbers.most_digits == 4
        && profile.distinct.keys().all(|text| {
            text.parse::<u32>()
                .is_ok_and(|year| (1900..=2100).contains(&year))
        });
    numbers.negative == 0
        && numbers.currencies.is_empty()
        && !year
        && ((same_length && never_repeats && profile.values >= 5) || numbers.most_digits >= 12)
}

/// The most decimals of the column, when the text uses this mark.
pub(crate) fn scale(numbers: &Numbers, mark: Mark) -> usize {
    let text = match mark {
        Mark::Point => numbers.point_scale,
        Mark::Comma => numbers.comma_scale,
    };
    text.max(numbers.stored_scale)
}

/// Decimals that the percent sign adds.
pub(crate) fn percent_scale(numbers: &Numbers) -> usize {
    if unit(numbers).is_some_and(Unit::is_percent) {
        2
    } else {
        0
    }
}

/// The unit that most numbers of a column have. A number with another one does not fit, so a person sees it.
pub(crate) fn unit(numbers: &Numbers) -> Option<Unit> {
    if numbers.percent * 2 > numbers.all {
        return Some(Unit::PERCENT);
    }
    let most = numbers.currencies.iter().max_by_key(|&(_, &rows)| rows);
    most.map(|(&unit, _)| unit)
}

fn missing_words(guess: &mut ColumnGuess, profile: &ColumnProfile) {
    // The result of a formula that failed says nothing about the row.
    guess.missing.extend(profile.errors.keys().cloned());
    for (word, &count) in &profile.missing_words {
        // "Pending" says something, also in a column of dates or of yes and no.
        let says_something =
            matches!(plain(word).as_str(), "pendiente" | "pending") && profile.values > 0;
        let real =
            says_something || (guess.reading == Reading::Text && can_be_real(word, count, profile));
        if real {
            guess
                .questions
                .push(ColumnQuestion::MissingWord(word.clone()));
        }
        guess.missing.push(word.clone());
    }
    let numbers = matches!(
        guess.reading,
        Reading::Integer { .. } | Reading::Decimal { .. }
    );
    if !numbers || profile.many_distinct {
        return;
    }
    // `99` or `-1` far from the other values usually means that nobody knew the value.
    let amount = |text: &str| text.parse::<f64>().ok();
    for word in [
        "99", "999", "9999", "99999", "999999", "-1", "-9", "-99", "-999", "-9999",
    ] {
        let Some(&count) = profile.distinct.get(word) else {
            continue;
        };
        let Some(value) = amount(word) else { continue };
        let others: Vec<f64> = profile
            .distinct
            .keys()
            .filter(|text| *text != word)
            .filter_map(|text| amount(text))
            .collect();
        let far = if value < 0.0 {
            others.iter().all(|&other| other >= 0.0)
        } else {
            others.iter().all(|&other| other * 2.0 < value)
        };
        // Ages go up to 90 and more, but nine people with exactly 99 years are too many.
        let most_other = profile
            .distinct
            .iter()
            .filter(|(text, _)| *text != word)
            .map(|(_, &count)| count)
            .max()
            .unwrap_or(0);
        let heap = others.len() >= 10
            && others.iter().all(|&other| other < value)
            && count >= 4
            && count >= most_other * 2;
        if (far && count > 1 && others.len() > 2) || heap {
            guess
                .questions
                .push(ColumnQuestion::MissingWord(word.to_owned()));
        }
    }
}

/// True when the word is like the other values: `NA` between codes of two letters, or `None` between names.
fn can_be_real(word: &str, count: u64, profile: &ColumnProfile) -> bool {
    let small = plain(word);
    if profile.values == 0 {
        return false;
    }
    if matches!(
        small.as_str(),
        "none" | "nil" | "unknown" | "desconocido" | "pendiente" | "missing"
    ) {
        return true;
    }
    if !small.chars().all(char::is_alphabetic) || small == "null" || small == "nan" {
        return false;
    }
    let like = |text: &&String| {
        text.chars().count() == word.chars().count()
            && text.chars().all(char::is_alphabetic)
            && text.chars().all(char::is_uppercase) == word.chars().all(char::is_uppercase)
    };
    let same = profile.distinct.keys().filter(like).count();
    same * 2 >= profile.distinct.len() && count > 0
}

#[cfg(test)]
mod tests {
    use super::{ColumnGuess, ColumnQuestion, ColumnWarning, guess_columns};
    use crate::profile::ColumnProfile;
    use ds_recipe::reading::date::DateFormat;
    use ds_recipe::reading::number::{Mark, Unit};
    use ds_recipe::reading::{Reading, Stored};

    #[test]
    fn whole_amounts_that_show_cents_have_decimals() {
        let guess = |header: &str| {
            let mut profile = ColumnProfile::default();
            for value in ["150", "300", "450", "1200", "75"] {
                profile.add_many(value, Stored::Number, 1);
            }
            profile.numbers.shown_scale = 2;
            guess_columns(&[(header, &profile)], 2026).remove(0).reading
        };
        assert!(matches!(
            guess("Importe"),
            Reading::Decimal { scale: 2, .. }
        ));
        assert!(!matches!(guess("Folio"), Reading::Decimal { .. }));
    }

    fn profile(values: &[&str]) -> ColumnProfile {
        let mut profile = ColumnProfile::default();
        for value in values {
            profile.add(value, Stored::Text);
        }
        profile
    }

    fn guess(header: &str, values: &[&str]) -> ColumnGuess {
        guess_columns(&[(header, &profile(values))], 2026).remove(0)
    }

    fn sure(header: &str, values: &[&str]) -> Reading {
        let guess = guess(header, values);
        assert_eq!(guess.questions, [], "{header}");
        guess.reading
    }

    #[test]
    fn the_error_of_a_formula_is_a_missing_value_with_a_warning() {
        let mut profile = profile(&["10.5", "20.25"]);
        profile.add("#REF!", Stored::Error);
        let guess = guess_columns(&[("Importe", &profile)], 2026).remove(0);
        assert_eq!(guess.missing, ["#REF!"]);
        assert_eq!(guess.warnings, [ColumnWarning::FormulaErrors(1)]);
    }

    #[test]
    fn identifiers_are_text() {
        for (header, values) in [
            ("Zona", ["001", "002", "010"]),
            ("Teléfono", ["5512345678", "5598765432", "5511112222"]),
            ("C.P.", ["76000", "44100", "76000"]),
            ("CustomerID", ["1", "2", "3"]),
        ] {
            assert_eq!(sure(header, &values), Reading::Text, "{header}");
        }
        assert_eq!(
            guess("Dato", &["48213", "48377", "51002", "60123", "71204"]).questions,
            [ColumnQuestion::Identifier]
        );
    }

    #[test]
    fn numbers_are_exact() {
        assert_eq!(
            sure("Piezas", &["5", "1,200,000", "17"]),
            Reading::Integer {
                mark: Mark::Point,
                unit: None
            }
        );
        assert_eq!(
            sure("Importe", &["$1,200.50", "($3.10)", ""]),
            Reading::Decimal {
                mark: Mark::Point,
                scale: 2,
                unit: Unit::of("$")
            }
        );
        assert_eq!(
            sure("Importe", &["1.200,50", "3,1", "-"]),
            Reading::Decimal {
                mark: Mark::Comma,
                scale: 2,
                unit: None
            }
        );
        assert_eq!(
            guess("Importe", &["$5.00", "€7.00"]).questions,
            [ColumnQuestion::Currencies]
        );
        assert_eq!(sure("Tasa", &["8%", "16%"]), Reading::Text);
    }

    #[test]
    fn a_stored_number_does_not_decide_the_mark_of_the_text() {
        let mixed = |text: &str| {
            let mut profile = profile(&[text]);
            for stored in ["1.234", "2500.5", "3000"] {
                profile.add(stored, Stored::Number);
            }
            guess_columns(&[("Peso", &profile)], 2026).remove(0)
        };
        let sure = mixed("1.234,50");
        assert_eq!(sure.questions, []);
        assert_eq!(
            sure.reading,
            Reading::Decimal {
                mark: Mark::Comma,
                scale: 3,
                unit: None
            }
        );
        assert_eq!(mixed("1.234").questions, [ColumnQuestion::DecimalMark]);
    }

    #[test]
    fn a_mark_with_two_readings_is_a_question() {
        assert_eq!(
            guess("Weight", &["1.234", "27.160"]).questions,
            [ColumnQuestion::DecimalMark]
        );
        let weight = guess("Weight", &["1.234", "1500"]);
        assert_eq!(weight.questions, [ColumnQuestion::DecimalMark]);
        let point = Mark::Point;
        assert_eq!(
            weight.reading,
            Reading::Decimal {
                mark: point,
                scale: 3,
                unit: None
            }
        );
        // The price of fuel has three decimals.
        let fuel = guess("Precio", &["1,459 €", "1,512 €"]);
        assert_eq!(fuel.questions, [ColumnQuestion::DecimalMark]);
        let whole = Reading::Integer {
            mark: point,
            unit: Unit::of("$"),
        };
        assert_eq!(sure("Importe", &["$950", "$1,200"]), whole);
    }

    #[test]
    fn another_column_only_decides_the_mark_with_a_strong_proof() {
        let units = profile(&["1.234", "12.000"]);
        let beside = |header: &str, values: &[&str]| {
            guess_columns(&[(header, &profile(values)), ("Piezas", &units)], 2026).remove(1)
        };
        let whole = Reading::Integer {
            mark: Mark::Comma,
            unit: None,
        };
        let strong = beside("Precio", &["1.234,50", "2.100,00", "12,5", "3.000,10"]);
        assert_eq!((&strong.reading, strong.questions.len()), (&whole, 0));
        let weak = beside("Precio", &["1.234,50"]);
        assert_eq!((&weak.reading, weak.questions.len()), (&whole, 1));
        let version = beside("Version", &["1.10", "1.11", "1.12", "1.12"]);
        assert_eq!(version.questions, [ColumnQuestion::DecimalMark]);
    }

    #[test]
    fn another_column_only_decides_the_order_of_dates_with_a_strong_proof() {
        let sent = profile(&["01/02/2026", "03/02/2026"]);
        let beside = |values: &[&str]| {
            guess_columns(&[("Pedido", &profile(values)), ("Enviado", &sent)], 2026).remove(1)
        };
        assert_eq!(
            beside(&["13/02/2026", "14/02/2026", "15/02/2026"]).questions,
            []
        );
        for weak in [&["25/03/2024"][..], &["25/03/2024", "one", "two", "three"]] {
            assert_eq!(beside(weak).questions, [ColumnQuestion::DateOrder]);
        }
    }

    #[test]
    fn dates_with_two_readings_are_a_question() {
        let day = |format| Reading::Date {
            formats: vec![format],
            short_years: None,
        };
        assert_eq!(
            sure("Fecha", &["01/02/2026", "13/02/2026"]),
            day(DateFormat::DayFirst)
        );
        assert_eq!(
            sure("Date", &["01/02/2026", "02/13/2026"]),
            day(DateFormat::MonthFirst)
        );
        assert_eq!(
            sure("Fecha", &["01/01/2026", "02/02/2026"]),
            day(DateFormat::DayFirst)
        );
        assert_eq!(
            guess("Fecha", &["01/02/2026", "03/02/2026"]).questions,
            [ColumnQuestion::DateOrder]
        );
        let mixed = guess("Fecha", &["2026-02-01", "13/02/2026"]);
        assert_eq!(
            mixed.questions,
            [ColumnQuestion::MixedFormats { two_ways: false }]
        );
        assert_eq!(sure("Hora", &["08:30", "9:15"]), Reading::Time);
    }

    #[test]
    fn the_century_of_two_digits_comes_from_the_header_or_a_person() {
        let years = |header: &str, values: &[&str]| {
            let guess = guess(header, values);
            let Reading::Date { short_years, .. } = guess.reading else {
                panic!("{header} is not a date");
            };
            let years = short_years.expect("years with two digits");
            assert!(years.is_valid());
            ((years.first, years.last), guess.questions)
        };
        let births = ["27/04/33", "18/04/56", "20/06/99", "20/06/05"];
        // 2030 to 2032 fit no value, because nobody can know them.
        assert_eq!(years("Nacimiento", &births), ((1933, 2029), vec![]));
        assert_eq!(years("Birth", &["27/04/27"]), ((1927, 2026), vec![]));
        let question = vec![ColumnQuestion::Century];
        assert_eq!(years("Fecha", &births), ((1987, 2076), question));
        assert_eq!(years("Vence", &["27/04/56"]), ((1987, 2076), vec![]));
        for recent in [&["27/04/25", "28/04/98"][..], &["27/04/26", "28/04/27"]] {
            assert_eq!(years("Fecha", recent), ((1957, 2046), vec![]));
        }
        let long = guess("Fecha", &["27/04/1956"]);
        assert!(matches!(
            long.reading,
            Reading::Date {
                short_years: None,
                ..
            }
        ));
    }

    #[test]
    fn a_code_like_a_day_is_text() {
        let codes = ["18-08-18", "19-12-26", "22-04-27"];
        assert_eq!(sure("Sort code", &codes), Reading::Text);
    }

    #[test]
    fn yes_and_no_are_clear_only_as_words() {
        assert_eq!(
            sure("Activo", &["Sí", "No", "SI"]),
            Reading::Boolean { values: None }
        );
        assert_eq!(
            guess("Factura", &["1", "0", "1"]).questions,
            [ColumnQuestion::YesNo]
        );
        assert_eq!(sure("Talla", &["CH", "G"]), Reading::Text);
    }

    #[test]
    fn too_many_people_with_the_same_highest_age_are_a_question() {
        let ages = [
            "22", "31", "45", "47", "52", "58", "63", "70", "76", "81", "84",
        ];
        let mut values = ages.to_vec();
        assert!(
            guess("Edad", &[&values[..], &["99"]].concat())
                .questions
                .is_empty()
        );
        values.extend(["99"; 5]);
        assert_eq!(
            guess("Edad", &values).questions,
            [ColumnQuestion::MissingWord("99".to_owned())]
        );
    }

    #[test]
    fn words_for_missing_values_can_be_real() {
        let country = guess("Country code", &["NA", "BW", "ZA"]);
        assert_eq!(
            country.questions,
            [ColumnQuestion::MissingWord("NA".to_owned())]
        );
        let staff = guess("Staff", &["NA", "5", "8"]);
        assert_eq!(
            (staff.reading, staff.questions.len()),
            (
                Reading::Integer {
                    mark: Mark::Point,
                    unit: None
                },
                0
            )
        );
        let age = guess("Edad", &["31", "22", "40", "999", "999"]);
        assert_eq!(
            age.questions,
            [ColumnQuestion::MissingWord("999".to_owned())]
        );
    }

    #[test]
    fn damaged_values_are_named_and_stay() {
        let guess = guess("Cuenta", &["1.23457E+15", "8660920353275241"]);
        assert_eq!(
            (guess.reading, guess.warnings),
            (Reading::Text, vec![ColumnWarning::DamagedNumbers(1)])
        );
    }

    #[test]
    fn a_name_that_can_mean_two_things_needs_the_values() {
        let money = sure("Amount (Incl VAT)", &["61173", "28733.33"]);
        assert_eq!(
            money,
            Reading::Decimal {
                mark: Mark::Point,
                scale: 2,
                unit: None
            }
        );
        assert_eq!(
            guess("Amount (Incl VAT)", &["61173", "28733"]).questions,
            [ColumnQuestion::Identifier]
        );
        assert_eq!(
            sure("Ticket", &["$120.50", "$80.00"]),
            Reading::Decimal {
                mark: Mark::Point,
                scale: 2,
                unit: Unit::of("$")
            }
        );
        assert_eq!(sure("Cliente", &["12", "7", "12"]), Reading::Text);
        assert_eq!(
            guess("Clave", &["1.1", "1.10"]).questions,
            [ColumnQuestion::Identifier]
        );
    }

    #[test]
    fn doubt_is_never_silent() {
        let asked = |header: &str, values: &[&str]| guess(header, values).questions;
        let dates = ["2025-01-31", "2025-02-30", "2025-03-01"];
        assert_eq!(asked("Fecha", &dates), [ColumnQuestion::Misfits(1)]);
        assert_eq!(
            asked("Nivel", &["1", "2", "3", "4", "5A"]),
            [ColumnQuestion::Mostly(1)]
        );
        assert_eq!(
            asked("Section", &["1.10", "1.9", "1.2"]),
            [ColumnQuestion::Identifier]
        );
        assert_eq!(asked("Precio", &["1.10", "1.9", "1.2"]), []);
        assert_eq!(
            asked("Avance", &["15%", "0.2"]),
            [ColumnQuestion::Percentages]
        );
        let word = ColumnQuestion::MissingWord("pendiente".to_owned());
        assert_eq!(asked("Pagado", &["si", "no", "pendiente"]), [word]);
        assert_eq!(sure("Avance", &["15%", "7.5%"]), Reading::Text);
    }

    #[test]
    fn days_of_a_spreadsheet_are_a_question() {
        let days = guess("Fecha", &["45321", "45322"]);
        assert_eq!(days.questions, [ColumnQuestion::SerialDates]);
        assert_eq!(
            days.reading,
            Reading::Date {
                formats: vec![DateFormat::Serial],
                short_years: None,
            }
        );
        let mixed = guess("Fecha", &["45321", "13/02/2024"]);
        assert_eq!(
            mixed.questions,
            [ColumnQuestion::MixedFormats { two_ways: false }]
        );
        assert_eq!(
            sure("Cajas", &["45321", "45322", "45322"]),
            Reading::Integer {
                mark: Mark::Point,
                unit: None
            }
        );
    }

    #[test]
    fn accounts_with_rounded_digits_are_damaged() {
        let guess = guess("CLABE", &["123456789012345000", "223456789012341000"]);
        assert_eq!(
            (guess.reading, guess.warnings),
            (Reading::Text, vec![ColumnWarning::DamagedNumbers(2)])
        );
    }

    #[test]
    fn lists_are_not_decimals() {
        assert_eq!(
            sure("Recorrido", &["5,1", "1,3", "1,3,5", "3,1", "2,4,6"]),
            Reading::Text
        );
    }

    #[test]
    fn a_value_that_does_not_fit_is_a_question() {
        let values = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "cinco"];
        assert_eq!(
            guess("Piezas", &values).questions,
            [ColumnQuestion::Misfits(1)]
        );
    }

    #[test]
    fn an_empty_column_is_text() {
        assert_eq!(sure("Notas", &["", " ", "\u{200b}"]), Reading::Text);
    }
}
