mod inside;
mod keys;
mod others;
mod prints;

use super::{Found, Writer, look, remove_temporary, unfinished};
use crate::OutputError;
use crate::table::{Column, Reference, Table};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, TableId};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// The place that the test with a second process gets.
const PLACE: &str = "DS_OUTPUT_TEST_PLACE";

fn column(name: &str, kind: ColumnType) -> Column {
    Column {
        id: ColumnId(1),
        name: name.to_owned(),
        title: name.to_owned(),
        comment: None,
        kind,
        digits: 10,
        required: false,
    }
}

fn table(columns: Vec<Column>) -> Table {
    Table {
        id: TableId(1),
        name: "sales".to_owned(),
        title: "Sales".to_owned(),
        comment: None,
        columns,
        generated: None,
        key: Vec::new(),
        references: Vec::new(),
    }
}

fn start(place: &Path) -> Result<Writer, OutputError> {
    Writer::new(place, &unfinished(place)?)
}

fn save(place: &Path, table: &Table, rows: &[&[Option<&str>]]) -> Result<(), OutputError> {
    let mut writer = start(place)?;
    let mut rows_of = writer.table(table)?;
    for row in rows {
        rows_of.row(row, None)?;
    }
    rows_of.finish()?;
    writer.finish()?.replace()?;
    Ok(())
}

/// Does something with a database, as another program.
fn with<T>(place: &Path, act: impl AsyncFnOnce(&mut SqliteConnection) -> T) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = SqliteConnectOptions::new()
            .filename(place)
            .create_if_missing(true);
        let mut connection = options.connect().await.unwrap();
        let result = act(&mut connection).await;
        connection.close().await.unwrap();
        result
    })
}

fn texts(place: &Path, sql: &str) -> Vec<String> {
    let query = sqlx::query_scalar(AssertSqlSafe(sql.to_owned()));
    with(place, async |connection| {
        query.fetch_all(connection).await.unwrap()
    })
}

fn files(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap();
    let mut names: Vec<String> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn every_type() -> Table {
    let mut long = column("long", ColumnType::Decimal { scale: 2 });
    long.digits = 20;
    table(vec![
        column("text", ColumnType::Text),
        column("whole", ColumnType::Integer),
        column("price", ColumnType::Decimal { scale: 2 }),
        long,
        column("day", ColumnType::Date),
        column("moment", ColumnType::DateTime),
        column("hour", ColumnType::Time),
        column("paid", ColumnType::Boolean),
    ])
}

#[test]
fn values_come_back_as_they_were() {
    let folder = tempfile::tempdir().unwrap();
    // Names that mean something in an address. Windows does not allow a question mark.
    let mark = if cfg!(windows) { "" } else { "?" };
    let folder = folder.path().join(format!("año 100%20 ¿{mark}#&"));
    fs::create_dir(&folder).unwrap();
    let place = folder.join("ventas.sqlite");
    let row = [
        Some("O'Brien \"x\"; DROP TABLE sales; --\n\0ñ"),
        Some("-9223372036854775808"),
        Some("1234567890123.10"),
        Some("123456789012345678.90"),
        Some("2024-02-29"),
        Some("2024-02-29T23:59:59.000001"),
        Some("07:05:00"),
        Some("true"),
    ];
    let empty = [None; 8];
    save(&place, &every_type(), &[&row, &empty]).unwrap();
    let sql = "SELECT text || '|' || whole || '|' || printf('%.2f', price) || '|' || long || '|' || day || '|' || \
               moment || '|' || hour || '|' || paid FROM sales WHERE text IS NOT NULL";
    let mut expected = row.map(Option::unwrap);
    expected[7] = "1";
    assert_eq!(texts(&place, sql), [expected.join("|")]);
    let none = "SELECT 'x' FROM sales WHERE coalesce(text, whole, price, long, day, moment, hour, paid) IS NULL";
    assert_eq!(texts(&place, none).len(), 1);
    assert_eq!(files(&folder), ["ventas.sqlite"]);
}

#[test]
fn a_value_of_another_type_does_not_enter() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let wrong = [
        (ColumnType::Integer, "1.5"),
        (ColumnType::Integer, "9223372036854775808"),
        (ColumnType::Decimal { scale: 2 }, "1,5"),
        (ColumnType::Date, "2023-02-29"),
        (ColumnType::Date, "29/02/2024"),
        (ColumnType::DateTime, "2024-02-29 10:00:00"),
        (ColumnType::DateTime, "2024-02-30T10:00:00"),
        (ColumnType::DateTime, "2024-02-29T10:00:00Z"),
        (ColumnType::Time, "10:00"),
        (ColumnType::Time, "10:00:00."),
        (ColumnType::Time, "10:00:00.5x"),
        (ColumnType::Boolean, "yes"),
    ];
    for (kind, value) in wrong {
        let result = save(&place, &table(vec![column("a", kind)]), &[&[Some(value)]]);
        assert_eq!(result, Err(OutputError::Value), "{kind:?} {value}");
    }
    assert!(files(folder.path()).is_empty());
}

#[test]
fn keys_and_required_columns_hold_for_other_programs() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let mut keyed = table(vec![
        column("folio", ColumnType::Text),
        column("line", ColumnType::Integer),
        column("name", ColumnType::Text),
    ]);
    keyed.key = vec![0, 1];
    if let Some(name) = keyed.columns.get_mut(2) {
        name.required = true;
    }
    save(&place, &keyed, &[&[Some("A"), Some("1"), Some("x")]]).unwrap();
    let refused = [
        "INSERT INTO sales VALUES ('A', 1, 'y')",
        "INSERT INTO sales VALUES (NULL, 2, 'y')",
        "INSERT INTO sales VALUES ('A', 2, NULL)",
        "INSERT INTO sales VALUES ('A', 'two', 'y')",
    ];
    with(&place, async |connection| {
        for sql in refused {
            assert!(sqlx::query(sql).execute(&mut *connection).await.is_err());
        }
        let good = sqlx::query("INSERT INTO sales VALUES ('A', 2, 'y')");
        good.execute(connection).await.unwrap();
    });
    let row: &[Option<&str>] = &[Some("A"), Some("1"), Some("x")];
    assert_eq!(save(&place, &keyed, &[row, row]), Err(OutputError::Value));
}

/// Sales that refer to a customer, and the customers after them.
fn related(customer: &str) -> (tempfile::TempDir, Result<(), OutputError>) {
    let folder = tempfile::tempdir().unwrap();
    let mut sales = table(vec![
        column("folio", ColumnType::Text),
        column("customer", ColumnType::Text),
    ]);
    sales.key = vec![0];
    sales.references = vec![Reference {
        columns: vec![1],
        table: "customers".to_owned(),
        key: vec!["code".to_owned()],
        index: Some("sales_customer".to_owned()),
    }];
    let mut customers = table(vec![column("code", ColumnType::Text)]);
    customers.name = "customers".to_owned();
    customers.key = vec![0];
    let write = || {
        let mut writer = start(&folder.path().join("a.sqlite"))?;
        let mut rows = writer.table(&sales)?;
        rows.row(&[Some("A-1"), Some(customer)], None)?;
        rows.row(&[Some("A-2"), None], None)?;
        rows.finish()?;
        let mut rows = writer.table(&customers)?;
        rows.row(&[Some("C-1")], None)?;
        rows.finish()?;
        writer.finish()?.replace()?;
        Ok(())
    };
    let result = write();
    (folder, result)
}

#[test]
fn a_reference_holds_for_other_programs() {
    let (folder, result) = related("C-1");
    result.unwrap();
    let place = folder.path().join("a.sqlite");
    let indexes = "SELECT name FROM sqlite_schema WHERE type = 'index' AND sql IS NOT NULL";
    assert_eq!(texts(&place, indexes), ["sales_customer"]);
    with(&place, async |connection| {
        let lost = sqlx::query("INSERT INTO sales VALUES ('A-3', 'C-2')");
        assert!(lost.execute(&mut *connection).await.is_err());
        let good = sqlx::query("INSERT INTO sales VALUES ('A-3', 'C-1')");
        good.execute(connection).await.unwrap();
    });
}

#[test]
fn a_reference_to_nothing_leaves_no_database() {
    let (folder, result) = related("C-2");
    assert_eq!(result, Err(OutputError::Write));
    assert!(files(folder.path()).is_empty());
}

#[test]
fn a_generated_key_numbers_the_rows() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let mut numbered = table(vec![column("a", ColumnType::Text)]);
    numbered.generated = Some("sales_id".to_owned());
    save(&place, &numbered, &[&[Some("x")], &[None], &[Some("y")]]).unwrap();
    let sql = "SELECT sales_id || coalesce(a, '-') FROM sales ORDER BY sales_id";
    assert_eq!(texts(&place, sql), ["1x", "2-", "3y"]);
}

#[test]
fn hostile_names_and_comments_stay_names_and_comments() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let hostile = "x\"); DROP TABLE a; --\n*/ , y TEXT);\r\n\u{2028}'";
    let mut bad = column(hostile, ColumnType::Date);
    bad.comment = Some(hostile.to_owned());
    let mut bad = table(vec![bad, column("b", ColumnType::Text)]);
    bad.name = hostile.to_owned();
    bad.comment = Some(hostile.to_owned());
    save(&place, &bad, &[&[Some("2024-01-01"), Some("b")]]).unwrap();
    assert_eq!(texts(&place, "SELECT name FROM sqlite_schema"), [hostile]);
    let kept = texts(&place, "SELECT sql FROM sqlite_schema");
    let lines = kept.first().unwrap().lines();
    let comments = lines.filter(|line| line.contains(" -- x\"); DROP TABLE a; -- */ , y TEXT);"));
    assert_eq!(comments.count(), 2);
}

#[test]
fn many_rows_and_columns_are_written() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let columns = (0..1500).map(|place| column(&format!("c{place}"), ColumnType::Integer));
    let wide = table(columns.collect());
    let row = vec![Some("7"); 1500];
    let rows = vec![row.as_slice(); 1201];
    save(&place, &wide, &rows).unwrap();
    let sum = "SELECT cast(sum(c0) + sum(c1499) AS TEXT) FROM sales";
    assert_eq!(texts(&place, sum), [(2 * 7 * 1201).to_string()]);
}

#[test]
fn a_place_with_something_else_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("notes.txt");
    let empty = folder.path().join("empty.sqlite");
    fs::write(&place, "Folio,Total\n1,2\n").unwrap();
    fs::write(&empty, "").unwrap();
    let refused = |place: &Path| start(place).err();
    assert_eq!(refused(&place), Some(OutputError::NotADatabase));
    assert_eq!(refused(folder.path()), Some(OutputError::NotADatabase));
    let away = folder.path().join("no").join("a.sqlite");
    assert_eq!(refused(&away), Some(OutputError::NoFolder));
    assert_eq!(look(&empty), Ok(Found::Nothing));
    assert_eq!(fs::read_to_string(&place).unwrap(), "Folio,Total\n1,2\n");
    assert_eq!(files(folder.path()), ["empty.sqlite", "notes.txt"]);
}

#[test]
fn a_database_says_who_changed_it() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let simple = table(vec![column("a", ColumnType::Text)]);
    save(&place, &simple, &[&[Some("1")]]).unwrap();
    let Ok(Found::Database(first)) = look(&place) else {
        panic!("there is a database");
    };
    assert!(first.is_ours());
    save(&place, &simple, &[&[Some("1")]]).unwrap();
    let second = look(&place).unwrap();
    assert_ne!(second, Found::Database(first));

    let mut writer = start(&place).unwrap();
    writer.table(&simple).unwrap().finish().unwrap();
    with(&place, async |connection| {
        let change = sqlx::query("INSERT INTO sales VALUES ('of another person')");
        change.execute(connection).await.unwrap();
    });
    assert_ne!(look(&place).unwrap(), second);
    let result = writer.finish().unwrap().replace();
    assert_eq!(result.err(), Some(OutputError::Changed));
    assert_eq!(
        texts(&place, "SELECT a FROM sales"),
        ["1", "of another person"]
    );
    assert_eq!(files(folder.path()), ["a.sqlite"]);

    let other = folder.path().join("b.sqlite");
    with(&other, async |connection| {
        let create = sqlx::query("CREATE TABLE t (a)");
        create.execute(connection).await.unwrap();
    });
    assert!(matches!(look(&other), Ok(Found::Database(mark)) if !mark.is_ours()));

    // A change in the middle of the file, with the same start.
    let before = look(&place).unwrap();
    let mut content = fs::read(&place).unwrap();
    content.extend([0; 4096]);
    fs::write(&place, content).unwrap();
    assert_ne!(look(&place).unwrap(), before);
}

#[test]
fn a_database_in_use_is_not_replaced() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    with(&place, async |connection| {
        for sql in ["CREATE TABLE t (a)", "BEGIN", "INSERT INTO t VALUES (1)"] {
            sqlx::query(sql).execute(&mut *connection).await.unwrap();
        }
        // Another thread, because this one waits for the connection.
        let place = place.clone();
        let result = std::thread::spawn(move || start(&place).err()).join();
        assert_eq!(result.unwrap(), Some(OutputError::InUse));
        sqlx::query("COMMIT").execute(connection).await.unwrap();
    });
    assert!(start(&place).is_ok());
}

/// Copies a database and its other files while a program changes it, as a crash leaves them.
fn crashed(mode: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let (live, left) = (folder.path().join("live"), folder.path().join("left"));
    fs::create_dir(&live).unwrap();
    fs::create_dir(&left).unwrap();
    with(&live.join("a.sqlite"), async |connection| {
        let mode = format!("PRAGMA journal_mode = {mode}");
        let create = "CREATE TABLE t (a)";
        let add = "INSERT INTO t VALUES (1)";
        for sql in [&mode, create, add, "BEGIN", add] {
            let sql = sqlx::AssertSqlSafe(sql.to_owned());
            sqlx::query(sql).execute(&mut *connection).await.unwrap();
        }
        // Windows does not let anybody read the shared memory (`-shm`) while a program writes. SQLite makes it again.
        for name in files(&live).iter().filter(|name| !name.ends_with("-shm")) {
            fs::copy(live.join(name), left.join(name)).unwrap();
        }
    });
    assert!(!place.exists());
    (folder, left.join("a.sqlite"))
}

#[test]
fn what_a_crash_left_is_completed() {
    for mode in ["DELETE", "WAL"] {
        let (_folder, place) = crashed(mode);
        assert!(matches!(look(&place), Ok(Found::Database(_))), "{mode}");
        // What was not complete is not there.
        assert_eq!(texts(&place, "SELECT CAST(a AS TEXT) FROM t"), ["1"]);
    }
}

#[test]
fn a_program_that_works_with_the_database_is_seen() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let simple = table(vec![column("a", ColumnType::Text)]);
    save(&place, &simple, &[&[Some("old")]]).unwrap();
    let writer = start(&place).unwrap();
    let ready = writer.finish().unwrap();
    with(&place, async |connection| {
        let begin = sqlx::query("BEGIN EXCLUSIVE").execute(&mut *connection);
        begin.await.unwrap();
        let result = std::thread::spawn(move || ready.replace()).join().unwrap();
        assert_eq!(result, Err(OutputError::InUse));
    });
    assert_eq!(texts(&place, "SELECT a FROM sales"), ["old"]);
}

#[test]
fn looking_changes_nothing() {
    for mode in ["DELETE", "WAL", "PERSIST"] {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("a.sqlite");
        with(&place, async |connection| {
            let mode = format!("PRAGMA journal_mode = {mode}");
            for sql in [&mode, "CREATE TABLE t (a)"] {
                let sql = sqlx::AssertSqlSafe(sql.to_owned());
                sqlx::query(sql).execute(&mut *connection).await.unwrap();
            }
        });
        let (before, names) = (fs::read(&place).unwrap(), files(folder.path()));
        let mark = look(&place).unwrap();
        assert!(matches!(mark, Found::Database(_)), "{mode}");
        assert_eq!(look(&place).unwrap(), mark, "{mode}");
        assert_eq!(fs::read(&place).unwrap(), before, "{mode}");
        assert_eq!(files(folder.path()), names, "{mode}");
    }
}

#[test]
fn the_number_of_a_run_stays_when_another_program_writes() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    save(&place, &table(vec![column("a", ColumnType::Text)]), &[]).unwrap();
    let mark = |found| match found {
        Ok(Found::Database(mark)) => mark,
        _ => panic!("no database"),
    };
    let before = mark(look(&place));
    with(&place, async |connection| {
        let sql = "INSERT INTO sales VALUES ('2')";
        sqlx::query(sql).execute(connection).await.unwrap();
    });
    let after = mark(look(&place));
    assert_ne!(after, before);
    assert!(before.number().is_some_and(|number| number > 0));
    assert_eq!(after.number(), before.number());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_that_is_not_there_leads_to_its_place() {
    use std::os::unix::fs::symlink;
    let folder = tempfile::tempdir().unwrap();
    let real = folder.path().join("data");
    fs::create_dir(&real).unwrap();
    let link = folder.path().join("a.sqlite");
    symlink("data/b.sqlite", &link).unwrap();
    let place = fs::canonicalize(&real).unwrap().join("b.sqlite");
    assert_eq!(super::resolve(&link).unwrap(), place);
    save(&link, &table(vec![column("a", ColumnType::Text)]), &[]).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(place.is_file());
    // A circle leads nowhere.
    let circle = folder.path().join("circle");
    symlink("circle", &circle).unwrap();
    assert_eq!(super::resolve(&circle), Err(OutputError::NoFolder));
}

#[cfg(unix)]
#[test]
fn a_link_and_the_permissions_stay() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = tempfile::tempdir().unwrap();
    let real = folder.path().join("real.sqlite");
    let link = folder.path().join("link.sqlite");
    fs::write(&real, "").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&real, &link).unwrap();
    let simple = table(vec![column("a", ColumnType::Text)]);
    save(&link, &simple, &[&[Some("1")]]).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(texts(&real, "SELECT a FROM sales"), ["1"]);
    let mode = fs::metadata(&real).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
}

/// Not a test. The next one starts it as a process and stops it.
#[test]
#[ignore = "another test starts it"]
fn writes_until_it_is_stopped() {
    let Some(place) = std::env::var_os(PLACE) else {
        return;
    };
    let mut writer = start(Path::new(&place)).unwrap();
    let simple = table(vec![column("a", ColumnType::Text)]);
    let mut rows = writer.table(&simple).unwrap();
    let text = "new ".repeat(500);
    loop {
        rows.row(&[Some(&text)], None).unwrap();
        std::thread::sleep(Duration::from_micros(200));
    }
}

#[test]
fn a_process_that_dies_leaves_the_old_database() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("a.sqlite");
    let simple = table(vec![column("a", ColumnType::Text)]);
    save(&place, &simple, &[&[Some("old")]]).unwrap();
    let before = fs::read(&place).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--ignored"])
        .arg("sqlite::tests::writes_until_it_is_stopped")
        .env(PLACE, &place)
        .spawn()
        .unwrap();
    let unfinished = || {
        let names = files(folder.path());
        names.into_iter().find(|name| name != "a.sqlite")
    };
    let start = Instant::now();
    let left = loop {
        let left = unfinished().map(|name| folder.path().join(name));
        // Killed when a good part is on the disk.
        if let Some(left) = left
            && fs::metadata(&left).is_ok_and(|file| file.len() > 3_000_000)
        {
            break left;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "it never wrote");
        std::thread::sleep(Duration::from_millis(20));
    };
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(fs::read(&place).unwrap(), before);
    assert_eq!(texts(&place, "SELECT a FROM sales"), ["old"]);

    remove_temporary(&place).unwrap();
    remove_temporary(&left).unwrap();
    remove_temporary(&left).unwrap();
    assert_eq!(files(folder.path()), ["a.sqlite"]);
    save(&place, &simple, &[&[Some("new")]]).unwrap();
    assert_eq!(texts(&place, "SELECT a FROM sales"), ["new"]);
}
