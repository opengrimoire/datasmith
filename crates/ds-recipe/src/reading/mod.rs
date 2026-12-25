//! How a column of text becomes values.

pub mod date;
pub mod number;
pub mod text;

use crate::private::{Private, Value};
use crate::recipe::TypeChoice;
use crate::words::plain;
use date::{DateFormat, ShortYears};
use number::{Mark, Unit};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Debug, Formatter};

/// What the file knew about a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stored {
    /// Text. In a text file, every cell is text.
    #[default]
    Text,
    /// A number of a spreadsheet, written as `1250.5`.
    Number,
    /// A day of a spreadsheet, written as `2026-03-01`.
    Date,
    /// A day with a time, written as `2026-03-01T08:30:00`.
    DateTime,
    /// A time of the day, written as `08:30:00`.
    Time,
    /// Yes or no, written as `true` and `false`.
    Boolean,
    /// An error of a formula, such as `#REF!`.
    Error,
}

impl Stored {
    /// All of them. The place of each one is its number in the working data.
    pub const ALL: [Self; 7] = [
        Self::Text,
        Self::Number,
        Self::Date,
        Self::DateTime,
        Self::Time,
        Self::Boolean,
        Self::Error,
    ];

    /// Its number in the working data.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::Text => 0,
            Self::Number => 1,
            Self::Date => 2,
            Self::DateTime => 3,
            Self::Time => 4,
            Self::Boolean => 5,
            Self::Error => 6,
        }
    }

    /// The kind with a number, or `None` when no kind has it.
    #[must_use]
    pub fn of_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }
}

/// The type of a column, with the decision that its values need.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    /// The text as it is. Every identifier is text, also when it only has digits.
    #[default]
    Text,
    /// A whole number.
    Integer {
        /// The decimal mark. The other one groups thousands.
        mark: Mark,
        /// The currency or the percent sign that the values can have. Without it, a value with one does not fit.
        unit: Option<Unit>,
    },
    /// An exact number with decimals.
    Decimal {
        /// The decimal mark.
        mark: Mark,
        /// The number of decimals.
        scale: u8,
        /// The currency or the percent sign that the values can have. Without it, a value with one does not fit.
        unit: Option<Unit>,
    },
    /// A day.
    Date {
        /// The formats of the column. More than one only after the person accepted it.
        formats: Vec<DateFormat>,
        /// The years that two digits can mean. Without them, a year needs four digits.
        short_years: Option<ShortYears>,
    },
    /// A day with a time, without a time zone.
    DateTime {
        /// The formats of the day.
        formats: Vec<DateFormat>,
        /// The years that two digits can mean. Without them, a year needs four digits.
        short_years: Option<ShortYears>,
    },
    /// A time of the day.
    Time,
    /// Yes or no.
    Boolean {
        /// The texts for yes and for no, or `None` for the common words.
        values: Option<YesNo>,
    },
}

/// The two texts of a column with yes and no.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YesNo {
    /// The text for yes.
    pub yes: String,
    /// The text for no. `None` when an empty cell means no.
    pub no: Option<String>,
}

/// It never says the texts, because they come from the file.
impl Debug for YesNo {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("YesNo")
    }
}

/// Words for yes and no that need no question.
#[must_use]
pub fn common_yes_no(text: &str) -> Option<bool> {
    match plain(text).as_str() {
        "si" | "yes" | "true" | "verdadero" | "cierto" => Some(true),
        "no" | "false" | "falso" => Some(false),
        _ => None,
    }
}

/// A value that does not fit the type of its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoesNotFit;

/// The formats for a value of this kind. A spreadsheet always stores a day in one form.
const fn formats_of(formats: &[DateFormat], stored: Stored) -> &[DateFormat] {
    match stored {
        Stored::Date | Stored::DateTime => &[DateFormat::YearFirst],
        _ => formats,
    }
}

impl Reading {
    /// The reading of a type, with its words from the private part. `None` when they are not there.
    #[must_use]
    pub fn of(choice: &TypeChoice, private: &Private) -> Option<Self> {
        Some(match choice {
            TypeChoice::Text {} => Self::Text,
            TypeChoice::Integer { mark, unit } => Self::Integer {
                mark: *mark,
                unit: *unit,
            },
            TypeChoice::Decimal { mark, scale, unit } => Self::Decimal {
                mark: *mark,
                scale: *scale,
                unit: *unit,
            },
            TypeChoice::Date {
                formats,
                short_years,
            } => Self::Date {
                formats: formats.clone(),
                short_years: *short_years,
            },
            TypeChoice::DateTime {
                formats,
                short_years,
            } => Self::DateTime {
                formats: formats.clone(),
                short_years: *short_years,
            },
            TypeChoice::Time {} => Self::Time,
            TypeChoice::Boolean { words: None } => Self::Boolean { values: None },
            TypeChoice::Boolean { words: Some(words) } => {
                let Value::Texts(words) = private.values.get(words)? else {
                    return None;
                };
                let (yes, no) = match words.as_slice() {
                    [yes] => (yes, None),
                    [yes, no] => (yes, Some(no)),
                    _ => return None,
                };
                Self::Boolean {
                    values: Some(YesNo {
                        yes: yes.clone(),
                        no: no.cloned(),
                    }),
                }
            }
        })
    }

    /// Turns a text into the canonical text of its value.
    ///
    /// The mark and the formats of the column are about text that people wrote. A number or a day that a spreadsheet
    /// stored has one form, so `1.234` stays one and something, also in a column with a decimal comma.
    ///
    /// # Errors
    ///
    /// When the text does not fit the type. The value is never changed to make it fit.
    pub fn convert(&self, text: &str, stored: Stored) -> Result<String, DoesNotFit> {
        // An error of a formula is not a value, also not for a column of text.
        if stored == Stored::Error {
            return Err(DoesNotFit);
        }
        let number = |mark, unit| match stored {
            Stored::Number => number::stored(text),
            _ => number::convert(text, mark, unit),
        };
        let converted = match self {
            Self::Text => Some(text.to_owned()),
            Self::Integer { mark, unit } => {
                number(*mark, *unit).filter(|number| !number.contains('.'))
            }
            Self::Decimal { mark, scale, unit } => number(*mark, *unit).filter(|number| {
                number
                    .split_once('.')
                    .is_none_or(|(_, end)| end.len() <= usize::from(*scale))
            }),
            Self::Date {
                formats,
                short_years,
            } => date::convert(text, formats_of(formats, stored), *short_years, false),
            Self::DateTime {
                formats,
                short_years,
            } => date::convert(text, formats_of(formats, stored), *short_years, true),
            Self::Time => date::time(text).map(|time| time.text()),
            Self::Boolean { .. } if stored == Stored::Boolean => {
                common_yes_no(text).map(|value| value.to_string())
            }
            Self::Boolean { values: None } => common_yes_no(text).map(|value| value.to_string()),
            Self::Boolean {
                values: Some(values),
            } => {
                let text = plain(text);
                if text == plain(&values.yes) {
                    Some("true".to_owned())
                } else if values.no.as_deref().is_some_and(|no| plain(no) == text) {
                    Some("false".to_owned())
                } else {
                    None
                }
            }
        };
        converted.ok_or(DoesNotFit)
    }
}

#[cfg(test)]
mod tests {
    use super::{DateFormat, DoesNotFit, Mark, Reading, Stored};

    #[test]
    fn a_kind_of_cell_keeps_its_number() {
        for kind in Stored::ALL {
            assert_eq!(Stored::of_number(kind.number()), Some(kind));
        }
        assert_eq!(Stored::of_number(7), None);
    }

    #[test]
    fn a_value_that_does_not_fit_is_never_changed() {
        assert_eq!(
            Reading::Integer {
                mark: Mark::Point,
                unit: None
            }
            .convert("12.5", Stored::Text),
            Err(DoesNotFit)
        );
        assert_eq!(
            Reading::Integer {
                mark: Mark::Point,
                unit: None
            }
            .convert("12.0", Stored::Text),
            Ok("12".to_owned())
        );
        assert_eq!(
            Reading::Decimal {
                mark: Mark::Point,
                scale: 2,
                unit: None
            }
            .convert("1.005", Stored::Text),
            Err(DoesNotFit)
        );
        assert_eq!(
            Reading::Boolean { values: None }.convert("Sí", Stored::Text),
            Ok("true".to_owned())
        );
        assert_eq!(
            Reading::Text.convert(" a ", Stored::Text),
            Ok(" a ".to_owned())
        );
    }

    #[test]
    fn a_stored_value_keeps_its_meaning_among_text_of_another_form() {
        let weight = Reading::Decimal {
            mark: Mark::Comma,
            scale: 3,
            unit: None,
        };
        assert_eq!(weight.convert("1.234", Stored::Text), Ok("1234".to_owned()));
        assert_eq!(
            weight.convert("1.234", Stored::Number),
            Ok("1.234".to_owned())
        );
        let day = Reading::Date {
            formats: vec![DateFormat::MonthFirst],
            short_years: None,
        };
        assert_eq!(
            day.convert("2026-03-01", Stored::Date),
            Ok("2026-03-01".to_owned())
        );
        let code = Reading::Boolean {
            values: Some(super::YesNo {
                yes: "x".to_owned(),
                no: None,
            }),
        };
        assert_eq!(
            code.convert("false", Stored::Boolean),
            Ok("false".to_owned())
        );
    }
}
