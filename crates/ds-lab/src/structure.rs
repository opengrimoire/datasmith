//! Measures the proposed tables, keys and relations of a case.

use crate::truth::{Column, Kind, Table, Truth};
use ds_model::structure::{
    ColumnFacts, Evidence, Overlap, Place, Repetition, Spread, TableFacts, key, name_of_things,
    relations, same_tables, splits,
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
            has_letters: values().any(|_| true)
                && values().all(|value| value.bytes().any(|byte| !byte.is_ascii_digit())),
        }
    });
    TableFacts {
        name: table.name.clone(),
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
        let Ok(splits) = splits(place, &facts(table), &[], &mut Memory(&tables));
        let moved: BTreeSet<usize> = splits
            .iter()
            .flat_map(|split| split.columns.iter().map(|(column, _)| *column))
            .collect();
        let pick = |name: String, columns: &[usize], rows: Vec<Vec<Option<String>>>| Table {
            name,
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
            table.name.clone(),
            &rest,
            table.rows.iter().map(|row| row_of(row, &rest)).collect(),
        ));
        for split in splits {
            let mut columns = vec![split.key];
            columns.extend(split.columns.iter().map(|(column, _)| *column));
            let headers = columns.iter().filter_map(|&at| table.columns.get(at));
            let headers: Vec<&str> = headers.map(|column| column.header.as_str()).collect();
            let name = match headers.split_first() {
                Some((key, others)) => name_of_things(key, others),
                None => String::new(),
            };
            columns.sort_unstable();
            let mut seen = HashSet::new();
            let rows = table.rows.iter().filter(|row| {
                row.get(split.key)
                    .and_then(Option::as_ref)
                    .is_some_and(|name| seen.insert(name))
            });
            result.push(pick(
                name,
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
    use ds_model::structure::{Key, Place, key, name_of_things, relations, splits};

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
        let Ok(found) = splits(0, &facts(&tables[0]), &[], &mut Memory(&tables));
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
    fn two_codes_before_a_name_are_the_key() {
        let columns = [
            ("Torre", Kind::Text),
            ("Departamento", Kind::Integer),
            ("Propietario", Kind::Text),
        ];
        let row = |n: usize| {
            let flat = (n / 3 + 101).to_string();
            vec![format!("T{}", n % 3), flat, "n".repeat(n + 1)]
        };
        let tables = [table(&columns, (0..12).map(row))];
        let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
        let both = Key {
            columns: vec![0, 1],
            repeated: 0,
        };
        assert_eq!(found, Some(both));
    }

    #[test]
    fn a_column_that_has_a_table_does_not_get_another_one() {
        let tables = [orders()];
        let Ok(found) = splits(0, &facts(&tables[0]), &[1], &mut Memory(&tables));
        assert!(found.iter().all(|split| split.key != 1));
    }

    #[test]
    fn a_table_of_things_has_the_name_of_the_thing() {
        assert_eq!(name_of_things("Doctor ID", &["Name"]), "Doctor");
        assert_eq!(name_of_things("No. de cliente", &["Nombre"]), "cliente");
        assert_eq!(
            name_of_things("Clave", &["Proveedor", "Ciudad"]),
            "Proveedor"
        );
        assert_eq!(name_of_things("ID", &[]), "ID");
    }

    #[test]
    fn columns_refer_to_the_table_that_has_most_of_their_values() {
        let codes = |header: &str, first: usize, rows: usize| {
            let rows = (first..first + rows).map(|n| vec![format!("AB-{n:03}")]);
            table(&[(header, Kind::Text)], rows)
        };
        let find = |tables: &[Table]| {
            let all: Vec<_> = tables.iter().map(facts).collect();
            let keys: Vec<_> = (0..tables.len())
                .map(|place| (place > 0).then(|| name(0, 0)))
                .collect();
            let Ok(found) = relations(&all, &keys, &mut Memory(tables));
            let of_first = found.into_iter().filter(|found| found.from.table == 0);
            of_first.map(|found| found.to.table).collect::<Vec<_>>()
        };
        // Both have the values, and the second one has all of them.
        let tables = [
            codes("Machine", 0, 20),
            codes("Machine", 0, 19),
            codes("Machine", 0, 30),
        ];
        assert_eq!(find(&tables), [2]);
        // Without a name, 8 of 10 values are enough only when there are many.
        assert_eq!(find(&[codes("Asset", 0, 30), codes("Machine", 0, 25)]), [1]);
        assert!(find(&[codes("Asset", 0, 10), codes("Machine", 0, 8)]).is_empty());
    }

    /// The relations of the first table to the second one: the column, and whether it is clear.
    fn found(tables: &[Table; 2], keys: [Option<Key>; 2]) -> Vec<(usize, bool)> {
        let all: Vec<_> = tables.iter().map(facts).collect();
        let Ok(found) = relations(&all, &keys, &mut Memory(tables));
        let of_first = found.iter().filter(|found| found.from.table == 0);
        of_first
            .map(|found| (found.from.columns[0], found.is_clear))
            .collect()
    }

    #[test]
    fn two_lists_that_count_their_rows_have_no_relation() {
        let list = |header: &str, rows: usize| {
            let columns = [(header, Kind::Text), ("Nota", Kind::Text)];
            let row = |n: usize| vec![format!("{n:04}"), "n".repeat(n)];
            table(&columns, (1..=rows).map(row))
        };
        let tables = [list("Número", 34), list("Número", 52)];
        assert_eq!(found(&tables, [Some(name(0, 0)), Some(name(0, 0))]), []);
        let tables = [list("Folio", 34), list("Número", 52)];
        assert_eq!(found(&tables, [Some(name(0, 0)), Some(name(0, 0))]), []);
        // In a column that is not the key it can be a relation, but a person has to say it.
        let tables = [list("Número", 34), list("Número", 52)];
        assert_eq!(found(&tables, [None, Some(name(0, 0))]), [(0, false)]);
        let tables = [list("Folio", 34), list("Número", 52)];
        assert_eq!(found(&tables, [None, Some(name(0, 0))]), [(0, false)]);
    }

    #[test]
    fn a_table_can_give_its_name_to_the_columns_that_refer_to_it() {
        let columns = [
            ("Claimed by", Kind::Text),
            ("Approved by", Kind::Text),
            ("Company", Kind::Text),
        ];
        let row = |n: usize| {
            let company = if n % 10 < 6 { n % 10 } else { n + 90 };
            vec![
                format!("E-{:03}", n % 20),
                format!("E-{:03}", n % 3),
                format!("{company:03}"),
            ]
        };
        let claims = table(&columns, (0..30).map(row));
        let of = |title: &str, first: &str, value: fn(usize) -> String| Table {
            name: title.to_owned(),
            ..table(&[(first, Kind::Text)], (0..24).map(|n| vec![value(n)]))
        };
        let staff = of("staff", "Employee no", |n| format!("E-{n:03}"));
        let keys = || [None, Some(name(0, 0))];
        // The two approvers are in the list of the people who claim, but it is only a guess.
        let both = [(0, true), (1, false)];
        assert_eq!(found(&[claims.clone(), staff], keys()), both);
        let code = |n: usize| format!("{n:03}");
        let companies = [claims.clone(), of("companies 2026", "Code", code)];
        assert_eq!(found(&companies, keys()), []);
        let row = |n: usize| {
            vec![format!(
                "{:03}",
                if n % 5 < 4 { n % 12 } else { 90 + n % 7 }
            )]
        };
        let visits = table(&[("Company", Kind::Text)], (0..60).map(row));
        let companies = [visits.clone(), of("companies 2026", "Code", code)];
        assert_eq!(found(&companies, keys()), [(0, true)]);
        assert_eq!(found(&[visits, of("prices", "Code", code)], keys()), []);
    }

    #[test]
    fn a_date_is_part_of_a_key_when_chance_does_not_explain_it() {
        let columns = [
            ("Week", Kind::Date),
            ("Employee no", Kind::Text),
            ("Hours", Kind::Decimal),
        ];
        let week = |n: usize| format!("2026-03-{:02}", n * 7 + 1);
        let rows = (0..4).flat_map(|w| (0..12).map(move |who| (w, who)));
        let rows = rows.map(|(w, who)| vec![week(w), format!("E-{who}"), "8".to_owned()]);
        let hours = table(&columns, rows);
        let sales = (0..12).map(|n| vec![week(n % 4), format!("E-{}", n * 5 % 7), "8".to_owned()]);
        let sales = table(&columns, sales);
        let of = |table: Table| {
            let tables = [table];
            let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
            found.map(|key| key.columns)
        };
        // Everybody has one row for each week. A dozen sales are different anyway.
        assert_eq!(of(hours), Some(vec![0, 1]));
        assert_eq!(of(sales), None);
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
