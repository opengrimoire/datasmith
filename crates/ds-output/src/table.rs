//! What a table of a database is, before it has the form of one kind of database.

use crate::names::names;
use ds_recipe::check::{ColumnType, States};
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::{self, Key, Recipe};

/// A table to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The table of the recipe.
    pub id: TableId,
    /// Its name in the database.
    pub name: String,
    /// What a developer needs to know about it.
    pub comment: Option<String>,
    /// Its columns, without the generated one.
    pub columns: Vec<Column>,
    /// The name of a column with a number for each row, which goes first and is the key.
    pub generated: Option<String>,
    /// The columns of the key, by their place.
    pub key: Vec<usize>,
}

/// A column to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Its name in the database.
    pub name: String,
    /// What a developer needs to know about it, such as its header in the file.
    pub comment: Option<String>,
    /// What its values are.
    pub kind: ColumnType,
    /// Digits of the longest exact number, with its decimals. Other types do not use it.
    pub digits: u8,
    /// True when every row has a value.
    pub required: bool,
}

/// Describes the tables of a recipe, in its order. `states` gives the columns of a table, and `digits` the digits of
/// the longest exact number in each of them.
#[must_use]
pub fn tables<'a>(
    recipe: &Recipe,
    states: impl Fn(TableId) -> Option<&'a States>,
    digits: impl Fn(TableId, usize) -> u8,
) -> Vec<Table> {
    let made = names(
        recipe.tables.iter().map(|table| table.name.as_str()),
        "table_1",
    );
    let tables = recipe.tables.iter().zip(made);
    tables
        .filter_map(|(table, name)| {
            Some(describe(table, name, states(table.id)?, |place| {
                digits(table.id, place)
            }))
        })
        .collect()
}

fn describe(
    table: &recipe::Table,
    name: String,
    states: &States,
    digits: impl Fn(usize) -> u8,
) -> Table {
    let generated = match &table.key {
        Some(Key::Generated { column }) => Some(column.name.as_str()),
        Some(Key::Columns { .. }) | None => None,
    };
    let seen = states.last.iter().map(|column| column.name.as_str());
    let mut made = names(generated.into_iter().chain(seen), "column_1").into_iter();
    let generated = generated.and_then(|_| made.next());
    let note = |column: Option<ColumnId>| {
        let mut notes = table.notes.iter();
        notes
            .find(|note| note.column == column)
            .map(|note| note.text.as_str())
    };
    let columns: Vec<Column> = states
        .last
        .iter()
        .zip(made)
        .enumerate()
        .map(|(place, (column, name))| {
            // A renamed column still says what its header was.
            let first = states.start.iter().find(|known| known.id == column.id);
            let header = first.map_or(column.name.as_str(), |known| known.name.as_str());
            Column {
                comment: comment(&name, header, note(Some(column.id))),
                name,
                kind: column.kind,
                digits: digits(place),
                required: table.required.contains(&column.id),
            }
        })
        .collect();
    let key = match &table.key {
        Some(Key::Columns { columns: key }) => key
            .iter()
            .filter_map(|id| states.last.iter().position(|column| column.id == *id))
            .collect(),
        Some(Key::Generated { .. }) | None => Vec::new(),
    };
    Table {
        id: table.id,
        comment: comment(&name, &table.name, note(None)),
        name,
        columns,
        generated,
        key,
    }
}

/// The name that a person knows, when it is another one, and their note.
fn comment(name: &str, known: &str, note: Option<&str>) -> Option<String> {
    let parts = [Some(known).filter(|known| *known != name), note];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join(": ");
    Some(text).filter(|text| !text.is_empty())
}
