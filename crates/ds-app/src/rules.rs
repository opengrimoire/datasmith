//! Rules as a person writes them: what must be true for the values of a column or for the rows of a table.

use crate::Problem;
use crate::steps::MOST_VALUES;
use ds_recipe::cells::value_of;
use ds_recipe::check::Column;
use ds_recipe::ids::{ColumnId, TableId, ValueId};
use ds_recipe::private::{Private, Value};
use ds_recipe::recipe::Rule;
use ds_recipe::rules::shape;
use ds_run::propose::Keep;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// What must be true. Numbers have a point for the decimals and no other marks, and days start with the year.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RuleInput {
    /// Every cell has a value.
    NotEmpty {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// No two rows say the same in these columns.
    Unique {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// The value is between two limits, and both of them are good values. One of them can be open.
    Range {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The smallest good value.
        least: Option<String>,
        /// The largest good value.
        most: Option<String>,
    },
    /// The value is one of these.
    List {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The values.
        values: Vec<String>,
    },
    /// The text is written like one of these examples.
    Like {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The examples. Only their shapes stay: `Ab-12` and `Xy-90` are the same example.
        shapes: Vec<String>,
    },
    /// The text is written like an email address.
    Email {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// The value is in a column of another table.
    Exists {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The other table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// Its column.
        #[cfg_attr(test, ts(as = "String"))]
        there: ColumnId,
    },
}

/// What a rule looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RuleKind {
    /// Every cell has a value.
    NotEmpty,
    /// No two rows say the same.
    Unique,
    /// The value is between two limits.
    Range,
    /// The value is one of a list.
    List,
    /// The text has a shape.
    Like,
    /// The text is an email address.
    Email,
    /// The value is in another table.
    Exists,
}

impl From<&Rule> for RuleKind {
    fn from(rule: &Rule) -> Self {
        match rule {
            Rule::NotEmpty { .. } => Self::NotEmpty,
            Rule::Unique { .. } => Self::Unique,
            Rule::Range { .. } => Self::Range,
            Rule::List { .. } => Self::List,
            Rule::Like { .. } => Self::Like,
            Rule::Email { .. } => Self::Email,
            Rule::Exists { .. } => Self::Exists,
        }
    }
}

impl RuleInput {
    /// The rule for the recipe. Its values stay in the private part.
    pub(crate) fn write(&self, kinds: &[Column], keep: &mut Keep<'_>) -> Result<Rule, Problem> {
        let value = |column: &ColumnId, text: &String| {
            let kind = kinds.iter().find(|kind| kind.id == *column);
            let kind = kind.ok_or(Problem::NotThere)?.kind;
            let value = value_of(kind, text).filter(|value| !value.is_empty());
            value.ok_or(Problem::BadValue)
        };
        let mut texts = |mut found: Vec<String>| {
            let mut seen = HashSet::new();
            found.retain(|text| seen.insert(text.clone()));
            if found.is_empty() || found.len() > MOST_VALUES {
                return Err(Problem::BadValue);
            }
            Ok(keep(Value::Texts(found))?)
        };
        Ok(match self {
            Self::NotEmpty { column } => Rule::NotEmpty { column: *column },
            Self::Unique { columns } if columns.is_empty() => return Err(Problem::BadValue),
            Self::Unique { columns } => Rule::Unique {
                columns: columns.clone(),
            },
            Self::Range {
                least: None,
                most: None,
                ..
            } => return Err(Problem::BadValue),
            Self::Range {
                column,
                least,
                most,
            } => {
                let mut limit = |text: &Option<String>| -> Result<Option<ValueId>, Problem> {
                    let Some(text) = text else { return Ok(None) };
                    Ok(Some(keep(Value::Text(value(column, text)?))?))
                };
                Rule::Range {
                    column: *column,
                    least: limit(least)?,
                    most: limit(most)?,
                }
            }
            Self::List { column, values } => {
                let values = values.iter().map(|text| value(column, text));
                Rule::List {
                    column: *column,
                    values: texts(values.collect::<Result<_, _>>()?)?,
                }
            }
            Self::Like { column, shapes } => {
                if shapes.iter().any(|text| text.trim().is_empty()) {
                    return Err(Problem::BadValue);
                }
                Rule::Like {
                    column: *column,
                    shapes: texts(shapes.iter().map(|text| shape(text)).collect())?,
                }
            }
            Self::Email { column } => Rule::Email { column: *column },
            Self::Exists {
                column,
                table,
                there,
            } => Rule::Exists {
                column: *column,
                table: *table,
                there: *there,
            },
        })
    }

    /// A rule as a person writes it.
    pub(crate) fn read(rule: &Rule, private: &Private) -> Result<Self, Problem> {
        let texts = |id| match private.values.get(id) {
            Some(Value::Texts(texts)) => Ok(texts.clone()),
            _ => Err(Problem::NeedsValues),
        };
        let limit = |id: &Option<ValueId>| match id.as_ref().map(|id| private.values.get(id)) {
            None => Ok(None),
            Some(Some(Value::Text(text))) => Ok(Some(text.clone())),
            Some(_) => Err(Problem::NeedsValues),
        };
        Ok(match rule {
            Rule::NotEmpty { column } => Self::NotEmpty { column: *column },
            Rule::Unique { columns } => Self::Unique {
                columns: columns.clone(),
            },
            Rule::Range {
                column,
                least,
                most,
            } => Self::Range {
                column: *column,
                least: limit(least)?,
                most: limit(most)?,
            },
            Rule::List { column, values } => Self::List {
                column: *column,
                values: texts(values)?,
            },
            Rule::Like { column, shapes } => Self::Like {
                column: *column,
                shapes: texts(shapes)?,
            },
            Rule::Email { column } => Self::Email { column: *column },
            Rule::Exists {
                column,
                table,
                there,
            } => Self::Exists {
                column: *column,
                table: *table,
                there: *there,
            },
        })
    }
}
