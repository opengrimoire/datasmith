use super::*;
use crate::layout::RowKind;
use crate::source::{Content, Source};
use std::fs;
use tempfile::TempDir;

/// A database that another program has open.
struct Other {
    connection: SqliteConnection,
    runtime: Runtime,
}

impl Other {
    fn new(place: &Path) -> Self {
        let runtime = Builder::new_current_thread().enable_time().build().unwrap();
        let options = SqliteConnectOptions::new()
            .filename(place)
            .create_if_missing(true)
            .foreign_keys(false);
        let connection = runtime.block_on(options.connect()).unwrap();
        Self {
            connection,
            runtime,
        }
    }

    fn run(&mut self, sql: &str) {
        let query = sqlx::raw_sql(AssertSqlSafe(sql.to_owned()));
        self.runtime
            .block_on(query.execute(&mut self.connection))
            .unwrap();
    }

    fn close(self) {
        self.runtime.block_on(self.connection.close()).unwrap();
    }
}

struct Test {
    folder: TempDir,
}

impl Test {
    fn new(sql: &str) -> Self {
        let test = Self {
            folder: TempDir::new().unwrap(),
        };
        test.run(sql);
        test
    }

    fn place(&self) -> PathBuf {
        self.folder.path().join("shop.db")
    }

    fn run(&self, sql: &str) {
        let mut other = Other::new(&self.place());
        other.run(sql);
        other.close();
    }

    fn open(&self) -> Result<Source, ReadError> {
        Source::open(&self.place(), &Limits::default())
    }

    fn hash(&self) -> String {
        self.open().unwrap().hash().unwrap()
    }
}

/// The rows of a table with the names first, and nothing as `-`.
fn rows(source: &mut Source, table: &str) -> Vec<String> {
    let mut rows = Vec::new();
    let read = source.read_rows(table, &Limits::default(), |row| {
        let cells = row.cells.iter().map(|cell| {
            if cell.stored == Stored::Text && cell.text.is_empty() {
                "-"
            } else {
                &cell.text
            }
        });
        rows.push(cells.collect::<Vec<_>>().join("|"));
        ControlFlow::Continue(())
    });
    read.unwrap();
    rows
}

fn names(source: &Source) -> Vec<String> {
    source
        .sheets()
        .into_iter()
        .map(|sheet| sheet.name)
        .collect()
}

fn left(source: &Source) -> Vec<(&str, Option<&str>, WhyOut)> {
    let left = source.left_out().iter();
    left.map(|left| (left.table.as_str(), left.column.as_deref(), left.why))
        .collect()
}

#[test]
fn gives_each_table_with_its_names_and_rows() {
    let test = Test::new(
        "CREATE TABLE clients (id INTEGER PRIMARY KEY, name TEXT, balance REAL);
         INSERT INTO clients VALUES (1, 'Ana', 1.5), (2, NULL, 0.1), (3, ' Eva ', 12);
         CREATE TABLE cities (code TEXT);
         INSERT INTO cities VALUES ('007');",
    );
    let mut source = test.open().unwrap();
    assert_eq!(names(&source), ["cities", "clients"]);
    assert_eq!(
        rows(&mut source, "clients"),
        ["id|name|balance", "1|Ana|1.5", "2|-|0.1", "3| Eva |12"]
    );
    assert_eq!(rows(&mut source, "cities"), ["code", "007"]);
}

#[test]
fn takes_rows_without_values_and_rows_that_look_like_totals_as_data() {
    let test = Test::new(
        "CREATE TABLE sales (city TEXT, amount INTEGER);
         INSERT INTO sales VALUES ('Lima', 1), (NULL, NULL), ('Total', 1), ('city', 'amount');",
    );
    let mut source = test.open().unwrap();
    let limits = Limits::default();
    let tables = crate::area::tables(&mut source, "sales", &limits).unwrap();
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].header, Some((1, 1)));
    let mut kinds = Vec::new();
    let read = source.read_rows("sales", &limits, |row| {
        kinds.push(tables[0].kind(&row));
        ControlFlow::Continue(())
    });
    read.unwrap();
    assert_eq!(kinds.len(), 5);
    assert!(kinds[1..].iter().all(|kind| *kind == RowKind::Data));
}

#[test]
fn keeps_all_digits_of_large_numbers() {
    let test = Test::new(
        "CREATE TABLE numbers (whole INTEGER, part REAL);
         INSERT INTO numbers VALUES (9223372036854775807, 1.10), (-5, 1e3), (0, 0.1 + 0.2);",
    );
    let mut source = test.open().unwrap();
    assert_eq!(
        rows(&mut source, "numbers"),
        ["whole|part", "9223372036854775807|1.1", "-5|1000", "0|0.3"]
    );
}

#[test]
fn sees_rows_that_are_only_in_the_second_file() {
    let test = Test::new(
        "PRAGMA journal_mode = WAL; CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);",
    );
    let before = test.hash();
    let mut other = Other::new(&test.place());
    other.run("PRAGMA wal_autocheckpoint = 0; SELECT * FROM t;");
    let bytes = fs::read(test.place()).unwrap();
    other.run("INSERT INTO t VALUES (2);");
    assert_eq!(fs::read(test.place()).unwrap(), bytes);
    let mut source = test.open().unwrap();
    assert_ne!(source.hash().unwrap(), before);
    assert_eq!(rows(&mut source, "t"), ["a", "1", "2"]);
}

#[test]
fn gives_the_same_rows_while_another_program_writes() {
    let test = Test::new(
        "PRAGMA journal_mode = WAL; CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);",
    );
    let mut other = Other::new(&test.place());
    other.run("INSERT INTO t VALUES (2);");
    let mut source = test.open().unwrap();
    other.run("INSERT INTO t VALUES (3);");
    assert_eq!(rows(&mut source, "t"), ["a", "1", "2"]);
}

#[test]
fn notices_a_write_when_it_reads_without_locks() {
    let test = Test::new(
        "PRAGMA journal_mode = WAL; CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);",
    );
    let mut source = test.open().unwrap();
    let mut other = Other::new(&test.place());
    other.run("INSERT INTO t VALUES (3);");
    let read = source.read_rows("t", &Limits::default(), |_| ControlFlow::Continue(()));
    assert_eq!(read, Err(ReadError::Changed));
}

#[cfg(unix)]
#[test]
fn reads_in_a_folder_where_it_cannot_write() {
    use std::os::unix::fs::PermissionsExt;
    let test = Test::new(
        "PRAGMA journal_mode = WAL; CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);",
    );
    let allow = |mode| fs::set_permissions(test.folder.path(), fs::Permissions::from_mode(mode));
    allow(0o500).unwrap();
    let read = test.open().map(|mut source| rows(&mut source, "t"));
    allow(0o700).unwrap();
    assert_eq!(read.unwrap(), ["a", "1"]);
}

#[test]
fn leaves_nothing_beside_the_file() {
    let test = Test::new(
        "PRAGMA journal_mode = WAL; CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);",
    );
    let bytes = fs::read(test.place()).unwrap();
    drop(test.open().unwrap());
    assert_eq!(fs::read_dir(test.folder.path()).unwrap().count(), 1);
    assert_eq!(fs::read(test.place()).unwrap(), bytes);
}

#[test]
fn has_the_same_hash_for_the_same_rows_in_another_order() {
    let create = "CREATE TABLE t (a INTEGER, b TEXT);";
    let hash = |rows: &str| Test::new(&format!("{create} INSERT INTO t VALUES {rows};")).hash();
    let first = hash("(1, 'x'), (2, 'y')");
    assert_eq!(first, hash("(2, 'y'), (1, 'x')"));
    assert_ne!(first, hash("(1, 'y'), (2, 'x')"));
    assert_ne!(first, hash("(1, 'x'), (2, 'y'), (2, 'y')"));
    // Two equal rows do not cancel each other.
    assert_ne!(hash("(1, 'x'), (1, 'x')"), hash("(2, 'y'), (2, 'y')"));
    // A number is not its text, and nothing is not an empty text.
    assert_ne!(hash("('x', 1)"), hash("('x', x'31')"));
    assert_ne!(hash("(1, NULL)"), hash("(1, '')"));
}

#[test]
fn reads_names_that_try_to_be_sql() {
    let test = Test::new(
        r#"CREATE TABLE "a""; DROP TABLE b; --" ("x"" y" INTEGER, "select" TEXT, "a'b" TEXT);
           INSERT INTO "a""; DROP TABLE b; --" VALUES (1, 'two', 'three');
           CREATE TABLE b (rowid TEXT, "Año" TEXT);
           INSERT INTO b VALUES ('mine', 'uno');"#,
    );
    let mut source = test.open().unwrap();
    let table = r#"a"; DROP TABLE b; --"#;
    assert_eq!(names(&source), [table, "b"]);
    assert_eq!(
        rows(&mut source, table),
        [r#"x" y|select|a'b"#, "1|two|three"]
    );
    assert_eq!(rows(&mut source, "b"), ["rowid|Año", "mine|uno"]);
}

#[test]
fn reads_tables_without_row_numbers_and_columns_that_sqlite_fills() {
    let test = Test::new(
        "CREATE TABLE t (code TEXT PRIMARY KEY, a INTEGER, twice AS (a * 2), more AS (a + 1) STORED)
           WITHOUT ROWID;
         INSERT INTO t (code, a) VALUES ('x', 4);",
    );
    let mut source = test.open().unwrap();
    assert_eq!(rows(&mut source, "t"), ["code|a|twice|more", "x|4|8|5"]);
}

#[test]
fn says_what_it_does_not_read() {
    let test = Test::new(
        "CREATE TABLE t (id BLOB, photo BLOB, note TEXT, mixed);
         INSERT INTO t VALUES (x'00ff', zeroblob(100), 'one', 1), (x'0102', NULL, 'two', x'31');
         CREATE TABLE damaged (a TEXT, b TEXT);
         INSERT INTO damaged VALUES (CAST(x'41ff42' AS TEXT), 'fine');
         CREATE TABLE nobody (a INTEGER);
         CREATE TABLE photos (photo BLOB);
         INSERT INTO photos VALUES (zeroblob(100));
         CREATE VIEW seen AS SELECT note FROM t;
         CREATE VIRTUAL TABLE words USING fts5(word);",
    );
    let mut source = test.open().unwrap();
    assert_eq!(names(&source), ["damaged", "t"]);
    assert_eq!(rows(&mut source, "t"), ["id|note", "00ff|one", "0102|two"]);
    assert_eq!(rows(&mut source, "damaged"), ["b", "fine"]);
    assert_eq!(
        left(&source),
        [
            ("damaged", Some("a"), WhyOut::Content),
            ("nobody", None, WhyOut::Empty),
            ("photos", None, WhyOut::Content),
            ("seen", None, WhyOut::View),
            ("t", Some("photo"), WhyOut::Content),
            ("t", Some("mixed"), WhyOut::Content),
            ("words", None, WhyOut::Virtual),
        ]
    );
}

#[test]
fn never_takes_a_part_of_a_long_text() {
    let test = Test::new(
        "CREATE TABLE t (a TEXT, b TEXT);
         INSERT INTO t VALUES ('short', 'x'), (CAST(zeroblob(2000000) AS TEXT), 'y');",
    );
    let mut source = test.open().unwrap();
    assert_eq!(rows(&mut source, "t"), ["b", "x", "y"]);
    assert_eq!(left(&source), [("t", Some("a"), WhyOut::Content)]);
}

#[test]
fn does_not_guess_when_a_program_stopped_in_the_middle() {
    let test = Test::new("CREATE TABLE t (a TEXT); INSERT INTO t VALUES ('old');");
    let mut other = Other::new(&test.place());
    // A small memory makes SQLite write to the file before the end of the change.
    other.run(
        "PRAGMA cache_size = 1; PRAGMA cache_spill = 1; BEGIN;
         INSERT INTO t WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 9000)
           SELECT 'new' || i FROM n;",
    );
    let copy = TempDir::new().unwrap();
    for name in ["shop.db", "shop.db-journal"] {
        fs::copy(test.folder.path().join(name), copy.path().join(name)).unwrap();
    }
    let copy = Test { folder: copy };
    assert!(matches!(copy.open(), Err(ReadError::Locked)));
}

#[test]
fn refuses_what_is_no_database() {
    let test = Test::new("CREATE TABLE t (a TEXT); INSERT INTO t VALUES ('one');");
    let bytes = fs::read(test.place()).unwrap();
    fs::write(test.place(), &bytes[..bytes.len() / 2]).unwrap();
    assert!(matches!(test.open(), Err(ReadError::Broken)));
    fs::write(test.place(), SIGNATURE).unwrap();
    assert!(matches!(test.open(), Err(ReadError::Broken)));
    let empty = Test::new("CREATE TABLE t (a TEXT);");
    assert!(matches!(empty.open(), Err(ReadError::NoTable)));
}

#[test]
fn stops_at_the_limit_of_rows() {
    let test = Test::new("CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1), (2), (3);");
    let limits = Limits {
        rows: 2,
        ..Limits::default()
    };
    let opened = Source::open(&test.place(), &limits);
    assert!(matches!(opened, Err(ReadError::TooLarge)));
}

#[test]
fn gives_no_hash_of_its_bytes() {
    let test = Test::new("CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1);");
    let hash = crate::source::hash_of(
        &test.place(),
        &Limits::default(),
        &std::sync::Arc::default(),
    );
    assert_eq!(hash, Err(ReadError::Unsupported));
}

#[test]
fn the_declared_keys_and_references_have_the_names_of_the_tables() {
    let test = Test::new(
        "CREATE TABLE Client (Code TEXT PRIMARY KEY, name TEXT);
         CREATE TABLE line (sale INTEGER, place INTEGER, client TEXT REFERENCES client,
             PRIMARY KEY (sale, place));
         CREATE TABLE note (id INTEGER PRIMARY KEY, sale INTEGER, place INTEGER, client TEXT,
             photo BLOB, lost INTEGER REFERENCES nowhere (id),
             FOREIGN KEY (sale, place) REFERENCES LINE (SALE, place),
             FOREIGN KEY (client) REFERENCES client (code));
         INSERT INTO client VALUES ('a', 'Ana');
         INSERT INTO line VALUES (1, 1, 'a');
         INSERT INTO note VALUES (1, 1, 1, 'a', zeroblob(100), 4);",
    );
    let source = test.open().unwrap();
    let text = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let link = |columns: &[&str], table: &str, to: &[&str]| Link {
        columns: text(columns),
        table: table.to_owned(),
        to: text(to),
    };
    assert_eq!(source.links("Client").key, text(&["Code"]));
    let line = source.links("line");
    assert_eq!(line.key, text(&["sale", "place"]));
    assert_eq!(line.references, [link(&["client"], "Client", &["Code"])]);
    let mut note = source.links("note").references;
    note.sort_by_key(|link| link.columns.len());
    let expected = [
        link(&["client"], "Client", &["Code"]),
        link(&["sale", "place"], "line", &["sale", "place"]),
    ];
    assert_eq!(note, expected);
}

#[test]
fn a_view_with_the_name_of_a_function_hides_nothing() {
    let test = Test::new(
        "CREATE TABLE t (id INTEGER PRIMARY KEY, a TEXT); INSERT INTO t VALUES (1, 'x');
         CREATE TABLE u (t INTEGER REFERENCES t (id)); INSERT INTO u VALUES (1);
         CREATE VIEW pragma_table_list AS SELECT 'main' AS schema, 'u' AS name, 'table' AS type;
         CREATE VIEW pragma_table_xinfo AS SELECT 1 AS pk;
         CREATE VIEW pragma_foreign_key_list AS SELECT 1 AS id;",
    );
    let source = test.open().unwrap();
    assert_eq!(names(&source), ["t", "u"]);
    let views = left(&source)
        .iter()
        .filter(|left| left.2 == WhyOut::View)
        .count();
    assert_eq!(views, 3);
    let Content::Database(database) = source.content() else {
        panic!("it is a database");
    };
    assert_eq!(database.links("t").unwrap().key, ["id"]);
    assert_eq!(database.links("u").unwrap().references.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_link_gives_the_rows_that_wait_beside_the_file() {
    let test = Test::new("PRAGMA journal_mode = WAL; CREATE TABLE t (a TEXT);");
    let mut other = Other::new(&test.place());
    other.run("PRAGMA wal_autocheckpoint = 0; INSERT INTO t VALUES ('one'), ('two');");
    let elsewhere = TempDir::new().unwrap();
    let link = elsewhere.path().join("link.db");
    std::os::unix::fs::symlink(test.place(), &link).unwrap();
    let mut source = Source::open(&link, &Limits::default()).unwrap();
    assert_eq!(rows(&mut source, "t"), ["a", "one", "two"]);
    drop(source);
    other.close();
}

#[test]
fn columns_that_grow_out_of_nothing_reach_a_limit() {
    let columns = |count: usize, size: usize| {
        // SQLite does not make the values when it adds the columns, so the file stays small.
        let columns = (0..count).map(|place| {
            format!(
                "ALTER TABLE t ADD COLUMN c{place} TEXT AS (replace(hex(zeroblob({size})), '00', a));"
            )
        });
        let columns = columns.collect::<String>();
        Test::new(&format!(
            "CREATE TABLE t (a TEXT); INSERT INTO t VALUES ('x');{columns}"
        ))
    };
    // One value that needs more memory than the program gives, and many values that are only large together.
    for (count, size) in [(1, 150_000_000), (80, 1_000_000)] {
        assert!(matches!(
            columns(count, size).open(),
            Err(ReadError::TooLarge)
        ));
    }
    assert!(columns(2, 1_000).open().is_ok());
}

#[test]
fn stops_inside_one_slow_row() {
    let test = Test::new("CREATE TABLE t (a TEXT); INSERT INTO t VALUES ('x');");
    let watch = Arc::new(Watch::default());
    let mut database = Database::open(&test.place(), &Limits::default(), &watch).unwrap();
    watch.stop();
    // Nothing in the program looks at the wish here, only SQLite itself.
    let endless =
        "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n";
    assert!(matches!(database.rows(endless), Err(ReadError::Stopped)));
}
