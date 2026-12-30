//! Formulas with the words that people know from spreadsheets.
//!
//! A formula is a typed tree. It is never SQL, and the words of a language are only a way to show it. Numbers are
//! exact. A calculation with a missing value has no result, so a missing value is never a zero in silence.

pub mod kinds;
pub mod number;
pub mod parse;
pub mod run;
pub mod write;

#[cfg(test)]
mod tests;

use crate::ids::{ColumnId, ValueId};
use crate::private::{Private, Value};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The most parts of a formula.
pub const PARTS: usize = 500;
/// The most parts inside of each other.
pub const DEPTH: usize = 40;

fn is_whole(scale: &u8) -> bool {
    *scale == 0
}

/// A formula, or a part of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Formula {
    /// The value of a column in the same row.
    Column {
        /// The column.
        column: ColumnId,
    },
    /// A number of the calculation, such as `0.16`.
    Number {
        /// Its digits with a point.
        digits: String,
    },
    /// A text, or a number that a value is compared with. It can speak about a person, so it is private.
    Value {
        /// Where the value is.
        value: ValueId,
        /// What it is.
        kind: Literal,
        /// The decimals of a number. They say how to write it inside of a text.
        #[serde(default, skip_serializing_if = "is_whole")]
        scale: u8,
    },
    /// Yes or no.
    Truth {
        /// True for yes.
        yes: bool,
    },
    /// A missing value, which people write as two quotes with nothing between them.
    Missing {},
    /// A calculation.
    Call {
        /// What it does.
        function: Function,
        /// With what.
        of: Vec<Formula>,
    },
}

/// The kind of a private value inside a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Literal {
    /// A text.
    Text,
    /// An exact number.
    Number,
}

/// The language of the words of a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// English.
    English,
    /// Spanish.
    Spanish,
}

macro_rules! functions {
    ($($(#[$note:meta])* $name:ident $english:literal $spanish:literal $least:literal $most:literal;)*) => {
        /// What a formula can do.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum Function {
            $($(#[$note])* $name,)*
        }

        impl Function {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$name),*];

            /// Its word. A sign such as `+` has none.
            #[must_use]
            pub const fn word(self, language: Language) -> &'static str {
                match (self, language) {
                    $((Self::$name, Language::English) => $english,
                    (Self::$name, Language::Spanish) => $spanish,)*
                }
            }

            /// The least and the most parts that it takes.
            #[must_use]
            pub const fn takes(self) -> (usize, usize) {
                match self {
                    $(Self::$name => ($least, $most),)*
                }
            }
        }
    };
}

functions! {
    /// `a + b`, also days after a date.
    Add "" "" 2 100;
    /// `a - b`, also the days between two dates.
    Subtract "" "" 2 2;
    /// `a * b`
    Multiply "" "" 2 100;
    /// `a / b`
    Divide "" "" 2 2;
    /// `-a`
    Negate "" "" 1 1;
    /// `a & b`: one text after the other. A missing one is left out.
    Join "" "" 2 100;
    /// `a = b`
    Equal "" "" 2 2;
    /// `a <> b`
    Different "" "" 2 2;
    /// `a < b`
    Less "" "" 2 2;
    /// `a <= b`
    AtMost "" "" 2 2;
    /// `a > b`
    More "" "" 2 2;
    /// `a >= b`
    AtLeast "" "" 2 2;
    /// One value when something is true, and another one when it is not.
    If "IF" "SI" 2 3;
    /// True when all are true.
    And "AND" "Y" 1 100;
    /// True when one of them is true.
    Or "OR" "O" 1 100;
    /// The contrary.
    Not "NOT" "NO" 1 1;
    /// True when the value is missing.
    IsBlank "ISBLANK" "ESBLANCO" 1 1;
    /// The first value that is not missing.
    IfBlank "IFBLANK" "SI.BLANCO" 2 100;
    /// A number with some decimals. A half goes away from zero.
    Round "ROUND" "REDONDEAR" 1 2;
    /// A number without its sign.
    Abs "ABS" "ABS" 1 1;
    /// What is left after a division.
    Mod "MOD" "RESIDUO" 2 2;
    /// The sum of the numbers that are not missing.
    Sum "SUM" "SUMA" 1 100;
    /// The average of the numbers that are not missing.
    Average "AVERAGE" "PROMEDIO" 1 100;
    /// The smallest one that is not missing.
    Min "MIN" "MIN" 1 100;
    /// The largest one that is not missing.
    Max "MAX" "MAX" 1 100;
    /// The first letters of a text.
    Left "LEFT" "IZQUIERDA" 1 2;
    /// The last letters of a text.
    Right "RIGHT" "DERECHA" 1 2;
    /// Letters from the middle of a text: from which one, and how many.
    Middle "MID" "EXTRAE" 3 3;
    /// How many letters a text has.
    Length "LEN" "LARGO" 1 1;
    /// Capital letters.
    Upper "UPPER" "MAYUSC" 1 1;
    /// Small letters.
    Lower "LOWER" "MINUSC" 1 1;
    /// A capital at the start of each word.
    Proper "PROPER" "NOMPROPIO" 1 1;
    /// A text with one space between words, and none at its ends.
    Trim "TRIM" "ESPACIOS" 1 1;
    /// A text with one part changed everywhere.
    Substitute "SUBSTITUTE" "SUSTITUIR" 3 3;
    /// True when a text is inside another one, without looking at case and accents.
    Contains "CONTAINS" "CONTIENE" 2 2;
    /// The year of a date.
    Year "YEAR" "AÑO" 1 1;
    /// The month of a date, from 1 to 12.
    Month "MONTH" "MES" 1 1;
    /// The day of a date, from 1 to 31.
    Day "DAY" "DIA" 1 1;
    /// The day of the week as in a spreadsheet, from 1 for Sunday to 7 for Saturday.
    Weekday "WEEKDAY" "DIASEM" 1 1;
    /// A date from its year, month and day, or the date of a date with a time.
    Date "DATE" "FECHA" 1 3;
}

/// A private value of a formula is not on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeedsValue;

impl Formula {
    /// Shows each part before the parts inside of it. The order is the number of a part in a [`kinds::Fault`].
    pub fn visit<'a>(&'a self, see: &mut impl FnMut(&'a Self)) {
        see(self);
        if let Self::Call { of, .. } = self {
            for part in of {
                part.visit(see);
            }
        }
    }

    /// The columns that it uses, each one time.
    #[must_use]
    pub fn columns(&self) -> Vec<ColumnId> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        self.visit(&mut |part| {
            if let Self::Column { column } = part
                && seen.insert(*column)
            {
                found.push(*column);
            }
        });
        found
    }

    /// The private values that it uses.
    #[must_use]
    pub fn values(&self) -> Vec<ValueId> {
        let mut found = Vec::new();
        self.visit(&mut |part| {
            if let Self::Value { value, .. } = part {
                found.push(*value);
            }
        });
        found
    }

    /// True when it has too many parts, or too many of them inside of each other. A recipe comes from anywhere.
    #[must_use]
    pub fn is_too_large(&self) -> bool {
        fn count(formula: &Formula, depth: usize, left: &mut usize) -> bool {
            if depth == 0 || *left == 0 {
                return true;
            }
            *left -= 1;
            matches!(formula, Formula::Call { of, .. }
                if of.iter().any(|part| count(part, depth - 1, left)))
        }
        count(self, DEPTH, &mut PARTS.clone())
    }

    /// True when each private value is there and is one of its kind.
    pub(crate) fn has_good_values(&self, private: &Private) -> bool {
        let mut good = true;
        self.visit(&mut |part| {
            if let Self::Value { value, kind, .. } = part {
                good &= Self::text_of(*value, private).is_ok_and(|text| match kind {
                    Literal::Text => true,
                    Literal::Number => number::Number::read(text).is_some(),
                });
            }
        });
        good
    }

    fn text_of(value: ValueId, private: &Private) -> Result<&str, NeedsValue> {
        match private.values.get(&value) {
            Some(Value::Text(text)) => Ok(text),
            _ => Err(NeedsValue),
        }
    }
}
