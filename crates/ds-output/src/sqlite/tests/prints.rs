use super::super::inside::Staging;
use super::super::prints::{Before, Prints};
use super::{column, save, table, texts, with};
use crate::OutputError;
use crate::table::Table;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::ColumnId;
use std::path::{Path, PathBuf};

const ROWS: [&[Option<&str>]; 3] = [
    &[
        Some("Ana"),
        Some("7"),
        Some("10.50"),
        Some("true"),
        Some("2026-01-31T13:05:00"),
        Some("12345678901234567.80"),
    ],
    &[None, Some("-3"), Some("-0.00"), Some("false"), None, None],
    &[Some(""), None, Some("3.00"), None, None, Some("0.10")],
];

/// A table with each kind of value, and a number for each row.
fn sales(generated: Option<&str>) -> Table {
    let mut long = column("long", ColumnType::Decimal { scale: 2 });
    long.digits = 19;
    let mut sales = table(vec![
        column("name", ColumnType::Text),
        column("pieces", ColumnType::Integer),
        column("amount", ColumnType::Decimal { scale: 2 }),
        column("paid", ColumnType::Boolean),
        column("moment", ColumnType::DateTime),
        long,
    ]);
    for (id, column) in (1..).zip(&mut sales.columns) {
        column.id = ColumnId(id);
    }
    sales.generated = generated.map(str::to_owned);
    sales
}

fn there(table: &Table) -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    save(&place, table, &ROWS).unwrap();
    (folder, place)
}

fn read(place: &Path, table: &Table, without: &[ColumnId]) -> Vec<(i64, Vec<u8>)> {
    let mut rows = Vec::new();
    let mut before = Before::new(place).unwrap();
    before
        .rows::<OutputError>(table, without, |number, bytes| {
            rows.push((number, bytes.to_vec()));
            Ok(())
        })
        .unwrap();
    rows
}

#[test]
fn a_row_has_the_same_bytes_in_the_files_and_in_the_database() {
    for generated in [None, Some("id")] {
        let sales = sales(generated);
        let (_folder, place) = there(&sales);
        // The second time without the first column.
        let first = [sales.columns[0].id];
        for without in [&[], first.as_slice()] {
            let mut prints = Prints::new(&sales, without);
            let own: Vec<(i64, Vec<u8>)> = (1..)
                .zip(ROWS)
                .map(|(number, cells)| (number, prints.row(cells).unwrap().to_vec()))
                .collect();
            assert_eq!(read(&place, &sales, without), own);
            assert!(own[0].1 != own[1].1 && own[1].1 != own[2].1);
        }
    }
}

#[test]
fn a_value_that_somebody_changed_has_other_bytes() {
    let sales = sales(Some("id"));
    let (_folder, place) = there(&sales);
    let before = read(&place, &sales, &[]);
    for change in [
        "UPDATE sales SET amount = 10.505 WHERE id = 1",
        "UPDATE sales SET name = NULL WHERE id = 3",
        "UPDATE sales SET name = x'416e61' WHERE id = 1",
    ] {
        with(&place, async |connection| {
            let query = sqlx::query(sqlx::AssertSqlSafe(change.to_owned()));
            query.execute(connection).await.unwrap();
        });
        assert_ne!(read(&place, &sales, &[]), before, "{change}");
    }
}

#[test]
fn new_rows_get_the_numbers_that_they_should_have() {
    let sales = sales(Some("id"));
    let (folder, place) = there(&sales);
    let mut staging = Staging::new(&folder.path().join("staged")).unwrap();
    let mut rows = staging.table(&sales).unwrap();
    rows.numbered(41, ROWS[0], None).unwrap();
    rows.numbered(42, ROWS[0], None).unwrap();
    rows.finish().unwrap();
    let staged = staging.finish().unwrap();
    let mut inside = staged.begin(Before::new(&place).unwrap()).unwrap();
    let found = inside.compare(0).unwrap();
    assert_eq!((found.before, found.rows, found.new), (3, 2, 2));
    let new = inside.insert::<OutputError>(0, || Ok(())).unwrap();
    inside.commit(&[found.before + new]).unwrap();
    let rows = texts(&place, "SELECT concat(id, name) FROM sales ORDER BY id");
    assert_eq!(rows, ["1Ana", "2", "3", "41Ana", "42Ana"]);
}

#[test]
fn a_change_after_the_first_look_stops_the_transaction() {
    let sales = sales(None);
    let (folder, place) = there(&sales);
    let mut staging = Staging::new(&folder.path().join("staged")).unwrap();
    let rows = staging.table(&sales).unwrap();
    rows.finish().unwrap();
    let staged = staging.finish().unwrap();
    let before = Before::new(&place).unwrap();
    with(&place, async |connection| {
        let query = sqlx::query("DELETE FROM sales WHERE name = 'Ana'");
        query.execute(connection).await.unwrap();
    });
    assert!(matches!(staged.begin(before), Err(OutputError::InUse)));
}

#[test]
fn the_highest_number_ignores_what_is_no_number() {
    let sales = sales(Some("id"));
    let (_folder, place) = there(&sales);
    let highest = |column: &str| Before::new(&place).unwrap().highest("sales", column);
    assert_eq!(highest("id"), Ok(3));
    // The highest number of pieces is 7, and the names are texts.
    assert_eq!(highest("pieces"), Ok(7));
    assert_eq!(highest("name"), Ok(0));
    assert_eq!(highest("nothing"), Ok(0));
    assert_eq!(Before::new(&place).unwrap().highest("other", "id"), Ok(0));
}
