//! A file that a person gives to the app. Its content decides what it is, and not its name.

use crate::cell::Row;
use crate::copy::Copy;
use crate::database::{self, Database, LeftOut, Links};
use crate::error::ReadError;
use crate::json::{self, Json};
use crate::layout::Table;
use crate::limits::Limits;
use crate::ods::Ods;
use crate::sheet::{Book, Merge, Sheet, check_archive};
use crate::text::{self, Encoding, Evidence, TextFormat};
use crate::watch::{Watch, Watched};
use ds_recipe::recipe::FileFormat;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufReader, Read};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Bytes of the file that decide the separator.
const SAMPLE_BYTES: usize = 512 * 1024;

/// An open file.
pub struct Source {
    path: PathBuf,
    content: Content,
    stamp: Stamp,
    watch: Arc<Watch>,
    letters: Option<Evidence>,
}

/// What a file has.
pub enum Content {
    /// Text with separators.
    Text(TextFormat),
    /// A spreadsheet.
    Book(Book),
    /// A database in one file.
    Database(Box<Database>),
    /// Lists and objects in a text.
    Json(Box<Json>),
    /// The copy of the tables of a server.
    Server(Box<Copy>),
}

/// The size and the time of a file. When one is different, another program wrote the file.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    bytes: u64,
    changed: Option<SystemTime>,
}

impl Stamp {
    fn of(path: &Path) -> Result<Self, ReadError> {
        let information = std::fs::metadata(path).map_err(|error| ReadError::from(&error))?;
        if !information.is_file() {
            return Err(ReadError::Unsupported);
        }
        Ok(Self {
            bytes: information.len(),
            changed: information.modified().ok(),
        })
    }
}

impl Source {
    /// Opens a file, and finds what it is.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, is over a limit, or is not a table.
    pub fn open(path: &Path, limits: &Limits) -> Result<Self, ReadError> {
        Self::open_watched(path, None, limits, Arc::default())
    }

    /// Opens a file that a person can stop. `format` says how to read a text file, or what tables a JSON file has.
    /// The app looks at the letters of a text in any case, because the next file of a person can come from another
    /// program.
    ///
    /// # Errors
    ///
    /// As [`Source::open`], and [`ReadError::Stopped`].
    pub fn open_watched(
        path: &Path,
        format: Option<&FileFormat>,
        limits: &Limits,
        watch: Arc<Watch>,
    ) -> Result<Self, ReadError> {
        let stamp = Stamp::of(path)?;
        if stamp.bytes > limits.file_bytes {
            return Err(ReadError::TooLarge);
        }
        watch.begin(stamp.bytes);
        let content = find_content(path, format, limits, &watch);
        if watch.is_stopped() {
            return Err(ReadError::Stopped);
        }
        let (content, letters) = content?;
        Ok(Self {
            path: path.to_owned(),
            content,
            stamp,
            watch,
            letters,
        })
    }

    /// Opens the copy of the tables of a server. The content of a file never decides that it is one, because only our
    /// own program makes them.
    ///
    /// # Errors
    ///
    /// [`ReadError::Gone`] without a copy, [`ReadError::Broken`] when it is damaged or of another version, and
    /// [`ReadError::NoTable`] when no table of the server can be read.
    pub fn open_copy(path: &Path, watch: Arc<Watch>) -> Result<Self, ReadError> {
        let stamp = Stamp::of(path)?;
        Ok(Self {
            path: path.to_owned(),
            content: Content::Server(Box::new(Copy::open(path)?)),
            stamp,
            watch,
            letters: None,
        })
    }

    /// What the file has.
    #[must_use]
    pub const fn content(&self) -> &Content {
        &self.content
    }

    /// What the letters of a text file say about its encoding. A spreadsheet always says how to read it.
    #[must_use]
    pub const fn letters(&self) -> Option<Evidence> {
        self.letters
    }

    /// True when a text file has the same text in another encoding.
    ///
    /// # Errors
    ///
    /// As [`Source::read_rows`].
    pub fn reads_the_same(&self, other: Encoding) -> Result<bool, ReadError> {
        let Content::Text(format) = &self.content else {
            return Ok(true);
        };
        self.watch.begin(self.stamp.bytes);
        let same = text::reads_the_same(opener(&self.path, &self.watch), format.encoding, other);
        if self.watch.is_stopped() {
            return Err(ReadError::Stopped);
        }
        same
    }

    /// Reads a text file in another way from now on. It does nothing with a spreadsheet.
    pub fn read_as(&mut self, format: TextFormat) {
        if let Content::Text(read) = &mut self.content {
            *read = format;
        }
    }

    /// The separator that the rows of a text file show, whatever a person chose.
    ///
    /// # Errors
    ///
    /// As [`Source::open`].
    pub fn separator(&self) -> Result<Option<char>, ReadError> {
        let Content::Text(format) = &self.content else {
            return Ok(None);
        };
        self.watch.begin(self.stamp.bytes);
        match guess_format(&self.path, &self.watch, format.encoding) {
            Ok(format) => Ok(format.separator),
            // An empty file has no rows that show one.
            Err(ReadError::NoTable) => Ok(None),
            Err(error) => Err(error),
        }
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
            Content::Database(database) => database.sheets(),
            Content::Json(json) => json.sheets(),
            Content::Server(copy) => copy.sheets(),
        }
    }

    /// What a database or a JSON file has and nobody reads.
    #[must_use]
    pub fn left_out(&self) -> &[LeftOut] {
        match &self.content {
            Content::Text(_) | Content::Book(_) => &[],
            Content::Database(database) => database.left_out(),
            Content::Json(json) => json.left_out(),
            Content::Server(copy) => copy.left_out(),
        }
    }

    /// The table of a sheet when the file says itself what its columns and rows are, so that nobody has to guess.
    #[must_use]
    pub fn declared(&self, sheet: &str) -> Option<Table> {
        match &self.content {
            Content::Text(_) | Content::Book(_) => None,
            Content::Database(database) => database.declared(sheet),
            Content::Json(json) => json.declared(sheet),
            Content::Server(copy) => copy.declared(sheet),
        }
    }

    /// What a file says about the key of a table and about its references.
    #[must_use]
    pub fn links(&self, sheet: &str) -> Links {
        match &self.content {
            Content::Text(_) | Content::Book(_) => Links::default(),
            Content::Database(database) => database.links(sheet).cloned().unwrap_or_default(),
            Content::Json(json) => json.links(sheet).cloned().unwrap_or_default(),
            Content::Server(copy) => copy.links(sheet).cloned().unwrap_or_default(),
        }
    }

    /// The merged cells of a sheet.
    ///
    /// # Errors
    ///
    /// When the file is damaged.
    pub fn merges(&mut self, sheet: &str) -> Result<Vec<Merge>, ReadError> {
        match &mut self.content {
            Content::Text(_) | Content::Database(_) | Content::Json(_) | Content::Server(_) => {
                Ok(Vec::new())
            }
            Content::Book(book) => book.merges(sheet),
        }
    }

    /// Reads the rows of a sheet. Spreadsheets leave out rows without a value, and text files give them.
    ///
    /// # Errors
    ///
    /// When the file is damaged or over a limit, when it changed since it was opened, or when a person stopped it.
    pub fn read_rows(
        &mut self,
        sheet: &str,
        limits: &Limits,
        mut sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        let watch = Arc::clone(&self.watch);
        let sink = |row| {
            watch.row();
            if watch.is_stopped() {
                return ControlFlow::Break(());
            }
            sink(row)
        };
        let result = match &mut self.content {
            Content::Text(format) => {
                watch.begin(self.stamp.bytes);
                let file = File::open(&self.path).map_err(|error| ReadError::from(&error))?;
                let input = Watched::new(file, Arc::clone(&watch));
                text::read_rows(input, *format, limits, sink)
            }
            Content::Book(book) => {
                watch.begin(0);
                book.read_rows(sheet, limits, sink)
            }
            Content::Database(database) => {
                watch.begin(0);
                database.read_rows(sheet, limits, sink)
            }
            Content::Json(json) => {
                watch.begin(self.stamp.bytes);
                let file = File::open(&self.path).map_err(|error| ReadError::from(&error))?;
                let input = Watched::new(file, Arc::clone(&watch));
                json.read_rows(input, sheet, limits, sink)
            }
            Content::Server(copy) => {
                watch.begin(0);
                copy.read_rows(sheet, limits, sink)
            }
        };
        if self.watch.is_stopped() {
            return Err(ReadError::Stopped);
        }
        // A file that changed can look damaged, so the change is the better answer.
        self.check_unchanged()?;
        result
    }

    /// The SHA-256 of the file, in hexadecimal. In a database it comes from the names and the rows.
    ///
    /// # Errors
    ///
    /// As [`Source::read_rows`].
    pub fn hash(&self) -> Result<String, ReadError> {
        if let Content::Database(database) = &self.content {
            return Ok(database.hash().to_owned());
        }
        if let Content::Json(json) = &self.content {
            self.check_unchanged()?;
            return Ok(json.hash().to_owned());
        }
        if let Content::Server(copy) = &self.content {
            return Ok(copy.hash().to_owned());
        }
        let hash = hash_file(&self.path, self.stamp.bytes, &self.watch)?;
        self.check_unchanged()?;
        Ok(hash)
    }

    /// Several passes over a file are only right when they read the same content.
    fn check_unchanged(&self) -> Result<(), ReadError> {
        // Its transaction gives the same rows also when another program writes.
        if let Content::Database(database) = &self.content {
            return database.check();
        }
        // It stays open, so a newer copy in its place changes nothing here.
        if matches!(self.content, Content::Server(_)) {
            return Ok(());
        }
        if Stamp::of(&self.path)? == self.stamp {
            Ok(())
        } else {
            Err(ReadError::Changed)
        }
    }
}

/// The SHA-256 of the content of a file, in hexadecimal. The file can be of any kind except a database, whose last rows
/// can be in another file.
///
/// # Errors
///
/// When the file cannot be read, is over the limit or a database, changed at the same time, or a person stopped it.
pub fn hash_of(path: &Path, limits: &Limits, watch: &Arc<Watch>) -> Result<String, ReadError> {
    let stamp = Stamp::of(path)?;
    if stamp.bytes > limits.file_bytes {
        return Err(ReadError::TooLarge);
    }
    if start_of(path)?.starts_with(database::SIGNATURE) {
        return Err(ReadError::Unsupported);
    }
    let hash = hash_file(path, stamp.bytes, watch)?;
    if Stamp::of(path)? == stamp {
        Ok(hash)
    } else {
        Err(ReadError::Changed)
    }
}

fn hash_file(path: &Path, bytes: u64, watch: &Arc<Watch>) -> Result<String, ReadError> {
    watch.begin(bytes);
    let file = File::open(path).map_err(|error| ReadError::from(&error))?;
    let mut input = Watched::new(file, Arc::clone(watch));
    let mut hash = Sha256::new();
    let mut piece = vec![0; 256 * 1024];
    loop {
        match input.read(&mut piece) {
            Ok(0) => break,
            Ok(count) => hash.update(piece.get(..count).unwrap_or_default()),
            Err(_) if watch.is_stopped() => return Err(ReadError::Stopped),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(ReadError::from(&error)),
        }
    }
    let bytes = hash.finalize();
    Ok(bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a text cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    }))
}

/// The first bytes of a file.
fn start_of(path: &Path) -> Result<Vec<u8>, ReadError> {
    let mut start = Vec::new();
    File::open(path)
        .and_then(|file| file.take(512).read_to_end(&mut start))
        .map_err(|error| ReadError::from(&error))?;
    Ok(start)
}

fn find_content(
    path: &Path,
    format: Option<&FileFormat>,
    limits: &Limits,
    watch: &Arc<Watch>,
) -> Result<(Content, Option<Evidence>), ReadError> {
    match Signature::of(&start_of(path)?) {
        Signature::Archive => {
            let names = check_archive(path, limits)?;
            let has = |name: &str| names.iter().any(|other| other.eq_ignore_ascii_case(name));
            if has("xl/workbook.xml") {
                Ok((Content::Book(Book::xlsx(path)?), None))
            } else if has("content.xml") {
                Ok((Content::Book(Book::Ods(Ods::open(path, limits)?)), None))
            } else {
                Err(ReadError::Unsupported)
            }
        }
        Signature::OldOffice => Ok((Content::Book(Book::xls(path, limits)?), None)),
        Signature::Database => {
            let database = Database::open(path, limits, watch)?;
            Ok((Content::Database(Box::new(database)), None))
        }
        Signature::Web => Err(ReadError::Broken),
        Signature::Other => Err(ReadError::Unsupported),
        Signature::Text => {
            let letters = text::find_encoding(opener(path, watch))?;
            let (sample, _) = text::sample(opener(path, watch)()?, letters.encoding, SAMPLE_BYTES)?;
            if json::is_json(&sample) {
                let known = match format {
                    Some(FileFormat::Json { read }) => Some(read),
                    _ => None,
                };
                let bytes = Stamp::of(path)?.bytes;
                let open = || {
                    watch.begin(bytes);
                    opener(path, watch)()
                };
                let json = Json::open(open, letters.encoding, known, limits)?;
                return Ok((Content::Json(Box::new(json)), None));
            }
            let format = match format {
                Some(FileFormat::Text { read }) => *read,
                _ => guess_format(path, watch, letters.encoding)?,
            };
            Ok((Content::Text(format), Some(letters)))
        }
    }
}

/// Opens a file for one more pass over its bytes.
fn opener<'a>(
    path: &'a Path,
    watch: &'a Arc<Watch>,
) -> impl Fn() -> Result<BufReader<Watched<File>>, ReadError> + 'a {
    move || {
        File::open(path)
            .map(|file| BufReader::new(Watched::new(file, Arc::clone(watch))))
            .map_err(|error| ReadError::from(&error))
    }
}

fn guess_format(
    path: &Path,
    watch: &Arc<Watch>,
    encoding: Encoding,
) -> Result<TextFormat, ReadError> {
    let (sample, complete) = text::sample(opener(path, watch)()?, encoding, SAMPLE_BYTES)?;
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
    Database,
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
        if start.starts_with(database::SIGNATURE) {
            return Self::Database;
        }
        let others: [&[u8]; 6] = [
            b"PAR1",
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
        Self::Text
    }
}
