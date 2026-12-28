//! Values that stay useful with less detail, and values that move with a secret of their person.

use crate::key::{Key, Purpose};
use crate::number::Exact;
use ds_recipe::copies::Period;
use jiff::ToSpan;
use jiff::civil::Date;

/// The fewest days that the dates of a person move. With less, most dates would stay in their month.
const LEAST_DAYS: u64 = 30;
/// The most days.
const MOST_DAYS: u64 = 730;
/// The parts of one in a factor.
const PARTS: i128 = 1_000_000;
/// The least change of an amount: 7%.
const LEAST_CHANGE: u64 = 70_000;
/// The most: 30%.
const MOST_CHANGE: u64 = 300_000;

/// The secrets of one person: their dates move together, and their amounts change together, in all tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    days: i64,
    factor: Exact,
}

impl Shift {
    /// The secrets of a person. `person` is their space and their normal identifier.
    #[must_use]
    pub fn of(key: &Key, person: &[&str]) -> Self {
        let days = key.short(Purpose::Days, person);
        let factor = key.short(Purpose::Factor, person);
        // The first bit says the direction, and the others how far.
        let far = |number: u64, least: u64, most: u64| {
            let far = i64::try_from(least + (number >> 1) % (most - least + 1)).unwrap_or(0);
            if number & 1 == 0 { far } else { -far }
        };
        Self {
            days: far(days, LEAST_DAYS, MOST_DAYS),
            factor: Exact {
                units: PARTS + i128::from(far(factor, LEAST_CHANGE, MOST_CHANGE)),
                scale: 6,
            },
        }
    }

    /// The date or the moment, moved by the days of the person. The time of the day stays.
    #[must_use]
    pub fn date(self, text: &str) -> Option<String> {
        let (date, time) = parts(text)?;
        let moved = date.checked_add(self.days.days()).ok()?;
        (1..=9999)
            .contains(&moved.year())
            .then(|| format!("{moved}{time}"))
    }

    /// The amount, changed by the factor of the person, with the decimals of its column.
    #[must_use]
    pub fn amount(self, amount: Exact, scale: u32) -> Option<Exact> {
        amount.times(self.factor)?.rounded(scale)
    }
}

/// The date of a text, and the rest of it, which is empty or a time.
fn parts(text: &str) -> Option<(Date, &str)> {
    let (date, time) = text.split_at_checked(10)?;
    let is_right = time.is_empty() || time.starts_with(['T', ' ']);
    is_right.then_some((date.parse().ok()?, time))
}

/// The first day of the period of a date. A moment becomes midnight of that day, so its type stays.
#[must_use]
pub fn period(text: &str, to: Period) -> Option<String> {
    let (date, time) = parts(text)?;
    let years = |count: i16| (date.year() - date.year().rem_euclid(count), 1);
    let (year, month) = match to {
        Period::Month => (date.year(), date.month()),
        Period::Quarter => (date.year(), (date.month() - 1) / 3 * 3 + 1),
        Period::Year => years(1),
        Period::FiveYears => years(5),
        Period::TenYears => years(10),
    };
    let start = Date::new(year.max(1), month, 1).ok()?;
    let mark = time.get(..1).unwrap_or_default();
    let midnight = if mark.is_empty() { "" } else { "00:00:00" };
    Some(format!("{start}{mark}{midnight}"))
}

/// The start of the group of a number. Numbers over or under a limit become the limit first.
#[must_use]
pub fn range(
    text: &str,
    size: Exact,
    least: Option<Exact>,
    most: Option<Exact>,
    scale: u32,
) -> Option<String> {
    let mut number = Exact::read(text)?;
    if let Some(least) = least.filter(|&least| number.is_less(least)) {
        number = least;
    }
    if let Some(most) = most.filter(|most| most.is_less(number)) {
        number = most;
    }
    let start = number.start_of_group(size)?;
    // A group that starts between two numbers of the column cannot be written in it.
    let written = start.rounded(scale)?;
    written.is(start).then(|| written.text())
}

/// The first characters of a code, such as `44` of the postal code `44100`.
#[must_use]
pub fn start(text: &str, letters: u32) -> String {
    let letters = usize::try_from(letters).unwrap_or(usize::MAX);
    text.trim().chars().take(letters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn shift(person: &str) -> Shift {
        Shift::of(&Key::new(&[3; 32]).unwrap(), &["email", person])
    }

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    #[test]
    fn the_dates_of_a_person_move_together() {
        let ana = shift("ana");
        let (one, two) = (
            ana.date("2026-01-10").unwrap(),
            ana.date("2026-03-01").unwrap(),
        );
        assert_eq!((date(&two) - date(&one)).get_days(), 50);
        assert_ne!(one, "2026-01-10");
        let moment = ana.date("2026-01-10T08:30:00").unwrap();
        assert_eq!(moment, format!("{one}T08:30:00"));
    }

    #[test]
    fn each_person_has_another_offset_and_factor() {
        let shifts: Vec<Shift> = (0..400).map(|number| shift(&number.to_string())).collect();
        let days: BTreeSet<i64> = shifts.iter().map(|shift| shift.days).collect();
        assert!(days.len() > 250, "{}", days.len());
        assert!(days.iter().all(|days| (30..=730).contains(&days.abs())));
        assert!(days.iter().any(|&days| days < 0) && days.iter().any(|&days| days > 0));
        for shift in shifts {
            let factor = shift.factor.units;
            assert!(
                (700_000..=930_000).contains(&factor) || (1_070_000..=1_300_000).contains(&factor)
            );
        }
    }

    #[test]
    fn an_amount_keeps_the_decimals_of_its_column() {
        let ana = shift("ana");
        let amount = ana.amount(Exact::read("1999.99").unwrap(), 2).unwrap();
        assert!(amount.scale == 2 && amount.text() != "1999.99");
        assert_eq!(
            ana.amount(Exact::read("0").unwrap(), 0).unwrap().text(),
            "0"
        );
    }

    #[test]
    fn a_period_is_its_first_day_and_the_type_stays() {
        for (text, to, expected) in [
            ("2026-08-19", Period::Month, "2026-08-01"),
            ("2026-08-19", Period::Quarter, "2026-07-01"),
            ("1987-08-19", Period::Year, "1987-01-01"),
            ("1987-08-19", Period::FiveYears, "1985-01-01"),
            ("1987-08-19", Period::TenYears, "1980-01-01"),
            ("2026-08-19T10:20:30", Period::Month, "2026-08-01T00:00:00"),
        ] {
            assert_eq!(period(text, to).as_deref(), Some(expected));
        }
        assert_eq!(period("yesterday", Period::Month), None);
    }

    #[test]
    fn a_number_becomes_the_start_of_its_group() {
        let exact = |text| Exact::read(text).unwrap();
        let group = |text, scale| {
            range(
                text,
                exact("5"),
                Some(exact("18")),
                Some(exact("80")),
                scale,
            )
        };
        assert_eq!(group("37", 0).as_deref(), Some("35"));
        assert_eq!(group("93", 0).as_deref(), Some("80"));
        assert_eq!(group("3", 0).as_deref(), Some("15"));
        assert_eq!(range("3", exact("2.5"), None, None, 0), None);
        assert_eq!(
            range("3", exact("2.5"), None, None, 1).as_deref(),
            Some("2.5")
        );
    }

    #[test]
    fn the_start_of_a_code_counts_letters_and_not_bytes() {
        assert_eq!(start("44100", 2), "44");
        assert_eq!(start("ñandú", 1), "ñ");
        assert_eq!(start("4", 3), "4");
    }
}
