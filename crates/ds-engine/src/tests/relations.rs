//! Rows that refer to a row of another table.

use super::*;
use crate::kept::KeptKeys;
use crate::lookup::Finished;
use crate::quote;
use crate::relations::{Alone, Reference, Related, relate, with_missing};
use crate::work::Work;
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::ids::RelationId;
use ds_recipe::recipe::WithoutPartner;

const ORDER: ColumnId = ColumnId(1);
const CUSTOMER: ColumnId = ColumnId(2);
const CITY: ColumnId = ColumnId(3);
const ID: ColumnId = ColumnId(4);
const PHONE: ColumnId = ColumnId(5);
const ZONE: ColumnId = ColumnId(6);

const TO_CUSTOMER: RelationId = RelationId(7);
const TO_CITY: RelationId = RelationId(8);

/// A final table with texts. `-` is an empty cell, and each row says its place among all rows of the files.
fn finished(work: &Work, name: &str, columns: &[ColumnId], rows: &[(u64, &str)]) -> Finished {
    let names = (0..columns.len()).map(|place| format!(", c{place} VARCHAR"));
    let table = quote::name(name);
    let sql = format!(
        "CREATE TABLE {table} (position UBIGINT, origin UBIGINT{}, unsaid UINTEGER[])",
        names.collect::<String>()
    );
    work.connection().execute_batch(&sql).unwrap();
    for (place, (origin, cells)) in rows.iter().enumerate() {
        let cells = cells.split('|').map(|cell| match cell {
            "-" => "NULL".to_owned(),
            cell => quote::text(cell),
        });
        let cells = cells.collect::<Vec<_>>().join(", ");
        let sql = format!("INSERT INTO {table} VALUES ({place}, {origin}, {cells}, NULL)");
        work.connection().execute_batch(&sql).unwrap();
    }
    let column = |id: &ColumnId| Column {
        id: *id,
        name: id.0.to_string(),
        kind: ColumnType::Text,
    };
    Finished {
        table: name.to_owned(),
        columns: columns.iter().map(column).collect(),
    }
}

/// Six rows of two files. A filter removed the second one.
const ORDERS: &[(u64, &str)] = &[
    (0, "1|Ana|Lima"),
    (2, "3|Eva|Lima"),
    (3, "4|-|Cusco"),
    (4, "5|Leo|Puno"),
    (5, "6|Eva|-"),
];

struct Tables {
    test: Test,
    orders: Finished,
    customers: Finished,
    cities: Finished,
    rows: Rows,
}

fn tables() -> Tables {
    // The recipe of the test needs a file. Nothing here reads it.
    let file: Cells<'_> = &[(DATA, false, "Ana", "1", Stored::Text)];
    let test = Test::new(&[file], Vec::new(), Vec::new());
    let work = test.data.get();
    let orders = finished(work, "t_orders", &[ORDER, CUSTOMER, CITY], ORDERS);
    let customers = &[(0, "Ana|01"), (1, "Luis|02"), (2, "-|03")];
    let customers = finished(work, "t_customers", &[ID, PHONE], customers);
    let cities = finished(work, "t_cities", &[ZONE], &[(0, "Lima"), (1, "Cusco")]);
    work.connection()
        .execute_batch(
            "CREATE TABLE o_one AS SELECT * FROM (VALUES (0::UBIGINT, 0::UINTEGER), (1, 1), (2, 0)) AS v(position, gone);
             CREATE TABLE o_two AS SELECT * FROM (VALUES (0::UBIGINT, 0::UINTEGER), (1, 0), (2, 0)) AS v(position, gone);",
        )
        .unwrap();
    let rows = Rows {
        parts: vec![("o_one".to_owned(), 3), ("o_two".to_owned(), 3)],
        reasons: vec![(Reason::Filter(StepId(9)), 1)],
        kept: 5,
    };
    Tables {
        test,
        orders,
        customers,
        cities,
        rows,
    }
}

impl Tables {
    fn relate(&self, choices: [Option<WithoutPartner>; 2]) -> Related {
        let [customer, city] = choices;
        let references = [
            Reference {
                relation: TO_CUSTOMER,
                columns: &[CUSTOMER],
                without_partner: customer,
                other: &self.customers,
                key: &[ID],
                kept: None,
            },
            Reference {
                relation: TO_CITY,
                columns: &[CITY],
                without_partner: city,
                other: &self.cities,
                key: &[ZONE],
                kept: None,
            },
        ];
        relate(self.test.data.get(), &self.orders, &self.rows, &references).unwrap()
    }

    fn lines(&self, table: &Finished) -> Vec<String> {
        let cells = (0..table.columns.len()).map(|place| format!("coalesce(c{place}, '-')"));
        let sql = format!(
            "SELECT concat_ws('|', {}) FROM {} ORDER BY position",
            cells.collect::<Vec<_>>().join(", "),
            quote::name(&table.table)
        );
        let work = self.test.data.get();
        let mut read = work.connection().prepare(&sql).unwrap();
        let rows = read.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }
}

#[test]
fn rows_without_a_partner_wait_with_the_first_relation_that_says_so() {
    let tables = tables();
    // Without a decision nothing goes away without a word.
    for choice in [None, Some(WithoutPartner::SetAside)] {
        let found = tables.relate([choice; 2]);
        assert_eq!(found.alone, [(TO_CUSTOMER, 3), (TO_CITY, 1)]);
        assert_eq!(
            found.rows.reasons,
            [
                (Reason::Filter(StepId(9)), 1),
                (Reason::NoPartner(TO_CUSTOMER), 3),
                (Reason::NoPartner(TO_CITY), 0),
            ]
        );
        assert_eq!(found.rows.kept, 2);
        // A row that does not say to whom it belongs stays.
        assert_eq!(tables.lines(&found.finished), ["1|Ana|Lima", "4|-|Cusco"]);
        let order = taken(
            tables.test.data.get(),
            &found.rows,
            Reason::NoPartner(TO_CUSTOMER),
        );
        assert_eq!(order.unwrap().rows, 3);
    }
}

#[test]
fn a_reference_to_nothing_can_become_empty() {
    let tables = tables();
    let empty = Some(WithoutPartner::Empty);
    let found = tables.relate([empty, empty]);
    assert_eq!(found.rows.kept, 5);
    assert_eq!(
        tables.lines(&found.finished),
        ["1|Ana|Lima", "3|-|Lima", "4|-|Cusco", "5|-|-", "6|-|-"]
    );
    // Only the customer of order 4 is blank in the file. The others lost theirs here.
    let work = tables.test.data.get();
    let marks = super::marks(work, &found.finished.table, &[ColumnType::Text; 3]);
    let marks: Vec<_> = marks.iter().map(|marks| marks.contains(",1,")).collect();
    assert_eq!(marks, [false, true, false, true, true]);
    let found = tables.relate([empty, Some(WithoutPartner::SetAside)]);
    assert_eq!(
        tables.lines(&found.finished),
        ["1|Ana|Lima", "3|-|Lima", "4|-|Cusco", "6|-|-"]
    );
}

#[test]
fn a_missing_key_can_get_a_row_of_its_own() {
    let tables = tables();
    let work = tables.test.data.get();
    let add = Some(WithoutPartner::Add);
    let found = tables.relate([add, Some(WithoutPartner::SetAside)]);
    assert_eq!(found.alone, [(TO_CUSTOMER, 3), (TO_CITY, 1)]);
    let own = (&tables.customers, &[ID][..]);
    let from = [(&found.finished, &[CUSTOMER][..])];
    // The order of Leo waits because of its city, so nobody needs Leo.
    let (customers, added) = with_missing(work, own, (3, 3), &from, None).unwrap();
    assert_eq!(added, 1);
    assert_eq!(
        tables.lines(&customers),
        ["Ana|01", "Luis|02", "-|03", "Eva|-"]
    );

    let found = tables.relate([add, None]);
    let more = finished(work, "t_more", &[ORDER], &[(0, "Leo"), (1, "Eva")]);
    let from = [
        (&found.finished, &[CUSTOMER][..]),
        (&more, &[ORDER][..]),
        (&more, &[ORDER][..]),
    ];
    let (customers, added) = with_missing(work, own, (3, 3), &from, None).unwrap();
    assert_eq!(added, 2);
    assert_eq!(tables.lines(&customers)[3..], ["Eva|-", "Leo|-"]);
    let marks = super::marks(work, &customers.table, &[ColumnType::Text; 2]);
    assert_eq!(marks, ["-", "-", "-", ",1,", ",1,"]);
}

#[test]
fn nothing_is_written_again_when_every_row_has_a_partner() {
    let tables = tables();
    let work = tables.test.data.get();
    let references = [Reference {
        relation: TO_CUSTOMER,
        columns: &[CUSTOMER],
        without_partner: None,
        other: &tables.orders,
        key: &[CUSTOMER],
        kept: None,
    }];
    let found = relate(work, &tables.orders, &tables.rows, &references).unwrap();
    assert_eq!(found.alone, [(TO_CUSTOMER, 0)]);
    assert_eq!(found.finished.table, tables.orders.table);
    assert_eq!(found.rows.kept, 5);
    let own = (&tables.customers, &[ID][..]);
    let from = [(&tables.customers, &[ID][..])];
    let (same, added) = with_missing(work, own, (3, 3), &from, None).unwrap();
    assert_eq!((same.table, added), (tables.customers.table.clone(), 0));
}

#[test]
fn each_file_has_its_own_count_and_the_first_values_are_examples() {
    let tables = tables();
    let work = tables.test.data.get();
    let found = tables.relate([Some(WithoutPartner::Empty), None]);
    let alone = |rows, alone: [u64; 2]| Alone {
        rows,
        alone: alone.to_vec(),
    };
    let first = found.of_files(work, (0, &[3])).unwrap();
    assert_eq!(first, [alone(2, [1, 0])]);
    let second = found.of_files(work, (1, &[1, 0, 2])).unwrap();
    assert_eq!(
        second,
        [alone(1, [0, 0]), alone(0, [0, 0]), alone(2, [2, 1])]
    );
    let relation = (TO_CUSTOMER, &[CUSTOMER][..]);
    let values = |wanted, most| {
        found
            .examples(work, &tables.orders, relation, wanted, most)
            .unwrap()
            .concat()
    };
    assert_eq!(values(None, 5), ["Eva", "Leo"]);
    assert_eq!(values(None, 1), ["Eva"]);
    assert_eq!(values(Some((1, 1..2)), 5), ["Leo"]);
}

#[test]
fn the_rows_that_refer_to_nothing_are_listed_with_their_source_table() {
    let tables = tables();
    let work = tables.test.data.get();
    let found = tables.relate([Some(WithoutPartner::Empty), None]);
    let orders = found.orders(work).unwrap();
    let places = orders.iter().map(|(relation, order)| {
        let table = quote::name(&order.table);
        let sql = format!("SELECT part, origin FROM {table} ORDER BY position");
        let mut read = work.connection().prepare(&sql).unwrap();
        let rows = read.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        let rows: Result<Vec<(u32, u64)>, _> = rows.unwrap().collect();
        (*relation, order.rows, rows.unwrap())
    });
    let places: Vec<_> = places.collect();
    let customers = (TO_CUSTOMER, 3, vec![(0, 2), (1, 1), (1, 2)]);
    assert_eq!(places, [customers, (TO_CITY, 1, vec![(1, 1)])]);
}

#[test]
fn a_row_can_refer_to_a_key_that_only_the_database_has() {
    let tables = tables();
    let work = tables.test.data.get();
    let kept = |keys: &[&str]| {
        let mut own = KeptKeys::new(work, &[ColumnType::Text]).unwrap();
        for key in keys {
            own.add(&[Some(key)]).unwrap();
        }
        own.finish().unwrap()
    };
    let known = kept(&["Eva", "Ana"]);
    // The name says the content, so the same keys do not repeat the work.
    assert_eq!(kept(&["Eva", "Ana"]), known);
    assert_ne!(kept(&["Eva"]), known);
    let relation = |choice| {
        let references = [Reference {
            relation: TO_CUSTOMER,
            columns: &[CUSTOMER],
            without_partner: choice,
            other: &tables.customers,
            key: &[ID],
            kept: Some(&known),
        }];
        relate(work, &tables.orders, &tables.rows, &references).unwrap()
    };
    assert_eq!(relation(None).alone, [(TO_CUSTOMER, 1)]);
    let found = relation(Some(WithoutPartner::Add));
    let own = (&tables.customers, &[ID][..]);
    let from = [(&found.finished, &[CUSTOMER][..])];
    let (customers, added) = with_missing(work, own, (3, 3), &from, Some(&known)).unwrap();
    assert_eq!(added, 1);
    assert_eq!(tables.lines(&customers)[3..], ["Leo|-"]);
}

#[test]
fn a_key_of_a_database_needs_the_exact_text_of_its_type() {
    let tables = tables();
    let work = tables.test.data.get();
    let kinds = [
        ColumnType::DateTime,
        ColumnType::Decimal { scale: 2 },
        ColumnType::Integer,
    ];
    let mut keys = KeptKeys::new(work, &kinds).unwrap();
    let mut add = |cells: [&str; 3]| keys.add(&cells.map(Some)).unwrap();
    add(["2026-01-31T13:05:00", "1.50", "7"]);
    add(["2026-01-31 13:05:00", "1.5", "007"]);
    let table = keys.finish().unwrap();
    let mut found = Vec::new();
    crate::export::texts::<EngineError>(work, &table, &kinds, |cells| {
        found.push(
            cells
                .iter()
                .map(|cell| cell.unwrap_or("-"))
                .collect::<Vec<_>>()
                .join("|"),
        );
        Ok(())
    })
    .unwrap();
    assert_eq!(found, ["2026-01-31T13:05:00|1.50|7", "-|-|-"]);
}
