//! A file that a person gives to the app. Its content decides what it is, and not its name.

use crate::cell::Row;
use crate::error::ReadError;
use crate::limits::Limits;
use crate::ods::Ods;
use crate::sheet::{Book, Merge, Sheet, check_archive};
use crate::text::{self, TextFormat};
use std::fs::File;
use std::io::{BufReader, Read};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

/// Bytes of the file that decide the separator.
const SAMPLE_BYTES: usize = 512 * 1024;

/// An open file.
pub struct Source {
    path: PathBuf,
    content: Content,
}

/// What a file has.
pub enum Content {
    /// Text with separators.
    Text(TextFormat),
    /// A spreadsheet.
    Book(Book),
}

impl Source {
    /// Opens a file, and finds what it is.
    pub fn open(path: &Path, limits: &Limits) -> Result<Self, ReadError> {
        let mut file = File::open(path).map_err(|_| ReadError::Unreadable)?;
        let information = file.metadata().map_err(|_| ReadError::Unreadable)?;
        if !information.is_file() {
            return Err(ReadError::Unsupported);
        }
        if information.len() > limits.file_bytes {
            return Err(ReadError::TooLarge);
        }
        let mut start = Vec::new();
        file.by_ref()
            .take(512)
            .read_to_end(&mut start)
            .map_err(|_| ReadError::Unreadable)?;
        let content = match Signature::of(&start) {
            Signature::Archive => {
                let names = check_archive(path, limits)?;
                let has = |name: &str| names.iter().any(|other| other.eq_ignore_ascii_case(name));
                if has("xl/workbook.xml") {
                    Content::Book(Book::xlsx(path)?)
                } else if has("content.xml") {
                    Content::Book(Book::Ods(Ods::open(path)?))
                } else {
                    return Err(ReadError::Unsupported);
                }
            }
            Signature::OldOffice => Content::Book(Book::xls(path)?),
            Signature::Web => return Err(ReadError::Broken),
            Signature::Other => return Err(ReadError::Unsupported),
            Signature::Text => Content::Text(guess_format(path)?),
        };
        Ok(Self {
            path: path.to_owned(),
            content,
        })
    }

    /// Opens a text file with a format that the person chose.
    #[must_use]
    pub fn text(path: &Path, format: TextFormat) -> Self {
        Self {
            path: path.to_owned(),
            content: Content::Text(format),
        }
    }

    /// What the file has.
    #[must_use]
    pub const fn content(&self) -> &Content {
        &self.content
    }

    /// The sheets. A text file has one without a name.
    #[must_use]
    pub fn sheets(&self) -> Vec<Sheet> {
        match &self.content {
            Content::Text(_) => vec![Sheet {
                name: String::new(),
                hidden: false,
            }],
            Content::Book(book) => book.sheets(),
        }
    }

    /// The merged cells of a sheet.
    pub fn merges(&mut self, sheet: &str) -> Result<Vec<Merge>, ReadError> {
        match &mut self.content {
            Content::Text(_) => Ok(Vec::new()),
            Content::Book(book) => book.merges(sheet),
        }
    }

    /// Reads the rows of a sheet. Spreadsheets leave out rows without a value, and text files give them.
    pub fn read_rows(
        &mut self,
        sheet: &str,
        limits: &Limits,
        sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        match &mut self.content {
            Content::Text(format) => {
                let file = File::open(&self.path).map_err(|_| ReadError::Unreadable)?;
                text::read_rows(file, *format, limits, sink)
            }
            Content::Book(book) => book.read_rows(sheet, limits, sink),
        }
    }
}

fn guess_format(path: &Path) -> Result<TextFormat, ReadError> {
    let open = || {
        File::open(path)
            .map(BufReader::new)
            .map_err(|_| ReadError::Unreadable)
    };
    let encoding = text::find_encoding(open()?)?;
    let (sample, complete) = text::sample(open()?, encoding, SAMPLE_BYTES)?;
    if sample.trim().is_empty() {
        return Err(ReadError::NoTable);
    }
    // Excel writes the separator in the first line of some files.
    let told = sample
        .strip_prefix("sep=")
        .and_then(|rest| rest.chars().next())
        .filter(char::is_ascii);
    Ok(TextFormat {
        encoding,
        separator: told.or_else(|| text::find_separator(&sample, complete)),
    })
}

/// What the first bytes of a file say.
enum Signature {
    Archive,
    OldOffice,
    Web,
    Other,
    Text,
}

impl Signature {
    fn of(start: &[u8]) -> Self {
        if start.starts_with(b"PK\x03\x04") || start.starts_with(b"PK\x05\x06") {
            return Self::Archive;
        }
        if start.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
            return Self::OldOffice;
        }
        let others: [&[u8]; 7] = [
            b"PAR1",
            b"SQLite format 3",
            b"%PDF",
            b"\x1f\x8b",
            b"\x89PNG",
            b"\xff\xd8\xff",
            b"{\\rtf",
        ];
        if others.iter().any(|&mark| start.starts_with(mark)) {
            return Self::Other;
        }
        let text = String::from_utf8_lossy(start).to_lowercase();
        let text = text.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
        if ["<!doctype", "<html", "<table", "<?xml", "<meta", "<head"]
            .iter()
            .any(|mark| text.starts_with(mark))
        {
            return Self::Web;
        }
        if text.starts_with('{') || text.starts_with("[{") {
            return Self::Other;
        }
        Self::Text
    }
}
