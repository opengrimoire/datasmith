//! Shows a formula in the words of a language.

use super::parse::{strength, truth};
use super::{Formula, Function, Language, Literal, NeedsValue};
use crate::ids::ColumnId;
use crate::private::Private;

const fn sign(function: Function) -> &'static str {
    match function {
        Function::Add => " + ",
        Function::Subtract => " - ",
        Function::Multiply => " * ",
        Function::Divide => " / ",
        Function::Join => " & ",
        Function::Equal => " = ",
        Function::Different => " <> ",
        Function::Less => " < ",
        Function::AtMost => " <= ",
        Function::More => " > ",
        Function::AtLeast => " >= ",
        _ => "",
    }
}

/// The formula as a person writes it.
///
/// # Errors
///
/// When a private value or the name of a column is not there.
pub fn write<'a>(
    formula: &Formula,
    name: &impl Fn(ColumnId) -> Option<&'a str>,
    private: &Private,
    language: Language,
) -> Result<String, NeedsValue> {
    let mut text = String::new();
    put(formula, 0, name, private, language, &mut text)?;
    Ok(text)
}

/// Writes a part. It gets brackets when the sign around it holds stronger than its own.
fn put<'a>(
    formula: &Formula,
    around: u8,
    name: &impl Fn(ColumnId) -> Option<&'a str>,
    private: &Private,
    language: Language,
    text: &mut String,
) -> Result<(), NeedsValue> {
    match formula {
        Formula::Column { column } => {
            let name = name(*column).ok_or(NeedsValue)?;
            text.push('[');
            text.push_str(&name.replace(']', "]]"));
            text.push(']');
        }
        Formula::Number { digits } => text.push_str(digits),
        Formula::Value { value, kind, .. } => {
            let value = Formula::text_of(*value, private)?;
            match kind {
                Literal::Number => text.push_str(value),
                Literal::Text => {
                    text.push('"');
                    text.push_str(&value.replace('"', "\"\""));
                    text.push('"');
                }
            }
        }
        Formula::Truth { yes } => text.push_str(truth(*yes, language)),
        Formula::Missing {} => text.push_str("\"\""),
        Formula::Call { function, of } => {
            let own = strength(*function);
            let brackets = own.is_none_or(|own| own < around);
            if own.is_none() {
                text.push_str(function.word(language));
            }
            if brackets {
                text.push('(');
            }
            if *function == Function::Negate {
                text.push('-');
            }
            let between = if own.is_some() { sign(*function) } else { ", " };
            for (place, part) in of.iter().enumerate() {
                if place > 0 {
                    text.push_str(between);
                }
                // `a - (b + c)` is not `a - b + c`.
                let around = own.map_or(0, |own| own + u8::from(place > 0));
                put(part, around, name, private, language, text)?;
            }
            if brackets {
                text.push(')');
            }
        }
    }
    Ok(())
}
