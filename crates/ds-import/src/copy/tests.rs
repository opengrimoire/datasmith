use super::{CopiedColumn, Copy, CopyError, CopyWriter};
use crate::cell::{Row, Stored};
use crate::database::{LeftOut, Links, WhyOut};
use crate::error::ReadError;
use crate::limits::Limits;
use crate::watch::Watch;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

struct Test {
    folder: TempDir,
    limits: Limits,
    watch: Arc<Watch>,
}

fn column(name: &str, kind: Stored, decimals: u8) -> CopiedColumn {
    CopiedColumn {
        name: name.to_owned(),
        kind,
        decimals,
    }
}

impl Test {
    fn new() -> Self {
        Self {
            folder: TempDir::new().unwrap(),
            limits: Limits::default(),
            watch: Arc::default(),
        }
    }

    fn place(&self) -> PathBuf {
        self.folder.path().join("shop.copy")
    }

    fn writer(&self) -> CopyWriter {
        CopyWriter::new(&self.place(), self.limits, Arc::clone(&self.watch)).unwrap()
    }

    /// Writes one table with one column.
    fn values(&self, kind: Stored, decimals: u8, values: &[Option<&str>]) -> Copy {
        let mut writer = self.writer();
        let columns = vec![column("value", kind, decimals)];
        let table = writer.table("things".to_owned(), columns, Links::default());
        table.unwrap();
        for value in values {
            writer.row([*value]).unwrap();
        }
        writer.finish().unwrap();
        Copy::open(&self.place()).unwrap()
    }

    fn files(&self) -> usize {
        fs::read_dir(self.folder.path()).unwrap().count()
    }
}

fn rows(copy: &Copy, table: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let read = copy.read_rows(table, &Limits::default(), |row| {
        rows.push(row);
        ControlFlow::Continue(())
    });
    read.unwrap();
    rows
}

/// The values of the first column without its name, with what the copy knows about them.
fn cells(copy: &Copy) -> Vec<(String, Stored, u8)> {
    let rows = rows(copy, "things").into_iter().skip(1);
    rows.map(|mut row| {
        let cell = row.cells.remove(0);
        (cell.text, cell.stored, cell.decimals)
    })
    .collect()
}

#[test]
fn tables_come_back_as_they_were() {
    let test = Test::new();
    let mut writer = test.writer();
    let links = Links {
        key: vec!["id".to_owned()],
        ..Links::default()
    };
    let columns = vec![
        column("id", Stored::Number, 0),
        column("Name", Stored::Text, 0),
    ];
    writer
        .table("clients".to_owned(), columns, links.clone())
        .unwrap();
    writer.row([Some("1"), Some("Ana\n\"Ruiz\"")]).unwrap();
    writer.row([Some("2"), None]).unwrap();
    writer.row([Some("3"), Some("")]).unwrap();
    let columns = vec![column("id", Stored::Text, 0)];
    writer
        .table("Clients".to_owned(), columns, Links::default())
        .unwrap();
    writer.row([Some("x")]).unwrap();
    writer.leave_out(LeftOut {
        table: "totals".to_owned(),
        column: None,
        why: WhyOut::View,
    });
    writer.finish().unwrap();
    assert_eq!(test.files(), 1);

    let copy = Copy::open(&test.place()).unwrap();
    let names: Vec<_> = copy.sheets().into_iter().map(|sheet| sheet.name).collect();
    assert_eq!(names, ["clients", "Clients"]);
    assert_eq!(copy.left_out().len(), 1);
    assert_eq!(copy.links("clients"), Some(&links));
    let clients = rows(&copy, "clients");
    let texts: Vec<Vec<&str>> = clients
        .iter()
        .map(|row| row.cells.iter().map(|cell| cell.text.as_str()).collect())
        .collect();
    assert_eq!(
        texts,
        [["id", "Name"], ["1", "Ana\n\"Ruiz\""], ["2", ""], ["3", ""]]
    );
    assert_eq!(clients.last().map(|row| row.number), Some(4));
    // The tables can be read in any order, and again.
    assert_eq!(rows(&copy, "Clients").len(), 2);
    assert_eq!(rows(&copy, "clients").len(), 4);
}

#[test]
fn numbers_keep_all_their_digits() {
    let test = Test::new();
    let long = "12345678901234567890123456789012345678.12";
    let copy = test.values(
        Stored::Number,
        2,
        &[Some(long), Some("150.00"), Some("-0.10")],
    );
    let number = |text: &str| (text.to_owned(), Stored::Number, 2);
    assert_eq!(
        cells(&copy),
        [number(long), number("150.00"), number("-0.10")]
    );
}

#[test]
fn numbers_with_an_exponent_are_written_out() {
    let test = Test::new();
    let copy = test.values(
        Stored::Number,
        0,
        &[Some("1e+20"), Some("1.5e-07"), Some("0.1")],
    );
    let number = |text: &str| (text.to_owned(), Stored::Number, 0);
    let found = cells(&copy);
    assert_eq!(
        found,
        [
            number("100000000000000000000"),
            number("0.00000015"),
            number("0.1")
        ]
    );
}

#[test]
fn values_that_only_a_server_has_stay_texts() {
    let test = Test::new();
    let all = |kind, values: &[&str]| {
        let given: Vec<Option<&str>> = values.iter().copied().map(Some).collect();
        let found = cells(&test.values(kind, 0, &given));
        found
            .into_iter()
            .map(|(text, kind, _)| (text, kind))
            .collect::<Vec<_>>()
    };
    let text = |text: &str| (text.to_owned(), Stored::Text);
    assert_eq!(
        all(Stored::Number, &["NaN", "Infinity", "-Infinity"]),
        [text("NaN"), text("Infinity"), text("-Infinity")]
    );
    assert_eq!(
        all(
            Stored::Date,
            &["2026-03-01", "infinity", "0044-03-15 BC", "12026-03-01"]
        ),
        [
            ("2026-03-01".to_owned(), Stored::Date),
            text("infinity"),
            text("0044-03-15 BC"),
            text("12026-03-01"),
        ]
    );
    assert_eq!(
        all(
            Stored::DateTime,
            &[
                "2026-03-01 08:30:00",
                "2026-03-01 08:30:00.25",
                "-infinity",
                "0044-03-15 08:30:00 BC"
            ]
        ),
        [
            ("2026-03-01T08:30:00".to_owned(), Stored::DateTime),
            ("2026-03-01T08:30:00.25".to_owned(), Stored::DateTime),
            text("-infinity"),
            text("0044-03-15 08:30:00 BC"),
        ]
    );
}

#[test]
fn the_hash_does_not_depend_on_the_order_of_the_rows() {
    let test = Test::new();
    let hash = |values: &[Option<&str>], kind| test.values(kind, 0, values).hash().to_owned();
    let first = hash(&[Some("1"), Some("2"), Some("2")], Stored::Text);
    assert_eq!(
        first,
        hash(&[Some("2"), Some("1"), Some("2")], Stored::Text)
    );
    assert_ne!(
        first,
        hash(&[Some("2"), Some("1"), Some("1")], Stored::Text)
    );
    assert_ne!(
        first,
        hash(&[Some("1"), Some("2"), Some("2")], Stored::Number)
    );
    assert_ne!(hash(&[None], Stored::Text), hash(&[Some("")], Stored::Text));
}

#[test]
fn a_copy_that_was_stopped_leaves_the_old_one() {
    let test = Test::new();
    let before = test.values(Stored::Text, 0, &[Some("old")]);
    let mut writer = test.writer();
    let columns = vec![column("value", Stored::Text, 0)];
    writer
        .table("things".to_owned(), columns, Links::default())
        .unwrap();
    writer.row([Some("new")]).unwrap();
    test.watch.stop();
    assert_eq!(writer.row([Some("newer")]), Err(CopyError::Stopped));
    drop(writer);
    assert_eq!(test.files(), 1);
    let after = Copy::open(&test.place()).unwrap();
    assert_eq!(after.hash(), before.hash());
}

#[test]
fn a_copy_has_limits() {
    let mut test = Test::new();
    test.limits.rows = 1;
    test.limits.cell_bytes = 4;
    let mut writer = test.writer();
    let columns = vec![column("value", Stored::Text, 0)];
    writer
        .table("things".to_owned(), columns, Links::default())
        .unwrap();
    assert_eq!(writer.row([Some("12345")]), Err(CopyError::TooLarge));
    writer.row([Some("1234")]).unwrap();
    assert_eq!(writer.row([Some("1")]), Err(CopyError::TooLarge));
}

#[test]
fn a_damaged_copy_is_refused() {
    let test = Test::new();
    test.values(Stored::Text, 0, &[Some("one"), Some("two")]);
    let good = fs::read(test.place()).unwrap();
    let place = test.folder.path().join("damaged");
    let open = |bytes: &[u8]| {
        fs::write(&place, bytes).unwrap();
        Copy::open(&place).map(drop)
    };
    for end in 0..good.len() {
        assert_eq!(open(&good[..end]), Err(ReadError::Broken), "{end}");
    }
    let mut other = good;
    other[0] = b'T';
    assert_eq!(open(&other), Err(ReadError::Broken));
    assert_eq!(
        Copy::open(Path::new("/nothing/here")).map(drop),
        Err(ReadError::Gone)
    );
}

#[test]
fn a_copy_without_a_table_says_so() {
    let test = Test::new();
    test.writer().finish().unwrap();
    let opened = Copy::open(&test.place()).map(drop);
    assert_eq!(opened, Err(ReadError::NoTable));
}
