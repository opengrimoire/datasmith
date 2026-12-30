use super::super::inside::Staging;
use super::super::others::{Again, Old, has_others};
use super::super::place::{Sign, sign};
use super::super::prints::Before;
use super::{column, start, table, texts, with};
use crate::OutputError;
use crate::compared::{Kind, Other};
use crate::table::{Reference, Table};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, TableId};
use sqlx::AssertSqlSafe;
use std::path::{Path, PathBuf};

type Rows<'a> = &'a [&'a [Option<&'a str>]];

const CLIENTS: Rows<'static> = &[&[Some("1"), Some("Ana")], &[Some("2"), Some("Luis")]];
const ORDERS: Rows<'static> = &[
    &[Some("10"), Some("1"), Some("1.50")],
    &[Some("11"), Some("2"), Some("2.00")],
];

fn clients() -> Table {
    let mut clients = table(vec![
        column("code", ColumnType::Text),
        column("name", ColumnType::Text),
    ]);
    clients.name = "clients".to_owned();
    clients.key = vec![0];
    number(&mut clients, 1);
    clients
}

fn orders() -> Table {
    let mut orders = table(vec![
        column("folio", ColumnType::Text),
        column("client", ColumnType::Text),
        column("amount", ColumnType::Decimal { scale: 2 }),
    ]);
    orders.id = TableId(2);
    orders.name = "orders".to_owned();
    orders.key = vec![0];
    orders.references = vec![Reference {
        columns: vec![1],
        table: "clients".to_owned(),
        key: vec!["code".to_owned()],
        index: Some("orders_client".to_owned()),
    }];
    number(&mut orders, 10);
    orders
}

fn number(table: &mut Table, first: u32) {
    for (column, id) in table.columns.iter_mut().zip(first..) {
        column.id = ColumnId(id);
    }
}

fn old(table: &Table) -> Old {
    let columns = table.columns.iter();
    let columns = columns.map(|column| (Some(column.id), column.name.clone()));
    let generated = table.generated.iter().map(|name| (None, name.clone()));
    let references = table.references.iter().map(|reference| {
        let columns = reference.columns.iter();
        columns
            .map(|place| table.columns[*place].name.clone())
            .collect()
    });
    Old {
        id: table.id,
        name: table.name.clone(),
        columns: columns.chain(generated).collect(),
        references: references.collect(),
    }
}

/// A folder with a database of two clients and two orders, and what other people made in it.
fn there(others: &[&'static str]) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let mut writer = start(&place).unwrap();
    for (table, rows) in [(clients(), CLIENTS), (orders(), ORDERS)] {
        let mut own = writer.table(&table).unwrap();
        for row in rows {
            own.row(row, None).unwrap();
        }
        own.finish().unwrap();
    }
    writer.finish().unwrap().replace().unwrap();
    with(&place, async |connection| {
        for sql in others {
            sqlx::query(AssertSqlSafe(*sql))
                .execute(&mut *connection)
                .await
                .unwrap();
        }
    });
    (folder, place)
}

fn again(place: &Path, tables: &[(&Table, Rows<'_>)]) -> Again {
    let mut staging = Staging::new(&place.parent().unwrap().join("staged")).unwrap();
    for (table, rows) in tables {
        let mut writer = staging.table(table).unwrap();
        for cells in *rows {
            writer.row(cells, None).unwrap();
        }
        writer.finish().unwrap();
    }
    let old = vec![old(&clients()), old(&orders())];
    let staged = staging.finish().unwrap();
    staged.again(Before::new(place).unwrap(), old).unwrap()
}

/// Makes the tables again, and says what does not fit.
fn make(place: &Path, tables: &[(&Table, Rows<'_>)]) -> Vec<Other> {
    let mut again = again(place, tables);
    assert_eq!(again.taken(), None);
    let found = again.make(|| Ok::<_, OutputError>(())).unwrap();
    let after: Vec<u64> = tables.iter().map(|(_, rows)| rows.len() as u64).collect();
    again.commit(&after).unwrap();
    found
}

fn other(kind: Kind, name: &str, is_lost: bool) -> Other {
    Other {
        kind,
        name: name.to_owned(),
        is_lost,
    }
}

fn names(place: &Path) -> Vec<String> {
    let sql = "SELECT name FROM sqlite_schema WHERE sql NOT NULL ORDER BY name";
    texts(place, sql)
}

#[test]
fn a_database_of_the_last_run_has_nothing_of_others() {
    let (_folder, place) = there(&[]);
    let old = [old(&clients()), old(&orders())];
    assert!(!has_others(&place, &old).unwrap());
    with(&place, async |connection| {
        let sql = "CREATE INDEX by_name ON clients (name)";
        sqlx::query(sql).execute(connection).await.unwrap();
    });
    assert!(has_others(&place, &old).unwrap());
}

#[test]
fn everything_of_others_stays_and_works() {
    let (_folder, place) = there(&[
        "CREATE TABLE notes (id INTEGER PRIMARY KEY, client TEXT REFERENCES clients (code))",
        "INSERT INTO notes VALUES (1, '1')",
        "CREATE VIEW totals AS SELECT client, sum(amount) AS total FROM orders GROUP BY client",
        "CREATE UNIQUE INDEX by_name ON clients (name)",
        "CREATE TABLE log (folio TEXT)",
        "CREATE TRIGGER logs AFTER INSERT ON orders BEGIN INSERT INTO log VALUES (new.folio); END",
    ]);
    let before = names(&place);
    let number = |place: &Path| sign(place).unwrap().map(|Sign { number, .. }| number);
    let first = number(&place);
    let more: Rows<'_> = &[ORDERS[0], ORDERS[1], &[Some("12"), Some("1"), Some("4.00")]];
    let found = make(&place, &[(&clients(), CLIENTS), (&orders(), more)]);
    assert_eq!(found, []);
    assert_eq!(names(&place), before);
    assert_ne!(number(&place), first);
    let totals = texts(&place, "SELECT client || ' ' || total FROM totals");
    assert_eq!(totals, ["1 5.5", "2 2"]);
    // The rows of a run are no news for a trigger. The next one is.
    assert_eq!(texts(&place, "SELECT folio FROM log"), [""; 0]);
    let sql = "INSERT INTO orders VALUES ('13', '1', 1.0) RETURNING folio";
    texts(&place, sql);
    assert_eq!(texts(&place, "SELECT folio FROM log"), ["13"]);
}

#[test]
fn a_name_that_is_gone_is_found_also_where_sqlite_accepts_it() {
    let (_folder, place) = there(&[
        "CREATE VIEW plain AS SELECT amount FROM orders",
        "CREATE VIEW quoted AS SELECT \"amount\" FROM orders",
        "CREATE VIEW other AS SELECT folio AS amounts FROM orders",
        "CREATE INDEX by_amount ON orders (\"amount\", folio)",
        "CREATE TRIGGER reads AFTER INSERT ON orders BEGIN SELECT new.amount; END",
        "CREATE TRIGGER writes AFTER INSERT ON clients BEGIN UPDATE orders SET amount = 0; END",
        "CREATE TRIGGER fine AFTER INSERT ON orders BEGIN SELECT new.folio; END",
    ]);
    let mut renamed = orders();
    renamed.columns[2].name = "total".to_owned();
    let found = make(&place, &[(&clients(), CLIENTS), (&renamed, ORDERS)]);
    let expected = [
        other(Kind::View, "plain", false),
        other(Kind::View, "quoted", false),
        other(Kind::Index, "by_amount", true),
        other(Kind::Trigger, "reads", true),
        other(Kind::Trigger, "writes", true),
    ];
    assert_eq!(found, expected);
    let left = [
        "clients",
        "fine",
        "orders",
        "orders_client",
        "other",
        "plain",
        "quoted",
    ];
    assert_eq!(names(&place), left);
}

#[test]
fn two_columns_that_change_their_names_with_each_other_are_found() {
    let (_folder, place) = there(&["CREATE VIEW all_names AS SELECT name FROM clients"]);
    let mut changed = clients();
    changed.columns[0].name = "name".to_owned();
    changed.columns[1].name = "code".to_owned();
    let mut orders = orders();
    orders.references[0].key = vec!["name".to_owned()];
    let found = make(&place, &[(&changed, CLIENTS), (&orders, ORDERS)]);
    assert_eq!(found, [other(Kind::View, "all_names", false)]);
}

#[test]
fn what_did_not_work_before_is_no_news() {
    let (_folder, place) = there(&[
        "CREATE VIEW broken AS SELECT missing FROM clients",
        "CREATE TRIGGER fails AFTER INSERT ON clients BEGIN INSERT INTO nowhere VALUES (1); END",
    ]);
    let before = names(&place);
    let found = make(&place, &[(&clients(), CLIENTS), (&orders(), ORDERS)]);
    assert_eq!(found, []);
    assert_eq!(names(&place), before);
}

#[test]
fn a_broken_part_does_not_hide_another_one() {
    let (_folder, place) = there(&[
        "CREATE VIEW names AS SELECT 1 AS n",
        "CREATE TRIGGER into_names INSTEAD OF INSERT ON names BEGIN INSERT INTO clients (name) VALUES (new.n); END",
        "CREATE TRIGGER fails AFTER INSERT ON orders BEGIN INSERT INTO nowhere VALUES (1); END",
        "CREATE TRIGGER counts AFTER DELETE ON orders BEGIN UPDATE clients SET name = 'none'; END",
    ]);
    let mut renamed = clients();
    renamed.columns[1].name = "full_name".to_owned();
    let found = make(&place, &[(&renamed, CLIENTS), (&orders(), ORDERS)]);
    let expected = [
        other(Kind::Trigger, "into_names", false),
        other(Kind::Trigger, "counts", true),
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_reference_to_a_table_that_is_gone_is_found_without_rows() {
    let (_folder, place) = there(&[
        "CREATE TABLE notes (folio TEXT REFERENCES Orders (folio))",
        "CREATE TABLE lost (folio TEXT REFERENCES nowhere (folio))",
    ]);
    let found = make(&place, &[(&clients(), CLIENTS)]);
    assert_eq!(found, [other(Kind::Table, "notes", false)]);
}

#[test]
fn a_text_that_hides_more_statements_is_refused() {
    // The things of others are made again from their text, and a connection runs all statements of a text.
    for thing in [
        "CREATE TRIGGER hides AFTER INSERT ON orders BEGIN SELECT 1; END",
        "CREATE INDEX hides ON orders (amount)",
        "CREATE VIEW hides AS SELECT 1",
    ] {
        let (_folder, place) = there(&[
            thing,
            "PRAGMA writable_schema = ON",
            "UPDATE sqlite_schema SET sql = sql || '; CREATE TABLE stolen (a)' WHERE name = 'hides'",
        ]);
        let before = std::fs::read(&place).unwrap();
        assert_eq!(
            has_others(&place, &[old(&clients()), old(&orders())]),
            Err(OutputError::Write),
            "{thing}"
        );
        assert_eq!(std::fs::read(&place).unwrap(), before);
    }
}

#[test]
fn an_index_that_refuses_the_new_rows_is_found() {
    let (_folder, place) = there(&["CREATE UNIQUE INDEX one ON clients (name)"]);
    let twice: Rows<'_> = &[&[Some("1"), Some("Ana")], &[Some("2"), Some("Ana")]];
    let found = make(&place, &[(&clients(), twice), (&orders(), ORDERS)]);
    assert_eq!(found, [other(Kind::Index, "one", true)]);
    assert_eq!(texts(&place, "SELECT name FROM clients"), ["Ana", "Ana"]);
}

#[test]
fn rows_of_others_that_lose_their_partner_are_found() {
    let (_folder, place) = there(&[
        "PRAGMA foreign_keys = OFF",
        "CREATE TABLE notes (client TEXT REFERENCES clients (code))",
        "INSERT INTO notes VALUES ('2'), ('7')",
        "CREATE TABLE empty (client TEXT REFERENCES clients (code))",
        "CREATE TABLE own (id INTEGER PRIMARY KEY, up INTEGER REFERENCES own (id))",
    ]);
    let tables = (clients(), orders());
    let same = make(&place, &[(&tables.0, CLIENTS), (&tables.1, ORDERS)]);
    assert_eq!(same, []);
    let fewer = make(
        &place,
        &[(&tables.0, &CLIENTS[..1]), (&tables.1, &ORDERS[..1])],
    );
    assert_eq!(fewer, [other(Kind::Table, "notes", false)]);
    // Another key is an error for SQLite, also in a table without rows.
    let mut other_key = clients();
    other_key.key = vec![1];
    let mut alone = orders();
    alone.references = Vec::new();
    let found = make(&place, &[(&other_key, CLIENTS), (&alone, ORDERS)]);
    let expected = [
        other(Kind::Table, "notes", false),
        other(Kind::Table, "empty", false),
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_table_that_the_recipe_lost_goes_away_with_its_things() {
    let (_folder, place) = there(&[
        "CREATE VIEW sums AS SELECT count(*) AS n FROM orders",
        "CREATE INDEX by_amount ON orders (amount)",
        "CREATE INDEX by_name ON clients (name)",
    ]);
    let found = make(&place, &[(&clients(), CLIENTS)]);
    let expected = [
        other(Kind::View, "sums", false),
        other(Kind::Index, "by_amount", true),
    ];
    assert_eq!(found, expected);
    assert_eq!(names(&place), ["by_name", "clients", "sums"]);
}

#[test]
fn a_name_of_others_is_never_taken() {
    let (_folder, place) = there(&["CREATE TABLE Items (id INTEGER)"]);
    let mut items = orders();
    items.name = "items".to_owned();
    let tables: [(&Table, Rows<'_>); 2] = [(&clients(), CLIENTS), (&items, ORDERS)];
    assert_eq!(again(&place, &tables).taken(), Some("Items"));
    let (_folder, place) = there(&["CREATE VIEW by_client AS SELECT 1"]);
    let mut indexed = orders();
    indexed.references[0].index = Some("by_client".to_owned());
    let tables: [(&Table, Rows<'_>); 2] = [(&clients(), CLIENTS), (&indexed, ORDERS)];
    assert_eq!(again(&place, &tables).taken(), Some("by_client"));
}

#[test]
fn without_the_end_everything_is_as_it_was() {
    let (_folder, place) = there(&["CREATE VIEW all_names AS SELECT name FROM clients"]);
    let before = std::fs::read(&place).unwrap();
    let mut again = again(&place, &[(&clients(), &CLIENTS[..1])]);
    again.make(|| Ok::<_, OutputError>(())).unwrap();
    drop(again);
    assert_eq!(std::fs::read(&place).unwrap(), before);
}

#[test]
fn a_program_that_has_the_database_open_sees_the_new_tables() {
    let (_folder, place) = there(&["CREATE VIEW all_names AS SELECT name FROM clients"]);
    with(&place, async |connection| {
        let count = "SELECT count(*) FROM all_names";
        let found: i64 = sqlx::query_scalar(count)
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert_eq!(found, 2);
        let place = place.clone();
        // The writer has its own runtime, and a runtime cannot start in another one.
        let other = std::thread::spawn(move || {
            make(
                &place,
                &[(&clients(), &CLIENTS[..1]), (&orders(), &ORDERS[..1])],
            )
        });
        assert_eq!(other.join().unwrap(), []);
        let found: i64 = sqlx::query_scalar(count)
            .fetch_one(connection)
            .await
            .unwrap();
        assert_eq!(found, 1);
    });
}
