//! The tables of a server as they were at one moment, in one file of the working data.
//!
//! A server is read one time from start to end, so that every later pass sees the same rows and needs no connection.
//! Its values come as texts, with the type of each column. The file is only for this program: another version reads the
//! server again.

use crate::cell::{Cell, Row, Stored};
use crate::database::{LeftOut, Links, Sum, code_text};
use crate::error::ReadError;
use crate::layout::Table;
use crate::limits::Limits;
use crate::sheet::{Sheet, number_text};
use crate::watch::Watch;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The first bytes of the file. The number changes with the form of the file and with what is read from a server.
const SIGNATURE: &[u8; 16] = b"tables of server";
const VERSION: u8 = 1;
/// The most bytes of the description at the end.
const LONGEST_ABOUT: u64 = 256 * 1024 * 1024;

/// A column of a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopiedColumn {
    /// Its name.
    pub name: String,
    /// What its values are.
    pub kind: Stored,
    /// The decimals that all its numbers have.
    pub decimals: u8,
}

/// A table with the place of its rows.
#[derive(Debug, Serialize, Deserialize)]
struct Copied {
    name: String,
    columns: Vec<CopiedColumn>,
    links: Links,
    rows: u64,
    start: u64,
}

/// What the file has. It is at the end, because only then all of it is known.
#[derive(Debug, Default, Serialize, Deserialize)]
struct About {
    version: u8,
    tables: Vec<Copied>,
    left_out: Vec<LeftOut>,
    hash: String,
}

/// Why a copy could not be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CopyError {
    /// The disk is full, or the system does not let us write.
    #[error("the working data cannot be written")]
    Storage,
    /// The server has more than the limit.
    #[error("the tables are larger than the limit")]
    TooLarge,
    /// A person stopped it.
    #[error("the reading was stopped")]
    Stopped,
}

impl From<std::io::Error> for CopyError {
    fn from(_: std::io::Error) -> Self {
        Self::Storage
    }
}

/// Writes a copy. Before [`Self::finish`] nobody sees it.
pub struct CopyWriter {
    /// It is there until the file has its name.
    output: Option<BufWriter<File>>,
    place: PathBuf,
    about: About,
    sum: Sum,
    all: Sha256,
    at: u64,
    row: Vec<u8>,
    limits: Limits,
    watch: Arc<Watch>,
}

impl CopyWriter {
    /// Starts a copy that takes the place of an older one.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn new(place: &Path, limits: Limits, watch: Arc<Watch>) -> Result<Self, CopyError> {
        let file = File::create(unfinished(place))?;
        let mut writer = Self {
            output: Some(BufWriter::with_capacity(256 * 1024, file)),
            place: place.to_owned(),
            about: About {
                version: VERSION,
                ..About::default()
            },
            sum: Sum::default(),
            all: Sha256::new(),
            at: 0,
            row: Vec::new(),
            limits,
            watch,
        };
        writer.write(SIGNATURE)?;
        writer.watch.begin(0);
        Ok(writer)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), CopyError> {
        self.at += bytes.len() as u64;
        if self.at > self.limits.file_bytes {
            return Err(CopyError::TooLarge);
        }
        let output = self.output.as_mut().ok_or(CopyError::Storage)?;
        Ok(output.write_all(bytes)?)
    }

    /// Starts a table. All rows until the next one belong to it.
    ///
    /// # Errors
    ///
    /// When there are too many tables or columns.
    pub fn table(
        &mut self,
        name: String,
        columns: Vec<CopiedColumn>,
        links: Links,
    ) -> Result<(), CopyError> {
        self.end();
        if self.about.tables.len() >= self.limits.tables || columns.len() > self.limits.columns {
            return Err(CopyError::TooLarge);
        }
        let mut add = |bytes: &[u8]| {
            self.all.update((bytes.len() as u64).to_le_bytes());
            self.all.update(bytes);
        };
        add(name.as_bytes());
        for column in &columns {
            add(column.name.as_bytes());
            add(&[column.kind.number(), column.decimals]);
        }
        self.about.tables.push(Copied {
            name,
            columns,
            links,
            rows: 0,
            start: self.at,
        });
        Ok(())
    }

    /// Ends the present table.
    fn end(&mut self) {
        let Some(table) = self.about.tables.last_mut() else {
            return;
        };
        let sum = std::mem::take(&mut self.sum);
        table.rows = sum.rows;
        self.all.update(sum.rows.to_le_bytes());
        for part in sum.parts {
            self.all.update(part.to_le_bytes());
        }
    }

    /// Adds a row to the present table.
    ///
    /// # Errors
    ///
    /// When it is over a limit, the disk is full, or a person stopped it.
    pub fn row<'a>(
        &mut self,
        cells: impl IntoIterator<Item = Option<&'a str>>,
    ) -> Result<(), CopyError> {
        if self.watch.is_stopped() {
            return Err(CopyError::Stopped);
        }
        self.watch.row();
        let mut row = std::mem::take(&mut self.row);
        row.clear();
        for cell in cells {
            // Zero is a cell without a value, so a text has one more than its bytes.
            let bytes = cell.map_or(0, |text| text.len() + 1);
            if bytes > self.limits.cell_bytes + 1 {
                return Err(CopyError::TooLarge);
            }
            let bytes = u32::try_from(bytes).map_err(|_| CopyError::TooLarge)?;
            row.extend(bytes.to_le_bytes());
            row.extend(cell.unwrap_or_default().as_bytes());
        }
        self.sum.add(Sha256::digest(&row).as_ref());
        if self.sum.rows > self.limits.rows {
            return Err(CopyError::TooLarge);
        }
        self.write(&row)?;
        self.row = row;
        Ok(())
    }

    /// Says what of the server is not in the copy.
    pub fn leave_out(&mut self, part: LeftOut) {
        self.about.left_out.push(part);
    }

    /// Writes the end, and gives the file its name.
    ///
    /// # Errors
    ///
    /// When the disk is full, or the system does not let us write.
    pub fn finish(mut self) -> Result<(), CopyError> {
        self.end();
        self.about.hash = code_text(&self.all.finalize_reset());
        let start = self.at;
        let about = serde_json::to_vec(&self.about).map_err(|_| CopyError::Storage)?;
        self.write(&about)?;
        self.write(&start.to_le_bytes())?;
        let output = self.output.as_mut().ok_or(CopyError::Storage)?;
        output.flush()?;
        // Windows gives no new name to an open file.
        self.output = None;
        let temporary = unfinished(&self.place);
        fs::rename(&temporary, &self.place).map_err(|error| {
            let _ = fs::remove_file(&temporary);
            error.into()
        })
    }
}

/// Takes away a copy that somebody stopped.
impl Drop for CopyWriter {
    fn drop(&mut self) {
        if self.output.take().is_some() {
            // The next copy takes its place in any case.
            let _ = fs::remove_file(unfinished(&self.place));
        }
    }
}

fn unfinished(place: &Path) -> PathBuf {
    let mut name = place.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// An open copy.
pub struct Copy {
    file: File,
    about: About,
}

impl Copy {
    /// Opens a copy.
    ///
    /// # Errors
    ///
    /// When it is not there, is not complete or comes from another version, and [`ReadError::NoTable`] when it is empty.
    pub(crate) fn open(path: &Path) -> Result<Self, ReadError> {
        let file = File::open(path).map_err(|error| ReadError::from(&error))?;
        let about = Self::about(&file).ok_or(ReadError::Broken)?;
        if about.tables.is_empty() {
            return Err(ReadError::NoTable);
        }
        Ok(Self { file, about })
    }

    fn about(mut file: &File) -> Option<About> {
        let mut signature = [0; SIGNATURE.len()];
        file.read_exact(&mut signature).ok()?;
        let end = file.seek(SeekFrom::End(-8)).ok()?;
        let mut start = [0; 8];
        file.read_exact(&mut start).ok()?;
        let start = u64::from_le_bytes(start);
        let bytes = end.checked_sub(start)?;
        if &signature != SIGNATURE || bytes > LONGEST_ABOUT {
            return None;
        }
        file.seek(SeekFrom::Start(start)).ok()?;
        let about: About = serde_json::from_reader(BufReader::new(file.take(bytes))).ok()?;
        (about.version == VERSION).then_some(about)
    }

    /// The tables, in the order of the server.
    pub(crate) fn sheets(&self) -> Vec<Sheet> {
        let tables = self.about.tables.iter();
        let sheets = tables.map(|table| Sheet {
            name: table.name.clone(),
            hidden: false,
        });
        sheets.collect()
    }

    /// What nobody reads.
    pub(crate) fn left_out(&self) -> &[LeftOut] {
        &self.about.left_out
    }

    /// The hash of all rows and names. It does not depend on the order of the rows.
    pub(crate) fn hash(&self) -> &str {
        &self.about.hash
    }

    fn table(&self, name: &str) -> Option<&Copied> {
        self.about.tables.iter().find(|table| table.name == name)
    }

    /// A table as the server says that it is. Its first row has the names.
    pub(crate) fn declared(&self, name: &str) -> Option<Table> {
        let table = self.table(name)?;
        let names = table.columns.iter().map(|column| column.name.clone());
        let names: Vec<String> = names.collect();
        Some(Table::declared(&names, table.rows))
    }

    /// What the server says about the key and the references of a table.
    pub(crate) fn links(&self, name: &str) -> Option<&Links> {
        self.table(name).map(|table| &table.links)
    }

    /// Gives the names of a table as its first row, and then its rows in the order of the copy.
    pub(crate) fn read_rows(
        &self,
        name: &str,
        limits: &Limits,
        mut sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        let table = self.table(name).ok_or(ReadError::NoTable)?;
        let row = |number, cells| Row {
            number,
            cells,
            ..Row::default()
        };
        let names = table.columns.iter().map(|column| Cell::text(&column.name));
        if sink(row(1, names.collect())).is_break() {
            return Ok(());
        }
        let mut file = &self.file;
        let moved = file.seek(SeekFrom::Start(table.start));
        moved.map_err(|error| ReadError::from(&error))?;
        let mut input = BufReader::with_capacity(256 * 1024, file);
        for number in 0..table.rows {
            let cells = table.columns.iter().map(|column| {
                let text = value(&mut input, limits.cell_bytes)?;
                Ok(text.map_or_else(Cell::default, |text| cell(text, column)))
            });
            let cells = cells.collect::<Result<Vec<Cell>, ReadError>>()?;
            if sink(row(number + 2, cells)).is_break() {
                return Ok(());
            }
        }
        Ok(())
    }
}

/// Reads the next value.
fn value(input: &mut impl Read, longest: usize) -> Result<Option<String>, ReadError> {
    let broken = |_| ReadError::Broken;
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes).map_err(broken)?;
    let bytes = usize::try_from(u32::from_le_bytes(bytes)).map_err(|_| ReadError::TooLarge)?;
    let Some(bytes) = bytes.checked_sub(1) else {
        return Ok(None);
    };
    if bytes > longest {
        return Err(ReadError::Broken);
    }
    let mut text = vec![0; bytes];
    input.read_exact(&mut text).map_err(broken)?;
    let text = String::from_utf8(text).map_err(|_| ReadError::Broken)?;
    Ok(Some(text))
}

/// A value with the type of its column. A server has values that no other system has, such as `infinity` in a column of
/// days and `NaN` in one of numbers. They stay texts, so that a person sees them.
fn cell(text: String, column: &CopiedColumn) -> Cell {
    match column.kind {
        Stored::Number if is_plain(&text) => {
            Cell::new(text, Stored::Number).showing(column.decimals)
        }
        Stored::Number => match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Cell::new(number_text(number), Stored::Number),
            _ => Cell::text(text),
        },
        Stored::Date if has_form(&text, "0000-00-00") => Cell::new(text, Stored::Date),
        Stored::DateTime if text.get(..19).is_some_and(is_moment) && !text.ends_with("BC") => {
            Cell::new(text.replacen(' ', "T", 1), Stored::DateTime)
        }
        kind @ (Stored::Time | Stored::Boolean) => Cell::new(text, kind),
        Stored::Date | Stored::DateTime | Stored::Text | Stored::Error => Cell::text(text),
    }
}

fn is_moment(text: &str) -> bool {
    has_form(text, "0000-00-00 00:00:00")
}

/// True when a text has digits at the places of the zeros, and the same signs at the others.
fn has_form(text: &str, form: &str) -> bool {
    text.len() == form.len()
        && text
            .bytes()
            .zip(form.bytes())
            .all(|(byte, sign)| match sign {
                b'0' => byte.is_ascii_digit(),
                sign => byte == sign,
            })
}

/// True when a number has only digits, with a point or without it.
fn is_plain(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    match digits.split_once('.') {
        Some((whole, end)) => is_digits(whole) && is_digits(end),
        None => is_digits(digits),
    }
}

#[cfg(test)]
mod tests;
