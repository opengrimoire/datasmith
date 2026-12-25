//! What is at the destination, and the step that replaces it.

use crate::OutputError;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The number that says that DataSmith made a database. It is `DtSm` in letters.
pub(super) const MAKER: i32 = 0x4474_536D;

/// Bytes at the start of a database, with a counter that every change raises.
const HEADER: usize = 100;
const MAGIC: &[u8] = b"SQLite format 3\0";

/// How the names of unfinished files start and end.
const PREFIX: &str = ".datasmith-";
const ENDING: &str = ".unfinished";

/// The start of a database, its size and the time of its last change. It is another one after any change, so it says if
/// somebody touched the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Mark(String);

impl Mark {
    fn new(header: &[u8; HEADER], file: &Metadata) -> Self {
        let start: String = header.iter().map(|byte| format!("{byte:02x}")).collect();
        let changed = file.modified().ok();
        let since = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        // Some disks keep the time in steps of two seconds.
        let time = since.map_or(0, |since| since.as_secs() / 2);
        Self(format!("{start}-{:x}-{time:x}", file.len()))
    }

    /// The mark as a text, for a record.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// True when DataSmith wrote the database, for any project.
    #[must_use]
    pub fn is_ours(&self) -> bool {
        self.0.get(136..144) == Some(format!("{MAKER:08x}").as_str())
    }
}

/// What is at a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Nothing, or a file without content.
    Nothing,
    /// A database.
    Database(Mark),
}

/// The real place of a file, without links.
///
/// # Errors
///
/// When its folder is not there.
pub fn resolve(place: &Path) -> Result<PathBuf, OutputError> {
    if let Ok(real) = fs::canonicalize(place) {
        return Ok(real);
    }
    let name = place.file_name().ok_or(OutputError::NoFolder)?;
    let absolute = std::path::absolute(place)?;
    let folder = absolute.parent().ok_or(OutputError::NoFolder)?;
    Ok(fs::canonicalize(folder)?.join(name))
}

fn beside(place: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(place);
    name.push(ending);
    PathBuf::from(name)
}

/// Looks at the place of a database without changing anything.
///
/// # Errors
///
/// When the folder is not there, when the place has something else, or when another program works with the database.
pub fn look(place: &Path) -> Result<Found, OutputError> {
    // Changes that wait in these files belong to the old database, and SQLite would put them into the new one.
    let journal = fs::metadata(beside(place, "-journal")).is_ok_and(|file| file.len() > 0);
    if journal || beside(place, "-wal").exists() {
        return Err(OutputError::InUse);
    }
    let mut start = Vec::with_capacity(HEADER);
    let about = match File::open(place) {
        Ok(file) => {
            let about = file.metadata()?;
            if !about.is_file() {
                return Err(OutputError::NotADatabase);
            }
            file.take(HEADER as u64).read_to_end(&mut start)?;
            about
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let folder = place.parent().ok_or(OutputError::NoFolder)?;
            return if folder.is_dir() {
                Ok(Found::Nothing)
            } else {
                Err(OutputError::NoFolder)
            };
        }
        Err(_) if place.is_dir() => return Err(OutputError::NotADatabase),
        Err(error) => return Err(error.into()),
    };
    if start.is_empty() {
        return Ok(Found::Nothing);
    }
    match <&[u8; HEADER]>::try_from(start.as_slice()) {
        Ok(header) if header.starts_with(MAGIC) => Ok(Found::Database(Mark::new(header, &about))),
        _ => Err(OutputError::NotADatabase),
    }
}

/// Creates an empty file beside the destination, on the same disk.
pub(super) fn temporary(place: &Path) -> Result<PathBuf, OutputError> {
    let folder = place.parent().ok_or(OutputError::NoFolder)?;
    let number = getrandom::u64().map_err(|_| OutputError::Write)?;
    let path = folder.join(format!("{PREFIX}{number:016x}{ENDING}"));
    File::options().write(true).create_new(true).open(&path)?;
    // The new database is for the same people as the old one.
    if let Ok(old) = fs::metadata(place) {
        fs::set_permissions(&path, old.permissions())?;
    }
    Ok(path)
}

/// Removes an unfinished file that a crash left. Another file is never touched.
///
/// # Errors
///
/// When the system does not allow it.
pub fn remove_temporary(path: &Path) -> Result<(), OutputError> {
    let name = path.file_name().and_then(|name| name.to_str());
    if !name.is_some_and(|name| name.starts_with(PREFIX) && name.ends_with(ENDING)) {
        return Ok(());
    }
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Writes a complete file to the disk, and not only to the memory of the system.
pub(super) fn sync(path: &Path) -> io::Result<()> {
    File::options().write(true).open(path)?.sync_all()
}

/// Makes the new name of a file durable. Windows does it with the file.
pub(super) fn sync_folder(place: &Path) {
    if cfg!(unix)
        && let Some(folder) = place.parent()
    {
        // The new database is there for every program. An error now would say the opposite, and the only thing in doubt
        // is a failure of the electricity in the next seconds, which leaves the complete old one.
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
}
