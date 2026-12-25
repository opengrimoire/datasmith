//! Dates and times as people write them.

use crate::words::plain;
use serde::{Deserialize, Serialize};

/// The order of the parts of a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DateFormat {
    /// `2026-03-01`, `2026/3/1` and `20260301`.
    YearFirst,
    /// `01/03/2026` for the first of March.
    DayFirst,
    /// `03/01/2026` for the first of March.
    MonthFirst,
    /// `1 mar 2026` and `March 1, 2026`.
    Named,
    /// `45321`, the number of the day in a spreadsheet.
    Serial,
}

/// The hundred years, or less, from which a year with two digits comes: `56` is 1956 when they are 1937 to 2029.
///
/// A year outside them does not fit, so a person sees it. Nobody can know the century from the two digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortYears {
    /// The first year.
    pub first: u16,
    /// The last year.
    pub last: u16,
}

impl ShortYears {
    /// True when each pair of digits is at most one year.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.first >= 1000
            && self.last <= 9999
            && self.first <= self.last
            && self.last - self.first < 100
    }

    /// The year of two digits.
    #[must_use]
    pub fn year(self, digits: u32) -> Option<u32> {
        let (first, last) = (u32::from(self.first), u32::from(self.last));
        let year = first + (digits + 100 - first % 100) % 100;
        (digits < 100 && year <= last).then_some(year)
    }
}

/// How the parts are written, before anybody decides which one is the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    /// The year comes first.
    YearFirst,
    /// Two small numbers and then the year.
    Numbers,
    /// The month is a word.
    Named,
}

/// A text that looks like a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// How it is written.
    pub shape: Shape,
    /// For `Numbers`, the first two numbers. For the others, the day and the month.
    pub parts: (u32, u32),
    /// The year as it is written, with two or four digits.
    pub year: u32,
    /// True when the year only had two digits.
    pub short_year: bool,
    /// The time of the day, when it is there.
    pub time: Option<Time>,
}

/// A time of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    hour: u32,
    minute: u32,
    second: u32,
    /// Millionths of a second.
    fraction: u32,
}

impl Time {
    /// The canonical text, such as `08:30:00`.
    #[must_use]
    pub fn text(&self) -> String {
        let text = format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second);
        if self.fraction == 0 {
            return text;
        }
        format!(
            "{text}.{}",
            format!("{:06}", self.fraction).trim_end_matches('0')
        )
    }
}

const MONTHS: [[&str; 5]; 12] = [
    ["enero", "ene", "january", "jan", ""],
    ["febrero", "feb", "february", "feb", ""],
    ["marzo", "mar", "march", "mar", ""],
    ["abril", "abr", "april", "apr", ""],
    ["mayo", "may", "may", "may", ""],
    ["junio", "jun", "june", "jun", ""],
    ["julio", "jul", "july", "jul", ""],
    ["agosto", "ago", "august", "aug", ""],
    ["septiembre", "sep", "september", "sept", "setiembre"],
    ["octubre", "oct", "october", "oct", ""],
    ["noviembre", "nov", "november", "nov", ""],
    ["diciembre", "dic", "december", "dec", ""],
];

/// The number of a month, from its name in Spanish or English.
#[must_use]
pub fn month_number(word: &str) -> Option<u32> {
    let word = plain(word.trim_end_matches('.'));
    let place = MONTHS
        .iter()
        .position(|names| !word.is_empty() && names.contains(&word.as_str()))?;
    u32::try_from(place + 1).ok()
}

const WEEKDAYS: [&str; 28] = [
    "lunes",
    "martes",
    "miercoles",
    "jueves",
    "viernes",
    "sabado",
    "domingo",
    "lun",
    "mie",
    "jue",
    "vie",
    "sab",
    "dom",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "wed",
    "thu",
    "fri",
    "sat",
    "sun",
    "mart",
];

/// Reads the parts of a date. `None` when the text is not a date, or when it has a time zone.
#[must_use]
pub fn written(text: &str) -> Option<Written> {
    let text = text.trim();
    if text.len() < 6 || text.len() > 48 || !text.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (day, time) = split_time(text);
    let time = match time {
        Some(time) => Some(self::time(time)?),
        None => None,
    };
    let mut written = date_parts(day)?;
    written.time = time;
    Some(written)
}

/// Splits `2026-03-01T08:30` and `01/03/2026 8:30 p. m.`.
fn split_time(text: &str) -> (&str, Option<&str>) {
    let Some(colon) = text.find(':') else {
        return (text, None);
    };
    let before = text.get(..colon).unwrap_or_default();
    let Some(place) = before.rfind(['T', ' ', '\u{a0}']) else {
        return (text, None);
    };
    let length = before
        .get(place..)
        .and_then(|rest| rest.chars().next())
        .map_or(1, char::len_utf8);
    let day = before
        .get(..place)
        .unwrap_or_default()
        .trim_end_matches([',', ' ']);
    (day, text.get(place + length..))
}

fn date_parts(text: &str) -> Option<Written> {
    let build = |shape, parts, year: &str| {
        let short_year = year.len() == 2;
        let year: u32 = year.parse().ok()?;
        (short_year || (1000..=9999).contains(&year)).then_some(Written {
            shape,
            parts,
            year,
            short_year,
            time: None,
        })
    };
    if text.bytes().any(|byte| byte.is_ascii_alphabetic()) {
        return named_parts(text)
            .and_then(|(day, month, year)| build(Shape::Named, (day, month), &year));
    }
    let separator = text.chars().find(|letter| !letter.is_ascii_digit());
    let Some(separator) = separator else {
        // `20260301`. Other numbers with eight digits are identifiers.
        let (year, rest) = (text.len() == 8)
            .then(|| text.split_at_checked(4))
            .flatten()?;
        let (month, day) = rest.split_at_checked(2)?;
        let year_number: u32 = year.parse().ok()?;
        let (day, month) = (day.parse().ok()?, month.parse().ok()?);
        let good = (1900..=2100).contains(&year_number) && is_day(year_number, month, day);
        return good
            .then(|| build(Shape::YearFirst, (day, month), year))
            .flatten();
    };
    if !matches!(separator, '/' | '-' | '.') {
        return None;
    }
    let mut parts = text.split(separator);
    let (first, second, third) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if parts.next().is_some()
        || !digits(first)
        || !digits(second)
        || !digits(third)
        || second.len() > 2
    {
        return None;
    }
    let (one, two): (u32, u32) = (first.parse().ok()?, second.parse().ok()?);
    if first.len() == 4 && third.len() <= 2 {
        let day = third.parse().ok()?;
        let found = build(Shape::YearFirst, (day, two), first)?;
        return is_day(found.year, two, day).then_some(found);
    }
    if first.len() > 2 || !matches!(third.len(), 2 | 4) {
        return None;
    }
    let found = build(Shape::Numbers, (one, two), third)?;
    (is_day(found.year, two, one) || is_day(found.year, one, two)).then_some(found)
}

/// The day, the month and the year of `1 de marzo de 2026`, `Mar 1, 2026`, `01-mar-26` and `lunes 1 marzo 2026`.
fn named_parts(text: &str) -> Option<(u32, u32, String)> {
    let mut month = None;
    let mut numbers = Vec::new();
    for word in text
        .split([' ', '-', '/', '.', ',', '\u{a0}'])
        .filter(|word| !word.is_empty())
    {
        if word.bytes().all(|byte| byte.is_ascii_digit()) {
            numbers.push(word);
        } else if let Some(number) = month_number(word) {
            if month.replace(number).is_some() {
                return None;
            }
        } else {
            let small = plain(word);
            let number = small
                .strip_suffix("st")
                .or_else(|| small.strip_suffix("nd"));
            let number = number
                .or_else(|| small.strip_suffix("rd"))
                .or_else(|| small.strip_suffix("th"));
            if let Some(length) = number
                .filter(|part| part.parse::<u32>().is_ok())
                .map(str::len)
            {
                numbers.push(word.get(..length)?);
            } else if !matches!(small.as_str(), "de" | "del" | "of")
                && !WEEKDAYS.contains(&small.as_str())
            {
                return None;
            }
        }
    }
    let [first, second] = numbers.as_slice() else {
        return None;
    };
    let (day, year) = if first.len() == 4 {
        (second, first)
    } else {
        (first, second)
    };
    if day.len() > 2 || !matches!(year.len(), 2 | 4) {
        return None;
    }
    let (day, month) = (day.parse().ok()?, month?);
    is_day(2000, month, day).then(|| (day, month, (*year).to_owned()))
}

/// True for a day that exists.
#[must_use]
pub const fn is_day(year: u32, month: u32, day: u32) -> bool {
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    day >= 1 && day <= last
}

/// Reads a time of the day: `8:30`, `08:30:15.250`, `8:30 PM` and `8:30 p. m.`.
#[must_use]
pub fn time(text: &str) -> Option<Time> {
    if !text.contains(':') {
        return None;
    }
    let text = text.trim();
    let end = text
        .find(|letter: char| letter.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (clock, half) = text.split_at_checked(end)?;
    // `8:30 am - 9:30 am` is two times, and one of them would be lost.
    let is_mark =
        |letter: char| letter.is_ascii_alphabetic() || letter == '.' || letter.is_whitespace();
    if !half.chars().all(is_mark) {
        return None;
    }
    let half: String = half
        .chars()
        .filter(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_lowercase();
    let clock = clock.trim();
    let mut parts = clock.split(':');
    let number = |part: Option<&str>| {
        part.filter(|part| {
            matches!(part.len(), 1 | 2) && part.bytes().all(|byte| byte.is_ascii_digit())
        })
        .and_then(|part| part.parse::<u32>().ok())
    };
    let (hour, minute) = (number(parts.next())?, number(parts.next())?);
    let (second, fraction) = match parts.next() {
        None => (0, 0),
        Some(rest) => match rest.split_once(['.', ',']) {
            None => (number(Some(rest))?, 0),
            Some((second, digits)) => {
                // A database keeps six digits, and the others would be lost.
                if digits.is_empty()
                    || digits.len() > 9
                    || !digits.bytes().all(|byte| byte.is_ascii_digit())
                    || digits.bytes().skip(6).any(|byte| byte != b'0')
                {
                    return None;
                }
                (
                    number(Some(second))?,
                    format!("{digits:0<6}").get(..6)?.parse().ok()?,
                )
            }
        },
    };
    if parts.next().is_some() || minute > 59 || second > 59 {
        return None;
    }
    let hour = match half.as_str() {
        "" if hour < 24 => hour,
        "am" if (1..=12).contains(&hour) => hour % 12,
        "pm" if (1..=12).contains(&hour) => hour % 12 + 12,
        _ => return None,
    };
    Some(Time {
        hour,
        minute,
        second,
        fraction,
    })
}

impl Written {
    /// The canonical day, such as `2026-03-01`. `None` when the text has another format, the day does not exist, or
    /// nobody said from which years two digits come.
    #[must_use]
    pub fn day(&self, format: DateFormat, short_years: Option<ShortYears>) -> Option<String> {
        let (day, month) = match (self.shape, format) {
            (Shape::YearFirst, DateFormat::YearFirst)
            | (Shape::Named, DateFormat::Named)
            | (Shape::Numbers, DateFormat::DayFirst) => self.parts,
            (Shape::Numbers, DateFormat::MonthFirst) => (self.parts.1, self.parts.0),
            _ => return None,
        };
        let year = if self.short_year {
            short_years?.year(self.year)?
        } else {
            self.year
        };
        is_day(year, month, day).then(|| format!("{year:04}-{month:02}-{day:02}"))
    }
}

/// Reads the number that a spreadsheet uses for a day, such as `45321` or `45321.5`. Day 1 is the first of January
/// of 1900.
fn serial(text: &str) -> Option<(String, Time)> {
    // Before March of 1900 the numbers of spreadsheets have an error of one day.
    const FIRST: u32 = 61;
    const LAST: u32 = 2_958_465;
    let (days, part) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(days) || !digits(part) || days.len() > 7 {
        return None;
    }
    let days: u32 = days
        .parse()
        .ok()
        .filter(|days| (FIRST..=LAST).contains(days))?;
    // Nine digits are finer than a second, and stay exact as a whole number.
    let part: String = part.chars().chain(std::iter::repeat('0')).take(9).collect();
    let seconds = (part.parse::<u64>().ok()? * 86_400 + 500_000_000) / 1_000_000_000;
    let seconds = u32::try_from(seconds)
        .ok()
        .filter(|&seconds| seconds < 86_400)?;
    let time = Time {
        hour: seconds / 3600,
        minute: seconds / 60 % 60,
        second: seconds % 60,
        fraction: 0,
    };
    // Days since the first of March of the year 0, so that the day that is only there sometimes is the last one.
    let day = days + 693_899;
    let era = day / 146_097;
    let of_era = day % 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + u32::from(month <= 2);
    Some((
        format!(
            "{year:04}-{month:02}-{:02}",
            of_year - (153 * shifted + 2) / 5 + 1
        ),
        time,
    ))
}

/// True for a number that is a day of a spreadsheet between 1954 and 2064. Other numbers are too unlikely.
#[must_use]
pub fn is_serial(text: &str) -> bool {
    let days = text.split_once('.').map_or(text, |(days, _)| days);
    days.parse::<u32>()
        .is_ok_and(|days| (20_000..60_000).contains(&days))
        && serial(text).is_some()
}

/// Reads a date with the first format that fits it.
#[must_use]
pub fn convert(
    text: &str,
    formats: &[DateFormat],
    short_years: Option<ShortYears>,
    with_time: bool,
) -> Option<String> {
    let known = written(text).and_then(|written| {
        let day = formats
            .iter()
            .find_map(|&format| written.day(format, short_years))?;
        Some((day, written.time))
    });
    let (day, time) = known.or_else(|| {
        let (day, time) = formats
            .contains(&DateFormat::Serial)
            .then(|| serial(text))
            .flatten()?;
        Some((day, Some(time)))
    })?;
    match (with_time, time) {
        (true, time) => Some(format!(
            "{day}T{}",
            time.map_or_else(|| "00:00:00".to_owned(), |time| time.text())
        )),
        (false, None) => Some(day),
        // A time that would be lost is not a date.
        (false, Some(time)) => (time.text() == "00:00:00").then_some(day),
    }
}

/// Writes a canonical day, or a day with a time, as a column with these formats reads it. `None` when it is not one.
#[must_use]
pub fn write(value: &str, formats: &[DateFormat]) -> Option<String> {
    let (day, time) = match value.split_once('T') {
        Some((day, time)) => (day, Some(time)),
        None => (value, None),
    };
    let mut parts = day.split('-').map(str::parse::<u32>);
    let mut part = || parts.next()?.ok();
    let (year, month, date) = (part()?, part()?, part()?);
    let is_written = |format: &&DateFormat| **format != DateFormat::Serial;
    let text = match formats.iter().find(is_written).or(formats.first())? {
        DateFormat::YearFirst => day.to_owned(),
        DateFormat::DayFirst => format!("{date:02}/{month:02}/{year:04}"),
        DateFormat::MonthFirst => format!("{month:02}/{date:02}/{year:04}"),
        DateFormat::Named => {
            let names = MONTHS.get(usize::try_from(month.checked_sub(1)?).ok()?)?;
            format!("{date} {} {year:04}", names[1])
        }
        DateFormat::Serial => return write_serial(year, month, date, time),
    };
    Some(match time {
        Some(time) => format!("{text} {time}"),
        None => text,
    })
}

/// The number of a spreadsheet for a day. It is the other direction of [`serial`].
fn write_serial(year: u32, month: u32, day: u32, time: Option<&str>) -> Option<String> {
    let year = year - u32::from(month <= 2);
    let (era, year) = (year / 400, year % 400);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * shifted + 2) / 5 + day - 1;
    let of_era = year * 365 + year / 4 - year / 100 + of_year;
    let days = (era * 146_097 + of_era).checked_sub(693_899)?;
    let Some(time) = time else {
        return Some(days.to_string());
    };
    let time = self::time(time)?;
    let seconds = u64::from(time.hour * 3600 + time.minute * 60 + time.second);
    let part = (seconds * 1_000_000_000 + 43_200) / 86_400;
    Some(format!("{days}.{part:09}"))
}

#[cfg(test)]
mod tests {
    use super::{DateFormat, ShortYears, convert, time, written};

    const YEARS: Option<ShortYears> = Some(ShortYears {
        first: 1950,
        last: 2046,
    });

    #[test]
    fn two_digits_are_a_year_of_the_column() {
        let births = ShortYears {
            first: 1933,
            last: 2029,
        };
        let read = |text: &str, years| convert(text, &[DateFormat::DayFirst], years, false);
        for (text, right) in [
            ("27/04/33", Some("1933-04-27")),
            ("08/01/56", Some("1956-01-08")),
            ("31/12/99", Some("1999-12-31")),
            ("29/02/00", Some("2000-02-29")),
            ("01/01/29", Some("2029-01-01")),
            ("01/01/30", None),
            ("01/01/1930", Some("1930-01-01")),
        ] {
            assert_eq!(read(text, Some(births)).as_deref(), right, "{text}");
        }
        assert_eq!(read("08/01/56", None), None);
        assert!(births.is_valid());
        for (first, last) in [(1933, 2033), (2000, 1999), (0, 50)] {
            assert!(!ShortYears { first, last }.is_valid());
        }
    }

    #[test]
    fn dates_have_one_text() {
        let read = |text: &str, format| convert(text, &[format], YEARS, false);
        for (text, format) in [
            ("2026-03-01", DateFormat::YearFirst),
            ("2026/3/1", DateFormat::YearFirst),
            ("20260301", DateFormat::YearFirst),
            ("01/03/2026", DateFormat::DayFirst),
            ("1.3.26", DateFormat::DayFirst),
            ("03-01-2026", DateFormat::MonthFirst),
            ("1 de marzo de 2026", DateFormat::Named),
            ("01-mar-26", DateFormat::Named),
            ("March 1st, 2026", DateFormat::Named),
            ("domingo, 1 de Marzo de 2026", DateFormat::Named),
        ] {
            assert_eq!(read(text, format).as_deref(), Some("2026-03-01"), "{text}");
        }
    }

    #[test]
    fn numbers_of_a_spreadsheet_can_be_dates() {
        let read = |text: &str, with_time| convert(text, &[DateFormat::Serial], None, with_time);
        assert_eq!(read("45351", false).as_deref(), Some("2024-02-29"));
        assert_eq!(read("45352", false).as_deref(), Some("2024-03-01"));
        assert_eq!(read("36526", false).as_deref(), Some("2000-01-01"));
        assert_eq!(
            read("45351.75", true).as_deref(),
            Some("2024-02-29T18:00:00")
        );
        assert_eq!(read("45351.75", false), None);
        assert_eq!(read("7", false), None);
    }

    #[test]
    fn days_that_do_not_exist_are_not_dates() {
        for text in [
            "31/02/2026",
            "2026-13-01",
            "0000-00-00",
            "99999999",
            "1-2",
            "10.5.3",
            "12/2026",
            "ene 2026",
        ] {
            assert_eq!(written(text), None, "{text}");
        }
        assert_eq!(
            convert("13/01/2026", &[DateFormat::MonthFirst], None, false),
            None
        );
    }

    #[test]
    fn times_have_one_text() {
        let read = |text: &str| time(text).map(|time| time.text());
        assert_eq!(read("8:05").as_deref(), Some("08:05:00"));
        assert_eq!(read("12:30 a. m.").as_deref(), Some("00:30:00"));
        assert_eq!(read("1:30:15.25 PM").as_deref(), Some("13:30:15.25"));
        assert_eq!((read("24:00"), read("8"), read("8:60")), (None, None, None));
        for lost in [
            "8:30 am - 9:30 am",
            "8:30 a 9:30",
            "8:30 - 9:30",
            "8:30:15.1234567",
        ] {
            assert_eq!(read(lost), None, "{lost}");
        }
        assert_eq!(read("8:30:15.120000000").as_deref(), Some("08:30:15.12"));
        let moment = |text: &str| {
            convert(
                text,
                &[DateFormat::DayFirst, DateFormat::YearFirst],
                None,
                true,
            )
        };
        assert_eq!(
            moment("01/03/2026 8:30 p. m.").as_deref(),
            Some("2026-03-01T20:30:00")
        );
        assert_eq!(
            moment("2026-03-01T08:30:00").as_deref(),
            Some("2026-03-01T08:30:00")
        );
        assert_eq!(moment("2026-03-01T08:30:00+01:00"), None);
        assert_eq!(moment("01/03/2026 8:30 am - 9:30 am"), None);
        assert_eq!(
            convert("2026-03-01 08:30", &[DateFormat::YearFirst], None, false),
            None
        );
    }
}
