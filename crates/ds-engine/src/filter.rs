//! Conditions about a row, as SQL that is always true or false.

use crate::rows::Problem;
use crate::table::{Cell, Maker};
use crate::work::Work;
use ds_recipe::cells::{State, holds};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, StepId, ValueId};
use ds_recipe::private::{Private, Value};
use ds_recipe::recipe::Condition;
use std::fmt::{self, Debug, Formatter};

/// SQL with a mark for each parameter, and the parameters in the same order.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Sql {
    pub(crate) text: String,
    pub(crate) values: Vec<String>,
}

/// It says how many parameters there are, and never their values.
impl Debug for Sql {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Sql({:?}, {})", self.text, self.values.len())
    }
}

impl Sql {
    /// Everything that decides its result, for a name.
    pub(crate) fn parts(&self) -> Vec<&[u8]> {
        let mut parts = vec![self.text.as_bytes()];
        parts.extend(self.values.iter().map(String::as_bytes));
        parts
    }

    pub(crate) fn add(&mut self, other: &Self) {
        self.text.push_str(&other.text);
        self.values.extend_from_slice(&other.values);
    }

    pub(crate) fn push(&mut self, text: &str) {
        self.text.push_str(text);
    }
}

impl From<String> for Sql {
    fn from(text: String) -> Self {
        Self {
            text,
            values: Vec::new(),
        }
    }
}

/// The type of the engine for a column.
pub(crate) fn sql_type(kind: ColumnType) -> String {
    match kind {
        ColumnType::Raw | ColumnType::Text => "VARCHAR".to_owned(),
        ColumnType::Integer => "BIGINT".to_owned(),
        ColumnType::Decimal { scale } => format!("DECIMAL(38, {scale})"),
        ColumnType::Date => "DATE".to_owned(),
        ColumnType::DateTime => "TIMESTAMP".to_owned(),
        ColumnType::Time => "TIME".to_owned(),
        ColumnType::Boolean => "BOOLEAN".to_owned(),
    }
}

/// Writes a condition. `maker` gives the cells of a column as they are before the step.
pub(crate) fn condition(
    condition: &Condition,
    step: StepId,
    maker: &mut Maker<'_, '_>,
) -> Result<Sql, Problem> {
    let present = |cell: &Cell| format!("({} = {})", cell.state, State::Value.number());
    Ok(match condition {
        Condition::All { of } => join(of, " AND ", step, maker)?,
        Condition::Any { of } => join(of, " OR ", step, maker)?,
        Condition::Empty { column } => format!("(NOT {})", present(&maker.cell(*column)?)).into(),
        Condition::NotEmpty { column } => present(&maker.cell(*column)?).into(),
        Condition::OneOf { column, values } => {
            let list = texts(maker.private(), *values, step)?;
            compare(*column, "IN", list, step, maker)?
        }
        Condition::NotOneOf { column, values } => {
            let list = texts(maker.private(), *values, step)?;
            let mut sql = Sql::from("(NOT ".to_owned());
            sql.add(&compare(*column, "IN", list, step, maker)?);
            sql.push(")");
            sql
        }
        Condition::AtLeast { column, limit } => {
            let limit = text(maker.private(), *limit, step)?;
            compare(*column, ">=", vec![limit], step, maker)?
        }
        Condition::AtMost { column, limit } => {
            let limit = text(maker.private(), *limit, step)?;
            compare(*column, "<=", vec![limit], step, maker)?
        }
        Condition::Contains { column, text: part } => {
            let good = maker.private().values.get(part);
            if !good.is_some_and(Value::can_be_searched) {
                return Err(Problem::NeedsValues(step));
            }
            let part = text(maker.private(), *part, step)?;
            let mut sql = Sql::from("(".to_owned());
            sql.add(&maker.cell_contains(*column, &part)?.value);
            sql.push(" = 'true')");
            sql
        }
    })
}

/// An empty list of parts cannot come from a checked recipe. All of nothing is true, and any of nothing is false.
fn join(
    parts: &[Condition],
    word: &str,
    step: StepId,
    maker: &mut Maker<'_, '_>,
) -> Result<Sql, Problem> {
    let mut sql = Sql::from("(".to_owned());
    for (place, part) in parts.iter().enumerate() {
        if place > 0 {
            sql.push(word);
        }
        sql.add(&condition(part, step, maker)?);
    }
    if parts.is_empty() {
        sql.push(if word == " AND " { "true" } else { "false" });
    }
    sql.push(")");
    Ok(sql)
}

/// Compares a column with values of its own type. A cell without a value is false.
fn compare(
    column: ColumnId,
    operator: &str,
    values: Vec<String>,
    step: StepId,
    maker: &mut Maker<'_, '_>,
) -> Result<Sql, Problem> {
    let cell = maker.cell(column)?;
    let kind = sql_type(cell.kind);
    let mut sql = Sql::from("coalesce(TRY_CAST(".to_owned());
    for value in &values {
        if !fits(maker.work(), value, cell.kind)? {
            return Err(Problem::Value(step));
        }
    }
    if values.is_empty() {
        return Ok("false".to_owned().into());
    }
    let mark = format!("TRY_CAST(? AS {kind})");
    let marks = vec![mark; values.len()].join(", ");
    let right = if operator == "IN" {
        format!("({marks})")
    } else {
        marks
    };
    sql.add(&cell.value);
    sql.push(&format!(" AS {kind}) {operator} {right}, false)"));
    sql.values.extend(values);
    Ok(sql)
}

/// True when a limit or a part of a list is exactly a value of the column. The engine would round it in silence.
fn fits(work: &Work, value: &str, kind: ColumnType) -> Result<bool, Problem> {
    let decimals = value
        .split_once('.')
        .map_or(0, |(_, decimals)| decimals.trim_end_matches('0').len());
    let exact = match kind {
        ColumnType::Decimal { scale } => decimals <= usize::from(scale),
        _ => true,
    };
    if !exact || !holds(kind, value) {
        return Ok(false);
    }
    let sql = format!("SELECT TRY_CAST(? AS {}) IS NOT NULL", sql_type(kind));
    let fits = work.connection().query_row(&sql, [value], |row| row.get(0));
    Ok(fits.map_err(crate::EngineError::from)?)
}

pub(crate) fn texts(private: &Private, id: ValueId, step: StepId) -> Result<Vec<String>, Problem> {
    match private.values.get(&id) {
        Some(Value::Texts(texts)) => Ok(texts.clone()),
        _ => Err(Problem::NeedsValues(step)),
    }
}

fn text(private: &Private, id: ValueId, step: StepId) -> Result<String, Problem> {
    match private.values.get(&id) {
        Some(Value::Text(text)) => Ok(text.clone()),
        _ => Err(Problem::NeedsValues(step)),
    }
}
