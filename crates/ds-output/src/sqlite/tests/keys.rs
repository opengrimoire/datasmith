//! Keys that come back from a database.

use super::super::keys::keys;
use super::{column, save, table, with};
use crate::OutputError;
use ds_recipe::check::ColumnType;
use sqlx::AssertSqlSafe;
use std::path::Path;

fn read(place: &Path, name: &str, columns: &[(&str, ColumnType)]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    let is_there = keys::<OutputError>(place, name, columns, |cells| {
        let cells: Vec<&str> = cells.iter().map(|cell| cell.unwrap_or("-")).collect();
        found.push(cells.join("|"));
        Ok(())
    });
    is_there.unwrap().then_some(found)
}

#[test]
fn a_key_comes_back_as_it_was_written() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let kinds = [
        ("rowid", ColumnType::Text),
        ("number", ColumnType::Integer),
        ("price", ColumnType::Decimal { scale: 2 }),
        ("day", ColumnType::Date),
        ("moment", ColumnType::DateTime),
        ("is \"on\"", ColumnType::Boolean),
    ];
    let mut own = table(
        kinds
            .iter()
            .map(|(name, kind)| column(name, *kind))
            .collect(),
    );
    own.name = "own".to_owned();
    let first = [
        "007",
        "-7",
        "0.10",
        "2026-01-31",
        "2026-01-31T13:05:00",
        "true",
    ];
    let second = [
        "1e3",
        "9007199254740993",
        "-1234567890123.45",
        "0999-12-01",
        "2026-01-01T00:00:00",
        "false",
    ];
    let rows = [first.map(Some), second.map(Some), [None; 6]];
    let rows: Vec<&[Option<&str>]> = rows.iter().map(<[_; 6]>::as_slice).collect();
    save(&place, &own, &rows).unwrap();
    let found = read(&place, "own", &kinds).unwrap();
    assert_eq!(
        found,
        [first.join("|"), second.join("|"), "-|-|-|-|-|-".to_owned()]
    );
    assert_eq!(read(&place, "own", &[("other", ColumnType::Text)]), None);
    assert_eq!(read(&place, "nothing", &kinds), None);
}

#[test]
fn a_value_of_another_kind_is_no_key() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let own = table(vec![column("price", ColumnType::Decimal { scale: 1 })]);
    save(&place, &own, &[&[Some("2.0")]]).unwrap();
    with(&place, async |connection| {
        for value in ["x'01'", "2.55", "3"] {
            let sql = format!("INSERT INTO \"{}\" VALUES ({value})", own.name);
            // The conditions of the table would refuse some of them.
            sqlx::query("PRAGMA ignore_check_constraints = ON")
                .execute(&mut *connection)
                .await
                .unwrap();
            sqlx::query(AssertSqlSafe(sql))
                .execute(&mut *connection)
                .await
                .unwrap();
        }
    });
    let kinds = [("price", ColumnType::Decimal { scale: 1 })];
    assert_eq!(
        read(&place, &own.name, &kinds).unwrap(),
        ["2.0", "-", "-", "3.0"]
    );
}

#[test]
fn many_keys_come_in_pages() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let own = table(vec![column("code", ColumnType::Integer)]);
    save(&place, &own, &[]).unwrap();
    with(&place, async |connection| {
        let sql = format!(
            "WITH RECURSIVE n(x) AS (SELECT -3 UNION ALL SELECT x + 1 FROM n WHERE x < 4500) \
             INSERT INTO \"{0}\" (rowid, code) SELECT x, x FROM n",
            own.name
        );
        sqlx::query(AssertSqlSafe(sql))
            .execute(&mut *connection)
            .await
            .unwrap();
    });
    let found = read(&place, &own.name, &[("code", ColumnType::Integer)]).unwrap();
    let expected: Vec<String> = (-3..=4500).map(|number: i32| number.to_string()).collect();
    assert_eq!(found, expected);
}
