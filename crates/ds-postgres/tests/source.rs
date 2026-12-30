//! What a schema of a real server gives as a source.
#![allow(clippy::unwrap_used, reason = "a test stops at the first surprise")]

use ds_postgres::testing::Database;
use ds_postgres::{
    Part, PostgresError, Purpose, SourceReference, SourceTable, Unread, connect, never, read,
};
use ds_recipe::place::Server;
use ds_recipe::reading::Stored;

const LONGEST: usize = 1024 * 1024;

#[derive(Debug, Default)]
struct Given {
    tables: Vec<SourceTable>,
    rows: Vec<Vec<Vec<Option<String>>>>,
    unread: Vec<(String, Option<String>, Unread)>,
}

impl Given {
    fn names(&self) -> Vec<&str> {
        self.tables
            .iter()
            .map(|table| table.name.as_str())
            .collect()
    }

    /// The rows of a table, with a line for each one.
    fn lines(&self, name: &str) -> Vec<String> {
        let place = self.tables.iter().position(|table| table.name == name);
        let rows = &self.rows[place.unwrap()];
        rows.iter()
            .map(|row| {
                let cells = row.iter().map(|cell| cell.as_deref().unwrap_or("NULL"));
                cells.collect::<Vec<_>>().join("|")
            })
            .collect()
    }

    fn kinds(&self, name: &str) -> Vec<(&str, Stored, u8)> {
        let table = self.tables.iter().find(|table| table.name == name).unwrap();
        let columns = table.columns.iter();
        columns
            .map(|column| (column.name.as_str(), column.kind, column.decimals))
            .collect()
    }

    fn why(&self, table: &str, column: Option<&str>) -> Option<Unread> {
        let mut all = self.unread.iter();
        all.find(|one| one.0 == table && one.1.as_deref() == column)
            .map(|one| one.2)
    }
}

/// Runs statements that name the tables without their schema.
fn make(database: &Database, sql: &str) {
    database.run(&format!("SET search_path = public; {sql}"));
}

fn read_with(
    database: &Database,
    server: &Server,
    mut before_rows: impl FnMut(),
) -> Result<Given, PostgresError> {
    let mut session = connect(server, &database.password, Purpose::Source, never())?;
    let mut given = Given::default();
    read(&mut session, ("public", "d1"), LONGEST, |part| {
        match part {
            Part::Unread { table, column, why } => {
                let column = column.map(ToOwned::to_owned);
                given.unread.push((table.to_owned(), column, why));
            }
            Part::Table(table) => {
                before_rows();
                given.tables.push(table.clone());
                given.rows.push(Vec::new());
            }
            Part::Row(cells) => {
                let cells = cells.iter().map(|cell| cell.map(ToOwned::to_owned));
                given.rows.last_mut().unwrap().push(cells.collect());
            }
        }
        Ok::<_, PostgresError>(())
    })?;
    session.close();
    Ok(given)
}

fn all(database: &Database) -> Given {
    read_with(database, &database.server, || ()).unwrap()
}

#[test]
fn tables_come_with_their_key_and_references() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE TABLE clients (id int PRIMARY KEY, name text); \
         CREATE TABLE \"Clients\" (\"id\" text, \"ID\" text); \
         CREATE TABLE \"odd \"\"name\" (folio int, client int REFERENCES clients, PRIMARY KEY (folio, client)); \
         INSERT INTO clients VALUES (2, 'Ana'), (1, NULL), (3, ''); \
         INSERT INTO \"Clients\" VALUES ('a', 'b'); \
         INSERT INTO \"odd \"\"name\" VALUES (7, 1)",
    );
    let given = all(&database);
    assert_eq!(given.names(), ["Clients", "clients", "odd \"name"]);
    // In the order of the key.
    assert_eq!(given.lines("clients"), ["1|NULL", "2|Ana", "3|"]);
    assert_eq!(given.lines("Clients"), ["a|b"]);
    let last = given.tables.last().unwrap();
    assert_eq!(last.key, ["folio", "client"]);
    assert_eq!(
        last.references,
        [SourceReference {
            columns: vec!["client".to_owned()],
            table: "clients".to_owned(),
            to: vec!["id".to_owned()],
        }]
    );
    assert!(given.unread.is_empty());
}

#[test]
fn values_come_complete() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE DOMAIN price AS numeric(38, 2); CREATE DOMAIN good_price AS price; \
         CREATE TYPE size AS ENUM ('small', 'large'); \
         CREATE TABLE things (a good_price, b numeric, c float8, d bool, e date, f timestamp, g timestamptz, h time, \
           i bytea, j int[], k jsonb, l uuid, m size, n interval, o bigint, p char(5), q numeric(5, 0)); \
         INSERT INTO things VALUES ('123456789012345678901234567890123456.10', 'NaN', 1e20, true, 'infinity', \
           '2026-03-01 08:30:00.25', '2026-03-01 08:30:00-06', '08:30', '\\x00ff', '{1,2}', '{\"a\": 1}', \
           '6ecd8c99-4036-403d-bf84-cf8400f67836', 'large', '1 day 02:00:00', 9007199254740993, 'ab', 12)",
    );
    let given = all(&database);
    assert_eq!(
        given.lines("things"),
        [
            "123456789012345678901234567890123456.10|NaN|1e+20|true|infinity|2026-03-01 08:30:00.25|\
          2026-03-01 14:30:00+00|08:30:00|00ff|{1,2}|{\"a\": 1}|6ecd8c99-4036-403d-bf84-cf8400f67836|large|\
          1 day 02:00:00|9007199254740993|ab|12"
        ]
    );
    let kinds = given.kinds("things");
    assert_eq!(kinds[0], ("a", Stored::Number, 2));
    assert_eq!(kinds[1], ("b", Stored::Number, 0));
    assert_eq!(kinds[3], ("d", Stored::Boolean, 0));
    assert_eq!(kinds[4], ("e", Stored::Date, 0));
    assert_eq!(kinds[5], ("f", Stored::DateTime, 0));
    assert_eq!(kinds[6], ("g", Stored::Text, 0));
    assert_eq!(kinds[7], ("h", Stored::Time, 0));
    assert_eq!(kinds[16], ("q", Stored::Number, 0));
}

#[test]
fn money_has_no_sign_of_a_country() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE TABLE sales (total money); INSERT INTO sales VALUES (1234.5), (-3)",
    );
    let given = all(&database);
    let numbers: Vec<f64> = given
        .lines("sales")
        .iter()
        .map(|line| line.parse().unwrap())
        .collect();
    assert_eq!(numbers, [1234.5, -3.0]);
}

#[test]
fn what_is_not_read_has_a_reason() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        &format!(
            "CREATE TABLE products (id int PRIMARY KEY, photo bytea, notes text, code bytea); \
         INSERT INTO products VALUES (1, decode(repeat('ff', 100), 'hex'), repeat('x', {}), '\\x01'); \
         CREATE TABLE photos (id bytea PRIMARY KEY); INSERT INTO photos SELECT photo FROM products; \
         CREATE TABLE plans (id int); CREATE VIEW totals AS SELECT count(*) FROM products; \
         CREATE MATERIALIZED VIEW stored AS SELECT id FROM products",
            LONGEST + 1
        ),
    );
    let given = all(&database);
    assert_eq!(given.names(), ["products"]);
    assert_eq!(given.lines("products"), ["1|01"]);
    assert_eq!(given.why("products", Some("photo")), Some(Unread::Content));
    assert_eq!(given.why("products", Some("notes")), Some(Unread::Content));
    assert_eq!(given.why("photos", Some("id")), Some(Unread::Content));
    assert_eq!(given.why("plans", None), Some(Unread::Empty));
    assert_eq!(given.why("totals", None), Some(Unread::View));
    assert_eq!(given.why("stored", None), Some(Unread::View));
}

#[test]
fn a_divided_table_is_one_and_its_heirs_are_their_own() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE TABLE sales (year int, folio int, PRIMARY KEY (year, folio)) PARTITION BY LIST (year); \
         CREATE TABLE sales_25 PARTITION OF sales FOR VALUES IN (2025); \
         CREATE TABLE sales_26 PARTITION OF sales FOR VALUES IN (2026); \
         INSERT INTO sales VALUES (2026, 1), (2025, 9); \
         CREATE TABLE people (name text); CREATE TABLE workers (pay int) INHERITS (people); \
         INSERT INTO people VALUES ('Ana'); INSERT INTO workers VALUES ('Luis', 5)",
    );
    let given = all(&database);
    assert_eq!(given.names(), ["people", "sales", "workers"]);
    assert_eq!(given.lines("sales"), ["2025|9", "2026|1"]);
    assert_eq!(given.lines("people"), ["Ana"]);
    assert_eq!(given.lines("workers"), ["Luis|5"]);
    assert_eq!(given.tables[1].key, ["year", "folio"]);
}

#[test]
fn a_part_of_a_table_in_another_schema_is_a_table() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE SCHEMA whole; CREATE TABLE whole.sales (year int, folio int) PARTITION BY LIST (year); \
         CREATE TABLE sales_26 PARTITION OF whole.sales FOR VALUES IN (2026); \
         INSERT INTO sales_26 VALUES (2026, 1)",
    );
    let given = all(&database);
    assert_eq!(given.names(), ["sales_26"]);
    assert_eq!(given.lines("sales_26"), ["2026|1"]);
}

#[test]
fn a_user_without_all_rights_learns_what_is_missing() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut server = database.person("other");
    server.schema = "public".to_owned();
    let user = format!("\"{}\"", server.user);
    make(
        &database,
        &format!(
            "CREATE TABLE open (id int PRIMARY KEY, pay int); CREATE TABLE closed (id int); \
         CREATE TABLE part (id int, own text); ALTER TABLE part ENABLE ROW LEVEL SECURITY; \
         CREATE POLICY mine ON part USING (own = current_user); \
         INSERT INTO open VALUES (1, 100); INSERT INTO closed VALUES (1); INSERT INTO part VALUES (1, 'x'); \
         GRANT SELECT (id) ON open TO {user}; GRANT SELECT ON part TO {user}",
        ),
    );
    let password = ds_postgres::Password::new("other".to_owned());
    let mut session = connect(&server, &password, Purpose::Source, never()).unwrap();
    let mut given = Given::default();
    read(&mut session, ("public", "d1"), LONGEST, |part| {
        match part {
            Part::Unread { table, column, why } => {
                let column = column.map(ToOwned::to_owned);
                given.unread.push((table.to_owned(), column, why));
            }
            Part::Table(table) => given.tables.push(table.clone()),
            Part::Row(cells) => assert_eq!(cells, [Some("1")]),
        }
        Ok::<_, PostgresError>(())
    })
    .unwrap();
    assert_eq!(given.names(), ["open"]);
    assert_eq!(given.why("open", Some("pay")), Some(Unread::Denied));
    assert_eq!(given.why("closed", None), Some(Unread::Denied));
    // Rows that are missing without a word would be a wrong total.
    assert_eq!(given.why("part", None), Some(Unread::Hidden));
}

#[test]
fn all_tables_are_from_the_same_moment() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE TABLE a (id int); CREATE TABLE b (id int); INSERT INTO a VALUES (1); INSERT INTO b VALUES (1)",
    );
    let mut is_first = true;
    let given = read_with(&database, &database.server, || {
        if std::mem::take(&mut is_first) {
            make(
                &database,
                "INSERT INTO a VALUES (2); INSERT INTO b VALUES (2); UPDATE b SET id = 5",
            );
        }
    });
    let given = given.unwrap();
    assert_eq!(given.lines("a"), ["1"]);
    assert_eq!(given.lines("b"), ["1"]);
}

#[test]
fn many_rows_and_wide_ones_arrive() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE TABLE lines (id int PRIMARY KEY, note text); \
         INSERT INTO lines SELECT n, CASE WHEN n % 5000 = 0 THEN repeat('y', 900000) ELSE 'n' END \
         FROM generate_series(1, 20000) AS n",
    );
    let given = all(&database);
    let lines = given.lines("lines");
    assert_eq!(lines.len(), 20_000);
    assert_eq!(lines[4_999].len(), 900_005);
}

#[test]
fn reading_can_be_stopped() {
    let Some(database) = Database::new() else {
        return;
    };
    make(
        &database,
        "CREATE TABLE a (id int); INSERT INTO a SELECT generate_series(1, 1000)",
    );
    let mut session = connect(
        &database.server,
        &database.password,
        Purpose::Source,
        never(),
    )
    .unwrap();
    let mut rows = 0;
    let end = read(&mut session, ("public", "d1"), LONGEST, |part| {
        rows += usize::from(matches!(part, Part::Row(_)));
        if rows < 10 {
            Ok(())
        } else {
            Err(PostgresError::Stopped)
        }
    });
    assert_eq!(end, Err(PostgresError::Stopped));
    assert_eq!(rows, 10);
}
