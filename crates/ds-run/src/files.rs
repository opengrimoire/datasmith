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
use ds_recipe::private;
use ds_recipe::reading::text::TextFormat;
use ds_recipe::recipe::{Area, AreaDoubt, FileFormat};
use ds_recipe::rows::RowKind;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Debug, Formatter};
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;

/// Longest text that is kept from the cells of a broken row that are outside of the columns.
const EXTRA_LETTERS: usize = 1_000;
/// Rows of a file as it is that a person sees at one time.
pub const RAW_ROWS: usize = 200;
/// Cells of such a row, and letters of such a cell.
const RAW_COLUMNS: usize = 100;
const RAW_LETTERS: usize = 300;
/// Rows outside of all tables that a sheet remembers. The others are only counted.
const MOST_OUTSIDE: usize = 50;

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

/// A row of a file as it is.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawRow {
    /// The number that a spreadsheet or a text editor shows, from 1.
    pub number: u64,
    /// True when the spreadsheet hides the row.
    pub hidden: bool,
    /// The first cells, and the first letters of each one.
    pub cells: Vec<String>,
}

impl RawRow {
    fn of(row: &Row) -> Self {
        let cells = row.cells.iter().take(RAW_COLUMNS);
        Self {
            number: row.number,
            hidden: row.hidden,
            cells: cells
                .map(|cell| cell.text.chars().take(RAW_LETTERS).collect())
                .collect(),
        }
    }
}

/// It never says a value.
impl Debug for RawRow {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "RawRow({}, {})", self.number, self.cells.len())
    }
}

/// Rows with a value that are in no table and in no header, such as titles and notes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outside {
    /// How many.
    pub rows: u64,
    /// The first ones.
    pub first: Vec<RawRow>,
}

/// A sheet of a file. A text file has one without a name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetInfo {
    /// The name.
    pub name: Option<String>,
    /// True when the spreadsheet hides it. Its tables are found, and a person decides if they enter.
    pub hidden: bool,
    /// The rows that no table took.
    pub outside: Outside,
}

/// What a file has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTables {
    /// The SHA-256 of the content.
    pub hash: String,
    /// How it was read.
    pub format: FileFormat,
    /// The sheets, in their order.
    pub sheets: Vec<SheetInfo>,
    /// The tables, in the order of the sheets.
    pub tables: Vec<Loaded>,
}

/// The tables of one sheet with the rows that none of them took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetTables {
    /// The tables.
    pub tables: Vec<Loaded>,
    /// The other rows.
    pub outside: Outside,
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
        let mut sheets = Vec::new();
        for sheet in self.source.sheets() {
            let found = area::tables(&mut self.source, &sheet.name, &self.limits)?;
            let stored = self.store(work, &sheet.name, &found)?;
            tables.extend(stored.tables);
            sheets.push(SheetInfo {
                name: self.sheet_name(&sheet.name),
                hidden: sheet.hidden,
                outside: stored.outside,
            });
        }
        if tables.is_empty() {
            return Err(ReadError::NoTable.into());
        }
        let tables = FileTables {
            hash: self.hash.clone(),
            format: self.format,
            sheets,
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
    ) -> Result<SheetTables, RunError> {
        let sheet = sheet.unwrap_or_default();
        let found = area::tables_at(&mut self.source, sheet, start, &self.limits)?;
        self.store(work, sheet, &found)
    }

    /// Gives rows of a sheet as they are in the file, from a number on. There are at most [`RAW_ROWS`].
    ///
    /// # Errors
    ///
    /// When the file has no such sheet, or it cannot be read.
    pub fn look(
        &mut self,
        work: &Work,
        sheet: Option<&str>,
        from: u64,
    ) -> Result<Vec<RawRow>, RunError> {
        let note = self.name("l", &(sheet, from))?;
        if let Some(known) = read_note(work, &note)? {
            return Ok(known);
        }
        let mut rows = Vec::new();
        let sheet = sheet.unwrap_or_default();
        self.source.read_rows(sheet, &self.limits, |row| {
            if row.number >= from {
                rows.push(RawRow::of(&row));
            }
            if rows.len() < RAW_ROWS {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        })?;
        write_note(work, &note, &rows)?;
        Ok(rows)
    }

    /// Finds a table of the recipe, and copies it. The places say where each column of the recipe is.
    ///
    /// # Errors
    ///
    /// As [`Opened::tables`].
    pub fn area(&mut self, work: &Work, area: &Area) -> Result<Option<FoundArea>, RunError> {
        if let Some(known) = known(work, &self.hash, &self.format, area)? {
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
        let Some(loaded) = self.store(work, sheet, &[table])?.tables.pop() else {
            return Ok(None);
        };
        let found = FoundArea { loaded, places };
        write_note(work, &area_note(&self.hash, &self.format, area)?, &found)?;
        Ok(Some(found))
    }

    /// The name of something that the content of the file and `more` decide.
    fn name(&self, prefix: &str, more: &impl Serialize) -> Result<String, RunError> {
        name(prefix, &self.hash, &self.format, more)
    }

    fn sheet_name(&self, sheet: &str) -> Option<String> {
        matches!(self.format, FileFormat::Book {}).then(|| sheet.to_owned())
    }

    /// Copies tables of one sheet with one pass. Tables that are there are not written again.
    fn store(
        &mut self,
        work: &Work,
        sheet: &str,
        found: &[Table],
    ) -> Result<SheetTables, RunError> {
        let mut loaded = Vec::with_capacity(found.len());
        for table in found {
            loaded.push(self.describe(sheet, table)?);
        }
        let sources: Vec<&str> = loaded.iter().map(|table| table.source.as_str()).collect();
        let note = self.name("o", &(sheet, sources))?;
        if let Some(known) = read_note::<SheetTables>(work, &note)?
            && all_there(work, &known.tables)?
        {
            return Ok(known);
        }
        let mut outside = Outside::default();
        let mut writers = Vec::with_capacity(found.len());
        for (table, loaded) in found.iter().zip(&mut loaded) {
            let writer = SourceWriter::new(work, &loaded.source, loaded.shape())?;
            writers.push((table, loaded, writer));
        }
        let mut failed: Option<EngineError> = None;
        self.source.read_rows(sheet, &self.limits, |row| {
            let mut taken = row.is_blank();
            for (table, loaded, writer) in &mut writers {
                match write(table, loaded, writer, &row) {
                    Ok(written) => taken |= written || is_header(loaded, row.number),
                    Err(error) => {
                        failed = Some(error);
                        return ControlFlow::Break(());
                    }
                }
            }
            if !taken {
                outside.rows += 1;
                if outside.first.len() < MOST_OUTSIDE {
                    outside.first.push(RawRow::of(&row));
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
        let stored = SheetTables {
            tables: loaded,
            outside,
        };
        write_note(work, &note, &stored)?;
        Ok(stored)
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
            sheet: self.sheet_name(sheet),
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

/// The name of something that a file, the way to read it and `more` decide.
fn name(
    prefix: &str,
    hash: &str,
    format: &FileFormat,
    more: &impl Serialize,
) -> Result<String, RunError> {
    let more = serde_json::to_vec(&(format, more)).map_err(|_| RunError::Unknown)?;
    Ok(cache::name(prefix, &[hash.as_bytes(), &more]))
}

/// The name of the note that says where a table of the recipe is in a file.
fn area_note(hash: &str, format: &FileFormat, area: &Area) -> Result<String, RunError> {
    let headers = area.columns.iter().map(|column| column.header.as_str());
    let headers: Vec<&str> = headers.collect();
    let decided = (area.id, &area.sheet, area.header_rows, headers);
    name("a", hash, format, &decided)
}

/// A table of the recipe in the working data, for a file with this content. The file is not needed.
pub(crate) fn known(
    work: &Work,
    hash: &str,
    format: &FileFormat,
    area: &Area,
) -> Result<Option<FoundArea>, RunError> {
    let found = read_note::<FoundArea>(work, &area_note(hash, format, area)?)?;
    match found {
        Some(found) if all_there(work, std::slice::from_ref(&found.loaded))? => Ok(Some(found)),
        _ => Ok(None),
    }
}

/// Remembers which table of a file a table of the recipe was made from. The file is then not searched again, and a
/// table that a person chose is found also when another one has the same headers.
pub(crate) fn remember(
    work: &Work,
    hash: &str,
    format: &FileFormat,
    area: &Area,
    loaded: &Loaded,
) -> Result<FoundArea, RunError> {
    let found = FoundArea {
        loaded: loaded.clone(),
        places: (0..loaded.columns.len()).map(Some).collect(),
    };
    write_note(work, &area_note(hash, format, area)?, &found)?;
    Ok(found)
}

/// A table of the recipe in a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundArea {
    /// The table.
    pub loaded: Loaded,
    /// For each column of the recipe, its place in the columns of the table.
    pub places: Vec<Option<usize>>,
}

impl FoundArea {
    /// What the private part of the project remembers of it, to notice that the next file is different.
    #[must_use]
    pub fn remembered(&self, hash: &str) -> private::Shape {
        let kinds = self.loaded.kinds.iter();
        let data = kinds.filter(|count| count.kind == RowKind::Data);
        private::Shape {
            headers: self.loaded.columns.clone(),
            rows: data.map(|count| count.rows).sum(),
            hash: hash.to_owned(),
        }
    }
}

/// True when the row is in the header of the table.
fn is_header(table: &Loaded, row: u64) -> bool {
    table
        .header
        .is_some_and(|(first, last)| (first..=last).contains(&row))
}

/// Writes a row when it belongs to the table, and says if it does.
fn write(
    table: &Table,
    loaded: &mut Loaded,
    writer: &mut SourceWriter<'_>,
    row: &Row,
) -> Result<bool, EngineError> {
    let kind = table.kind(row);
    if kind == RowKind::Outside {
        return Ok(false);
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
    )?;
    Ok(true)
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
pub(crate) fn read_note<T: for<'a> Deserialize<'a>>(
    work: &Work,
    name: &str,
) -> Result<Option<T>, RunError> {
    let note = work.note(name)?;
    Ok(note.and_then(|note| serde_json::from_str(&note).ok()))
}

pub(crate) fn write_note(work: &Work, name: &str, note: &impl Serialize) -> Result<(), RunError> {
    let note = serde_json::to_string(note).map_err(|_| RunError::Unknown)?;
    Ok(work.write_note(name, &note)?)
}
