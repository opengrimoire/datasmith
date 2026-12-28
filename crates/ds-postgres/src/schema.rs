//! The only place that writes names, types and tables as SQL for Postgres.

use ds_output::table::{Reference, Table};
use ds_recipe::check::ColumnType;

/// The columns that a table of Postgres can have. The rows wait in a table with three more.
pub(crate) const MOST_COLUMNS: usize = 1_597;
/// The digits of each exact number. It is always the same, so a longer number does not change the structure.
const DIGITS: u8 = 38;

/// Quotes a name. A name with a zero byte cannot exist, and the byte would end the statement.
pub(crate) fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\0', "").replace('"', "\"\""))
}

/// Writes a text as a value. The connection always reads a backslash as a normal letter.
pub(crate) fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\0', "").replace('\'', "''"))
}

/// Writes a list of texts as one value.
pub(crate) fn literals<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    let texts: Vec<String> = texts.into_iter().map(literal).collect();
    format!("ARRAY[{}]::text[]", texts.join(", "))
}

/// A name with its schema.
pub(crate) fn at(schema: &str, name: &str) -> String {
    format!("{}.{}", quoted(schema), quoted(name))
}

/// Several names in a row.
pub(crate) fn list<'a>(names: impl IntoIterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.into_iter().map(|name| quoted(name)).collect();
    names.join(", ")
}

/// The type of a column, with the words that the server uses when it describes a table.
#[must_use]
pub fn stored(kind: ColumnType) -> String {
    match kind {
        ColumnType::Raw | ColumnType::Text => "text".to_owned(),
        ColumnType::Integer => "bigint".to_owned(),
        ColumnType::Decimal { scale } => format!("numeric({DIGITS},{scale})"),
        ColumnType::Date => "date".to_owned(),
        ColumnType::DateTime => "timestamp without time zone".to_owned(),
        ColumnType::Time => "time without time zone".to_owned(),
        ColumnType::Boolean => "boolean".to_owned(),
    }
}

/// The text of a value, in the same writing that the values of the files have.
pub(crate) fn text(value: &str, kind: ColumnType) -> String {
    match kind {
        ColumnType::DateTime => format!("replace({value}::text, ' ', 'T')"),
        _ => format!("{value}::text"),
    }
}

/// A column as the server must describe it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Described {
    pub name: String,
    pub kind: String,
    pub required: bool,
}

impl Described {
    /// The column as a line of the structure.
    pub(crate) fn line(&self) -> String {
        let end = if self.required { " not null" } else { "" };
        format!("column {} {}{end}", quoted(&self.name), self.kind)
    }
}

/// The columns of a table, with the generated one.
pub(crate) fn columns(table: &Table) -> Vec<Described> {
    let generated = table.generated.iter().map(|name| Described {
        name: name.clone(),
        kind: stored(ColumnType::Integer),
        required: true,
    });
    let own = table.columns.iter().enumerate();
    let own = own.map(|(place, column)| Described {
        name: column.name.clone(),
        kind: stored(column.kind),
        required: column.required || table.key.contains(&place),
    });
    generated.chain(own).collect()
}

/// The names of the columns of the key.
pub(crate) fn key(table: &Table) -> Vec<String> {
    match &table.generated {
        Some(name) => vec![name.clone()],
        None => named(table, &table.key),
    }
}

/// The names of columns by their places.
pub(crate) fn named(table: &Table, places: &[usize]) -> Vec<String> {
    let columns = places.iter().filter_map(|place| table.columns.get(*place));
    columns.map(|column| column.name.clone()).collect()
}

/// The statement that creates a table, without its references.
pub(crate) fn create(schema: &str, table: &Table) -> String {
    let mut lines: Vec<String> = columns(table)
        .iter()
        .map(|column| {
            let end = if column.required { " NOT NULL" } else { "" };
            format!("{} {}{end}", quoted(&column.name), column.kind)
        })
        .collect();
    let key = key(table);
    if !key.is_empty() {
        lines.push(format!("PRIMARY KEY ({})", list(&key)));
    }
    format!(
        "CREATE TABLE {} ({})",
        at(schema, &table.name),
        lines.join(", ")
    )
}

/// The statements that connect a table with the others. They go after the rows, because then the server checks all rows
/// at one time. Postgres gives the names, so they are free and short enough.
pub(crate) fn connect(schema: &str, table: &Table) -> Vec<String> {
    let name = at(schema, &table.name);
    let mut all = Vec::new();
    for reference in &table.references {
        let Reference {
            columns,
            table: other,
            key,
            index,
        } = reference;
        let own = list(&named(table, columns));
        if index.is_some() {
            all.push(format!("CREATE INDEX ON {name} ({own})"));
        }
        all.push(format!(
            "ALTER TABLE {name} ADD FOREIGN KEY ({own}) REFERENCES {} ({})",
            at(schema, other),
            list(key)
        ));
    }
    all
}

/// The statements that explain a table and its columns to a developer. An old text goes away when there is no new one.
pub(crate) fn notes(table: &Table) -> Vec<(Option<String>, Option<String>)> {
    let own = [(None, table.comment.clone())];
    let number = table.generated.as_ref().map(|name| {
        let text = "a number that DataSmith gave to each row".to_owned();
        (Some(name.clone()), Some(text))
    });
    let columns = table.columns.iter();
    let columns = columns.map(|column| (Some(column.name.clone()), column.comment.clone()));
    own.into_iter().chain(number).chain(columns).collect()
}

/// The statement that writes a comment, or takes it away. `table` is a complete name in quotes.
pub(crate) fn note(table: &str, column: Option<&str>, text: Option<&str>) -> String {
    let text = text.map_or_else(|| "NULL".to_owned(), literal);
    match column {
        Some(column) => format!("COMMENT ON COLUMN {table}.{} IS {text}", quoted(column)),
        None => format!("COMMENT ON TABLE {table} IS {text}"),
    }
}

/// The places of tables, so that each one comes after those it refers to.
pub(crate) fn in_order(tables: &[Table]) -> Vec<usize> {
    let mut order: Vec<usize> = Vec::with_capacity(tables.len());
    while order.len() < tables.len() {
        let before = order.len();
        for (place, table) in tables.iter().enumerate() {
            let mut others = table.references.iter().filter_map(|reference| {
                let other = tables
                    .iter()
                    .position(|other| other.name == reference.table)?;
                (other != place).then_some(other)
            });
            if !order.contains(&place) && others.all(|other| order.contains(&other)) {
                order.push(place);
            }
        }
        if order.len() == before {
            // A recipe has no circles. The server refuses the rows if that is ever not so.
            let rest: Vec<usize> = (0..tables.len())
                .filter(|place| !order.contains(place))
                .collect();
            order.extend(rest);
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::{at, literal, literals, quoted};

    #[test]
    fn a_name_cannot_leave_its_quotes() {
        assert_eq!(quoted("plain"), "\"plain\"");
        assert_eq!(
            quoted("a\"; DROP TABLE b; --"),
            "\"a\"\"; DROP TABLE b; --\""
        );
        assert_eq!(quoted("a\0\"b"), "\"a\"\"b\"");
        assert_eq!(at("s\"", "t"), "\"s\"\"\".\"t\"");
    }

    #[test]
    fn a_text_cannot_leave_its_quotes() {
        assert_eq!(literal("it's \\' \0'"), "'it''s \\'' '''");
        assert_eq!(literals(["a", "b'"]), "ARRAY['a', 'b''']::text[]");
        assert_eq!(literals([]), "ARRAY[]::text[]");
    }
}
