//! Files on their way into the working data.
//!
//! A file is read one time for each content and each way to read it. The working data keeps the rows, and a note with
//! what a person must see about them.

use crate::RunError;
use crate::copies;
use crate::propose::Draft;
use crate::run::Run;
use ds_engine::source::{Shape, SourceRow, SourceWriter};
use ds_engine::{EngineError, Work, cache};
use ds_import::area::{self, Found, Search, Sketch};
use ds_import::cell::{Cell, Row, Stored};
use ds_import::layout::{Doubt, Start, Table};
use ds_import::source::Content;
use ds_import::text::Evidence;
use ds_import::{LeftOut, Limits, Links, ReadError, Source, Watch};
use ds_recipe::place::Server;
use ds_recipe::private::{self, Twin};
use ds_recipe::reading::text::{Encoding, TextFormat};
use ds_recipe::recipe::{Area, AreaDoubt, FileFormat};
use ds_recipe::rows::RowKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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
    /// The numbers of each column and how their cells show them, in the order of the columns.
    pub numbers: Vec<ShownNumbers>,
    /// What the reading was not sure about.
    pub doubts: Vec<AreaDoubt>,
    /// What the file says about its key and its references. The rows can say something else.
    pub links: LoadedLinks,
}

/// What a database or a JSON file says about the key of a table and about other tables, by the places of the columns.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedLinks {
    /// The columns that name a row, or nothing.
    pub key: Vec<usize>,
    /// The columns whose values are in other tables of the file.
    pub references: Vec<LoadedLink>,
    /// The columns with positions, so no other file has their values.
    pub positions: Vec<usize>,
}

/// Columns whose values are in another table of the same file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadedLink {
    /// The places of the columns.
    pub columns: Vec<usize>,
    /// The other table, as the sheets are named.
    pub sheet: String,
    /// The headers of its columns, in the same order.
    pub to: Vec<String>,
}

impl LoadedLinks {
    /// Takes what a file says about a sheet with these headers.
    fn of(links: Links, headers: &[String]) -> Self {
        let places = |names: &[String]| -> Option<Vec<usize>> {
            let place = |name| headers.iter().position(|header| header == name);
            names.iter().map(place).collect()
        };
        let references = links.references.into_iter().filter_map(|link| {
            Some(LoadedLink {
                columns: places(&link.columns)?,
                sheet: link.table,
                to: link.to,
            })
        });
        Self {
            key: places(&links.key).unwrap_or_default(),
            references: references.collect(),
            positions: places(&links.positions).unwrap_or_default(),
        }
    }
}

/// How the cells of a spreadsheet show the numbers of a column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownNumbers {
    /// Cells with a number.
    pub all: u64,
    /// The ones that always show decimals.
    pub with_decimals: u64,
    /// The decimals that they show, at most.
    pub scale: u8,
}

impl ShownNumbers {
    /// Adds the numbers of another file.
    pub(crate) fn add(&mut self, other: Self) {
        self.all += other.all;
        self.with_decimals += other.with_decimals;
        self.scale = self.scale.max(other.scale);
    }

    /// The decimals that most cells show.
    pub(crate) fn decimals(self) -> usize {
        if self.with_decimals * 2 > self.all {
            usize::from(self.scale)
        } else {
            0
        }
    }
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

    /// Its first row and its first column.
    pub(crate) fn start(&self) -> (u64, usize) {
        let row = self.header.map_or(self.rows.0, |(first, _)| first);
        (row, self.places.iter().copied().min().unwrap_or(0))
    }

    /// The rows of its header.
    pub(crate) fn header_rows(&self) -> u8 {
        self.header.map_or(0, |(first, last)| {
            u8::try_from(last.saturating_sub(first) + 1).unwrap_or(1)
        })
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
    /// The tables that the app found alone, also when a person said later where they start.
    pub guessed: Vec<Sketch>,
}

impl SheetInfo {
    /// True when a person sees something in it.
    const fn is_filled(&self) -> bool {
        !self.hidden && (!self.guessed.is_empty() || self.outside.rows > 0)
    }
}

/// What the letters of a file show, whatever a person chose. A spreadsheet and a file with only plain letters show
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letters {
    /// The encoding that they show.
    pub found: Option<Encoding>,
    /// True when the way to read the file gives the letters that they show.
    pub fit: bool,
    /// True when some letters are damaged.
    pub damaged: bool,
}

/// What a file has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileTables {
    /// The SHA-256 of the content.
    pub hash: String,
    /// How it was read.
    pub format: FileFormat,
    /// What its letters show.
    pub letters: Letters,
    /// The sheets, in their order.
    pub sheets: Vec<SheetInfo>,
    /// The tables, in the order of the sheets.
    pub tables: Vec<Loaded>,
    /// What a database has and nobody reads.
    pub left_out: Vec<LeftOut>,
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
    /// How the recipe or a person reads it. The notes about its tables have this format in their names, because they
    /// are searched before anybody opens the file.
    asked: FileFormat,
    letters: Letters,
    /// True when nobody said how to read the file, and its letters can mean something else.
    is_doubtful: bool,
    /// True when it is one of the files of a folder, where the same sheet can have another name in each one.
    in_folder: bool,
    /// The visible sheets that are not empty, when somebody asked for them.
    filled: Option<Vec<String>>,
    limits: Limits,
}

/// Compares the way to read a file with its letters.
fn letters_of(source: &Source) -> Result<Letters, RunError> {
    let evidence = source.letters().filter(|letters| letters.has_special);
    let (Some(evidence), Content::Text(read)) = (evidence, source.content()) else {
        return Ok(Letters {
            found: None,
            fit: true,
            damaged: false,
        });
    };
    let is_same = evidence.encoding == read.encoding;
    let damaged = is_same && read.encoding == Encoding::Utf8 && !evidence.is_sure;
    Ok(Letters {
        found: Some(evidence.encoding),
        fit: !damaged && (is_same || source.reads_the_same(evidence.encoding)?),
        damaged,
    })
}

/// How a file is read.
fn format_of(source: &Source) -> FileFormat {
    match source.content() {
        Content::Text(read) => FileFormat::Text { read: *read },
        Content::Book(_) => FileFormat::Book {},
        Content::Database(_) | Content::Server(_) => FileFormat::Database {},
        Content::Json(json) => FileFormat::Json {
            read: json.format(),
        },
    }
}

/// True when a file of the recipe is still of the same kind. JSON can have other lists each time.
fn is_same_kind(found: &FileFormat, asked: &FileFormat) -> bool {
    found == asked
        || matches!(
            (found, asked),
            (FileFormat::Json { .. }, FileFormat::Json { .. })
        )
}

/// True when the bytes cannot be in the encoding that the recipe reads. Many bytes are valid in each old encoding, so
/// only Unicode can be sure.
const fn is_proven(letters: Evidence, read: Encoding) -> bool {
    const fn is_wide(encoding: Encoding) -> bool {
        matches!(encoding, Encoding::Utf16Le | Encoding::Utf16Be)
    }
    let is_unicode = matches!(letters.encoding, Encoding::Utf8) || is_wide(letters.encoding);
    letters.is_sure && is_unicode && (letters.has_special || is_wide(read))
}

impl Opened {
    /// Opens a file. `format` says how to read a text file, or which lists a JSON file has. What the letters show is
    /// known in any case.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or a person stopped it.
    pub fn new(
        path: &Path,
        format: Option<&FileFormat>,
        limits: Limits,
        watch: Arc<Watch>,
    ) -> Result<Self, RunError> {
        let is_guess = format.is_none();
        let source = Source::open_watched(path, format, &limits, watch)?;
        let is_doubtful = is_guess && source.letters().is_some_and(|letters| !letters.is_sure);
        Self::of(source, is_doubtful, limits)
    }

    /// Opens the tables of a server. The rows are the ones of the last copy, unless the run needs new ones.
    ///
    /// # Errors
    ///
    /// When there is no copy and the server does not give one, or a person stopped it.
    pub fn of_server(run: &Run, server: &Server, limits: Limits) -> Result<Self, RunError> {
        Self::of(copies::open(run, server, limits)?, false, limits)
    }

    fn of(source: Source, is_doubtful: bool, limits: Limits) -> Result<Self, RunError> {
        let format = format_of(&source);
        Ok(Self {
            hash: source.hash()?,
            letters: letters_of(&source)?,
            is_doubtful,
            source,
            asked: format.clone(),
            format,
            in_folder: false,
            filled: None,
            limits,
        })
    }

    /// Opens a file as a recipe reads it. When another program wrote the file this time, its bytes can prove that they
    /// are Unicode. Then they are read so, because in another encoding the letters would be wrong.
    ///
    /// # Errors
    ///
    /// As [`Opened::new`], and when the file is of another kind than the recipe reads.
    pub(crate) fn of_recipe(
        path: &Path,
        asked: FileFormat,
        limits: Limits,
        watch: Arc<Watch>,
    ) -> Result<Self, RunError> {
        let mut source = Source::open_watched(path, Some(&asked), &limits, watch)?;
        if !is_same_kind(&format_of(&source), &asked) {
            return Err(ReadError::Unsupported.into());
        }
        if let (FileFormat::Text { read }, Some(letters)) = (&asked, source.letters())
            && is_proven(letters, read.encoding)
        {
            source.read_as(TextFormat {
                encoding: letters.encoding,
                ..*read
            });
        }
        let opened = Self::of(source, false, limits)?;
        Ok(Self { asked, ..opened })
    }

    /// Looks for a table in the other sheets too, when the file has no sheet with the name of the recipe.
    pub(crate) const fn in_folder(mut self) -> Self {
        self.in_folder = true;
        self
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

    /// What its letters show.
    #[must_use]
    pub const fn letters(&self) -> Letters {
        self.letters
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
            let stored = self.store(work, &sheet.name, &found, &[])?;
            tables.extend(stored.tables);
            sheets.push(SheetInfo {
                name: self.sheet_name(&sheet.name),
                hidden: sheet.hidden,
                outside: stored.outside,
                guessed: found.iter().map(Sketch::of).collect(),
            });
        }
        if tables.is_empty() {
            return Err(ReadError::NoTable.into());
        }
        let tables = FileTables {
            hash: self.hash.clone(),
            format: self.format.clone(),
            letters: self.letters,
            sheets,
            tables,
            left_out: self.source.left_out().to_vec(),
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
        self.store(work, sheet, &found, &[])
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

    /// Finds tables of the recipe, and copies them. Each area has the table that it was among equal ones the last time.
    /// The areas of one sheet are found together, so that two of them never take the same table.
    ///
    /// A text file without any of them can have another separator than the recipe reads.
    ///
    /// # Errors
    ///
    /// As [`Opened::tables`].
    pub fn areas(
        &mut self,
        work: &Work,
        wanted: &[(&Area, Option<Twin>)],
    ) -> Result<Vec<Placed>, RunError> {
        let all = self.placed(work, wanted)?;
        if all.iter().all(|placed| matches!(placed, Placed::Missing))
            && let Some(other) = self.other_separator(work, wanted)?
        {
            return Ok(other);
        }
        Ok(all)
    }

    /// Finds the tables with the separator that the rows show. It gives them only when nothing about them is strange,
    /// because with a wrong separator the values go to other columns.
    fn other_separator(
        &mut self,
        work: &Work,
        wanted: &[(&Area, Option<Twin>)],
    ) -> Result<Option<Vec<Placed>>, RunError> {
        let FileFormat::Text { read } = self.format else {
            return Ok(None);
        };
        let separator = self.source.separator()?;
        if separator.is_none() || separator == read.separator {
            return Ok(None);
        }
        let (format, asked) = (self.format.clone(), self.asked.clone());
        self.source.read_as(TextFormat { separator, ..read });
        self.format = format_of(&self.source);
        self.asked = self.format.clone();
        let all = self.placed(work, wanted)?;
        let is_right = self.is_complete(&all)?;
        self.asked = asked;
        if !is_right {
            self.source.read_as(read);
            self.format = format;
            return Ok(None);
        }
        for ((area, _), placed) in wanted.iter().zip(&all) {
            if let Placed::Found(found) = placed {
                note_area(work, &self.hash, &self.asked, area, found)?;
            }
        }
        Ok(Some(all))
    }

    /// True when each table has all its columns, and no row has more values than the header. In a file with commas, a
    /// price such as `1,50` without quotes makes a longer row.
    fn is_complete(&mut self, all: &[Placed]) -> Result<bool, RunError> {
        let mut tables = Vec::with_capacity(all.len());
        for placed in all {
            let Placed::Found(found) = placed else {
                return Ok(false);
            };
            if found.places.iter().any(Option::is_none) {
                return Ok(false);
            }
            tables.push((found.loaded.header, found.loaded.rows, 0));
        }
        let mut is_right = true;
        self.source.read_rows("", &self.limits, |row| {
            for (header, (first, last), width) in &mut tables {
                if is_header(*header, row.number) {
                    *width = row.cells.len().max(*width);
                } else if (*first..=*last).contains(&row.number) {
                    is_right &= row.cells.len() <= *width;
                }
            }
            if is_right {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        })?;
        Ok(is_right)
    }

    fn placed(
        &mut self,
        work: &Work,
        wanted: &[(&Area, Option<Twin>)],
    ) -> Result<Vec<Placed>, RunError> {
        let mut all = Vec::with_capacity(wanted.len());
        for (area, _) in wanted {
            let known = known(work, &self.hash, &self.asked, area)?;
            all.push(known.map(|found| Placed::Found(Box::new(found))));
        }
        let mut sheets: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (at, (area, _)) in wanted.iter().enumerate() {
            let sheet = area.sheet.as_deref().unwrap_or_default();
            sheets.entry(sheet).or_default().push(at);
        }
        for (sheet, places) in sheets {
            if places.iter().all(|&at| all[at].is_some()) {
                continue;
            }
            let known = self.source.sheets();
            if known.iter().any(|known| known.name == sheet) {
                self.search(work, sheet, wanted, &places, &mut all)?;
            } else if self.in_folder {
                let is_other = |name: &str| {
                    let mut areas = wanted.iter();
                    areas.any(|(area, _)| area.sheet.as_deref() == Some(name))
                };
                let left = known.into_iter();
                let left = left.filter(|known| !known.hidden && !is_other(&known.name));
                let left: Vec<String> = left.map(|known| known.name).collect();
                self.search_others(work, &left, wanted, &places, &mut all)?;
            }
        }
        let all: Vec<Placed> = all
            .into_iter()
            .map(|placed| placed.unwrap_or(Placed::Missing))
            .collect();
        Ok(without_doubles(all))
    }

    /// Finds the areas of a sheet that has another name in this file. When several sheets can be it, only a person can
    /// say which one.
    fn search_others(
        &mut self,
        work: &Work,
        sheets: &[String],
        wanted: &[(&Area, Option<Twin>)],
        places: &[usize],
        all: &mut [Option<Placed>],
    ) -> Result<(), RunError> {
        let areas: Vec<(&Area, Option<Twin>)> = places.iter().map(|&at| wanted[at]).collect();
        let mut having = Vec::new();
        for sheet in sheets {
            let found = area::find(&mut self.source, sheet, &areas, &self.limits)?;
            let mut found = found.found.iter();
            if found.any(|search| !matches!(search, Search::Missing)) {
                having.push(sheet);
            }
        }
        match having[..] {
            [] => {}
            [sheet] => self.search(work, sheet, wanted, places, all)?,
            _ => {
                for &at in places {
                    all[at].get_or_insert(Placed::Unclear);
                }
            }
        }
        Ok(())
    }

    /// Finds the areas of one sheet that are not known yet, and writes a note for each one.
    fn search(
        &mut self,
        work: &Work,
        sheet: &str,
        wanted: &[(&Area, Option<Twin>)],
        places: &[usize],
        all: &mut [Option<Placed>],
    ) -> Result<(), RunError> {
        let areas: Vec<(&Area, Option<Twin>)> = places.iter().map(|&at| wanted[at]).collect();
        let found = area::find(&mut self.source, sheet, &areas, &self.limits)?;
        let mut new = Vec::new();
        let mut tables = Vec::new();
        for (&at, search) in places.iter().zip(found.found) {
            match search {
                Search::Found(one) => {
                    let Found {
                        table,
                        places,
                        twin,
                    } = *one;
                    tables.push(table);
                    new.push((at, places, twin));
                }
                Search::Unclear if all[at].is_none() => all[at] = Some(Placed::Unclear),
                Search::Missing | Search::Unclear => {}
            }
        }
        if new.is_empty() {
            return Ok(());
        }
        let stored = self.store(work, sheet, &tables, &found.others)?;
        let sheets = self.filled()?;
        for ((at, places, twin), loaded) in new.into_iter().zip(stored.tables) {
            if all[at].is_some() {
                continue;
            }
            let one = FoundArea {
                loaded,
                places,
                letters: self.letters,
                outside: stored.outside.rows,
                tables: found.guessed.len(),
                sheets: sheets.clone(),
                twin,
            };
            let note = area_note(&self.hash, &self.asked, wanted[at].0)?;
            write_note(work, &note, &one)?;
            all[at] = Some(Placed::Found(Box::new(one)));
        }
        Ok(())
    }

    /// The visible sheets that are not empty. A text file has none.
    fn filled(&mut self) -> Result<Vec<String>, RunError> {
        match self.format {
            FileFormat::Text { .. } => return Ok(Vec::new()),
            FileFormat::Book {} => {}
            // The reader only gives tables with rows. A row without any value is still a row.
            FileFormat::Database {} => {
                let sheets = self.source.sheets().into_iter();
                return Ok(sheets.map(|sheet| sheet.name).collect());
            }
            FileFormat::Json { .. } => {
                let Content::Json(json) = self.source.content() else {
                    return Ok(Vec::new());
                };
                return Ok(json.filled());
            }
        }
        if let Some(filled) = &self.filled {
            return Ok(filled.clone());
        }
        let mut filled = Vec::new();
        for sheet in self.source.sheets() {
            if sheet.hidden {
                continue;
            }
            let mut has_value = false;
            let read = self.source.read_rows(&sheet.name, &self.limits, |row| {
                has_value = !row.is_blank();
                if has_value {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            });
            match read {
                Ok(()) => {}
                Err(error @ (ReadError::Stopped | ReadError::Changed)) => return Err(error.into()),
                // A damaged sheet that no table reads does not stop a run, but it is there.
                Err(_) => has_value = true,
            }
            if has_value {
                filled.push(sheet.name);
            }
        }
        self.filled = Some(filled.clone());
        Ok(filled)
    }

    /// The name of something that the content of the file and `more` decide.
    fn name(&self, prefix: &str, more: &impl Serialize) -> Result<String, RunError> {
        name(prefix, &self.hash, &self.format, more)
    }

    fn sheet_name(&self, sheet: &str) -> Option<String> {
        match self.format {
            FileFormat::Text { .. } => None,
            FileFormat::Book {} | FileFormat::Database {} => Some(sheet.to_owned()),
            // The first list of a file has no name.
            FileFormat::Json { .. } => (!sheet.is_empty()).then(|| sheet.to_owned()),
        }
    }

    /// Copies tables of one sheet with one pass. Tables that are there are not written again. The rows of `others` are
    /// in a table that nobody wants, so they are not outside of all tables.
    fn store(
        &mut self,
        work: &Work,
        sheet: &str,
        found: &[Table],
        others: &[Table],
    ) -> Result<SheetTables, RunError> {
        let mut loaded = Vec::with_capacity(found.len());
        for table in found {
            loaded.push(self.describe(sheet, table)?);
        }
        let sources: Vec<&str> = loaded.iter().map(|table| table.source.as_str()).collect();
        let ignored: Vec<_> = others
            .iter()
            .map(|table| (table.header, table.rows))
            .collect();
        let note = self.name("o", &(sheet, sources, ignored))?;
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
                    Ok(written) => taken |= written || is_header(loaded.header, row.number),
                    Err(error) => {
                        failed = Some(error);
                        return ControlFlow::Break(());
                    }
                }
            }
            taken = taken
                || others.iter().any(|table| {
                    is_header(table.header, row.number) || table.kind(&row) != RowKind::Outside
                });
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
        let with_stored = match self.format {
            FileFormat::Text { .. } => false,
            FileFormat::Book {} | FileFormat::Database {} | FileFormat::Json { .. } => true,
        };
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
        if self.is_doubtful {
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
            links: LoadedLinks::of(self.source.links(sheet), &columns),
            columns,
            places,
            with_stored,
            kinds: Vec::new(),
            numbers: vec![ShownNumbers::default(); table.columns.len()],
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
    let headers = area.columns.iter();
    let headers: Vec<Vec<&str>> = headers.map(|one| one.headers().collect()).collect();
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

/// Remembers which table of a draft a table of the recipe was made from. The file is then not searched again, and a
/// table that a person chose is found also when another one has the same headers.
pub(crate) fn remember(
    work: &Work,
    draft: &Draft,
    area: &Area,
    loaded: &Loaded,
) -> Result<FoundArea, RunError> {
    let found = found_in(draft, area, loaded)?;
    note_area(work, &draft.hash, &draft.format, area, &found)?;
    Ok(found)
}

/// Remembers a table of the recipe for a content, so that the next time nobody has to look for it.
pub(crate) fn note_area(
    work: &Work,
    hash: &str,
    format: &FileFormat,
    area: &Area,
    found: &FoundArea,
) -> Result<(), RunError> {
    write_note(work, &area_note(hash, format, area)?, found)
}

/// Describes a table of a draft as the table of the recipe that comes from it.
pub(crate) fn found_in(draft: &Draft, area: &Area, loaded: &Loaded) -> Result<FoundArea, RunError> {
    let mut sheets = draft.sheets.iter();
    let sheet = sheets.find(|sheet| sheet.name == loaded.sheet);
    let sheet = sheet.ok_or(RunError::Unknown)?;
    let (row, place) = loaded.start();
    Ok(FoundArea {
        loaded: loaded.clone(),
        places: draft.places(loaded).into_iter().map(Some).collect(),
        letters: draft.letters,
        outside: sheet.outside.rows,
        tables: sheet.guessed.len(),
        sheets: draft
            .sheets
            .iter()
            .filter(|sheet| sheet.is_filled())
            .filter_map(|sheet| sheet.name.clone())
            .collect(),
        twin: area::twin(area, &sheet.guessed, row, place),
    })
}

/// A table of the recipe in a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundArea {
    /// The table.
    pub loaded: Loaded,
    /// For each column of the recipe, its place in the columns of the table.
    pub places: Vec<Option<usize>>,
    /// What the letters of the file show.
    pub letters: Letters,
    /// Rows of the sheet that are in no table.
    pub outside: u64,
    /// Tables of the sheet, also the ones that nobody wants.
    pub tables: usize,
    /// The visible sheets of the file that are not empty. A text file has none.
    pub sheets: Vec<String>,
    /// Which of the tables with the same columns it is.
    pub twin: Option<Twin>,
}

/// Where a table of the recipe is in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placed {
    /// Here.
    Found(Box<FoundArea>),
    /// The file does not have it.
    Missing,
    /// Several tables can be it, and only a person can say which one.
    Unclear,
}

impl Placed {
    pub(crate) fn found(self) -> Option<FoundArea> {
        match self {
            Self::Found(found) => Some(*found),
            Self::Missing | Self::Unclear => None,
        }
    }
}

/// Two tables of the recipe never read the same table of a file, because its rows would then be there two times.
fn without_doubles(mut all: Vec<Placed>) -> Vec<Placed> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for placed in &all {
        if let Placed::Found(found) = placed {
            *seen.entry(found.loaded.source.clone()).or_default() += 1;
        }
    }
    for placed in &mut all {
        let is_double = matches!(placed, Placed::Found(found) if seen.get(&found.loaded.source).is_some_and(|times| *times > 1));
        if is_double {
            *placed = Placed::Unclear;
        }
    }
    all
}

impl FoundArea {
    /// What the private part of the project remembers of it, to notice that the next file is different.
    #[must_use]
    pub fn remembered(&self, hash: &str) -> private::Shape {
        private::Shape {
            headers: self.loaded.columns.clone(),
            rows: self.data_rows(),
            hash: hash.to_owned(),
            letters: self.letters.found,
            outside: Some(self.outside),
            tables: Some(self.tables),
            sheets: (!self.sheets.is_empty()).then(|| self.sheets.clone()),
            twin: self.twin,
            doubts: Some(self.loaded.doubts.clone()),
            shares: BTreeMap::new(),
            unsaved: false,
        }
    }

    /// The rows of data.
    pub(crate) fn data_rows(&self) -> u64 {
        let kinds = self.loaded.kinds.iter();
        let data = kinds.filter(|count| count.kind == RowKind::Data);
        data.map(|count| count.rows).sum()
    }
}

/// True when the row is in the header of the table.
fn is_header(header: Option<(u64, u64)>, row: u64) -> bool {
    header.is_some_and(|(first, last)| (first..=last).contains(&row))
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
    if kind == RowKind::Data {
        for (place, shown) in loaded.places.iter().zip(&mut loaded.numbers) {
            let cell = row.cells.get(*place).unwrap_or(&empty);
            if cell.stored == Stored::Number {
                shown.add(ShownNumbers {
                    all: 1,
                    with_decimals: u64::from(cell.decimals > 0),
                    scale: cell.decimals,
                });
            }
        }
    }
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

/// A number that changes when the same file gives other notes, for example after a fix of a guess. Notes of another
/// version are not found, so they are written again.
const NOTES: u8 = 10;

fn note_name(name: &str) -> String {
    format!("{NOTES} {name}")
}

/// Reads a note of this version.
pub(crate) fn read_note<T: for<'a> Deserialize<'a>>(
    work: &Work,
    name: &str,
) -> Result<Option<T>, RunError> {
    let note = work.note(&note_name(name))?;
    Ok(note.and_then(|note| serde_json::from_str(&note).ok()))
}

pub(crate) fn write_note(work: &Work, name: &str, note: &impl Serialize) -> Result<(), RunError> {
    let note = serde_json::to_string(note).map_err(|_| RunError::Unknown)?;
    Ok(work.write_note(&note_name(name), &note)?)
}
