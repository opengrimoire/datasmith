//! Files on their way into the working data.
//!
//! A file is read one time for each content and each way to read it. The working data keeps the rows, and a note with
//! what a person must see about them.

use crate::RunError;
use ds_engine::source::{Shape, SourceRow, SourceWriter};
use ds_engine::{EngineError, Work, cache};
use ds_import::area::{self, Found};
use ds_import::cell::{Cell, Row};
use ds_import::layout::{Doubt, Start, Table};
use ds_import::source::Content;
use ds_import::{Limits, ReadError, Source, Watch};
use ds_recipe::reading::text::TextFormat;
use ds_recipe::recipe::{Area, AreaDoubt, FileFormat};
use ds_recipe::rows::RowKind;
use serde::{Deserialize, Serialize};
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;

/// Longest text that is kept from the cells of a broken row that are outside of the columns.
const EXTRA_LETTERS: usize = 1_000;

/// Rows of one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindCount {
    /// The kind.
    pub kind: RowKind,
    /// True for rows that the spreadsheet hides.
    pub hidden: bool,
    /// How many.
    pub rows: u64,
}

/// A table of a file in the working data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loaded {
    /// The name of its source table.
    pub source: String,
    /// The sheet, or `None` in a text file.
    pub sheet: Option<String>,
    /// First and last row of the header.
    pub header: Option<(u64, u64)>,
    /// First and last row that can be data.
    pub rows: (u64, u64),
    /// The headers, in the order of the columns.
    pub columns: Vec<String>,
    /// The place of each column in a row of the file, from 0.
    pub places: Vec<usize>,
    /// True when the file says how it stores a cell.
    pub with_stored: bool,
    /// The rows by their kind.
    pub kinds: Vec<KindCount>,
    /// What the reading was not sure about.
    pub doubts: Vec<AreaDoubt>,
}

impl Loaded {
    /// How the source table looks.
    #[must_use]
    pub fn shape(&self) -> Shape {
        Shape {
            columns: self.columns.len(),
            with_stored: self.with_stored,
        }
    }

    /// All rows of the table, also the ones that are not data.
    #[must_use]
    pub fn all_rows(&self) -> u64 {
        self.kinds.iter().map(|count| count.rows).sum()
    }
}

/// What a file has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTables {
    /// The SHA-256 of the content.
    pub hash: String,
    /// How it was read.
    pub format: FileFormat,
    /// The tables, in the order of the sheets.
    pub tables: Vec<Loaded>,
}

/// A file that is open, with the hash of its content.
pub struct Opened {
    source: Source,
    hash: String,
    format: FileFormat,
    limits: Limits,
}

impl Opened {
    /// Opens a file. `format` says how to read a text file, and nothing is guessed then.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or a person stopped it.
    pub fn new(
        path: &Path,
        format: Option<TextFormat>,
        limits: Limits,
        watch: Arc<Watch>,
    ) -> Result<Self, RunError> {
        let source = Source::open_watched(path, format, &limits, watch)?;
        let format = match source.content() {
            Content::Text(read) => FileFormat::Text { read: *read },
            Content::Book(_) => FileFormat::Book {},
        };
        Ok(Self {
            hash: source.hash()?,
            source,
            format,
            limits,
        })
    }

    /// The SHA-256 of the content.
    #[must_use]
    pub fn hash(&self) -> &str {
        &self.hash
    }

    /// How it is read.
    #[must_use]
    pub const fn format(&self) -> &FileFormat {
        &self.format
    }

    /// Finds the tables of all sheets and copies them into the working data.
    ///
    /// # Errors
    ///
    /// When the file has no table, or it cannot be read or stored.
    pub fn tables(&mut self, work: &Work) -> Result<FileTables, RunError> {
        let note = self.name("f", &"")?;
        if let Some(known) = read_note::<FileTables>(work, &note)?
            && all_there(work, &known.tables)?
        {
            return Ok(known);
        }
        let mut tables = Vec::new();
        for sheet in self.source.sheets() {
            let found = area::tables(&mut self.source, &sheet.name, &self.limits)?;
            tables.extend(self.store(work, &sheet.name, &found)?);
        }
        if tables.is_empty() {
            return Err(ReadError::NoTable.into());
        }
        let tables = FileTables {
            hash: self.hash.clone(),
            format: self.format,
            tables,
        };
        write_note(work, &note, &tables)?;
        Ok(tables)
    }

    /// Copies the tables of a sheet when a person says where the first one starts.
    ///
    /// # Errors
    ///
    /// As [`Opened::tables`].
    pub fn tables_at(
        &mut self,
        work: &Work,
        sheet: Option<&str>,
        start: Start,
    ) -> Result<Vec<Loaded>, RunError> {
        let sheet = sheet.unwrap_or_default();
        let found = area::tables_at(&mut self.source, sheet, start, &self.limits)?;
        self.store(work, sheet, &found)
    }

    /// Finds a table of the recipe, and copies it. The places say where each column of the recipe is.
    ///
    /// # Errors
    ///
    /// As [`Opened::tables`].
    pub fn area(&mut self, work: &Work, area: &Area) -> Result<Option<FoundArea>, RunError> {
        let headers: Vec<&str> = area
            .columns
            .iter()
            .map(|column| column.header.as_str())
            .collect();
        let note = self.name("a", &(&area.sheet, area.header_rows, headers))?;
        if let Some(known) = read_note::<FoundArea>(work, &note)?
            && all_there(work, std::slice::from_ref(&known.loaded))?
        {
            return Ok(Some(known));
        }
        let sheet = area.sheet.as_deref().unwrap_or_default();
        if !self.source.sheets().iter().any(|known| known.name == sheet) {
            return Ok(None);
        }
        let Some(Found { table, places }) =
            area::find(&mut self.source, sheet, area, &self.limits)?
        else {
            return Ok(None);
        };
        let Some(loaded) = self.store(work, sheet, &[table])?.pop() else {
            return Ok(None);
        };
        let found = FoundArea { loaded, places };
        write_note(work, &note, &found)?;
        Ok(Some(found))
    }

    /// The name of something that the content of the file and `more` decide.
    fn name(&self, prefix: &str, more: &impl Serialize) -> Result<String, RunError> {
        let more = serde_json::to_vec(&(&self.format, more)).map_err(|_| RunError::Unknown)?;
        Ok(cache::name(prefix, &[self.hash.as_bytes(), &more]))
    }

    /// Copies tables of one sheet with one pass.
    fn store(
        &mut self,
        work: &Work,
        sheet: &str,
        found: &[Table],
    ) -> Result<Vec<Loaded>, RunError> {
        let mut loaded = Vec::with_capacity(found.len());
        for table in found {
            loaded.push(self.describe(sheet, table)?);
        }
        let mut writers = Vec::with_capacity(found.len());
        for (table, loaded) in found.iter().zip(&mut loaded) {
            // The kinds are not part of the name, so a table that is there is written again only without its note.
            let writer = SourceWriter::new(work, &loaded.source, loaded.shape())?;
            writers.push((table, loaded, writer));
        }
        let mut failed: Option<EngineError> = None;
        self.source.read_rows(sheet, &self.limits, |row| {
            for (table, loaded, writer) in &mut writers {
                if let Err(error) = write(table, loaded, writer, &row) {
                    failed = Some(error);
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        })?;
        if let Some(error) = failed {
            return Err(error.into());
        }
        for (_, loaded, writer) in writers {
            if writer.finish()? != loaded.all_rows() {
                return Err(RunError::Unknown);
            }
        }
        Ok(loaded)
    }

    fn describe(&self, sheet: &str, table: &Table) -> Result<Loaded, RunError> {
        let is_book = matches!(self.format, FileFormat::Book {});
        let columns: Vec<String> = table
            .columns
            .iter()
            .map(|column| column.name.clone())
            .collect();
        let places: Vec<usize> = table.columns.iter().map(|column| column.place).collect();
        let mut doubts: Vec<AreaDoubt> = table
            .doubts
            .iter()
            .map(|doubt| match doubt {
                Doubt::HeaderRow | Doubt::NoHeader => AreaDoubt::Header,
                Doubt::HiddenRows(_) => AreaDoubt::HiddenRows,
                Doubt::Totals(_) => AreaDoubt::DoubtfulTotals,
                Doubt::SingleCells(_) => AreaDoubt::SingleCells,
            })
            .collect();
        if !self.source.is_sure_of_letters() {
            doubts.push(AreaDoubt::Letters);
        }
        doubts.sort_unstable();
        doubts.dedup();
        let decided = (sheet, table.header, table.rows, &columns, &places);
        Ok(Loaded {
            source: self.name("s", &decided)?,
            sheet: is_book.then(|| sheet.to_owned()),
            header: table.header,
            rows: table.rows,
            columns,
            places,
            with_stored: is_book,
            kinds: Vec::new(),
            doubts,
        })
    }
}

/// A table of the recipe in a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundArea {
    /// The table.
    pub loaded: Loaded,
    /// For each column of the recipe, its place in the columns of the table.
    pub places: Vec<Option<usize>>,
}

/// Writes a row when it belongs to the table.
fn write(
    table: &Table,
    loaded: &mut Loaded,
    writer: &mut SourceWriter<'_>,
    row: &Row,
) -> Result<(), EngineError> {
    let kind = table.kind(row);
    if kind == RowKind::Outside {
        return Ok(());
    }
    let hidden = row.hidden;
    match loaded
        .kinds
        .iter_mut()
        .find(|count| (count.kind, count.hidden) == (kind, hidden))
    {
        Some(count) => count.rows += 1,
        None => loaded.kinds.push(KindCount {
            kind,
            hidden,
            rows: 1,
        }),
    }
    let extra = (kind == RowKind::Broken).then(|| extra(row, &loaded.places));
    let empty = Cell::default();
    let cells = loaded.places.iter().map(|place| {
        let cell = row.cells.get(*place).unwrap_or(&empty);
        (cell.text.as_str(), cell.stored)
    });
    writer.add(
        SourceRow {
            line: row.number,
            kind,
            hidden,
            extra: extra.as_deref().filter(|extra| !extra.is_empty()),
        },
        cells,
    )
}

/// The values of a row that are in no column, for the person who looks at it.
fn extra(row: &Row, places: &[usize]) -> String {
    let outside = row.cells.iter().enumerate().filter_map(|(place, cell)| {
        (!cell.is_blank() && !places.contains(&place)).then_some(cell.text.as_str())
    });
    let text = outside.collect::<Vec<_>>().join(" | ");
    text.chars().take(EXTRA_LETTERS).collect()
}

fn all_there(work: &Work, tables: &[Loaded]) -> Result<bool, RunError> {
    for table in tables {
        if !work.has(&table.source)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A note that cannot be read is from another version, and is written again.
fn read_note<T: for<'a> Deserialize<'a>>(work: &Work, name: &str) -> Result<Option<T>, RunError> {
    let note = work.note(name)?;
    Ok(note.and_then(|note| serde_json::from_str(&note).ok()))
}

fn write_note(work: &Work, name: &str, note: &impl Serialize) -> Result<(), RunError> {
    let note = serde_json::to_string(note).map_err(|_| RunError::Unknown)?;
    Ok(work.write_note(name, &note)?)
}
