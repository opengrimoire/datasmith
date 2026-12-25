//! The best way to read a column as each type, for a person who wants another type than the proposed one.

use crate::guess::{percent_scale, scale, short_years_of, unit};
use crate::names::when;
use crate::{ColumnGuess, ColumnSummary};
use ds_recipe::reading::date::DateFormat;
use ds_recipe::reading::number::Mark;
use ds_recipe::reading::{Reading, YesNo};

/// The most decimals of an exact number.
const MOST_SCALE: usize = 18;
/// Decimals of a column that has none yet.
const USUAL_SCALE: usize = 2;

/// One reading for each type, always in the same order. The guess is one of them when it has the type.
#[must_use]
pub fn readings(
    header: &str,
    summary: &ColumnSummary,
    guess: &ColumnGuess,
    this_year: u16,
) -> Vec<Reading> {
    let mark = mark(summary, &guess.reading);
    let scale = match guess.reading {
        Reading::Decimal { scale, .. } => scale,
        _ => {
            let shown = scale(&summary.numbers, mark) + percent_scale(&summary.numbers);
            let scale = if shown == 0 { USUAL_SCALE } else { shown };
            u8::try_from(scale.min(MOST_SCALE)).unwrap_or(0)
        }
    };
    let unit = unit(&summary.numbers);
    let (formats, short_years) = match &guess.reading {
        Reading::Date {
            formats,
            short_years,
        }
        | Reading::DateTime {
            formats,
            short_years,
        } => (formats.clone(), *short_years),
        _ => (
            formats(summary),
            short_years_of(&summary.dates, when(header), this_year).0,
        ),
    };
    let values = match &guess.reading {
        Reading::Boolean { values } => values.clone(),
        _ => two_words(summary),
    };
    vec![
        Reading::Text,
        Reading::Integer { mark, unit },
        Reading::Decimal { mark, scale, unit },
        Reading::Date {
            formats: formats.clone(),
            short_years,
        },
        Reading::DateTime {
            formats,
            short_years,
        },
        Reading::Time,
        Reading::Boolean { values },
    ]
}

/// The decimal mark that most values show. `1.234` alone is more often one thousand and something.
fn mark(summary: &ColumnSummary, guess: &Reading) -> Mark {
    if let Reading::Integer { mark, .. } | Reading::Decimal { mark, .. } = guess {
        return *mark;
    }
    let numbers = &summary.numbers;
    let comma = (numbers.only_comma, numbers.with_point_like_group);
    let point = (numbers.only_point, numbers.with_comma_like_group);
    if comma > point {
        Mark::Comma
    } else {
        Mark::Point
    }
}

/// The ways to write a date that the values show, or the usual ones when there is no date.
fn formats(summary: &ColumnSummary) -> Vec<DateFormat> {
    let dates = &summary.dates;
    let order = if dates.only_month_first > dates.only_day_first {
        DateFormat::MonthFirst
    } else {
        DateFormat::DayFirst
    };
    if dates.all == 0 {
        return if summary.numbers.all > 0 {
            vec![DateFormat::Serial]
        } else {
            vec![DateFormat::YearFirst, order, DateFormat::Named]
        };
    }
    let two_numbers =
        dates.only_day_first + dates.only_month_first + dates.two_ways + dates.same_both_ways;
    [
        (dates.year_first, DateFormat::YearFirst),
        (dates.named, DateFormat::Named),
        (two_numbers, order),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(_, format)| format)
    .collect()
}

/// The words of a column that only has two. The common words for yes and no need no decision.
fn two_words(summary: &ColumnSummary) -> Option<YesNo> {
    match (&summary.common[..], summary.different) {
        ([(yes, _), (no, _)], Some(2)) => Some(YesNo {
            yes: yes.clone(),
            no: Some(no.clone()),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::readings;
    use crate::{ColumnProfile, ColumnSummary, guess_columns};
    use ds_recipe::reading::date::DateFormat;
    use ds_recipe::reading::number::{Mark, Unit};
    use ds_recipe::reading::{Reading, Stored};

    fn all(header: &str, values: &[&str]) -> (Reading, Vec<Reading>) {
        let mut profile = ColumnProfile::default();
        values
            .iter()
            .for_each(|value| profile.add(value, Stored::Text));
        let guess = guess_columns(&[(header, &profile)], 2026).remove(0);
        let found = readings(header, &ColumnSummary::of(&profile), &guess, 2026);
        (guess.reading, found)
    }

    #[test]
    fn the_guess_is_one_of_the_readings_and_the_others_follow_the_values() {
        let (guess, found) = all("Total", &["1.250,50", "980,00", "12,75"]);
        assert!(found.contains(&guess));
        assert!(found.contains(&Reading::Decimal {
            mark: Mark::Comma,
            scale: 2,
            unit: None
        }));

        // Most values say the unit, so the numbers keep it. The others do not fit.
        for (values, unit) in [(["$5", "$7", "€3"], "$"), (["15%", "16%", "0.2"], "%")] {
            let (guess, found) = all("Dato", &values);
            assert_eq!(guess, Reading::Text);
            let unit = Unit::of(unit);
            let has_unit = |reading: &&Reading| matches!(reading, Reading::Decimal { unit: found, .. } if *found == unit);
            assert_eq!(found.iter().filter(has_unit).count(), 1);
        }

        // Dates of three places, which stay text until a person decides.
        let (_, found) = all("Nota", &["31/01/2026", "ayer", "15/02/2026", "luego", "x"]);
        assert!(found.contains(&Reading::Date {
            formats: vec![DateFormat::DayFirst],
            short_years: None
        }));

        let (_, found) = all("Estado", &["Activo", "Baja", "Activo", "Activo", "Baja"]);
        let Some(Reading::Boolean {
            values: Some(words),
        }) = found.last()
        else {
            panic!("no words");
        };
        assert_eq!(
            (words.yes.as_str(), words.no.as_deref()),
            ("Activo", Some("Baja"))
        );
    }
}
