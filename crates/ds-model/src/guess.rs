//! The type of a column, from its profile.
//!
//! A guess without a question must be right. When the values allow two readings, the guess has a question, and its
//! reading is only the first proposal.

use crate::checks::Identifier;
use crate::names::{Hint, hint};
use crate::profile::ColumnProfile;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::reading::number::Mark;
use ds_recipe::reading::{Reading, YesNo};
use ds_recipe::words::{plain, words};

/// A question about a column.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// Do the two values mean yes and no?
    YesNo,
    /// Is it an identifier, or a number?
    Identifier,
    /// Some values do not fit the type of the others.
    Misfits(u64),
    /// The numbers have several currencies, so they cannot be added.
    Currencies,
}

/// Something that cannot be repaired, and that a person must know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// The proposal for a column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

/// The reading of a column of numbers after a person chose the decimal mark.
#[must_use]
pub fn reading_with_mark(profile: &ColumnProfile, mark: Mark) -> Reading {
    let scale = scale(profile, mark) + percent_scale(profile);
    match u8::try_from(scale) {
        Ok(0) | Err(_) => Reading::Integer { mark },
        Ok(scale) => Reading::Decimal { mark, scale },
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
        Reading::Date { formats } => Reading::Date {
            formats: change(formats),
        },
        Reading::DateTime { formats } => Reading::DateTime {
            formats: change(formats),
        },
        other => other.clone(),
    }
}
/// What the other columns of the same file show. A file has one way to write numbers and dates.
#[derive(Clone, Copy, Debug, Default)]
struct Habits {
    mark: Option<Mark>,
    order: Option<DateFormat>,
}

/// Guesses all columns of a table together, because one column can explain another one.
#[must_use]
pub fn guess_columns(columns: &[(&str, &ColumnProfile)]) -> Vec<ColumnGuess> {
    let count = |part: fn(&ColumnProfile) -> u64| {
        columns
            .iter()
            .map(|(_, profile)| u64::from(part(profile) > 0))
            .sum::<u64>()
    };
    let number = |profile: &ColumnProfile| {
        profile.numbers.all == profile.values && profile.stored_numbers == 0
    };
    let points = columns
        .iter()
        .filter(|(_, profile)| number(profile) && profile.numbers.only_point > 0)
        .count();
    let commas = columns
        .iter()
        .filter(|(_, profile)| number(profile) && profile.numbers.only_comma > 0)
        .count();
    let habits = Habits {
        mark: match (points, commas) {
            (0, 0) => None,
            (_, 0) => Some(Mark::Point),
            (0, _) => Some(Mark::Comma),
            _ => None,
        },
        order: match (
            count(|profile| profile.dates.only_day_first),
            count(|profile| profile.dates.only_month_first),
        ) {
            (0, 0) => None,
            (_, 0) => Some(DateFormat::DayFirst),
            (0, _) => Some(DateFormat::MonthFirst),
            _ => None,
        },
    };
    columns
        .iter()
        .map(|(header, profile)| guess(header, profile, habits))
        .collect()
}

fn guess(header: &str, profile: &ColumnProfile, habits: Habits) -> ColumnGuess {
    let hint = hint(header);
    let mut guess = ColumnGuess {
        warnings: warnings(header, profile),
        ..ColumnGuess::default()
    };
    choose(&mut guess, hint, profile, habits);
    missing_words(&mut guess, profile);
    guess
}

/// Numbers that a spreadsheet damaged. Zeros after 15 digits are damage only when most long numbers have them.
const fn damaged_numbers(profile: &ColumnProfile) -> u64 {
    let rounded = profile.rounded_numbers;
    let by_chance = rounded < 2 || rounded * 2 <= profile.long_numbers;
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
    if half(dates.all, hint == Hint::Date)
        && !(dates.compact * 2 > dates.all && matches!(hint, Hint::Identifier | Hint::Quantity))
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
        (false, false) => habits.order,
    };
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
    } else if small > 0 && order.is_none() && dates.two_ways > 0 {
        guess.questions.push(ColumnQuestion::DateOrder);
    }
    let doubtful = dates.compact * 2 > dates.all || dates.like_a_version > 0;
    if doubtful && hint != Hint::Date {
        guess.questions.push(ColumnQuestion::Identifier);
    }
    let serial_time = formats.contains(&DateFormat::Serial) && scale(profile, Mark::Point) > 0;
    guess.reading = if dates.with_time > 0 || serial_time {
        Reading::DateTime { formats }
    } else {
        Reading::Date { formats }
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
    let scale = scale(profile, mark);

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
        };
        return;
    }
    if numbers.most_digits > 18 {
        return;
    }
    guess.reading = Reading::Integer { mark };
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
    // Somebody who groups thousands does not write 1500 in the same column.
    if numbers.long_without_groups > 0 {
        return decimal;
    }
    // Nobody writes money with three decimals.
    if !numbers.currencies.is_empty() {
        return decimal.other();
    }
    if let Some(mark) = habits.mark {
        return mark;
    }
    guess.questions.push(ColumnQuestion::DecimalMark);
    decimal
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
fn scale(profile: &ColumnProfile, mark: Mark) -> usize {
    let numbers = &profile.numbers;
    let text = match mark {
        Mark::Point => numbers.point_scale,
        Mark::Comma => numbers.comma_scale,
    };
    text.max(numbers.stored_scale)
}

/// Decimals that the percent sign adds.
fn percent_scale(profile: &ColumnProfile) -> usize {
    if profile.numbers.percent > 0 { 2 } else { 0 }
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
        if far && count > 1 && others.len() > 2 {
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
    use ds_recipe::reading::number::Mark;
    use ds_recipe::reading::{Reading, Stored};

    fn profile(values: &[&str]) -> ColumnProfile {
        let mut profile = ColumnProfile::default();
        for value in values {
            profile.add(value, Stored::Text);
        }
        profile
    }

    fn guess(header: &str, values: &[&str]) -> ColumnGuess {
        guess_columns(&[(header, &profile(values))]).remove(0)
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
        let guess = guess_columns(&[("Importe", &profile)]).remove(0);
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
            Reading::Integer { mark: Mark::Point }
        );
        assert_eq!(
            sure("Importe", &["$1,200.50", "($3.10)", ""]),
            Reading::Decimal {
                mark: Mark::Point,
                scale: 2
            }
        );
        assert_eq!(
            sure("Importe", &["1.200,50", "3,1", "-"]),
            Reading::Decimal {
                mark: Mark::Comma,
                scale: 2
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
            guess_columns(&[("Peso", &profile)]).remove(0)
        };
        let sure = mixed("1.234,50");
        assert_eq!(sure.questions, []);
        assert_eq!(
            sure.reading,
            Reading::Decimal {
                mark: Mark::Comma,
                scale: 3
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
        assert_eq!(
            sure("Weight", &["1.234", "1500"]),
            Reading::Decimal {
                mark: Mark::Point,
                scale: 3
            }
        );
        let (price, units) = (profile(&["1.234,50"]), profile(&["1.234", "12.000"]));
        let guesses = guess_columns(&[("Precio", &price), ("Piezas", &units)]);
        assert_eq!(
            (&guesses[1].reading, guesses[1].questions.len()),
            (&Reading::Integer { mark: Mark::Comma }, 0)
        );
    }

    #[test]
    fn dates_with_two_readings_are_a_question() {
        let day = |format| Reading::Date {
            formats: vec![format],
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
    fn words_for_missing_values_can_be_real() {
        let country = guess("Country code", &["NA", "BW", "ZA"]);
        assert_eq!(
            country.questions,
            [ColumnQuestion::MissingWord("NA".to_owned())]
        );
        let staff = guess("Staff", &["NA", "5", "8"]);
        assert_eq!(
            (staff.reading, staff.questions.len()),
            (Reading::Integer { mark: Mark::Point }, 0)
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
                scale: 2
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
                scale: 2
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
                formats: vec![DateFormat::Serial]
            }
        );
        let mixed = guess("Fecha", &["45321", "13/02/2024"]);
        assert_eq!(
            mixed.questions,
            [ColumnQuestion::MixedFormats { two_ways: false }]
        );
        assert_eq!(
            sure("Cajas", &["45321", "45322", "45322"]),
            Reading::Integer { mark: Mark::Point }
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
