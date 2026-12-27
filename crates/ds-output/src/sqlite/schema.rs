//! The only place that writes names and comments into the SQL of SQLite.

use crate::table::{Column, Reference, Table};
use ds_recipe::check::ColumnType;

/// Digits of a number that SQLite gives back exactly. It keeps decimals as binary numbers.
const EXACT_DIGITS: u8 = 15;

/// Quotes a name of a table or a column.
pub(super) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Writes a text as a comment until the end of the line.
fn comment(text: &str) -> String {
    let clean = text.replace(
        |letter: char| letter.is_control() || matches!(letter, '\u{2028}' | '\u{2029}'),
        " ",
    );
    format!(" -- {}", clean.trim())
}

/// How SQLite keeps a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kept {
    Text,
    Integer,
    Real,
    /// 0 or 1.
    Boolean,
}

impl Kept {
    pub(super) const fn of(column: &Column) -> Self {
        Self::with(column.kind, column.digits)
    }

    const fn with(kind: ColumnType, digits: u8) -> Self {
        match kind {
            ColumnType::Integer => Self::Integer,
            ColumnType::Decimal { .. } if digits <= EXACT_DIGITS => Self::Real,
            ColumnType::Boolean => Self::Boolean,
            _ => Self::Text,
        }
    }
}

/// The name of the type that a column has. The names are the ones that the usual libraries know, and SQLite itself only
/// looks at the condition of the column. `digits` is the length of the longest exact number.
#[must_use]
pub fn stored(kind: ColumnType, digits: u8) -> String {
    let name = match (kind, Kept::with(kind, digits)) {
        (ColumnType::Decimal { scale }, Kept::Real) => {
            return format!("DECIMAL({EXACT_DIGITS}, {scale})");
        }
        // SQLite would lose the last digits of the other exact numbers.
        (ColumnType::Raw | ColumnType::Text | ColumnType::Decimal { .. }, _) => "TEXT",
        (ColumnType::Integer, _) => "INTEGER",
        (ColumnType::Date, _) => "DATE",
        (ColumnType::DateTime, _) => "DATETIME",
        (ColumnType::Time, _) => "TIME",
        (ColumnType::Boolean, _) => "BOOLEAN",
    };
    name.to_owned()
}

/// The condition that all values of a column meet.
fn condition(column: &Column) -> Option<String> {
    let name = quoted(&column.name);
    let fraction = |from: u8| {
        format!(
            "(length({name}) = {} OR (substr({name}, {from}) GLOB '.[0-9]*' AND substr({name}, {}) NOT GLOB '*[^0-9]*'))",
            from - 1,
            from + 1
        )
    };
    match (column.kind, Kept::of(column)) {
        (ColumnType::Integer, _) => Some(format!("typeof({name}) IN ('integer', 'null')")),
        // A list of three makes SQLite build an index for each statement, and three times the work.
        (ColumnType::Decimal { .. }, Kept::Real) => {
            Some(format!("typeof({name}) NOT IN ('text', 'blob')"))
        }
        (ColumnType::Raw | ColumnType::Text | ColumnType::Decimal { .. }, _) => None,
        (ColumnType::Date, _) => Some(format!("{name} IS date({name})")),
        (ColumnType::DateTime, _) => Some(format!(
            "substr({name}, 1, 19) IS strftime('%Y-%m-%dT%H:%M:%S', substr({name}, 1, 19)) AND {}",
            fraction(20)
        )),
        (ColumnType::Time, _) => Some(format!(
            "substr({name}, 1, 8) IS time(substr({name}, 1, 8)) AND {}",
            fraction(9)
        )),
        (ColumnType::Boolean, _) => Some(format!("{name} IN (0, 1)")),
    }
}

fn list<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.map(|name| quoted(name)).collect();
    names.join(", ")
}

/// The columns of a reference.
fn columns(table: &Table, reference: &Reference) -> String {
    let columns = reference.columns.iter();
    list(columns.filter_map(|place| Some(&table.columns.get(*place)?.name)))
}

/// The statements that create the indexes of a table. SQLite makes the one of the key by itself.
pub(super) fn indexes(table: &Table) -> Vec<String> {
    let references = table.references.iter();
    let index = |reference: &Reference| {
        let name = reference.index.as_deref()?;
        let columns = reference.columns.iter();
        let columns = columns.filter_map(|place| Some(&table.columns.get(*place)?.name));
        Some(index_on(name, &table.name, columns))
    };
    references.filter_map(index).collect()
}

/// The statement that creates an index. SQLite keeps this text, so it also says if an index is one of these.
pub(super) fn index_on<'a>(
    name: &str,
    table: &str,
    columns: impl Iterator<Item = &'a String>,
) -> String {
    let (name, table) = (quoted(name), quoted(table));
    format!("CREATE INDEX {name} ON {table} ({})", list(columns))
}

/// The statement that creates a table. SQLite has no comments of its own, but it keeps this text with the ones inside.
pub(super) fn create(table: &Table) -> String {
    let mut lines: Vec<(String, Option<String>)> = Vec::with_capacity(table.columns.len() + 2);
    if let Some(name) = &table.generated {
        let note = "a number that DataSmith gave to each row".to_owned();
        lines.push((format!("{} INTEGER NOT NULL", quoted(name)), Some(note)));
    }
    for (place, column) in table.columns.iter().enumerate() {
        let kind = stored(column.kind, column.digits);
        let mut line = format!("{} {kind}", quoted(&column.name));
        // SQLite accepts empty cells in most keys if nobody says this.
        if column.required || table.key.contains(&place) {
            line.push_str(" NOT NULL");
        }
        if let Some(check) = condition(column) {
            line.push_str(&format!(" CHECK ({check})"));
        }
        lines.push((line, column.comment.clone()));
    }
    let key: Vec<String> = match &table.generated {
        Some(name) => vec![quoted(name)],
        None => {
            let columns = table
                .key
                .iter()
                .filter_map(|place| table.columns.get(*place));
            columns.map(|column| quoted(&column.name)).collect()
        }
    };
    if !key.is_empty() {
        lines.push((format!("PRIMARY KEY ({})", key.join(", ")), None));
    }
    for reference in &table.references {
        let line = format!(
            "FOREIGN KEY ({}) REFERENCES {} ({})",
            columns(table, reference),
            quoted(&reference.table),
            list(reference.key.iter())
        );
        lines.push((line, None));
    }
    let mut sql = format!("CREATE TABLE {} (\n", quoted(&table.name));
    if let Some(text) = &table.comment {
        sql.push_str(&format!(" {}\n", comment(text)));
    }
    let last = lines.len().saturating_sub(1);
    for (place, (line, note)) in lines.iter().enumerate() {
        let end = if place == last { "" } else { "," };
        let note = note.as_deref().map(comment).unwrap_or_default();
        sql.push_str(&format!("  {line}{end}{note}\n"));
    }
    sql.push(')');
    sql
}
