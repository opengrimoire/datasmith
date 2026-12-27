//! Measures the proposed tables, keys and relations of a case.

use crate::truth::{Column, Kind, Table, Truth};
use crate::words::Day;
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
        among: Option<usize>,
    ) -> Result<Repetition, Infallible> {
        let mut groups: HashMap<&str, HashMap<Option<&str>, u64>> = HashMap::new();
        let mut all: HashMap<Option<&str>, u64> = HashMap::new();
        let mut seen = HashSet::new();
        for row in self.0.get(table).map_or(&[][..], |table| &table.rows) {
            if let Some(among) = among
                && !row
                    .get(among)
                    .and_then(Option::as_deref)
                    .is_some_and(|thing| seen.insert(thing))
            {
                continue;
            }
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

    fn range(&mut self, table: usize, column: usize) -> Result<Option<u64>, Infallible> {
        let Some(table) = self.0.get(table) else {
            return Ok(None);
        };
        let kind = table.columns.get(column).map(|column| column.kind);
        let is_day = matches!(kind, Some(Kind::Date | Kind::DateTime));
        let mut lists: HashMap<&str, (i64, i64)> = HashMap::new();
        let values = table.rows.iter().filter_map(|row| cell(row, column));
        for value in values {
            let letters = value.trim_end_matches(|letter: char| letter.is_ascii_digit());
            let number = value.get(letters.len()..).unwrap_or_default();
            let (start, number) = if is_day {
                ("", day(value))
            } else {
                let short = number.len() <= 18;
                (letters, number.parse().ok().filter(|_| short))
            };
            let Some(number) = number else {
                return Ok(None);
            };
            let (first, last) = lists.entry(start).or_insert((number, number));
            (*first, *last) = ((*first).min(number), (*last).max(number));
        }
        let fit: i64 = lists.values().map(|(first, last)| last - first + 1).sum();
        Ok(u64::try_from(fit).ok().filter(|fit| *fit > 0))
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

fn cell(row: &[Option<String>], column: usize) -> Option<&str> {
    row.get(column)?.as_deref()
}

/// The number of a day that the truth writes as `2026-03-01`, also with a time after it.
fn day(value: &str) -> Option<i64> {
    let mut parts = value.get(..10)?.split('-').map(|part| part.parse().ok());
    let mut part = || parts.next().flatten();
    let (year, month, day): (u32, u32, u32) = (part()?, part()?, part()?);
    Some(Day::new(i32::try_from(year).ok()?, month, day).serial_1900())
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
        is_decided: false,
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
    fn the_fee_of_a_category_is_a_question_and_the_state_of_a_city_is_nothing() {
        let columns = [
            ("Recibo", Kind::Integer),
            ("No.", Kind::Integer),
            ("Nombre", Kind::Text),
            ("Cat.", Kind::Text),
            ("Cuota", Kind::Decimal),
        ];
        let payments = |members: usize, fee: fn(usize) -> usize| {
            let row = move |n: usize| {
                let member = n % members;
                vec![
                    (n + 20_000).to_string(),
                    (member * 3 + 1_000).to_string(),
                    "n".repeat(member + 1),
                    ["Adulto", "Juvenil", "Infantil"][member % 3].to_owned(),
                    fee(member).to_string(),
                ]
            };
            table(&columns, (0..members * 4).map(row))
        };
        let of = |table: Table| {
            let tables = [table];
            let Ok(found) = splits(0, &facts(&tables[0]), &[], &mut Memory(&tables));
            let found = found.into_iter();
            found
                .map(|split| (split.key, split.columns.len(), split.is_clear))
                .collect::<Vec<_>>()
        };
        let both = [(3, 1, false), (1, 2, true)];
        assert_eq!(of(payments(40, |member| 350 + member % 3 * 100)), both);
        // Six members say too little about it, although they have many payments.
        let few = of(payments(6, |member| 350 + member % 3 * 100));
        assert_eq!(few, [(1, 3, true)]);
        // Here each member has its own fee.
        let own = of(payments(40, |member| 350 + member));
        assert_eq!(own, [(1, 3, true)]);
    }

    #[test]
    fn a_code_and_its_name_are_a_question_and_a_city_and_its_state_are_nothing() {
        let columns = [
            ("Entry", Kind::Integer),
            ("Swimmer no", Kind::Integer),
            ("Name", Kind::Text),
            ("Club", Kind::Text),
            ("Club name", Kind::Text),
        ];
        let of = |clubs: usize, names: usize| {
            let row = |n: usize| {
                let swimmer = n % 48;
                let club = swimmer % clubs;
                vec![
                    (n + 5_000).to_string(),
                    (swimmer * 3 + 100).to_string(),
                    "n".repeat(swimmer + 1),
                    ["DOL", "MAR", "ORC", "RAY", "SEA"][club].to_owned(),
                    ["Dolphins", "Marlins", "Orcas", "Rays", "Seals"][club % names].to_owned(),
                ]
            };
            let tables = [table(&columns, (0..192).map(row))];
            let Ok(found) = splits(0, &facts(&tables[0]), &[], &mut Memory(&tables));
            let found = found.into_iter();
            found
                .map(|split| (split.key, split.columns.len(), split.is_clear))
                .collect::<Vec<_>>()
        };
        assert_eq!(of(5, 5), [(3, 1, false), (1, 2, true)]);
        // Two clubs have the same name here, as two cities have the same state.
        assert_eq!(of(5, 3), [(1, 3, true)]);
    }

    /// The relations that the default keys of some tables with names allow, as headers, with what is clear.
    fn related(tables: &[(&str, Table)], is_decided: bool) -> Vec<(String, String, bool)> {
        let tables: Vec<Table> = tables
            .iter()
            .map(|(name, table)| Table {
                name: (*name).to_owned(),
                ..table.clone()
            })
            .collect();
        let mut all: Vec<_> = tables.iter().map(facts).collect();
        all.iter_mut()
            .for_each(|facts| facts.is_decided = is_decided);
        let keys: Vec<Option<Key>> = (0..all.len())
            .map(|place| {
                let Ok(found) = key(place, &all[place], &mut Memory(&tables));
                found.filter(|key| key.repeated == 0)
            })
            .collect();
        let Ok(found) = relations(&all, &keys, &mut Memory(&tables));
        let header = |place: &Place| {
            let table = &tables[place.table];
            format!("{}.{}", table.name, table.columns[place.columns[0]].header)
        };
        found
            .iter()
            .map(|found| (header(&found.from), header(&found.to), found.is_clear))
            .collect()
    }

    fn relation(from: &str, to: &str, is_clear: bool) -> (String, String, bool) {
        (from.to_owned(), to.to_owned(), is_clear)
    }

    fn account(n: usize) -> String {
        format!("AC{:03}", n * 7 + 1)
    }

    fn person(n: usize) -> String {
        let letter = |n: usize| (b'a' + n as u8) as char;
        format!("Person {}{}", letter(n / 26), letter(n % 26))
    }

    fn customers() -> Table {
        let columns = [("Account", Kind::Text), ("Customer", Kind::Text)];
        table(&columns, (0..30).map(|n| vec![account(n), person(n)]))
    }

    #[test]
    fn the_table_that_refers_says_how_the_other_one_names_its_rows() {
        let hour = |n: usize| format!("{:02}:00 a {:02}:00", n + 6, n + 7);
        let columns = [("Horario", Kind::Text), ("Programa", Kind::Text)];
        let programs = table(&columns, (0..11).map(|n| vec![hour(n), person(n)]));
        let columns = [("Folio", Kind::Text), ("Programa", Kind::Text)];
        let row = |n: usize| vec![format!("F-{n:04}"), person(n * 5 % 11)];
        let spots = table(&columns, (0..80).map(row));
        let tables = [("programas", programs), ("spots", spots)];
        let found = [relation("spots.Programa", "programas.Programa", true)];
        assert_eq!(related(&tables, false), found);
        // The key that a person chose stays.
        assert_eq!(related(&tables, true), []);
    }

    #[test]
    fn a_code_stays_the_key_when_other_tables_use_it() {
        let columns = [
            ("Order", Kind::Text),
            ("Account", Kind::Text),
            ("Customer", Kind::Text),
        ];
        let row = |n: usize| {
            let customer = n * 7 % 30;
            vec![format!("O-{n:04}"), account(customer), person(customer)]
        };
        let orders = table(&columns, (0..90).map(row));
        let tables = [("customers", customers()), ("orders", orders)];
        let found = [relation("orders.Account", "customers.Account", true)];
        assert_eq!(related(&tables, false), found);
        // Without any reference there is no reason for another key.
        assert_eq!(related(&[("customers", customers())], false), []);
    }

    #[test]
    fn the_same_mail_in_two_lists_is_never_clear() {
        let list = |code: &str, all: usize, mails: usize| {
            let columns = [(code, Kind::Text), ("Email", Kind::Text)];
            let row = |n: usize| {
                let mail = format!("{}@example.org", person(n % mails).replace(' ', ""));
                vec![format!("{code}{:03}", n * 3 + 1), mail]
            };
            table(&columns, (0..all).map(row))
        };
        let customers = || ("customers", list("C", 40, 40));
        assert_eq!(
            related(&[customers(), ("newsletter", list("N", 30, 30))], false),
            []
        );
        assert_eq!(
            related(&[customers(), ("visits", list("V", 90, 30))], false),
            [relation("visits.Email", "customers.Email", false)]
        );
    }

    #[test]
    fn short_codes_are_a_question() {
        let letter = |n: usize| ((b'A' + n as u8) as char).to_string();
        let columns = [("Section", Kind::Text), ("Room", Kind::Text)];
        let sections = table(&columns, (0..5).map(|n| vec![letter(n), person(n)]));
        let columns = [("Exam", Kind::Integer), ("Grade", Kind::Text)];
        let row = |n: usize| vec![(n + 700).to_string(), letter(n * 3 % 5)];
        let exams = table(&columns, (0..60).map(row));
        let found = related(&[("sections", sections), ("exams", exams)], false);
        assert_eq!(found, [relation("exams.Grade", "sections.Section", false)]);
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
        // Without a name, 8 of 10 codes are enough for a question, and 7 are not.
        assert_eq!(find(&[codes("Asset", 0, 30), codes("Machine", 0, 25)]), [1]);
        assert_eq!(find(&[codes("Asset", 0, 10), codes("Machine", 0, 8)]), [1]);
        assert!(find(&[codes("Asset", 0, 10), codes("Machine", 0, 7)]).is_empty());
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
        // A few numbers of a long range are no accident, also when they are the key of both lists.
        let codes = |header: &str, rows: usize| {
            let columns = [(header, Kind::Text), ("Nota", Kind::Text)];
            let row = |n: usize| vec![format!("{:04}", n * 7 + n % 5), "n".repeat(n)];
            table(&columns, (1..=rows).map(row))
        };
        let tables = [codes("Empleado", 34), codes("Clave", 52)];
        let keys = [Some(name(0, 0)), Some(name(0, 0))];
        assert_eq!(found(&tables, keys), [(0, false)]);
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
    fn one_row_for_each_day_has_the_day_as_its_key() {
        let columns = [("Date", Kind::Date), ("Visitors", Kind::Integer)];
        let of = |days: usize| {
            let row = |n: usize| {
                let day = n * days;
                let day = format!("2026-{:02}-{:02}", day / 28 + 1, day % 28 + 1);
                vec![day, (n * 7 % 11).to_string()]
            };
            let tables = [table(&columns, (0..20).map(row))];
            let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
            found
        };
        assert_eq!(of(1), Some(name(0, 0)));
        // Twenty days of nine months are different anyway.
        assert_eq!(of(13), None);
    }

    #[test]
    fn a_name_that_is_almost_never_repeated_is_no_part_of_a_key() {
        let columns = [
            ("Season", Kind::Text),
            ("Team", Kind::Text),
            ("Shirt", Kind::Integer),
            ("Player", Kind::Text),
        ];
        let row = |n: usize| {
            let team = ["FOX", "OWL", "BEA"][n / 2 % 3];
            vec![
                format!("202{}/2{}", n % 2 + 4, n % 2 + 5),
                team.to_owned(),
                (n / 6 + 1).to_string(),
                "n".repeat(n.min(58) / 3 * 3 + n % 3 + 1),
            ]
        };
        let tables = [table(&columns, (0..60).map(row))];
        let Ok(found) = key(0, &facts(&tables[0]), &mut Memory(&tables));
        assert_eq!(found.map(|key| key.columns), Some(vec![0, 1, 2]));
    }

    #[test]
    fn a_relation_can_have_several_columns_with_other_names() {
        let teams = [("Season", Kind::Text), ("Team code", Kind::Text)];
        let code = |n: usize| ["FOX", "OWL", "BEA", "HAW", "OTT", "WOL"][n % 6].to_owned();
        let season = |n: usize| format!("202{}/2{}", n % 2 + 4, n % 2 + 5);
        let teams = table(&teams, (0..12).map(|n| vec![season(n / 6), code(n)]));
        let columns = [
            ("Season", Kind::Text),
            ("Home", Kind::Text),
            ("Away", Kind::Text),
            ("Venue", Kind::Text),
        ];
        let row = |n: usize| vec![season(n / 30), code(n), code(n + n / 6 + 1), "x".repeat(n)];
        let matches = table(&columns, (0..60).map(row));
        let tables = [matches, teams];
        let all: Vec<_> = tables.iter().map(facts).collect();
        let key = Key {
            columns: vec![0, 1],
            repeated: 0,
        };
        let Ok(found) = relations(&all, &[None, Some(key)], &mut Memory(&tables));
        let found: Vec<_> = found
            .into_iter()
            .map(|found| (found.from.columns, found.is_clear))
            .collect();
        assert_eq!(found, [(vec![0, 1], false), (vec![0, 2], false)]);
    }

    #[test]
    fn most_codes_of_a_short_list_are_enough_for_a_question() {
        const NONE: [u64; 0] = [];
        let codes = |header: &str, all: usize, code: &dyn Fn(usize) -> String| {
            let columns = [(header, Kind::Text), ("Nota", Kind::Text)];
            let rows = (0..all * 3).map(|n| vec![code(n % all), "n".repeat(n)]);
            table(&columns, rows)
        };
        let list = |known: usize, code: &dyn Fn(usize) -> String| {
            let columns = [("Clave", Kind::Text), ("Nota", Kind::Text)];
            table(
                &columns,
                (0..known).map(|n| vec![code(n), "n".repeat(n + 1)]),
            )
        };
        let missing = |known: usize, all: usize, code: &dyn Fn(usize) -> String| -> Vec<u64> {
            let tables = [codes("Enviado por", all, code), list(known, code)];
            let facts: Vec<_> = tables.iter().map(facts).collect();
            let keys = [None, Some(name(0, 0))];
            let Ok(found) = relations(&facts, &keys, &mut Memory(&tables));
            let found = found.iter().map(|found| found.overlap.without_partner);
            found.collect::<Vec<_>>()
        };
        let letters = |n: usize| format!("SUC{}", (b'A' + n as u8) as char);
        assert_eq!(missing(5, 6, &letters), [1]);
        assert_eq!(missing(8, 9, &letters), [1]);
        assert_eq!(missing(8, 10, &letters), [2]);
        assert_eq!(missing(5, 7, &letters), NONE);
        assert_eq!(missing(4, 5, &letters), NONE);
        let digits = |n: usize| format!("{:04}", n * 7 + 1);
        assert_eq!(missing(8, 9, &digits), NONE);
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
