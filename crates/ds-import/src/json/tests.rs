//! JSON files as a person gets them from an API or from another program.
#![allow(clippy::unwrap_used, reason = "a test that fails must stop")]

use crate::cell::{Cell, Row, Stored};
use crate::database::{LeftOut, WhyOut};
use crate::error::ReadError;
use crate::limits::Limits;
use crate::source::{Content, Source};
use crate::watch::Watch;
use ds_recipe::reading::{JsonFormat, RowName};
use ds_recipe::recipe::FileFormat;
use std::ops::ControlFlow;
use std::sync::Arc;

/// Opens a text as a file.
fn open_with(text: &[u8], known: Option<&JsonFormat>, limits: &Limits) -> Result<Read, ReadError> {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("data.csv");
    std::fs::write(&path, text).unwrap();
    let known = known.map(|read| FileFormat::Json { read: read.clone() });
    let source = Source::open_watched(&path, known.as_ref(), limits, Arc::<Watch>::default())?;
    Ok(Read {
        source,
        _folder: folder,
    })
}

fn open(text: &str) -> Read {
    open_with(text.as_bytes(), None, &Limits::default()).unwrap()
}

fn problem(text: &str) -> ReadError {
    match open_with(text.as_bytes(), None, &Limits::default()) {
        Ok(_) => panic!("the file was read"),
        Err(error) => error,
    }
}

struct Read {
    source: Source,
    _folder: tempfile::TempDir,
}

impl Read {
    fn format(&self) -> JsonFormat {
        let Content::Json(json) = self.source.content() else {
            panic!("the file is no JSON");
        };
        json.format()
    }

    fn sheets(&self) -> Vec<String> {
        let sheets = self.source.sheets().into_iter();
        sheets.map(|sheet| sheet.name).collect()
    }

    fn cells(&mut self, sheet: &str) -> Vec<Row> {
        let mut rows = Vec::new();
        let sink = |row| {
            rows.push(row);
            ControlFlow::Continue(())
        };
        self.source
            .read_rows(sheet, &Limits::default(), sink)
            .unwrap();
        rows
    }

    /// The rows as text. A position of this file is `#` and its number.
    fn rows(&mut self, sheet: &str) -> Vec<String> {
        let hash = self.source.hash().unwrap();
        let mark = format!("{}-", &hash[..16]);
        let rows = self.cells(sheet).into_iter();
        rows.map(|row| {
            let cells = row.cells.iter().map(|cell| cell.text.replace(&mark, "#"));
            cells.collect::<Vec<_>>().join("|")
        })
        .collect()
    }
}

#[test]
fn a_list_of_objects_is_a_table_and_objects_in_it_are_columns() {
    let mut file = open(
        r#"[{"id":1,"customer":{"name":"Ana","city":"León"},"paid":true},
            {"id":2,"customer":{"name":"Luis"},"paid":false,"note":null}]"#,
    );
    assert_eq!(file.sheets(), [""]);
    assert_eq!(
        file.rows(""),
        [
            "id|customer.name|customer.city|paid|note",
            "1|Ana|León|true|",
            "2|Luis||false|",
        ]
    );
}

#[test]
fn a_list_in_a_row_is_a_table_that_names_its_row() {
    let mut file = open(
        r#"[{"id":"A-1","lines":[{"product":"Pen","taxes":[{"rate":0.16}]},{"product":"Ink"}]},
            {"id":"A-2","lines":[]},
            {"id":"A-3","lines":[{"product":"Pen","taxes":[{"rate":0.08},{"rate":0.03}]}]}]"#,
    );
    assert_eq!(file.sheets(), ["", "lines", "lines.taxes"]);
    assert_eq!(file.rows(""), ["id", "A-1", "A-2", "A-3"]);
    assert_eq!(
        file.rows("lines"),
        [
            "(row)|(of)|(place)|product",
            "#1|A-1|1|Pen",
            "#2|A-1|2|Ink",
            "#3|A-3|1|Pen",
        ]
    );
    assert_eq!(
        file.rows("lines.taxes"),
        [
            "(of) lines|(place)|rate",
            "#1|1|0.16",
            "#3|1|0.08",
            "#3|2|0.03"
        ]
    );
    let links = file.source.links("lines.taxes");
    assert_eq!(links.key, ["(of) lines", "(place)"]);
    assert_eq!(links.references[0].table, "lines");
    assert_eq!(links.references[0].to, ["(row)"]);
    assert_eq!(links.positions, ["(of) lines"]);
    let links = file.source.links("lines");
    assert_eq!(links.key, ["(row)"]);
    assert_eq!(links.references[0].to, ["id"]);
    assert_eq!(links.positions, ["(row)"]);
}

#[test]
fn the_name_of_a_row_can_come_after_its_lists() {
    let mut file = open(
        r#"[{"items":[{"sku":"x"},{"sku":"y"}],"order_id":7},{"items":[{"sku":"x"}],"order_id":8}]"#,
    );
    assert_eq!(
        file.rows("items"),
        ["(of)|(place)|sku", "7|1|x", "7|2|y", "8|1|x"]
    );
}

#[test]
fn a_value_that_repeats_or_is_missing_never_names_a_row() {
    for text in [
        r#"[{"id":1,"tags":["a"]},{"id":1,"tags":["b"]}]"#,
        r#"[{"id":1,"tags":["a"]},{"tags":["b"]}]"#,
        r#"[{"id":1,"tags":["a"]},{"id":null,"tags":["b"]}]"#,
        r#"[{"id":1,"tags":["a"]},{"id":" ","tags":["b"]}]"#,
        r#"[{"id":1,"tags":["a"]},{"id":"1","tags":["b"]}]"#,
    ] {
        let rows = open(text).rows("tags");
        assert_eq!(rows, ["(of)|(place)|(value)", "#1|1|a", "#2|1|b"], "{text}");
    }
}

#[test]
fn two_files_with_equal_positions_have_other_names() {
    let first = open(r#"[{"city":"León","tags":["a"]}]"#).cells("tags");
    let second = open(r#"[{"city":"Lima","tags":["a"]}]"#).cells("tags");
    assert_ne!(first[1].cells[0], second[1].cells[0]);
}

#[test]
fn a_list_of_values_is_a_table_with_one_value() {
    let mut file =
        open(r#"[{"id":1,"tags":["a",null,3,true]},{"id":2,"tags":"b"},{"id":3,"tags":null}]"#);
    assert_eq!(
        file.rows("tags"),
        [
            "(of)|(place)|(value)",
            "1|1|a",
            "1|2|",
            "1|3|3",
            "1|4|true",
            "2|1|b"
        ]
    );
}

#[test]
fn a_place_that_is_an_object_or_a_list_is_always_a_list() {
    let mut file = open(r#"[{"id":1,"line":{"a":1}},{"id":2,"line":[{"a":2},{"a":3}]}]"#);
    assert_eq!(file.rows(""), ["id", "1", "2"]);
    assert_eq!(
        file.rows("line"),
        ["(of)|(place)|a", "1|1|1", "2|1|2", "2|2|3"]
    );
}

#[test]
fn the_next_file_reads_a_known_list_as_a_list() {
    let known = open(r#"[{"id":1,"line":[{"a":2}]}]"#).format();
    let next = br#"[{"id":5,"line":{"a":1}}]"#;
    let mut file = open_with(next, Some(&known), &Limits::default()).unwrap();
    assert_eq!(file.rows("line"), ["(of)|(place)|a", "5|1|1"]);
    assert_eq!(file.format(), known);
}

#[test]
fn the_next_file_names_its_rows_as_the_first_one() {
    let known = open(r#"[{"id":1,"tags":["a"]},{"id":1,"tags":["b"]}]"#).format();
    assert_eq!(known.tables[0].name, RowName::Position {});
    let next = br#"[{"id":5,"tags":["a"]}]"#;
    let mut file = open_with(next, Some(&known), &Limits::default()).unwrap();
    assert_eq!(file.rows(""), ["(row)|id", "#1|5"]);
    assert_eq!(file.rows("tags"), ["(of)|(place)|(value)", "#1|1|a"]);
}

#[test]
fn the_values_around_the_list_are_a_table_of_one_row() {
    let mut file = open(r#"{"data":[{"a":1},{"a":2}]}"#);
    assert_eq!(file.sheets(), ["data"]);
    assert_eq!(file.rows("data"), ["a", "1", "2"]);

    let mut file = open(r#"{"page":4,"data":[{"a":1},{"a":2}],"meta":{"total":2}}"#);
    assert_eq!(file.sheets(), ["", "data"]);
    assert_eq!(file.rows(""), ["(row)|page|meta.total", "#1|4|2"]);
    assert_eq!(file.rows("data"), ["(of)|(place)|a", "#1|1|1", "#1|2|2"]);
}

#[test]
fn a_file_with_a_value_on_each_line_is_a_table() {
    let mut file = open("{\"a\":1,\"b\":[1]}\n{\"a\":2}\r\n\n{\"b\":[2,3]}\n");
    assert_eq!(file.rows(""), ["(row)|a", "#1|1", "#2|2", "#3|"]);
    assert_eq!(
        file.rows("b"),
        ["(of)|(place)|(value)", "#1|1|1", "#3|1|2", "#3|2|3"]
    );
    let mut file = open("[1,\"x\"]\n[2,\"y\",true]\n");
    assert_eq!(file.rows(""), ["(1)|(2)|(3)", "1|x|", "2|y|true"]);
}

#[test]
fn rows_without_a_value_count() {
    let mut file = open(r#"[{"a":1},{},{"a":null},null]"#);
    assert_eq!(file.rows(""), ["a", "1", "", "", ""]);
}

#[test]
fn two_places_never_have_the_same_header() {
    let text = r#"[{"a.b":1,"a":{"b":2},"":3,"(place)":4,"\"a\"":5,"x":6,"x":7," ":8}]"#;
    let mut file = open(text);
    assert_eq!(
        file.rows(""),
        [
            r#""a.b"|a.b|""|"(place)"|"\"a\""|x|(2) x|" ""#,
            "1|2|3|4|5|6|7|8"
        ]
    );
}

#[test]
fn a_list_of_lists_is_a_table_only_with_few_values() {
    let mut file = open(r#"{"rows":[["Ana",1],["Luis",2,"x"],[]]}"#);
    assert_eq!(
        file.rows("rows"),
        ["(1)|(2)|(3)", "Ana|1|", "Luis|2|x", "||"]
    );

    let mut file = open(r#"[{"id":1,"shape":[[[1,2],[3,4]]]}]"#);
    assert_eq!(file.sheets(), [""]);
    assert_eq!(file.rows(""), ["id", "1"]);
    let left = |why| LeftOut {
        table: "shape".to_owned(),
        column: None,
        why,
    };
    assert_eq!(file.source.left_out(), [left(WhyOut::Lists)]);
    let file = open(r#"[{"id":1,"shape":[]}]"#);
    assert_eq!(file.source.left_out(), [left(WhyOut::Empty)]);
}

#[test]
fn numbers_keep_their_text_and_letters_are_read() {
    let text = r#"[{"n":1.50},{"n":-0.0},{"n":1e3},{"n":12345678901234567890},{"n":"\u00d1\ud83d\ude00\n\/"}]"#;
    let cells = open(text).cells("");
    let cells: Vec<Cell> = cells.into_iter().map(|row| row.cells[0].clone()).collect();
    assert_eq!(
        cells[1..],
        [
            Cell::new("1.50", Stored::Number),
            Cell::new("-0.0", Stored::Number),
            Cell::new("1000", Stored::Number),
            Cell::new("12345678901234567890", Stored::Number),
            Cell::text("Ñ😀\n/"),
        ]
    );
}

#[test]
fn an_exponent_is_written_out_without_a_change_of_the_value() {
    for (text, plain) in [
        ("1.5E-7", "0.00000015"),
        ("-12.34e1", "-123.4"),
        ("12.34e+4", "123400"),
        ("120e-2", "1.20"),
        ("0e5", "0"),
        ("0.05e2", "5"),
        ("3e0", "3"),
        ("1e999999999999", "1e999999999999"),
        ("1e-401", "1e-401"),
    ] {
        let cells = open(&format!(r#"[{{"n":{text}}}]"#)).cells("");
        assert_eq!(cells[1].cells[0], Cell::new(plain, Stored::Number));
    }
}

#[test]
fn utf16_is_read_and_an_old_encoding_is_not() {
    let text = r#"[{"a":"Ñandú"}]"#;
    let bytes: Vec<u8> = std::iter::once(0xfeff)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut file = open_with(&bytes, None, &Limits::default()).unwrap();
    assert_eq!(file.rows(""), ["a", "Ñandú"]);
    let old = b"[{\"a\":\"\xd1and\xfa\"}]";
    let old = open_with(old, None, &Limits::default());
    assert_eq!(old.err(), Some(ReadError::Broken));
}

#[test]
fn a_damaged_file_is_never_a_text_with_separators() {
    for text in [
        r#"[{"a":1},{"a":2"#,
        r#"[{"a":1},{"a":2}"#,
        r#"[{"a":1},]"#,
        r#"[{"a":1,}]"#,
        r#"[{"a":1}{"a":2}]"#,
        r#"[{"a":01}]"#,
        r#"[{"a":1.}]"#,
        r#"[{"a":.5}]"#,
        r#"[{"a":NaN}]"#,
        r#"[{"a":truex}]"#,
        r#"[{"a":1x}]"#,
        r#"[{"a":"\ud83d"}]"#,
        r#"[{"a":"\x"}]"#,
        r#"[{"a" 1}]"#,
        r#"[{"a":}]"#,
        r#"[{"a":1}]]"#,
        "[{\"a\":\"1\n2\"}]",
        "{\"a\":1}\n{\"a\":",
        r#"{"a":1},{"a":2}"#,
        "{'a': 1}",
    ] {
        assert_eq!(problem(text), ReadError::Broken, "{text}");
    }
    assert_eq!(problem("[]"), ReadError::NoTable);
    assert_eq!(problem("{}"), ReadError::NoTable);
}

#[test]
fn a_table_that_starts_with_a_bracket_is_no_json() {
    for text in [
        "[Total],[Name]\n1,2\n",
        "[2025],[2026]\n1,2\n",
        "{a},b\n1,2\n",
        "1,2\n3,4\n",
        "\"a\",\"b\"\n1,2\n",
    ] {
        let file = open(text);
        assert!(matches!(file.source.content(), Content::Text(_)), "{text}");
    }
}

#[test]
fn a_hostile_file_reaches_a_limit() {
    let deep = format!("{}1{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(problem(&deep), ReadError::TooLarge);
    let keys: Vec<String> = (0..2_100).map(|key| format!("\"k{key}\":1")).collect();
    assert_eq!(
        problem(&format!("[{{{}}}]", keys.join(","))),
        ReadError::TooLarge
    );
    let long = format!("[{{\"a\":\"{}\"}}]", "x".repeat(1024 * 1024 + 1));
    assert_eq!(problem(&long), ReadError::TooLarge);
    let path = format!("[{{\"{}\":{{\"a\":1,\"b\":2}}}}]", "k".repeat(5_000));
    assert_eq!(problem(&path), ReadError::TooLarge);
}

#[test]
fn many_small_rows_that_wait_for_their_name_reach_a_limit() {
    let limits = Limits {
        row_bytes: 100_000,
        ..Limits::default()
    };
    let rows = "{},".repeat(5_000);
    let text = format!("[{{\"items\":[{{\"a\":1}},{rows}{{\"a\":2}}],\"id\":7}},{{\"id\":8}}]");
    let mut file = open_with(text.as_bytes(), None, &limits).unwrap();
    let read = file
        .source
        .read_rows("items", &limits, |_| ControlFlow::Continue(()));
    assert_eq!(read.unwrap_err(), ReadError::TooLarge);
}

#[test]
fn a_known_list_without_items_is_a_table_without_rows() {
    let known = open(r#"[{"id":1,"line":[{"a":2}],"tags":["x"]}]"#).format();
    let next = br#"[{"id":5,"line":[]},{"id":6}]"#;
    let mut file = open_with(next, Some(&known), &Limits::default()).unwrap();
    assert_eq!(file.sheets(), ["", "line", "tags"]);
    assert_eq!(file.rows("line"), [""]);
    assert_eq!(file.rows("tags"), [""]);
    assert_eq!(file.format(), known);
}
