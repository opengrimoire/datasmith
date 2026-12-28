use super::super::inside::{Staged, Staging, has_tables};
use super::super::place::{Sign, sign};
use super::super::prints::Before;
use super::{PLACE, column, save, table, texts, with};
use crate::OutputError;
use crate::compared::Compared;
use crate::table::{Column, Reference, Table};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::TableId;
use ds_recipe::recipe::Blanks;
use sqlx::AssertSqlSafe;
use sqlx::sqlite::SqliteConnection;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

type Row<'a> = (&'a [Option<&'a str>], Option<&'a str>);

fn people() -> Table {
    let mut people = table(vec![
        column("code", ColumnType::Text),
        column("name", ColumnType::Text),
        column("amount", ColumnType::Decimal { scale: 2 }),
    ]);
    people.name = "people".to_owned();
    people.key = vec![0];
    people
}

/// A folder with a database of three people.
fn there() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let rows: [&[Option<&str>]; 3] = [
        &[Some("1"), Some("Ana"), Some("10.50")],
        &[Some("2"), Some("Luis"), None],
        &[Some("3"), None, Some("7.00")],
    ];
    save(&place, &people(), &rows).unwrap();
    (folder, place)
}

fn staged(place: &Path, tables: &[(&Table, &[Row<'_>])]) -> Staged {
    let file = place.parent().unwrap().join("staged");
    let mut staging = Staging::new(&file).unwrap();
    for (table, rows) in tables {
        let mut writer = staging.table(table).unwrap();
        for (cells, unsaid) in *rows {
            writer.row(cells, *unsaid).unwrap();
        }
        writer.finish().unwrap();
    }
    staging.finish().unwrap()
}

const fn go_on() -> Result<(), OutputError> {
    Ok(())
}

/// Adds the new rows, and changes the old ones if somebody says what a blank cell does.
fn put(place: &Path, rows: &[Row<'_>], update: Option<Blanks>) -> Result<Compared, OutputError> {
    let mut inside = staged(place, &[(&people(), rows)]).begin(Before::new(place)?)?;
    let found = inside.compare(0)?;
    if let Some(blanks) = update {
        inside.update(0, blanks, go_on)?;
    }
    let new = inside.insert(0, go_on)?;
    assert_eq!(new, found.new);
    inside.commit(&[found.before + new])?;
    Ok(found)
}

fn all(place: &Path) -> Vec<String> {
    let sql = "SELECT concat_ws('|', code, ifnull(name, '-'), ifnull(amount, '-')) FROM people ORDER BY rowid";
    texts(place, sql)
}

async fn run(connection: &mut SqliteConnection, sql: &str) {
    let query = sqlx::query(AssertSqlSafe(sql.to_owned()));
    query.execute(connection).await.unwrap();
}

const ROWS: &[Row<'static>] = &[
    // The same, with another writing of the number.
    (&[Some("1"), Some("Ana"), Some("10.5")], None),
    // Another name, and a value where the database has none.
    (&[Some("2"), Some("Luisa"), Some("4.00")], None),
    // A name, and a blank cell where the database has a value.
    (&[Some("3"), Some("Eva"), None], None),
    (&[Some("4"), Some("Leo"), Some("1.25")], None),
];

#[test]
fn new_rows_are_added_and_the_others_stay() {
    let (folder, place) = there();
    let before = sign(&place).unwrap().unwrap();
    let found = put(&place, ROWS, None).unwrap();
    let expected = Compared {
        before: 3,
        rows: 4,
        new: 1,
        others: 2,
        blanks: 1,
        changed: 2,
        unsaid: 0,
    };
    assert_eq!(found, expected);
    let rows = ["1|Ana|10.5", "2|Luis|-", "3|-|7", "4|Leo|1.25"];
    assert_eq!(all(&place), rows);
    let after = sign(&place).unwrap().unwrap();
    assert!(after.is_ours && after.number != before.number);
    // The file of the project is not there anymore.
    let names = fs::read_dir(folder.path()).unwrap().count();
    assert_eq!(names, 1);
    // The same rows a second time are all there.
    let found = put(&place, &ROWS[3..], None).unwrap();
    assert_eq!((found.new, found.changed), (0, 0));
}

#[test]
fn a_blank_cell_does_what_the_person_said() {
    for (blanks, last) in [(Blanks::Keep, "3|Eva|7"), (Blanks::Empty, "3|Eva|-")] {
        let (_folder, place) = there();
        put(&place, ROWS, Some(blanks)).unwrap();
        let rows = ["1|Ana|10.5", "2|Luisa|4", last, "4|Leo|1.25"];
        assert_eq!(all(&place), rows, "{blanks:?}");
    }
}

#[test]
fn a_cell_that_the_files_do_not_know_never_removes_a_value() {
    let (_folder, place) = there();
    let rows: &[Row<'_>] = &[(&[Some("1"), None, None], Some(",2,"))];
    let found = put(&place, rows, Some(Blanks::Empty)).unwrap();
    assert_eq!((found.others, found.blanks, found.unsaid), (0, 1, 1));
    assert_eq!(all(&place)[0], "1|-|10.5");
}

#[test]
fn without_the_end_nothing_changed() {
    let (_folder, place) = there();
    let before = (all(&place), fs::read(&place).unwrap());
    let mut inside = staged(&place, &[(&people(), ROWS)])
        .begin(Before::new(&place).unwrap())
        .unwrap();
    inside.update(0, Blanks::Empty, go_on).unwrap();
    inside.insert(0, go_on).unwrap();
    drop(inside);
    assert_eq!((all(&place), fs::read(&place).unwrap()), before);
    // Another number of rows than expected takes everything back too.
    let mut inside = staged(&place, &[(&people(), ROWS)])
        .begin(Before::new(&place).unwrap())
        .unwrap();
    inside.insert(0, go_on).unwrap();
    assert_eq!(inside.commit(&[3]), Err(OutputError::Write));
    // And so does a stop.
    let mut inside = staged(&place, &[(&people(), ROWS)])
        .begin(Before::new(&place).unwrap())
        .unwrap();
    let stopped = inside.insert(0, || Err(OutputError::Denied));
    assert_eq!(stopped, Err(OutputError::Denied));
    drop(inside);
    assert_eq!((all(&place), fs::read(&place).unwrap()), before);
}

#[test]
fn a_program_that_has_the_database_open_sees_the_new_rows() {
    for mode in ["DELETE", "WAL"] {
        let (_folder, place) = there();
        with(&place, async |connection| {
            run(connection, &format!("PRAGMA journal_mode = {mode}")).await;
            run(connection, "INSERT INTO people VALUES ('9', 'Own', 1)").await;
            let own = place.clone();
            let work = std::thread::spawn(move || put(&own, ROWS, None));
            assert_eq!(work.join().unwrap().unwrap().before, 4, "{mode}");
            let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM people")
                .fetch_one(&mut *connection)
                .await
                .unwrap();
            assert_eq!(rows, 5, "{mode}");
            let own = place.clone();
            let known = std::thread::spawn(move || sign(&own)).join().unwrap();
            assert!(matches!(known, Ok(Some(Sign { is_ours: true, .. }))));
        });
        assert_eq!(all(&place).len(), 5, "{mode}");
    }
}

#[test]
fn a_program_that_writes_is_not_disturbed() {
    let (_folder, place) = there();
    with(&place, async |connection| {
        run(connection, "BEGIN IMMEDIATE").await;
        let own = place.clone();
        let work = std::thread::spawn(move || put(&own, ROWS, None));
        assert_eq!(work.join().unwrap().unwrap_err(), OutputError::InUse);
        run(connection, "ROLLBACK").await;
    });
    assert_eq!(all(&place).len(), 3);
}

#[test]
fn another_structure_is_refused() {
    let changes = [
        "ALTER TABLE people ADD COLUMN city TEXT",
        "ALTER TABLE people RENAME COLUMN name TO full_name",
        "DROP TABLE people",
        "ALTER TABLE people RENAME TO old; CREATE VIEW people AS SELECT * FROM old",
        "DROP TABLE people; CREATE TABLE people (code TEXT NOT NULL, name TEXT, amount DECIMAL(15, 2))",
    ];
    for change in changes {
        let (_folder, place) = there();
        with(&place, async |connection| {
            for sql in change.split("; ") {
                run(connection, sql).await;
            }
        });
        assert_eq!(has_tables(&place, &[people()]), Ok(false), "{change}");
        let begun = staged(&place, &[(&people(), ROWS)]).begin(Before::new(&place).unwrap());
        assert!(matches!(begun, Err(OutputError::Changed)), "{change}");
    }
    let (_folder, place) = there();
    let mut longer = people();
    longer.columns[2].digits = 20;
    // Such a number would lose digits in the column that is there.
    assert_eq!(has_tables(&place, &[longer]), Ok(false));
    let mut noted = people();
    noted.columns[1].comment = Some("The complete name".to_owned());
    assert_eq!(has_tables(&place, &[noted]), Ok(true));
}

#[test]
fn objects_of_other_people_stay() {
    let (_folder, place) = there();
    with(&place, async |connection| {
        for sql in [
            "CREATE TABLE log (code TEXT)",
            "CREATE TRIGGER note AFTER INSERT ON people BEGIN INSERT INTO log VALUES (new.code); END",
            "CREATE INDEX by_name ON people (name)",
            "CREATE VIEW names AS SELECT name FROM people",
        ] {
            run(connection, sql).await;
        }
    });
    put(&place, ROWS, None).unwrap();
    assert_eq!(texts(&place, "SELECT code FROM log"), ["4"]);
    let left = texts(&place, "SELECT name FROM sqlite_schema WHERE sql NOT NULL");
    assert_eq!(left, ["people", "log", "note", "by_name", "names"]);
}

#[test]
fn a_new_reference_to_nothing_takes_everything_back() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let mut orders = table(vec![
        column("id", ColumnType::Integer),
        column("person", ColumnType::Text),
    ]);
    orders.key = vec![0];
    orders.id = TableId(2);
    orders.name = "orders".to_owned();
    orders.references = vec![Reference {
        columns: vec![1],
        table: "people".to_owned(),
        key: vec!["code".to_owned()],
        index: None,
    }];
    let mut writer = super::start(&place).unwrap();
    writer.table(&orders).unwrap().finish().unwrap();
    writer.table(&people()).unwrap().finish().unwrap();
    writer.finish().unwrap().replace().unwrap();
    // Somebody else left a reference to nothing. It is not a problem of this run.
    with(&place, async |connection| {
        run(connection, "PRAGMA foreign_keys = OFF").await;
        run(connection, "INSERT INTO orders VALUES (1, 'X')").await;
    });
    let person = people();
    let add = |id, name| {
        let row: &[Row<'_>] = &[(&[Some(id), Some(name)], None)];
        let who: &[Row<'_>] = &[(&[Some("1"), Some("Ana"), None], None)];
        let staged = staged(&place, &[(&orders, row), (&person, who)]);
        let mut inside = staged.begin(Before::new(&place).unwrap()).unwrap();
        let rows = [0, 1].map(|table| {
            let before = inside.compare(table).unwrap().before;
            before + inside.insert(table, go_on).unwrap()
        });
        inside.commit(&rows)
    };
    assert_eq!(add("2", "1"), Ok(()));
    assert_eq!(add("3", "nobody"), Err(OutputError::Write));
    assert_eq!(texts(&place, "SELECT person FROM orders"), ["X", "1"]);
    // Another one is not fine because the old one is right now.
    with(&place, async |connection| {
        run(connection, "INSERT INTO people VALUES ('X', 'Eva', NULL)").await;
        run(connection, "PRAGMA foreign_keys = OFF").await;
        run(connection, "INSERT INTO orders VALUES (4, 'Y')").await;
    });
    assert_eq!(add("5", "nobody"), Err(OutputError::Write));
}

#[test]
fn many_rows_and_columns_are_compared() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let columns: Vec<Column> = (0..1_500)
        .map(|number| column(&format!("c{number}"), ColumnType::Integer))
        .collect();
    let mut wide = table(columns);
    wide.key = vec![0, 1];
    let row = vec![Some("1"); 1_500];
    save(&place, &wide, &[&row]).unwrap();
    let mut other = row.clone();
    other[1_499] = Some("2");
    let mut inside = staged(&place, &[(&wide, &[(&other, None)])])
        .begin(Before::new(&place).unwrap())
        .unwrap();
    assert_eq!(inside.compare(0).unwrap().others, 1);
    assert_eq!(inside.update(0, Blanks::Keep, go_on), Ok(1));
    inside.commit(&[1]).unwrap();
    assert_eq!(
        texts(&place, "SELECT CAST(c1499 AS TEXT) FROM sales"),
        ["2"]
    );

    let (_folder, place) = there();
    let codes: Vec<String> = (0..45_000).map(|code| format!("n{code}")).collect();
    let rows: Vec<[Option<&str>; 3]> = codes
        .iter()
        .map(|code| [Some(&**code), None, None])
        .collect();
    let rows: Vec<Row<'_>> = rows.iter().map(|row| (row.as_slice(), None)).collect();
    assert_eq!(put(&place, &rows, None).unwrap().new, 45_000);
}

/// Not a test of its own: another process runs it, and the test kills that process.
#[test]
#[ignore = "another test runs it in a process of its own"]
fn waits_in_the_middle_of_a_transaction() {
    let place = PathBuf::from(std::env::var_os(PLACE).unwrap());
    let mut inside = staged(&place, &[(&people(), ROWS)])
        .begin(Before::new(&place).unwrap())
        .unwrap();
    inside.insert(0, go_on).unwrap();
    fs::write(place.with_extension("ready"), "").unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn a_process_that_dies_in_the_transaction_changes_nothing() {
    let (folder, place) = there();
    let before = sign(&place).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact"])
        .arg("sqlite::tests::inside::waits_in_the_middle_of_a_transaction")
        .env(PLACE, &place)
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !place.with_extension("ready").exists() {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(10));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(all(&place).len(), 3);
    assert_eq!(sign(&place).unwrap(), before);
    // The file that it left is not in the way of the next run.
    assert!(folder.path().join("staged").exists());
    put(&place, ROWS, None).unwrap();
    assert_eq!(all(&place).len(), 4);
}

#[test]
fn a_question_shows_the_first_cells_that_are_different() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let mut own = table(vec![
        column("code", ColumnType::Text),
        column("price", ColumnType::Decimal { scale: 2 }),
        column("paid", ColumnType::Boolean),
    ]);
    own.key = vec![0];
    let old: [&[Option<&str>]; 3] = [
        &[Some("a"), Some("1.50"), Some("true")],
        &[Some("b"), Some("2.00"), Some("true")],
        &[Some("c"), Some("3.00"), None],
    ];
    save(&place, &own, &old).unwrap();
    // Another program wrote bytes that are no text.
    with(&place, async |connection| {
        let sql = "PRAGMA ignore_check_constraints = ON; UPDATE sales SET price = CAST(x'ff' AS TEXT) WHERE code = 'c'";
        sqlx::raw_sql(sql).execute(connection).await.unwrap();
    });
    let rows: [Row<'_>; 4] = [
        (&[Some("new"), Some("9.00"), None], None),
        (&[Some("c"), Some("3.00"), None], None),
        (&[Some("b"), Some("2.10"), Some("false")], None),
        (&[Some("a"), Some("1.50"), None], None),
    ];
    let mut inside = staged(&place, &[(&own, &rows)])
        .begin(Before::new(&place).unwrap())
        .unwrap();
    let mut seen = |only_blank, most| -> Vec<String> {
        let found = inside.differences(0, only_blank, most).unwrap();
        let all = found.into_iter().map(|one| {
            let [database, files] = [one.database, one.files].map(Option::unwrap_or_default);
            format!("{} {database} > {files}", one.key[0].1)
        });
        all.collect()
    };
    assert_eq!(
        seen(false, 3),
        ["c \u{fffd} > 3.00", "b 2.00 > 2.10", "a true > "]
    );
    assert_eq!(seen(false, 1).len(), 1);
    assert_eq!(seen(true, 3), ["a true > "]);
}
