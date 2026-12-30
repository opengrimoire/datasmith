//! The rows of a table of a file, as the file has them.
//!
//! This table is written one time for each content of a file and each way to read it. No step changes it, so a person
//! can always see where a value came from.

use crate::batch::{Batch, Builder};
use crate::pages::{POSITION, column};
use crate::work::{Work, unfinished};
use crate::{EngineError, cache, quote};
use ds_recipe::reading::Stored;
use ds_recipe::rows::RowKind;
use ds_recipe::words::is_blank;
use duckdb::Appender;
use duckdb::arrow::array::{BooleanBuilder, StringBuilder, UInt8Builder, UInt64Builder};

/// The number of the row in the file.
pub const LINE: &str = "line";
/// What the row is, as the number of a [`RowKind`].
pub const KIND: &str = "kind";
/// True for a row that the spreadsheet hides.
pub const HIDDEN: &str = "hidden";
/// The values of a broken row that are outside of the columns.
pub const EXTRA: &str = "extra";
/// The columns that the file of a row does not have. Only a table that joins the files of a folder has it.
pub(crate) const ABSENT: &str = "absent";

/// Columns before the ones of the data.
const FIXED: usize = 5;

/// The name of the column that says how a spreadsheet stored a cell.
#[must_use]
pub fn stored(index: usize) -> String {
    format!("k{index}")
}

/// A row on its way into the working data.
#[derive(Clone, Copy)]
pub struct SourceRow<'a> {
    /// Its number in the file.
    pub line: u64,
    /// What it is.
    pub kind: RowKind,
    /// True when the spreadsheet hides it.
    pub hidden: bool,
    /// Values outside of the columns, for a broken row.
    pub extra: Option<&'a str>,
}

/// How a source table looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// Columns with data.
    pub columns: usize,
    /// True when the file knows more than the text of a cell, so the table keeps the kind of each one.
    pub with_stored: bool,
}

/// Writes a source table. The table has its name only after [`SourceWriter::finish`].
pub struct SourceWriter<'a> {
    work: &'a Work,
    appender: Appender<'a>,
    batch: Batch,
    table: String,
    shape: Shape,
    rows: u64,
}

impl<'a> SourceWriter<'a> {
    /// Starts a table. What an earlier attempt left is removed.
    ///
    /// # Errors
    ///
    /// When the engine cannot create the table.
    pub fn new(work: &'a Work, table: &str, shape: Shape) -> Result<Self, EngineError> {
        let connection = work.connection();
        let unfinished = unfinished(table);
        let mut columns = vec![
            (
                POSITION.to_owned(),
                "UBIGINT",
                Builder::Large(UInt64Builder::new()),
            ),
            (
                LINE.to_owned(),
                "UBIGINT",
                Builder::Large(UInt64Builder::new()),
            ),
            (
                KIND.to_owned(),
                "UTINYINT",
                Builder::Small(UInt8Builder::new()),
            ),
            (
                HIDDEN.to_owned(),
                "BOOLEAN",
                Builder::Truth(BooleanBuilder::new()),
            ),
            (
                EXTRA.to_owned(),
                "VARCHAR",
                Builder::Text(StringBuilder::new()),
            ),
        ];
        for index in 0..shape.columns {
            columns.push((
                column(index),
                "VARCHAR",
                Builder::Text(StringBuilder::new()),
            ));
        }
        if shape.with_stored {
            for index in 0..shape.columns {
                columns.push((
                    stored(index),
                    "UTINYINT",
                    Builder::Small(UInt8Builder::new()),
                ));
            }
        }
        let definition = columns.iter().map(|(name, kind, _)| (name.as_str(), *kind));
        define(work, &unfinished, definition)?;
        let columns = columns
            .into_iter()
            .map(|(name, _, builder)| (name, builder))
            .collect();
        Ok(Self {
            work,
            appender: connection.appender(&unfinished)?,
            batch: Batch::new(columns),
            table: table.to_owned(),
            shape,
            rows: 0,
        })
    }

    /// Adds a row. Cells that are not there are empty, and a row outside of the table is not kept.
    ///
    /// # Errors
    ///
    /// When there are more cells than columns, or the engine fails.
    pub fn add<'c>(
        &mut self,
        row: SourceRow<'_>,
        cells: impl IntoIterator<Item = (&'c str, Stored)>,
    ) -> Result<(), EngineError> {
        let Some(kind) = row.kind.number() else {
            return Ok(());
        };
        let mut bytes = row.extra.map_or(0, str::len);
        let mut cells = cells.into_iter();
        let (fixed, data) = self.batch.columns.split_at_mut(FIXED);
        for (place, builder) in fixed.iter_mut().enumerate() {
            match builder {
                Builder::Large(builder) => {
                    builder.append_value(if place == 0 { self.rows } else { row.line });
                }
                Builder::Small(builder) => builder.append_value(kind),
                Builder::Truth(builder) => builder.append_value(row.hidden),
                Builder::Text(builder) => builder.append_option(row.extra),
            }
        }
        let (texts, kinds) = data.split_at_mut(self.shape.columns);
        let mut kinds = kinds.iter_mut();
        for builder in texts {
            // A cell with only spaces is empty for every step, so the table does not have it.
            let cell = cells.next().filter(|(text, _)| !is_blank(text));
            if let Builder::Text(builder) = builder {
                builder.append_option(cell.map(|(text, _)| text));
            }
            if let Some(Builder::Small(builder)) = kinds.next() {
                builder.append_value(cell.map_or(Stored::Text, |(_, stored)| stored).number());
            }
            bytes = bytes.saturating_add(cell.map_or(0, |(text, _)| text.len()));
        }
        // A value without a column would disappear in silence.
        if cells.any(|(text, _)| !is_blank(text)) {
            return Err(EngineError::Query);
        }
        self.rows += 1;
        self.batch.end_row(bytes, &mut self.appender)
    }

    /// Ends the table and gives its number of rows.
    ///
    /// # Errors
    ///
    /// When the engine cannot write the last rows, or when the table has another number of rows than it received.
    pub fn finish(mut self) -> Result<u64, EngineError> {
        self.batch.write(&mut self.appender)?;
        self.appender.flush()?;
        drop(self.appender);
        self.work.keep(&self.table, self.rows)?;
        Ok(self.rows)
    }
}

/// Creates an empty table.
pub(crate) fn define<'c>(
    work: &Work,
    table: &str,
    columns: impl Iterator<Item = (&'c str, &'c str)>,
) -> Result<(), EngineError> {
    let definition: Vec<String> = columns
        .map(|(name, kind)| format!("{} {kind}", quote::name(name)))
        .collect();
    let name = quote::name(table);
    Ok(work.connection().execute_batch(&format!(
        "DROP TABLE IF EXISTS {name}; CREATE TABLE {name} ({})",
        definition.join(", ")
    ))?)
}

/// A list of columns, as the engine reads it.
pub(crate) fn numbers(columns: impl Iterator<Item = usize>) -> String {
    let columns: Vec<String> = columns.map(|index| index.to_string()).collect();
    format!("CAST([{}] AS UINTEGER[])", columns.join(", "))
}

/// The source table of one file on its way into the table of its folder.
#[derive(Clone, Copy, Debug)]
pub struct FileRows<'a> {
    /// The name of the source table.
    pub source: &'a str,
    /// The name of the file, which becomes the last column.
    pub name: &'a str,
    /// For each column before the last one, its place in the source table.
    pub places: &'a [Option<usize>],
    /// The rows of the source table.
    pub rows: u64,
}

/// Puts the source tables of files below each other in one source table, and gives its name.
///
/// Each row says in [`ABSENT`] which columns its file does not have. An empty cell alone does not show it.
///
/// The name comes from the files, their names and their places, so the same files are not joined again. Each row keeps
/// the number that it has in its own file. `shape` has the column with the name of the file.
///
/// # Errors
///
/// When a file has another number of places than the table has columns, or the engine fails or was stopped.
pub fn join(work: &Work, files: &[FileRows<'_>], shape: Shape) -> Result<String, EngineError> {
    let data = shape.columns.checked_sub(1).ok_or(EngineError::Query)?;
    let mut parts = vec![ABSENT.into(), vec![u8::from(shape.with_stored)]];
    for file in files {
        if file.places.len() != data {
            return Err(EngineError::Query);
        }
        parts.push(file.source.as_bytes().to_vec());
        parts.push(file.name.as_bytes().to_vec());
        parts.push(file.places.iter().fold(Vec::new(), |mut all, place| {
            // Zero is for a column that the file does not have.
            let place = place.map_or(0, |place| place + 1);
            all.extend(place.to_le_bytes());
            all
        }));
    }
    let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    let table = cache::name("s", &parts);
    if work.has(&table)? {
        return Ok(table);
    }
    let texts: Vec<String> = (0..shape.columns).map(column).collect();
    let kinds: Vec<String> = (0..shape.columns).map(stored).collect();
    let fixed = [
        (POSITION, "UBIGINT"),
        (LINE, "UBIGINT"),
        (KIND, "UTINYINT"),
        (HIDDEN, "BOOLEAN"),
        (EXTRA, "VARCHAR"),
    ];
    let kinds = kinds.iter().filter(|_| shape.with_stored);
    let columns = fixed
        .into_iter()
        .chain(texts.iter().map(|name| (name.as_str(), "VARCHAR")))
        .chain(kinds.map(|name| (name.as_str(), "UTINYINT")))
        .chain([(ABSENT, "UINTEGER[]")]);
    let new = unfinished(&table);
    define(work, &new, columns)?;
    let mut before = 0_u64;
    for file in files {
        work.check()?;
        let texts = file.places.iter().map(|place| {
            place.map_or_else(|| "NULL".to_owned(), |place| quote::name(&column(place)))
        });
        let mut cells: Vec<String> = texts.collect();
        cells.push("?".to_owned());
        if shape.with_stored {
            let none = Stored::Text.number().to_string();
            let kinds = file.places.iter().map(|place| {
                place.map_or_else(|| none.clone(), |place| quote::name(&stored(place)))
            });
            cells.extend(kinds);
            cells.push(none.clone());
        }
        let absent = file.places.iter().enumerate();
        let absent = absent.filter(|(_, place)| place.is_none());
        cells.push(numbers(absent.map(|(index, _)| index)));
        let sql = format!(
            "INSERT INTO {} SELECT CAST({POSITION} + {before} AS UBIGINT), {LINE}, {KIND}, {HIDDEN}, {EXTRA}, {}
             FROM {} ORDER BY rowid",
            quote::name(&new),
            cells.join(", "),
            quote::name(file.source),
        );
        work.connection().execute(&sql, [file.name])?;
        before += file.rows;
    }
    work.keep(&table, before)?;
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::{FileRows, Shape, SourceRow, SourceWriter, join};
    use crate::pages::{count, page};
    use crate::work::tests::Temporary;
    use ds_recipe::reading::Stored;
    use ds_recipe::rows::RowKind;

    const fn row(line: u64, kind: RowKind) -> SourceRow<'static> {
        SourceRow {
            line,
            kind,
            hidden: false,
            extra: None,
        }
    }

    #[test]
    fn a_source_table_has_every_row_in_order_and_no_blank_cells() {
        let data = Temporary::new();
        let shape = Shape {
            columns: 2,
            with_stored: true,
        };
        let mut writer = SourceWriter::new(data.get(), "s_1", shape).unwrap();
        for line in 0..5000 {
            let text = format!("v{line}");
            let cells = [(text.as_str(), Stored::Text), (" \u{a0}", Stored::Number)];
            writer.add(row(line + 2, RowKind::Data), cells).unwrap();
        }
        writer.add(row(9000, RowKind::Outside), []).unwrap();
        writer
            .add(row(9001, RowKind::Total), [("9", Stored::Number)])
            .unwrap();
        assert!(
            count(data.get().connection(), "s_1").is_err(),
            "it has no name yet"
        );
        assert_eq!(writer.finish().unwrap(), 5001);
        let cells = page(data.get().connection(), "s_1", 4999..5001, 0..2).unwrap();
        let first = ["v4999", "9"].map(|text| Some(text.to_owned()));
        assert_eq!(cells, [first.to_vec(), vec![None, None]]);
        let last: (u64, u8, u8, u8) = data
            .get()
            .connection()
            .query_row(
                "SELECT line, kind, k0, k1 FROM s_1 WHERE position = 5000",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(last, (9001, 2, 1, 0));
    }

    #[test]
    fn the_files_of_a_folder_become_one_table_with_their_names() {
        let data = Temporary::new();
        let work = data.get();
        let shape = |columns| Shape {
            columns,
            with_stored: true,
        };
        let file = |name: &str, columns, rows: &[&[&str]]| {
            let mut writer = SourceWriter::new(work, name, shape(columns)).unwrap();
            for (line, cells) in (2..).zip(rows) {
                let cells = cells.iter().map(|text| (*text, Stored::Number));
                writer.add(row(line, RowKind::Data), cells).unwrap();
            }
            writer.finish().unwrap()
        };
        file("s_1", 2, &[&["a", "1"], &["b", "2"]]);
        file("s_2", 3, &[&["3", "", "c"]]);
        let one = FileRows {
            source: "s_1",
            name: "it's \"one\".csv",
            places: &[Some(0), Some(1)],
            rows: 2,
        };
        let two = FileRows {
            source: "s_2",
            name: "two.csv",
            places: &[Some(2), None],
            rows: 1,
        };
        let joined = join(work, &[one, two], shape(3)).unwrap();
        let cells = page(work.connection(), &joined, 0..3, 0..3).unwrap();
        let text = |cell: Option<String>| cell.unwrap_or_else(|| "-".to_owned());
        let cells: Vec<String> = cells
            .into_iter()
            .map(|column| column.into_iter().map(text).collect::<Vec<_>>().join("|"))
            .collect();
        let names = "it's \"one\".csv|it's \"one\".csv|two.csv";
        assert_eq!(cells, ["a|b|c", "1|2|-", names]);
        let lines: Vec<(u64, u8, u8)> = work
            .connection()
            .prepare(&format!("SELECT line, k0, k2 FROM {joined} ORDER BY rowid"))
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(lines, [(2, 1, 0), (3, 1, 0), (2, 1, 0)]);
        let absent =
            format!("SELECT count(*) FROM {joined} WHERE absent = [1] AND line = 2 AND c0 = 'c'");
        let absent: u64 = work
            .connection()
            .query_row(&absent, [], |row| row.get(0))
            .unwrap();
        assert_eq!(absent, 1, "only the second file has no second column");
        assert_eq!(join(work, &[one, two], shape(3)).unwrap(), joined);
        assert_ne!(join(work, &[two, one], shape(3)).unwrap(), joined);
        let wrong = FileRows { rows: 3, ..one };
        let alone = join(work, &[wrong], shape(3));
        assert!(alone.is_err(), "a row that is missing is an error");
        assert!(join(work, &[one], shape(4)).is_err());
    }

    #[test]
    fn a_value_without_a_column_is_an_error() {
        let data = Temporary::new();
        let shape = Shape {
            columns: 1,
            with_stored: false,
        };
        let mut writer = SourceWriter::new(data.get(), "s_1", shape).unwrap();
        let cells = [("a", Stored::Text), ("b", Stored::Text)];
        assert!(writer.add(row(1, RowKind::Data), cells).is_err());
    }
}
