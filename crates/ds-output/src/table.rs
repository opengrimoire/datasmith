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
    /// Its name as the person sees it.
    pub title: String,
    /// What a developer needs to know about it.
    pub comment: Option<String>,
    /// Its columns, without the generated one.
    pub columns: Vec<Column>,
    /// The name of a column with a number for each row, which goes first and is the key.
    pub generated: Option<String>,
    /// The columns of the key, by their place.
    pub key: Vec<usize>,
    /// The columns whose values are the key of another table.
    pub references: Vec<Reference>,
}

impl Table {
    /// True when the values of its rows say which row is the same as another one.
    #[must_use]
    pub const fn has_own_key(&self) -> bool {
        self.generated.is_none() && !self.key.is_empty()
    }
}

/// Columns that refer to a row of another table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// The columns, by their place.
    pub columns: Vec<usize>,
    /// The name of the other table.
    pub table: String,
    /// The names of the columns of its key, in the same order.
    pub key: Vec<String>,
    /// The name of an index for these columns, when the key of their own table does not start with them.
    pub index: Option<String>,
}

/// A column to create.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The column of the recipe.
    pub id: ColumnId,
    /// Its name in the database.
    pub name: String,
    /// Its name as the person sees it.
    pub title: String,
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
    let mut tables: Vec<Table> = tables
        .filter_map(|(table, name)| {
            Some(describe(table, name, states(table.id)?, |place| {
                digits(table.id, place)
            }))
        })
        .collect();
    let links: Vec<Link> = recipe
        .relations
        .iter()
        .filter_map(|relation| {
            let from = tables.iter().position(|table| table.id == relation.from)?;
            let to = tables.iter().position(|table| table.id == relation.to)?;
            let last = &states(relation.from)?.last;
            let place = |id: &ColumnId| last.iter().position(|column| column.id == *id);
            let columns: Vec<usize> = relation.columns.iter().map(place).collect::<Option<_>>()?;
            let same = tables.get(to)?.key.len() == columns.len();
            same.then_some(Link { from, columns, to })
        })
        .collect();
    same_digits(&mut tables, &links);
    refer(&mut tables, links);
    tables
}

/// A relation by the places of its tables and columns.
struct Link {
    from: usize,
    columns: Vec<usize>,
    to: usize,
}

/// Two columns that refer to each other are kept in the same way, so they have the same digits.
fn same_digits(tables: &mut [Table], links: &[Link]) {
    // A key can refer to another key, so a change can go on to the next relation.
    for link in links.iter().flat_map(|_| links) {
        for (place, own) in link.columns.iter().enumerate() {
            let other = tables.get(link.to).and_then(|table| table.key.get(place));
            let pair = [(link.from, Some(*own)), (link.to, other.copied())];
            let of = |(table, column): (usize, Option<usize>)| -> Option<u8> {
                Some(tables.get(table)?.columns.get(column?)?.digits)
            };
            let most = pair.into_iter().filter_map(of).max().unwrap_or_default();
            for (table, column) in pair {
                let columns = tables.get_mut(table).map(|table| &mut table.columns);
                let found = columns
                    .zip(column)
                    .and_then(|(all, place)| all.get_mut(place));
                if let Some(found) = found {
                    found.digits = most;
                }
            }
        }
    }
}

/// Writes the relations into their tables. An index shares its names with the tables.
fn refer(tables: &mut [Table], links: Vec<Link>) {
    let names_of = |table: &Table, places: &[usize]| -> Vec<String> {
        let columns = places.iter().filter_map(|place| table.columns.get(*place));
        columns.map(|column| column.name.clone()).collect()
    };
    let wanted: Vec<String> = links
        .iter()
        .filter_map(|link| {
            let table = tables.get(link.from)?;
            Some(format!(
                "{}_{}",
                table.name,
                names_of(table, &link.columns).join("_")
            ))
        })
        .collect();
    let taken = tables.iter().map(|table| table.name.as_str());
    let indexes = names(taken.chain(wanted.iter().map(String::as_str)), "index_1");
    let indexes: Vec<String> = indexes.into_iter().skip(tables.len()).collect();
    for (link, index) in links.into_iter().zip(indexes) {
        let Some(other) = tables.get(link.to) else {
            continue;
        };
        let (table, key) = (other.name.clone(), names_of(other, &other.key));
        if let Some(own) = tables.get_mut(link.from) {
            let has_index = own.key.starts_with(&link.columns)
                || own
                    .references
                    .iter()
                    .any(|known| known.columns == link.columns);
            own.references.push(Reference {
                columns: link.columns,
                table,
                key,
                index: (!has_index).then_some(index),
            });
        }
    }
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
                id: column.id,
                comment: comment(&name, header, note(Some(column.id))),
                name,
                title: column.name.clone(),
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
        title: table.name.clone(),
        columns,
        generated,
        key,
        references: Vec::new(),
    }
}

/// The name that a person knows, when it is another one, and their note.
fn comment(name: &str, known: &str, note: Option<&str>) -> Option<String> {
    let parts = [Some(known).filter(|known| *known != name), note];
    let text = parts.into_iter().flatten().collect::<Vec<_>>().join(": ");
    Some(text).filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{Column, Link, Table, refer, same_digits};
    use ds_recipe::check::ColumnType;
    use ds_recipe::ids::{ColumnId, TableId};

    fn table(id: u32, name: &str, columns: &[(&str, u8)], key: Vec<usize>) -> Table {
        let columns = columns.iter().zip(1..).map(|((name, digits), id)| Column {
            id: ColumnId(id),
            name: (*name).to_owned(),
            title: (*name).to_owned(),
            comment: None,
            kind: ColumnType::Decimal { scale: 2 },
            digits: *digits,
            required: false,
        });
        Table {
            id: TableId(id),
            name: name.to_owned(),
            title: name.to_owned(),
            comment: None,
            columns: columns.collect(),
            generated: None,
            key,
            references: Vec::new(),
        }
    }

    #[test]
    fn a_relation_has_the_names_of_the_database_and_one_index() {
        let mut tables = [
            table(1, "sales", &[("customer", 18), ("city", 3)], vec![1, 0]),
            table(2, "customers", &[("code", 4)], vec![0]),
            table(3, "sales_customer", &[("code", 2)], vec![0]),
        ];
        let link = |from, columns: &[usize], to| Link {
            from,
            columns: columns.to_vec(),
            to,
        };
        let links = vec![
            link(1, &[0], 2),
            link(0, &[0], 1),
            link(0, &[0], 2),
            link(0, &[1], 2),
        ];
        same_digits(&mut tables, &links);
        let digits = tables.each_ref().map(|table| table.columns[0].digits);
        // A value is kept in the same way in all of them.
        assert_eq!(digits, [18, 18, 18]);
        refer(&mut tables, links);
        let [sales, customers, _] = tables;
        let indexes = |table: &Table| -> Vec<Option<String>> {
            let references = table.references.iter();
            references.map(|one| one.index.clone()).collect()
        };
        // The name is taken by a table, the second relation has the same column, and the key starts with the city.
        let name = Some("sales_customer_2".to_owned());
        assert_eq!(indexes(&sales), [name, None, None]);
        assert_eq!(indexes(&customers), [None]);
        let first = &sales.references[0];
        assert_eq!(
            (first.table.as_str(), first.key.as_slice()),
            ("customers", ["code".to_owned()].as_slice())
        );
    }
}
