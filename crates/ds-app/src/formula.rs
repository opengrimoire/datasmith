//! Formulas between the interface and the recipe. The interface has the text of a formula, and the recipe has its tree
//! with ids and private values.

use crate::Problem;
use crate::view::{ColumnKind, Language};
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::formula::kinds::{Needs, Why};
use ds_recipe::formula::parse::{Fault, parse};
use ds_recipe::formula::{self, Formula};
use ds_recipe::ids::{ColumnId, ValueId};
use ds_recipe::private::Value;
use ds_run::propose::Keep;
use serde::Serialize;

/// What a part of a formula must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FormulaNeed {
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
    /// A number, a date or a time.
    Order,
    /// Everything that is not true or false.
    Written,
    /// The type of the other parts.
    Same {
        /// The type.
        kind: ColumnKind,
    },
}

/// What is wrong with a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FormulaFault {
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
        least: u64,
        /// The most.
        most: u64,
    },
    /// The type is another one.
    Type {
        /// What it must be.
        needs: FormulaNeed,
        /// What it is, or nothing for a missing value.
        has: Option<ColumnKind>,
    },
    /// A number has too many digits.
    Digits,
    /// The formula is too long, or has too many parts inside of each other.
    TooLarge,
}

impl From<Needs> for FormulaNeed {
    fn from(needs: Needs) -> Self {
        match needs {
            Needs::Number => Self::Number,
            Needs::Whole => Self::Whole,
            Needs::Text => Self::Text,
            Needs::Day => Self::Day,
            Needs::Truth => Self::Truth,
            Needs::Order => Self::Order,
            Needs::Written => Self::Written,
            Needs::Same(kind) => Self::Same { kind: kind.into() },
        }
    }
}

impl From<Why> for FormulaFault {
    fn from(why: Why) -> Self {
        match why {
            Why::Empty => Self::Empty,
            Why::Sign => Self::Sign,
            Why::Unfinished => Self::Unfinished,
            Why::Missing => Self::Missing,
            Why::Open => Self::Open,
            Why::Unexpected => Self::Unexpected,
            Why::Comma => Self::Comma,
            Why::UnknownFunction => Self::UnknownFunction,
            Why::UnknownColumn => Self::UnknownColumn,
            Why::Unclear => Self::Unclear,
            Why::Parts { least, most } => Self::Parts {
                least: least as u64,
                most: most as u64,
            },
            Why::Type { needs, has } => Self::Type {
                needs: needs.into(),
                has: has.map(Into::into),
            },
            Why::Digits => Self::Digits,
            Why::TooLarge => Self::TooLarge,
        }
    }
}

impl From<Language> for formula::Language {
    fn from(language: Language) -> Self {
        match language {
            Language::En => Self::English,
            Language::Es => Self::Spanish,
        }
    }
}

/// The place of a fault as the interface counts it, in units of UTF-16.
fn fault(text: &str, fault: &Fault) -> Problem {
    let units = |end: usize| {
        let before = text.get(..end).unwrap_or(text);
        before.encode_utf16().count() as u64
    };
    Problem::Formula {
        from: units(fault.range.start),
        to: units(fault.range.end),
        why: fault.why.into(),
    }
}

/// Reads a formula with the columns before its step. A column without a type is text, and the caller gives it that type
/// when the formula uses it.
pub(crate) fn read(
    text: &str,
    language: Language,
    columns: &[Column],
    keep: &mut Keep<'_>,
) -> Result<Formula, Problem> {
    let columns: Vec<Column> = columns
        .iter()
        .map(|column| Column {
            kind: match column.kind {
                ColumnType::Raw => ColumnType::Text,
                kind => kind,
            },
            ..column.clone()
        })
        .collect();
    let mut problem = None;
    let formula = parse(text, &columns, language.into(), &mut |value| {
        keep(Value::Text(value)).unwrap_or_else(|failed| {
            problem = Some(failed);
            ValueId(0)
        })
    });
    match problem {
        Some(problem) => Err(problem.into()),
        None => formula.map_err(|found| fault(text, &found)),
    }
}

/// The columns without a type that a formula uses.
pub(crate) fn raw(formula: &Formula, columns: &[Column]) -> Vec<ColumnId> {
    let mut used = formula.columns();
    used.retain(|id| {
        let mut columns = columns.iter();
        columns.any(|column| column.id == *id && column.kind.is_raw())
    });
    used
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{FormulaFault, fault};
    use crate::Problem;
    use ds_recipe::formula::kinds::Why;
    use ds_recipe::formula::parse::Fault;
    use ds_recipe::formula::{Function, Language};

    /// The words of the functions, for the interface.
    pub(crate) fn words() -> String {
        let named = Function::ALL.iter().filter_map(|function| {
            let word = |language| function.word(language);
            let (en, es) = (word(Language::English), word(Language::Spanish));
            let id = serde_json::to_string(function).unwrap();
            let id = id.trim_matches('"');
            (!en.is_empty()).then(|| format!("  {id}: {{ en: \"{en}\", es: \"{es}\" }},\n"))
        });
        let words: String = named.collect();
        format!(
            "/** The functions of a formula, with their word in each language. */\nexport const FUNCTIONS = {{\n{words}}} as const;\n"
        )
    }

    #[test]
    fn a_fault_has_its_place_as_the_interface_counts_it() {
        // An emoji has two units in the interface and four bytes here.
        let text = "\"\u{1f600}é\" + 1";
        let start = text.find('+').unwrap();
        let found = Fault {
            range: start..start + 1,
            why: Why::Sign,
        };
        let expected = Problem::Formula {
            from: 6,
            to: 7,
            why: FormulaFault::Sign,
        };
        assert_eq!(fault(text, &found), expected);
    }
}
