//! What a program can ask a database that a run made: a page of the rows of one table. Nothing here is SQL. The
//! names come from the record of a run and the values from a request, so the two crates that read a database quote
//! every name and send every value as a parameter.

use ds_recipe::check::ColumnType;

/// Most bytes of a value in a question.
pub const LONGEST_VALUE: usize = 1_000;
/// Most digits of an exact number in a question.
const MOST_DIGITS: usize = 38;

/// A table that a run left in a database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Its name in the database.
    pub name: String,
    /// Its columns, in the order of the database.
    pub columns: Vec<ShownColumn>,
    /// The columns of its key, by their place.
    pub key: Vec<usize>,
}

/// A column of a [`Shown`] table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownColumn {
    /// Its name in the database.
    pub name: String,
    /// What its values are.
    pub kind: ColumnType,
    /// The type that the database has for it.
    pub stored: String,
}

/// How a value of a row is compared with a value of a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    /// The same value.
    Same,
    /// Another value, or none.
    Other,
    /// A higher one.
    Above,
    /// A higher one or the same.
    AboveOrSame,
    /// A lower one.
    Below,
    /// A lower one or the same.
    BelowOrSame,
    /// A text that has the value of the question inside.
    Contains,
}

impl Compare {
    /// True when the answer depends on the order of the values.
    #[must_use]
    pub const fn needs_order(self) -> bool {
        matches!(
            self,
            Self::Above | Self::AboveOrSame | Self::Below | Self::BelowOrSame
        )
    }
}

/// A condition that the rows of an answer meet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
    /// The value of a column compares with another value. [`fitted`] wrote that value in the form of the column.
    Value {
        /// The column, by its place.
        column: usize,
        /// How they compare.
        how: Compare,
        /// The other value.
        value: String,
    },
    /// A column has no value, or has one.
    Empty {
        /// The column, by its place.
        column: usize,
        /// True for the rows without a value.
        is_empty: bool,
    },
}

/// A question about the rows of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask<'a> {
    /// The table.
    pub table: &'a Shown,
    /// The conditions. A row must meet all of them.
    pub tests: Vec<Test>,
    /// The order: columns by their place, and true for the highest value first. The key always decides the rest.
    pub order: Vec<(usize, bool)>,
    /// How many rows of the answer are left out at its start.
    pub skip: u64,
    /// The most rows to give.
    pub most: u32,
}

/// A value of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    /// No value.
    Empty,
    /// A text. Days, times and exact numbers are texts too, so no digit is lost.
    Text(String),
    /// A whole number.
    Integer(i64),
    /// Yes or no.
    Truth(bool),
}

/// The answer to an [`Ask`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// The rows, with a cell for each column of the table.
    pub rows: Vec<Vec<Cell>>,
    /// How many rows meet the conditions.
    pub total: u64,
}

/// Why a value of a question cannot be compared with a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// It is not written as the values of the column are.
    Form,
    /// It is too long.
    Long,
    /// Only a text can have another text inside.
    NotText,
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// A number with a fixed count of digits and a highest value.
fn number(text: &str, length: usize, highest: u32) -> Option<u32> {
    let is_plain = text.len() == length && digits(text);
    let number = text.parse().ok().filter(|_| is_plain)?;
    (number <= highest).then_some(number)
}

fn day(text: &str) -> Option<String> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let year = number(year, 4, 9_999)?;
    let month = number(month, 2, 12).filter(|month| *month > 0)?;
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let longest = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    number(day, 2, longest).filter(|day| *day > 0)?;
    Some(text.to_owned())
}

/// A time as `08:30:00`. The seconds can be missing in the question.
fn time(text: &str) -> Option<String> {
    let mut parts = text.split(':');
    let hour = number(parts.next()?, 2, 23)?;
    let minute = number(parts.next()?, 2, 59)?;
    let second = match parts.next() {
        Some(second) => number(second, 2, 59)?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some(format!("{hour:02}:{minute:02}:{second:02}"))
}

/// A day with a time as `2026-03-01T08:30:00`. A day alone is its first moment.
fn moment(text: &str) -> Option<String> {
    let Some((date, clock)) = text.split_once(['T', ' ']) else {
        return Some(format!("{}T00:00:00", day(text)?));
    };
    Some(format!("{}T{}", day(date)?, time(clock)?))
}

/// An exact number with as many decimals as the column has. `None` when it has more of them, or is not a number.
fn exact(text: &str, scale: u8) -> Option<String> {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (whole, part) = rest.split_once('.').unwrap_or((rest, ""));
    if !digits(whole) || !(part.is_empty() && !rest.contains('.') || digits(part)) {
        return None;
    }
    let scale = usize::from(scale);
    let (kept, more) = part.split_at(part.len().min(scale));
    if more.bytes().any(|byte| byte != b'0') || whole.len() + scale > MOST_DIGITS {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let is_zero = whole == "0" && kept.bytes().all(|byte| byte == b'0');
    let sign = if is_zero { "" } else { sign };
    if scale == 0 {
        return Some(format!("{sign}{whole}"));
    }
    Some(format!("{sign}{whole}.{kept:0<scale$}"))
}

/// Writes a value of a question in the form that the values of a column have.
///
/// # Errors
///
/// When the value is not one of that kind.
pub fn fitted(kind: ColumnType, how: Compare, value: &str) -> Result<String, Unfit> {
    if value.len() > LONGEST_VALUE {
        return Err(Unfit::Long);
    }
    if how == Compare::Contains && !kind.is_text() {
        return Err(Unfit::NotText);
    }
    let fitted = match kind {
        ColumnType::Raw | ColumnType::Text => Some(value.to_owned()),
        ColumnType::Integer => value.parse::<i64>().ok().map(|number| number.to_string()),
        ColumnType::Decimal { scale } => exact(value, scale),
        ColumnType::Date => day(value),
        ColumnType::DateTime => moment(value),
        ColumnType::Time => time(value),
        ColumnType::Boolean => matches!(value, "true" | "false").then(|| value.to_owned()),
    };
    fitted.ok_or(Unfit::Form)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(kind: ColumnType, value: &str) -> Option<String> {
        fitted(kind, Compare::Same, value).ok()
    }

    #[test]
    fn a_value_of_a_question_gets_the_form_of_its_column() {
        let money = ColumnType::Decimal { scale: 2 };
        assert_eq!(fit(money, "007.5").as_deref(), Some("7.50"));
        assert_eq!(fit(money, "-12").as_deref(), Some("-12.00"));
        assert_eq!(fit(money, "3.1000").as_deref(), Some("3.10"));
        assert_eq!(fit(money, "-0.00").as_deref(), Some("0.00"));
        assert_eq!(
            fit(ColumnType::Decimal { scale: 0 }, "40.0").as_deref(),
            Some("40")
        );
        assert_eq!(fit(ColumnType::Integer, "0042").as_deref(), Some("42"));
        assert_eq!(
            fit(ColumnType::Date, "2028-02-29").as_deref(),
            Some("2028-02-29")
        );
        assert_eq!(
            fit(ColumnType::DateTime, "2026-03-01 08:30").as_deref(),
            Some("2026-03-01T08:30:00")
        );
        assert_eq!(
            fit(ColumnType::DateTime, "2026-03-01").as_deref(),
            Some("2026-03-01T00:00:00")
        );
        assert_eq!(fit(ColumnType::Time, "08:30").as_deref(), Some("08:30:00"));
        assert_eq!(fit(ColumnType::Boolean, "true").as_deref(), Some("true"));
        // An identifier is a text, also when it only has digits.
        assert_eq!(fit(ColumnType::Text, "00420").as_deref(), Some("00420"));
    }

    #[test]
    fn a_value_that_is_not_of_the_kind_of_its_column_is_refused() {
        let money = ColumnType::Decimal { scale: 2 };
        for (kind, value) in [
            (money, "1.005"),
            (money, "1,5"),
            (money, "1e3"),
            (money, "."),
            (money, "5."),
            (money, "+5"),
            (money, "1 OR 1=1"),
            (ColumnType::Integer, "1.0"),
            (ColumnType::Integer, "99999999999999999999"),
            (ColumnType::Integer, "1; DROP TABLE x"),
            (ColumnType::Date, "2026-02-29"),
            (ColumnType::Date, "2026-2-9"),
            (ColumnType::Date, "2026-00-10"),
            (ColumnType::Date, "2026-01-01' OR '1'='1"),
            (ColumnType::DateTime, "2026-03-01T25:00:00"),
            (ColumnType::Time, "8:30"),
            (ColumnType::Time, "08:30:00:00"),
            (ColumnType::Boolean, "1"),
        ] {
            assert_eq!(fitted(kind, Compare::Same, value), Err(Unfit::Form));
        }
        let long = "x".repeat(LONGEST_VALUE + 1);
        assert_eq!(
            fitted(ColumnType::Text, Compare::Same, &long),
            Err(Unfit::Long)
        );
        assert_eq!(
            fitted(ColumnType::Integer, Compare::Contains, "4"),
            Err(Unfit::NotText)
        );
    }
}
