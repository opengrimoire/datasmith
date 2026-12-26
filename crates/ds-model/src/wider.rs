//! Types that read more values than the one of a column, for a file that another program wrote.

use crate::guess::short_years_of;
use crate::names::when;
use crate::profile::Dates;
use ds_recipe::reading::number::{Mark, Unit};
use ds_recipe::reading::{date, number};
use ds_recipe::recipe::TypeChoice;
use std::collections::BTreeSet;

/// What the values that do not fit a type have. It has no value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    dates: Dates,
    units: BTreeSet<Unit>,
}

impl Unread {
    /// Adds a value that does not fit.
    pub fn see(&mut self, text: &str) {
        if let Some(written) = date::written(text)
            && written.short_year
        {
            *self.dates.short_years.entry(written.year).or_default() += 1;
        }
        if let Some(unit) = number::written(text).and_then(|written| written.unit) {
            self.units.insert(unit);
        }
    }
}

/// The types that can also read the values, in groups. The first group changes less, so the next one only matters when
/// no type of it reads all values. When more than one type of a group reads all, the values have two meanings.
///
/// `has_mark` is false when no value of the column ever was a number in a text, so nobody knows its decimal mark yet.
/// A percent sign is never proposed, because it makes the number a hundred times smaller.
#[must_use]
pub fn wider(
    to: &TypeChoice,
    unread: &Unread,
    (header, this_year): (&str, u16),
    has_mark: bool,
) -> Vec<Vec<TypeChoice>> {
    match to {
        TypeChoice::Date { .. } | TypeChoice::DateTime { .. } => {
            wider_dates(to, unread, (header, this_year))
        }
        TypeChoice::Integer { .. } | TypeChoice::Decimal { .. } => {
            vec![wider_numbers(to, unread, has_mark)]
        }
        TypeChoice::Text {} | TypeChoice::Time {} | TypeChoice::Boolean { .. } => Vec::new(),
    }
}

fn wider_dates(
    to: &TypeChoice,
    unread: &Unread,
    (header, this_year): (&str, u16),
) -> Vec<Vec<TypeChoice>> {
    if unread.dates.short_years.is_empty() {
        return vec![to.with_more()];
    }
    let (years, is_sure) = short_years_of(&unread.dates, when(header), this_year);
    let mut with_years = to.clone();
    let (TypeChoice::Date { short_years, .. } | TypeChoice::DateTime { short_years, .. }) =
        &mut with_years
    else {
        return Vec::new();
    };
    // Who knows the century of the column already said it. Other years do not fit on purpose.
    if short_years.is_some() || !is_sure {
        return Vec::new();
    }
    *short_years = years;
    let more = with_years.with_more();
    vec![vec![with_years], more]
}

fn wider_numbers(to: &TypeChoice, unread: &Unread, has_mark: bool) -> Vec<TypeChoice> {
    let mut units = unread.units.iter();
    let found = match (units.next(), units.next()) {
        (None, _) => None,
        (Some(unit), None) if !unit.is_percent() => Some(*unit),
        _ => return Vec::new(),
    };
    let with = |other: bool| {
        let mut wider = to.clone();
        if let TypeChoice::Integer { mark, unit } | TypeChoice::Decimal { mark, unit, .. } =
            &mut wider
        {
            *unit = unit.or(found);
            if other {
                *mark = match mark {
                    Mark::Point => Mark::Comma,
                    Mark::Comma => Mark::Point,
                };
            }
        }
        wider
    };
    let marks: &[bool] = if has_mark { &[false] } else { &[false, true] };
    let types = marks.iter().map(|&other| with(other));
    types.filter(|wider| wider != to).collect()
}

#[cfg(test)]
mod tests {
    use super::{Unread, wider};
    use ds_recipe::reading::date::{DateFormat, ShortYears};
    use ds_recipe::reading::number::{Mark, Unit};
    use ds_recipe::recipe::TypeChoice;

    fn unread(values: &[&str]) -> Unread {
        let mut unread = Unread::default();
        for value in values {
            unread.see(value);
        }
        unread
    }

    fn date(formats: &[DateFormat], short_years: Option<ShortYears>) -> TypeChoice {
        TypeChoice::Date {
            formats: formats.to_vec(),
            short_years,
        }
    }

    fn decimal(mark: Mark, unit: Option<&str>) -> TypeChoice {
        TypeChoice::Decimal {
            mark,
            scale: 2,
            unit: unit.and_then(Unit::of),
        }
    }

    #[test]
    fn short_years_get_the_years_that_the_header_and_the_values_say() {
        let to = date(&[DateFormat::DayFirst], None);
        let found = wider(
            &to,
            &unread(&["03/02/26", "05/03/25"]),
            ("Fecha", 2026),
            true,
        );
        let TypeChoice::Date {
            formats,
            short_years: Some(years),
        } = &found[0][0]
        else {
            panic!("no years: {found:?}")
        };
        assert_eq!(formats[..], [DateFormat::DayFirst]);
        assert!(years.first <= 2025 && years.last >= 2026, "{years:?}");
        // Dates of 40 years ahead can be of the last century.
        let births = unread(&["03/02/66", "05/03/71"]);
        assert!(wider(&to, &births, ("Fecha", 2026), true).is_empty());
        // The years of the column are known, and these are not among them.
        let known = date(&[DateFormat::DayFirst], Some(*years));
        assert!(wider(&known, &births, ("Fecha", 2026), true).is_empty());
    }

    #[test]
    fn a_currency_is_added_and_a_percent_sign_never() {
        let to = decimal(Mark::Point, None);
        let dollars = unread(&["$1,072.84", "12.50"]);
        let with = |mark| decimal(mark, Some("$"));
        assert_eq!(
            wider(&to, &dollars, ("Total", 2026), true),
            [[with(Mark::Point)]]
        );
        let both = [with(Mark::Point), with(Mark::Comma)];
        assert_eq!(wider(&to, &dollars, ("Total", 2026), false), [both]);
        for values in [&["15%"][..], &["$5", "€5"]] {
            let found = wider(&to, &unread(values), ("Total", 2026), false);
            assert_eq!(found, [[]; 1], "{values:?}");
        }
    }

    #[test]
    fn only_a_column_without_numbers_in_texts_gets_another_mark() {
        let to = decimal(Mark::Point, None);
        let values = unread(&["1.072,84"]);
        let found = wider(&to, &values, ("Total", 2026), false);
        assert_eq!(found, [[decimal(Mark::Comma, None)]]);
        let found = wider(&to, &values, ("Total", 2026), true);
        assert_eq!(found, [[]; 1]);
    }
}
