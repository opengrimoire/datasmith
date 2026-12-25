//! Measures the proposed tables, keys and relations of a case.

use crate::truth::{Column, Kind, Table, Truth};
use ds_model::structure::{
    ColumnFacts, Evidence, Overlap, Place, Repetition, Spread, TableFacts, key, relations,
    same_tables, splits,
};
use ds_recipe::reading::Reading;
use ds_recipe::reading::number::Mark;
use ds_recipe::words::plain;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::convert::Infallible;

/// What the proposal has in common with the truth.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Structure {
    /// Tables, keys and relations of the truth.
    pub all: usize,
    /// The part that was proposed.
    pub found: usize,
    /// What was not proposed.
    pub missed: Vec<String>,
    /// Proposals that the truth does not have.
    pub extra: Vec<String>,
}

/// Counts in memory. The app does the same with queries.
struct Memory<'a>(&'a [Table]);

type Value<'a> = Vec<&'a str>;

impl<'a> Memory<'a> {
    /// The values of the rows where no column is empty.
    fn values(&self, place: &'a Place) -> impl Iterator<Item = Value<'a>> + use<'a> {
        let rows = self.0.get(place.table).map(|table| table.rows.as_slice());
        rows.unwrap_or_default().iter().filter_map(|row| {
            place
                .columns
                .iter()
                .map(|&column| row.get(column)?.as_deref())
                .collect()
        })
    }
}

impl Evidence for Memory<'_> {
    type Error = Infallible;

    fn spread(&mut self, place: &Place) -> Result<Spread, Infallible> {
        let values: Vec<Value> = self.values(place).collect();
        Ok(Spread {
            filled: values.len() as u64,
            different: values.iter().collect::<HashSet<_>>().len() as u64,
        })
    }

    fn repetition(
        &mut self,
        table: usize,
        by: usize,
        decided: usize,
    ) -> Result<Repetition, Infallible> {
        let mut groups: HashMap<&str, HashMap<Option<&str>, u64>> = HashMap::new();
        let mut all: HashMap<Option<&str>, u64> = HashMap::new();
        for row in self.0.get(table).map_or(&[][..], |table| &table.rows) {
            let Some(name) = row.get(by).and_then(Option::as_deref) else {
                continue;
            };
            let value = row.get(decided).and_then(Option::as_deref);
            *groups.entry(name).or_default().entry(value).or_default() += 1;
            *all.entry(value).or_default() += 1;
        }
        let rows: u64 = all.values().sum();
        let repeated = rows - groups.len() as u64;
        let exceptions = groups
            .values()
            .map(|values| values.values().sum::<u64>() - values.values().max().unwrap_or(&0))
            .sum();
        let same: u64 = all.values().map(|count| count * count).sum();
        let by_chance = repeated * (rows * rows - same) / (rows * rows).max(1);
        Ok(Repetition {
            repeated,
            exceptions,
            by_chance,
        })
    }

    fn overlap(&mut self, from: &Place, to: &Place) -> Result<Overlap, Infallible> {
        let there: HashSet<Value> = self.values(to).collect();
        let here: Vec<Value> = self.values(from).collect();
        let missing: Vec<&Value> = here
            .iter()
            .filter(|value| !there.contains(*value))
            .collect();
        Ok(Overlap {
            different: here.iter().collect::<HashSet<_>>().len() as u64,
            without_partner: missing.iter().collect::<HashSet<_>>().len() as u64,
            rows_without_partner: missing.len() as u64,
        })
    }
}

fn facts(table: &Table) -> TableFacts {
    let columns = table.columns.iter().enumerate().map(|(place, column)| {
        let values = || {
            table
                .rows
                .iter()
                .filter_map(move |row| row.get(place)?.as_deref())
        };
        ColumnFacts {
            header: column.header.clone(),
            reading: match column.kind {
                Kind::Text => Reading::Text,
                Kind::Integer => Reading::Integer {
                    mark: Mark::Point,
                    unit: None,
                },
                Kind::Decimal => Reading::Decimal {
                    mark: Mark::Point,
                    scale: 2,
                    unit: None,
                },
                Kind::Date => Reading::Date {
                    formats: Vec::new(),
                    short_years: None,
                },
                Kind::DateTime => Reading::DateTime {
                    formats: Vec::new(),
                    short_years: None,
                },
                Kind::Time => Reading::Time,
                Kind::Boolean => Reading::Boolean { values: None },
            },
            longest: values()
                .map(|value| value.chars().count())
                .max()
                .unwrap_or(0),
            has_digits: values().all(|value| value.bytes().any(|byte| byte.is_ascii_digit())),
        }
    });
    TableFacts {
        rows: table.rows.len() as u64,
        columns: columns.collect(),
    }
}

/// Joins the tables with the same columns, in the order of the columns of the first one.
fn join_same(tables: &[Table]) -> Vec<Table> {
    let facts: Vec<TableFacts> = tables.iter().map(facts).collect();
    let groups = same_tables(&facts);
    let mut result = Vec::new();
    for (place, table) in tables.iter().enumerate() {
        let Some(group) = groups.iter().find(|group| group.contains(&place)) else {
            result.push(table.clone());
            continue;
        };
        if group.first() != Some(&place) {
            continue;
        }
        let mut joined = table.clone();
        for other in group.iter().skip(1).filter_map(|&other| tables.get(other)) {
            let order: Vec<Option<usize>> = table
                .columns
                .iter()
                .map(|column| {
                    let name = plain(&column.header);
                    other
                        .columns
                        .iter()
                        .position(|other| plain(&other.header) == name)
                })
                .collect();
            joined.rows.extend(other.rows.iter().map(|row| {
                let value = |place: &Option<usize>| row.get((*place)?).cloned().flatten();
                order.iter().map(value).collect()
            }));
        }
        result.push(joined);
    }
    result
}

/// Takes the proposed tables out. For an exception, the most common value stays.
fn apply_splits(tables: Vec<Table>) -> Vec<Table> {
    let mut result = Vec::new();
    for (place, table) in tables.iter().enumerate() {
        let Ok(splits) = splits(place, &facts(table), &mut Memory(&tables));
        let moved: BTreeSet<usize> = splits
            .iter()
            .flat_map(|split| split.columns.iter().map(|(column, _)| *column))
            .collect();
        let pick = |columns: &[usize], rows: Vec<Vec<Option<String>>>| Table {
            name: String::new(),
            columns: columns
                .iter()
                .filter_map(|&column| table.columns.get(column).cloned())
                .collect(),
            key: Vec::new(),
            relations: Vec::new(),
            rows,
        };
        let row_of = |row: &Vec<Option<String>>, columns: &[usize]| -> Vec<Option<String>> {
            columns
                .iter()
                .map(|&column| row.get(column).cloned().flatten())
                .collect()
        };
        let rest: Vec<usize> = (0..table.columns.len())
            .filter(|column| !moved.contains(column))
            .collect();
        result.push(pick(
            &rest,
            table.rows.iter().map(|row| row_of(row, &rest)).collect(),
        ));
        for split in splits {
            let mut columns = vec![split.key];
            columns.extend(split.columns.iter().map(|(column, _)| *column));
            columns.sort_unstable();
            let mut seen = HashSet::new();
            let rows = table.rows.iter().filter(|row| {
                row.get(split.key)
                    .and_then(Option::as_ref)
                    .is_some_and(|name| seen.insert(name))
            });
            result.push(pick(
                &columns,
                rows.map(|row| row_of(row, &columns)).collect(),
            ));
        }
    }
    result
}

fn headers<'a>(columns: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    columns.map(plain).collect()
}

fn all_headers(table: &Table) -> BTreeSet<String> {
    headers(
        table
            .columns
            .iter()
            .map(|column: &Column| column.header.as_str()),
    )
}

fn say(names: &BTreeSet<String>) -> String {
    names
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Compares the proposal for some tables, as they were read, with the truth.
#[must_use]
pub fn structure(truth: &Truth, read: &[Table]) -> Structure {
    let tables = apply_splits(join_same(read));
    let facts: Vec<TableFacts> = tables.iter().map(facts).collect();
    let mut memory = Memory(&tables);
    let mut keys = Vec::new();
    for (place, table) in facts.iter().enumerate() {
        let Ok(found) = key(place, table, &mut memory);
        keys.push(found);
    }
    let Ok(relations) = relations(&facts, &keys, &mut memory);

    let named =
        |table: usize, columns: &[usize]| {
            headers(columns.iter().filter_map(|&column| {
                Some(tables.get(table)?.columns.get(column)?.header.as_str())
            }))
        };
    let mut right: BTreeSet<String> = BTreeSet::new();
    let mut proposed: BTreeSet<String> = BTreeSet::new();
    let mut not_tested: BTreeSet<String> = BTreeSet::new();
    for table in &truth.tables {
        let id = say(&all_headers(table));
        right.insert(format!("table {id}"));
        if table.key.is_empty() {
            not_tested.insert(id);
        } else {
            let key = say(&headers(table.key.iter().map(String::as_str)));
            right.insert(format!("key {key} of table {id}"));
        }
        for relation in &table.relations {
            let from = say(&headers(relation.columns.iter().map(String::as_str)));
            let to = say(&headers(relation.to_columns.iter().map(String::as_str)));
            right.insert(format!(
                "relation {from} of table {} to {to}",
                say(&all_headers(table))
            ));
        }
    }
    for (table, key) in tables
        .iter()
        .zip(&keys)
        .enumerate()
        .map(|(place, (table, key))| {
            (
                table,
                key.as_ref().map(|key| say(&named(place, &key.columns))),
            )
        })
    {
        let id = say(&all_headers(table));
        proposed.insert(format!("table {id}"));
        if let Some(key) = key.filter(|_| !not_tested.contains(&id)) {
            proposed.insert(format!("key {key} of table {id}"));
        }
    }
    for relation in &relations {
        let id = tables
            .get(relation.from.table)
            .map(all_headers)
            .unwrap_or_default();
        proposed.insert(format!(
            "relation {} of table {} to {}",
            say(&named(relation.from.table, &relation.from.columns)),
            say(&id),
            say(&named(relation.to.table, &relation.to.columns))
        ));
    }
    Structure {
        all: right.len(),
        found: right.intersection(&proposed).count(),
        missed: right.difference(&proposed).cloned().collect(),
        extra: proposed.difference(&right).cloned().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Memory, facts};
    use crate::truth::{Column, Kind, Table};
    use ds_model::structure::{Key, Place, key, relations, splits};

    fn table(columns: &[(&str, Kind)], rows: impl Iterator<Item = Vec<String>>) -> Table {
        let columns = columns.iter().map(|&(header, kind)| Column {
            header: header.to_owned(),
            kind,
            also: None,
        });
        Table {
            name: String::new(),
            columns: columns.collect(),
            key: Vec::new(),
            relations: Vec::new(),
            rows: rows
                .map(|row| {
                    row.into_iter()
                        .map(|value| (!value.is_empty()).then_some(value))
                        .collect()
                })
                .collect(),
        }
    }

    fn name(column: usize, repeated: u64) -> Key {
        Key {
            columns: vec![column],
            repeated,
        }
    }

    fn orders() -> Table {
        let row = |number: usize| {
            let customer = number * 7 % 9;
            let city = if number == 20 {
                "Other"
            } else {
                ["Puebla", "Lima", "Quito"][customer % 3]
            };
            vec![
                format!("P-{number:03}"),
                format!("C{customer}"),
                format!("Name {customer}"),
                city.to_owned(),
                (number * 13 % 40).to_string(),
            ]
        };
        let columns = [
            ("Pedido", Kind::Text),
            ("Cliente", Kind::Text),
            ("Nombre", Kind::Text),
            ("Ciudad", Kind::Text),
            ("Cantidad", Kind::Integer),
        ];
        table(&columns, (0..80).map(row))
    }

    #[test]
    fn repeated_customers_are_their_own_table_with_exceptions() {
        let tables = [orders()];
        let Ok(found) = splits(0, &facts(&tables[0]), &mut Memory(&tables));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].key, found[0].things), (1, 9));
        assert_eq!(found[0].columns, [(2, 0), (3, 1)]);
    }

    #[test]
    fn a_key_is_a_code_that_never_repeats() {
        let tables = [orders()];
        let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
        assert_eq!(found, Some(name(0, 0)));
        let columns = [
            ("Nombre", Kind::Text),
            ("Clave", Kind::Text),
            ("Monto", Kind::Decimal),
        ];
        let rows = (0..9).map(|n| vec!["n".repeat(n + 1), format!("K{n}"), n.to_string()]);
        let tables = [table(&columns, rows)];
        let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
        assert_eq!(found, Some(name(1, 0)));
        let rows =
            (0..30).map(|n| vec!["n".repeat(n + 1), format!("K{}", n.min(28)), n.to_string()]);
        let tables = [table(&columns, rows)];
        let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
        assert_eq!(found, Some(name(0, 0)));
    }

    #[test]
    fn small_numbers_need_a_name_to_be_a_relation() {
        let numbers = |header: &str, other: &str| {
            let columns = [(header, Kind::Integer), (other, Kind::Integer)];
            table(
                &columns,
                (1..=30).map(|n| vec![n.to_string(), (n % 5 + 1).to_string()]),
            )
        };
        let find = |other: &str| {
            let tables = [numbers("Máquina", "Piso"), numbers("Encuesta", other)];
            let all: Vec<_> = tables.iter().map(facts).collect();
            let keys = [Some(name(0, 0)), Some(name(0, 0))];
            let Ok(found) = relations(&all, &keys, &mut Memory(&tables));
            found
                .into_iter()
                .map(|found| (found.from, found.to))
                .collect::<Vec<_>>()
        };
        assert_eq!(find("Comida"), []);
        let place = |table, column| Place {
            table,
            columns: vec![column],
        };
        assert_eq!(find("No. de máquina"), [(place(1, 1), place(0, 0))]);
    }
}
