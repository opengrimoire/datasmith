//! The result of a formula for a row.

use super::kinds::{self, scale_of};
use super::number::Number;
use super::{Formula, Function, Literal, NeedsValue};
use crate::cells::{holds, in_words};
use crate::check::ColumnType;
use crate::ids::ColumnId;
use crate::private::Private;
use crate::reading::date::is_day;
use crate::words::{is_blank, is_hidden, plain, trimmed};
use serde::Serialize;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt::{self, Debug, Formatter};
use unicode_normalization::char::is_combining_mark;

/// Why a formula has no result for a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// A number has more digits than a column can have.
    TooLarge,
    /// Something is divided by zero.
    DividedByZero,
    /// There is no such day.
    NotADay,
    /// A place or a number of letters is not possible.
    NotPossible,
}

/// A value during a calculation. Dates and times are canonical texts.
#[derive(Clone, PartialEq, Eq, Serialize)]
enum Cell<'a> {
    Missing,
    Number(Number),
    Text(Cow<'a, str>),
    Moment(Cow<'a, str>),
    Truth(bool),
}

#[derive(Clone, PartialEq, Eq, Serialize)]
enum What {
    /// The place of a column in the row.
    Column(usize),
    /// A value of the formula.
    Cell(Cell<'static>),
    Call(Function, Vec<Part>),
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct Part {
    what: What,
    /// The type of its value. A missing value has no type.
    kind: Option<ColumnType>,
}

/// A formula that is ready for the rows of a table.
///
/// As data it has its private values and the types of its columns, so two of them are only equal when they always give
/// the same results.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Calculation {
    root: Part,
    kind: ColumnType,
}

/// It never shows its values.
impl Debug for Calculation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Calculation({:?})", self.kind)
    }
}

impl Calculation {
    /// Prepares a formula. Its type was checked before.
    ///
    /// # Errors
    ///
    /// When a private value is not there. A step never does nothing in silence.
    pub fn new(
        formula: &Formula,
        kind: &impl Fn(ColumnId) -> Option<ColumnType>,
        private: &Private,
    ) -> Result<Self, NeedsValue> {
        let kinds = kinds::all(formula, kind);
        let columns = formula.columns();
        let root = ready(formula, &columns, &mut kinds.into_iter(), private)?;
        let kind = root.kind.ok_or(NeedsValue)?;
        Ok(Self { root, kind })
    }

    /// The type of the results.
    #[must_use]
    pub const fn kind(&self) -> ColumnType {
        self.kind
    }

    /// The canonical text of the result for a row, or `None` when it is missing. The row has the values of
    /// [`Formula::columns`], in that order.
    ///
    /// # Errors
    ///
    /// When there is no result.
    pub fn run(&self, row: &[Option<&str>]) -> Result<Option<String>, Trouble> {
        let Some(text) = text(value(&self.root, row)?, self.kind)? else {
            return Ok(None);
        };
        let text = trimmed(&text);
        if !holds(self.kind, text) {
            return Err(Trouble::TooLarge);
        }
        Ok((!text.is_empty()).then(|| text.to_owned()))
    }
}

fn ready(
    formula: &Formula,
    columns: &[ColumnId],
    kinds: &mut impl Iterator<Item = Option<ColumnType>>,
    private: &Private,
) -> Result<Part, NeedsValue> {
    let kind = kinds.next().flatten();
    let number = |digits: &str| Some(What::Cell(Cell::Number(Number::read(digits)?)));
    let what = match formula {
        Formula::Column { column } => {
            let place = columns.iter().position(|other| other == column);
            What::Column(place.ok_or(NeedsValue)?)
        }
        Formula::Number { digits } => number(digits).ok_or(NeedsValue)?,
        Formula::Value { value, kind, .. } => {
            let text = Formula::text_of(*value, private)?;
            match kind {
                // A space between two texts is not a missing value here.
                Literal::Text => What::Cell(Cell::Text(text.to_owned().into())),
                Literal::Number => number(text).ok_or(NeedsValue)?,
            }
        }
        Formula::Truth { yes } => What::Cell(Cell::Truth(*yes)),
        Formula::Missing {} => What::Cell(Cell::Missing),
        Formula::Call { function, of } => {
            let mut parts = Vec::with_capacity(of.len());
            for part in of {
                parts.push(ready(part, columns, kinds, private)?);
            }
            What::Call(*function, parts)
        }
    };
    Ok(Part { what, kind })
}

/// A text without anything to see is a missing value, as in every column.
fn text_cell(text: Cow<'_, str>) -> Cell<'_> {
    if is_blank(&text) {
        Cell::Missing
    } else {
        Cell::Text(text)
    }
}

/// The canonical text of a value.
fn text(cell: Cell<'_>, kind: ColumnType) -> Result<Option<Cow<'_, str>>, Trouble> {
    Ok(match cell {
        Cell::Missing => None,
        Cell::Number(number) => {
            let scale = scale_of(kind).unwrap_or(0);
            let text = number.text(scale).ok_or(Trouble::TooLarge)?;
            // The same number has the same text in every column.
            let short = if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.')
            } else {
                &text
            };
            Some(short.to_owned().into())
        }
        Cell::Text(text) | Cell::Moment(text) => Some(text),
        Cell::Truth(yes) => Some(if yes { "true" } else { "false" }.into()),
    })
}

fn value<'a>(part: &'a Part, row: &[Option<&'a str>]) -> Result<Cell<'a>, Trouble> {
    match &part.what {
        What::Column(place) => {
            let Some(text) = row.get(*place).copied().flatten() else {
                return Ok(Cell::Missing);
            };
            Ok(match part.kind {
                Some(ColumnType::Integer | ColumnType::Decimal { .. }) => {
                    Cell::Number(Number::read(text).ok_or(Trouble::TooLarge)?)
                }
                Some(ColumnType::Date | ColumnType::DateTime | ColumnType::Time) => {
                    Cell::Moment(text.into())
                }
                Some(ColumnType::Boolean) => Cell::Truth(text == "true"),
                _ => text_cell(text.into()),
            })
        }
        What::Cell(cell) => Ok(cell.clone()),
        What::Call(function, parts) => call(*function, parts, row),
    }
}

/// Functions that do not look at all of their parts, or that have a use for a missing value.
fn call<'a>(
    function: Function,
    parts: &'a [Part],
    row: &[Option<&'a str>],
) -> Result<Cell<'a>, Trouble> {
    match function {
        Function::If => {
            let [condition, yes, rest @ ..] = parts else {
                return Err(Trouble::NotPossible);
            };
            match (value(condition, row)?, rest) {
                (Cell::Truth(true), _) => value(yes, row),
                (Cell::Truth(false), [no]) => value(no, row),
                // Nobody knows if it is true, so nobody knows the value.
                _ => Ok(Cell::Missing),
            }
        }
        Function::And | Function::Or => {
            let decides = function == Function::Or;
            let mut result = Cell::Truth(!decides);
            for part in parts {
                match value(part, row)? {
                    Cell::Truth(yes) if yes == decides => return Ok(Cell::Truth(yes)),
                    Cell::Truth(_) => {}
                    _ => result = Cell::Missing,
                }
            }
            Ok(result)
        }
        Function::IsBlank => {
            let blank = parts.first().map(|part| value(part, row)).transpose()?;
            Ok(Cell::Truth(matches!(blank, None | Some(Cell::Missing))))
        }
        Function::IfBlank => {
            for part in parts {
                match value(part, row)? {
                    Cell::Missing => {}
                    found => return Ok(found),
                }
            }
            Ok(Cell::Missing)
        }
        Function::Join => {
            let mut all = String::new();
            for part in parts {
                let kind = part.kind.unwrap_or(ColumnType::Text);
                all.extend(text(value(part, row)?, kind)?);
            }
            Ok(text_cell(all.into()))
        }
        Function::Sum | Function::Average | Function::Min | Function::Max => {
            let mut there = Vec::with_capacity(parts.len());
            for part in parts {
                match value(part, row)? {
                    Cell::Missing => {}
                    found => there.push(found),
                }
            }
            together(function, there)
        }
        _ => {
            let mut all = Vec::with_capacity(parts.len());
            for (place, part) in parts.iter().enumerate() {
                match value(part, row)? {
                    // A part that changes into nothing is taken out.
                    Cell::Missing if function == Function::Substitute && place == 2 => {
                        all.push(Cell::Text("".into()));
                    }
                    Cell::Missing => return Ok(Cell::Missing),
                    found => all.push(found),
                }
            }
            plain_call(function, &all)
        }
    }
}

fn together(function: Function, cells: Vec<Cell<'_>>) -> Result<Cell<'_>, Trouble> {
    let count = cells.len();
    let mut cells = cells.into_iter();
    let Some(mut result) = cells.next() else {
        return Ok(Cell::Missing);
    };
    for cell in cells {
        result = match function {
            Function::Min if order(&cell, &result)?.is_lt() => cell,
            Function::Max if order(&cell, &result)?.is_gt() => cell,
            Function::Min | Function::Max => result,
            _ => match (result, cell) {
                (Cell::Number(sum), Cell::Number(number)) => Cell::Number(sum.plus(number)?),
                _ => return Err(Trouble::NotPossible),
            },
        };
    }
    match result {
        Cell::Number(sum) if function == Function::Average => {
            let count = i128::try_from(count).map_err(|_| Trouble::TooLarge)?;
            Ok(Cell::Number(sum.over(Number::whole(count))?))
        }
        result => Ok(result),
    }
}

/// Which value comes first. The canonical texts of dates and times have the order of the calendar.
fn order(left: &Cell<'_>, right: &Cell<'_>) -> Result<Ordering, Trouble> {
    match (left, right) {
        (Cell::Number(left), Cell::Number(right)) => left.compare(*right),
        (Cell::Text(left), Cell::Text(right)) | (Cell::Moment(left), Cell::Moment(right)) => {
            Ok(left.cmp(right))
        }
        (Cell::Truth(left), Cell::Truth(right)) => Ok(left.cmp(right)),
        _ => Err(Trouble::NotPossible),
    }
}

/// Functions that have no result when one of their parts is missing.
fn plain_call<'a>(function: Function, cells: &[Cell<'a>]) -> Result<Cell<'a>, Trouble> {
    use Cell::{Moment, Text, Truth};
    let compared = |good: fn(Ordering) -> bool| match cells {
        [left, right] => Ok(Truth(good(order(left, right)?))),
        _ => Err(Trouble::NotPossible),
    };
    match (function, cells) {
        (Function::Equal, _) => compared(Ordering::is_eq),
        (Function::Different, _) => compared(Ordering::is_ne),
        (Function::Less, _) => compared(Ordering::is_lt),
        (Function::AtMost, _) => compared(Ordering::is_le),
        (Function::More, _) => compared(Ordering::is_gt),
        (Function::AtLeast, _) => compared(Ordering::is_ge),
        (Function::Not, [Truth(yes)]) => Ok(Truth(!yes)),
        (Function::Subtract, [Moment(left), Moment(right)]) => {
            let days = days_of(left)?.0 - days_of(right)?.0;
            Ok(Cell::Number(Number::whole(days.into())))
        }
        (Function::Add | Function::Subtract, [Moment(day), rest @ ..]) => {
            let mut sum = Number::ZERO;
            for cell in rest {
                let Cell::Number(number) = cell else {
                    return Err(Trouble::NotPossible);
                };
                sum = sum.plus(*number)?;
            }
            let sum = if function == Function::Subtract {
                sum.negative()?
            } else {
                sum
            };
            let days = sum.count().ok_or(Trouble::NotADay)?;
            Ok(Moment(day_after(day, days)?.into()))
        }
        (Function::Date, [Moment(day)]) => Ok(Moment(
            day.get(..10).ok_or(Trouble::NotADay)?.to_owned().into(),
        )),
        (Function::Year | Function::Month | Function::Day, [Moment(day)]) => {
            let (_, (year, month, day)) = days_of(day)?;
            let part = match function {
                Function::Year => year,
                Function::Month => month,
                _ => day,
            };
            Ok(Cell::Number(Number::whole(part.into())))
        }
        // The first of January of 1970 was a Thursday.
        (Function::Weekday, [Moment(day)]) => {
            let place = (days_of(day)?.0 + 4).rem_euclid(7) + 1;
            Ok(Cell::Number(Number::whole(place.into())))
        }
        (_, [Text(_), ..]) => with_text(function, cells),
        _ => with_numbers(function, cells),
    }
}

fn with_numbers<'a>(function: Function, cells: &[Cell<'a>]) -> Result<Cell<'a>, Trouble> {
    let mut numbers = Vec::with_capacity(cells.len());
    for cell in cells {
        let Cell::Number(number) = cell else {
            return Err(Trouble::NotPossible);
        };
        numbers.push(*number);
    }
    let whole = |number: Number| number.count().ok_or(Trouble::NotPossible);
    let result = match (function, numbers.as_slice()) {
        (Function::Add, [first, rest @ ..]) => {
            rest.iter().try_fold(*first, |sum, next| sum.plus(*next))?
        }
        (Function::Subtract, [left, right]) => left.plus(right.negative()?)?,
        (Function::Multiply, [first, rest @ ..]) => {
            rest.iter().try_fold(*first, |all, next| all.times(*next))?
        }
        (Function::Divide, [left, right]) => left.over(*right)?,
        (Function::Negate, [number]) => number.negative()?,
        (Function::Abs, [number]) if number.is_negative() => number.negative()?,
        (Function::Abs, [number]) => *number,
        (Function::Round, [number]) => number.rounded(0)?,
        (Function::Round, [number, decimals]) => {
            let decimals = i32::try_from(whole(*decimals)?).map_err(|_| Trouble::NotPossible)?;
            number.rounded(decimals)?
        }
        // The result has the sign of the divisor, as in a spreadsheet.
        (Function::Mod, [left, right]) => {
            let times = left.over(*right)?.floor();
            left.plus(right.times(times)?.negative()?)?
        }
        (Function::Date, [year, month, day]) => {
            let part = |number| u32::try_from(whole(number)?).map_err(|_| Trouble::NotADay);
            let (year, month, day) = (part(*year)?, part(*month)?, part(*day)?);
            if !(1..=9999).contains(&year) || !is_day(year, month, day) {
                return Err(Trouble::NotADay);
            }
            return Ok(Cell::Moment(
                format!("{year:04}-{month:02}-{day:02}").into(),
            ));
        }
        _ => return Err(Trouble::NotPossible),
    };
    Ok(Cell::Number(result))
}

/// The letters that a person sees. An accent of its own belongs to the letter before it.
fn letters(text: &str) -> Vec<&str> {
    let starts: Vec<usize> = text
        .char_indices()
        .filter(|&(place, letter)| place == 0 || !(is_combining_mark(letter) || is_hidden(letter)))
        .map(|(place, _)| place)
        .collect();
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts
        .iter()
        .zip(ends)
        .filter_map(|(&start, end)| text.get(start..end))
        .collect()
}

fn with_text<'a>(function: Function, cells: &[Cell<'a>]) -> Result<Cell<'a>, Trouble> {
    use Cell::Text;
    let count = |cell: &Cell<'_>| match cell {
        Cell::Number(number) => {
            let count = number.count().ok_or(Trouble::NotPossible)?;
            usize::try_from(count).map_err(|_| Trouble::NotPossible)
        }
        _ => Err(Trouble::NotPossible),
    };
    let result = match (function, cells) {
        (Function::Left | Function::Right, [Text(text), rest @ ..]) => {
            let many = rest.first().map_or(Ok(1), count)?;
            let letters = letters(text);
            let many = many.min(letters.len());
            let part = if function == Function::Left {
                letters.get(..many)
            } else {
                letters.get(letters.len() - many..)
            };
            part.unwrap_or_default().concat()
        }
        (Function::Middle, [Text(text), first, many]) => {
            let first = count(first)?.checked_sub(1).ok_or(Trouble::NotPossible)?;
            let many = count(many)?;
            let letters = letters(text);
            letters.into_iter().skip(first).take(many).collect()
        }
        (Function::Length, [Text(text)]) => {
            let count = i128::try_from(letters(text).len()).map_err(|_| Trouble::TooLarge)?;
            return Ok(Cell::Number(Number::whole(count)));
        }
        (Function::Upper, [Text(text)]) => text.to_uppercase(),
        (Function::Lower, [Text(text)]) => text.to_lowercase(),
        (Function::Proper, [Text(text)]) => in_words(text),
        (Function::Trim, [Text(text)]) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        (Function::Substitute, [Text(text), Text(old), Text(new)]) => {
            text.replace(old.as_ref(), new)
        }
        (Function::Contains, [Text(text), Text(part)]) => {
            return Ok(Cell::Truth(plain(text).contains(&plain(part))));
        }
        _ => return Err(Trouble::NotPossible),
    };
    Ok(text_cell(result.into()))
}

/// The days since the start of 1970, and the year, the month and the day.
fn days_of(text: &str) -> Result<(i64, (u32, u32, u32)), Trouble> {
    let part = |range| text.get(range).and_then(|part: &str| part.parse().ok());
    let (Some(year), Some(month), Some(day)) = (part(0..4), part(5..7), part(8..10)) else {
        return Err(Trouble::NotADay);
    };
    if !is_day(year, month, day) {
        return Err(Trouble::NotADay);
    }
    // A year starts in March here, so the day of a leap year is the last one.
    let from_march = i64::from((month + 9) % 12);
    let years = i64::from(year) - i64::from(month <= 2);
    let leaps = years.div_euclid(4) - years.div_euclid(100) + years.div_euclid(400);
    let days = years * 365 + leaps + (from_march * 153 + 2) / 5 + i64::from(day) - 1;
    Ok((days - 719_468, (year, month, day)))
}

/// The day some days after another one.
fn day_after(day: &str, days: i64) -> Result<String, Trouble> {
    /// The days of 400 years. After them, the calendar repeats.
    const CYCLE: i64 = 146_097;
    let days = days_of(day)?
        .0
        .checked_add(days)
        .and_then(|days| days.checked_add(719_468))
        .ok_or(Trouble::NotADay)?;
    let (cycle, rest) = (days.div_euclid(CYCLE), days.rem_euclid(CYCLE));
    let years = (rest - rest / 1_460 + rest / 36_524 - rest / 146_096) / 365;
    let in_year = rest - (years * 365 + years / 4 - years / 100);
    let from_march = (in_year * 5 + 2) / 153;
    let day = in_year - (from_march * 153 + 2) / 5 + 1;
    let month = (from_march + 2) % 12 + 1;
    let year = cycle
        .checked_mul(400)
        .and_then(|year| year.checked_add(years + i64::from(month <= 2)))
        .filter(|year| (1..=9999).contains(year))
        .ok_or(Trouble::NotADay)?;
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}
