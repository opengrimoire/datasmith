//! The types of a formula. A formula with a wrong type never runs.

use super::number::{DECIMALS, Number};
use super::{Formula, Function, Literal};
use crate::check::{ColumnType, limits};
use crate::ids::ColumnId;

/// What a part of a formula must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// A number.
    Number,
    /// A number without decimals.
    Whole,
    /// A text.
    Text,
    /// A date, with or without a time.
    Day,
    /// Something that is true or not.
    Truth,
    /// Something with an order: a number, a date or a time.
    Order,
    /// Something that can be written: everything that is not true or false.
    Written,
    /// The type of the other parts.
    Same(ColumnType),
}

/// What is wrong with a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Nothing is there.
    Empty,
    /// A sign has no meaning here.
    Sign,
    /// A text has no quote at its end, or a name has no bracket.
    Unfinished,
    /// A value, a column or a function is missing here.
    Missing,
    /// A bracket is not closed.
    Open,
    /// This does not follow from what is before it.
    Unexpected,
    /// The decimals of a number stand after a point, and a comma separates the parts of a function.
    Comma,
    /// No function has this name.
    UnknownFunction,
    /// No column has this name.
    UnknownColumn,
    /// Several columns can have this name.
    Unclear,
    /// A function takes more or less parts.
    Parts {
        /// The least.
        least: usize,
        /// The most.
        most: usize,
    },
    /// The type is another one.
    Type {
        /// What it must be.
        needs: Needs,
        /// What it is. `None` for a missing value.
        has: Option<ColumnType>,
    },
    /// A number has too many digits.
    Digits,
    /// The formula is too long, or has too many parts inside of each other.
    TooLarge,
}

/// Something wrong in a part of a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The number of the part, in the order of [`Formula::visit`].
    pub part: usize,
    /// What is wrong.
    pub why: Why,
}

/// The number of decimals of a type. Only numbers have them.
#[must_use]
pub const fn scale_of(kind: ColumnType) -> Option<u8> {
    match kind {
        ColumnType::Integer => Some(0),
        ColumnType::Decimal { scale } => Some(scale),
        _ => None,
    }
}

const fn number(scale: u8) -> ColumnType {
    match scale {
        0 => ColumnType::Integer,
        scale if scale > limits::DIGITS => ColumnType::Decimal {
            scale: limits::DIGITS,
        },
        scale => ColumnType::Decimal { scale },
    }
}

/// The type for two values in one column. `None` when no type has both.
fn together(left: ColumnType, right: ColumnType) -> Option<ColumnType> {
    match (scale_of(left), scale_of(right)) {
        (Some(left), Some(right)) => Some(number(left.max(right))),
        _ => (left == right).then_some(left),
    }
}

/// The digits of a number in a formula, or `None` when a column cannot have it.
pub(super) fn read(digits: &str) -> Option<(Number, u8)> {
    let part = digits.split_once('.').map_or("", |(_, part)| part);
    let scale = u8::try_from(part.len()).ok()?;
    let number = Number::read(digits)?;
    (scale <= limits::DIGITS).then_some((number, scale))
}

/// Finds the type of a formula.
///
/// # Errors
///
/// The first part with something wrong.
pub fn check(
    formula: &Formula,
    kind: &impl Fn(ColumnId) -> Option<ColumnType>,
) -> Result<ColumnType, Fault> {
    if formula.is_too_large() {
        return Err(Fault {
            part: 0,
            why: Why::TooLarge,
        });
    }
    let mut place = 0;
    // A formula that never has a value is a mistake.
    find(formula, kind, &mut place, &mut |_, _| {})?.ok_or(Fault {
        part: 0,
        why: Why::Empty,
    })
}

/// Finds the type of each part, in the order of [`Formula::visit`]. The formula was checked before.
pub(super) fn all(
    formula: &Formula,
    kind: &impl Fn(ColumnId) -> Option<ColumnType>,
) -> Vec<Option<ColumnType>> {
    let mut found = Vec::new();
    // Parts inside come first, so each one knows its own place.
    let result = find(formula, kind, &mut 0, &mut |place, kind| {
        if found.len() <= place {
            found.resize(place + 1, None);
        }
        if let Some(found) = found.get_mut(place) {
            *found = kind;
        }
    });
    if result.is_err() {
        found.clear();
    }
    found
}

/// A part with its number and its type. A missing value has no type of its own.
type Part = (usize, Option<ColumnType>);

fn find(
    formula: &Formula,
    kind: &impl Fn(ColumnId) -> Option<ColumnType>,
    place: &mut usize,
    see: &mut impl FnMut(usize, Option<ColumnType>),
) -> Result<Option<ColumnType>, Fault> {
    let part = *place;
    *place += 1;
    let fault = |why| Fault { part, why };
    let found = match formula {
        Formula::Column { column } => {
            // A column without a type has the text of the file.
            Some(match kind(*column).ok_or(fault(Why::UnknownColumn))? {
                ColumnType::Raw => ColumnType::Text,
                kind => kind,
            })
        }
        Formula::Number { digits } => {
            let (_, scale) = read(digits).ok_or(fault(Why::Digits))?;
            Some(number(scale))
        }
        Formula::Value { kind, scale, .. } => Some(match kind {
            Literal::Text => ColumnType::Text,
            Literal::Number if *scale <= limits::DIGITS => number(*scale),
            Literal::Number => return Err(fault(Why::Digits)),
        }),
        Formula::Truth { .. } => Some(ColumnType::Boolean),
        Formula::Missing {} => None,
        Formula::Call { function, of } => {
            let mut parts = Vec::with_capacity(of.len());
            for inner in of {
                let number = *place;
                parts.push((number, find(inner, kind, place, see)?));
            }
            let (least, most) = function.takes();
            if !(least..=most).contains(&of.len()) {
                return Err(fault(Why::Parts { least, most }));
            }
            call(*function, of, &parts)?
        }
    };
    see(part, found);
    Ok(found)
}

const fn fits(needs: Needs, kind: ColumnType) -> bool {
    use ColumnType::{Boolean, Date, DateTime, Decimal, Integer, Raw, Text};
    match needs {
        Needs::Number => matches!(kind, Integer | Decimal { .. }),
        Needs::Whole => matches!(kind, Integer),
        Needs::Text => matches!(kind, Raw | Text),
        Needs::Day => matches!(kind, Date | DateTime),
        Needs::Truth => matches!(kind, Boolean),
        Needs::Order => !matches!(kind, Raw | Text | Boolean),
        Needs::Written => !matches!(kind, Boolean),
        Needs::Same(_) => false,
    }
}

fn need(parts: &[Part], needs: Needs) -> Result<(), Fault> {
    match parts
        .iter()
        .find(|(_, kind)| kind.is_some_and(|kind| !fits(needs, kind)))
    {
        None => Ok(()),
        Some(&(part, has)) => Err(Fault {
            part,
            why: Why::Type { needs, has },
        }),
    }
}

/// The one type of some parts.
fn same(parts: &[Part]) -> Result<Option<ColumnType>, Fault> {
    let mut found: Option<ColumnType> = None;
    for &(part, has) in parts {
        let Some(kind) = has else { continue };
        found = Some(match found {
            None => kind,
            Some(before) => together(before, kind).ok_or(Fault {
                part,
                why: Why::Type {
                    needs: Needs::Same(before),
                    has,
                },
            })?,
        });
    }
    Ok(found)
}

/// The largest number of decimals of some numbers.
fn scale(parts: &[Part]) -> u8 {
    let scales = parts.iter().filter_map(|(_, kind)| scale_of((*kind)?));
    scales.max().unwrap_or(0)
}

/// The type of the result of a function.
fn call(function: Function, of: &[Formula], parts: &[Part]) -> Result<Option<ColumnType>, Fault> {
    use ColumnType::{Boolean, Date, Integer, Text};
    let (first, rest) = parts.split_at_checked(1).unwrap_or((parts, &[]));
    let kind = first.first().and_then(|(_, kind)| *kind);
    let result = match function {
        Function::Add | Function::Subtract if kind == Some(Date) => {
            // The days between two dates, or a date some days later or before.
            if function == Function::Subtract && rest.iter().all(|(_, kind)| *kind == Some(Date)) {
                Integer
            } else {
                need(rest, Needs::Whole)?;
                Date
            }
        }
        Function::Add
        | Function::Subtract
        | Function::Mod
        | Function::Sum
        | Function::Negate
        | Function::Abs => {
            need(parts, Needs::Number)?;
            number(scale(parts))
        }
        Function::Multiply => {
            need(parts, Needs::Number)?;
            let scales = parts.iter().filter_map(|(_, kind)| scale_of((*kind)?));
            number(scales.fold(0, u8::saturating_add))
        }
        Function::Divide | Function::Average => {
            need(parts, Needs::Number)?;
            number(scale(parts).max(DECIMALS))
        }
        Function::Round => {
            need(first, Needs::Number)?;
            need(rest, Needs::Whole)?;
            match of.get(1) {
                None => Integer,
                Some(Formula::Number { digits }) => {
                    let decimals: i32 = digits.parse().unwrap_or(i32::MAX);
                    if decimals.unsigned_abs() > u32::from(limits::DIGITS) {
                        let part = rest.first().map_or(0, |(part, _)| *part);
                        let why = Why::Digits;
                        return Err(Fault { part, why });
                    }
                    number(u8::try_from(decimals).unwrap_or(0))
                }
                Some(_) => number(scale(first)),
            }
        }
        Function::Join => {
            need(parts, Needs::Written)?;
            Text
        }
        Function::Equal | Function::Different => {
            same(parts)?;
            Boolean
        }
        Function::Less | Function::AtMost | Function::More | Function::AtLeast => {
            need(parts, Needs::Order)?;
            same(parts)?;
            Boolean
        }
        Function::If => {
            need(first, Needs::Truth)?;
            return same(rest);
        }
        Function::IfBlank => return same(parts),
        Function::And | Function::Or | Function::Not => {
            need(parts, Needs::Truth)?;
            Boolean
        }
        Function::IsBlank => Boolean,
        Function::Min | Function::Max => {
            need(parts, Needs::Order)?;
            return same(parts);
        }
        Function::Left | Function::Right | Function::Middle => {
            need(first, Needs::Text)?;
            need(rest, Needs::Whole)?;
            Text
        }
        Function::Length => {
            need(parts, Needs::Text)?;
            Integer
        }
        Function::Upper
        | Function::Lower
        | Function::Proper
        | Function::Trim
        | Function::Substitute => {
            need(parts, Needs::Text)?;
            Text
        }
        Function::Contains => {
            need(parts, Needs::Text)?;
            Boolean
        }
        Function::Year | Function::Month | Function::Day | Function::Weekday => {
            need(parts, Needs::Day)?;
            Integer
        }
        Function::Date => {
            match parts.len() {
                1 => need(parts, Needs::Day)?,
                3 => need(parts, Needs::Whole)?,
                _ => {
                    return Err(Fault {
                        part: first.first().map_or(0, |(part, _)| part.saturating_sub(1)),
                        why: Why::Parts { least: 1, most: 3 },
                    });
                }
            }
            Date
        }
    };
    Ok(Some(result))
}
