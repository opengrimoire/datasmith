//! What is at the destination, and the step that replaces it.

use super::rows::Open;
use super::runtime;
use crate::OutputError;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteArguments, SqliteConnectOptions};
use sqlx::{ConnectOptions, Connection};
use std::ffi::OsString;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// The number that says that DataSmith made a database. It is `DtSm` in letters.
pub(super) const MAKER: i32 = 0x4474_536D;

/// Bytes at the start of a database, with a counter that every change raises.
const HEADER: usize = 100;
const MAGIC: &[u8] = b"SQLite format 3\0";

/// How the names of unfinished files start and end.
pub(crate) const PREFIX: &str = ".datasmith-";
pub(crate) const ENDING: &str = ".unfinished";

/// Links that lead to other links, before the place counts as one that is not there.
const MOST_LINKS: usize = 40;
/// How long a program that works with the database can take to finish.
const PATIENCE: Duration = Duration::from_secs(2);

/// The start of a database, its size and the time of its last change. It is another one after any change, so it says if
/// somebody touched the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Mark(String);

impl Mark {
    /// The mark of files that are not a database. It is a hash of what they have.
    pub(crate) const fn of_files(hash: String) -> Self {
        Self(hash)
    }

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

    /// The number that a run gave to the database. A change by another program does not change it.
    #[must_use]
    pub fn number(&self) -> Option<u32> {
        u32::from_str_radix(self.0.get(120..128)?, 16).ok()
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

/// The real place of a file, without links. A link can also show where a file will be.
///
/// # Errors
///
/// When its folder is not there.
pub fn resolve(place: &Path) -> Result<PathBuf, OutputError> {
    let mut place = std::path::absolute(place)?;
    for _ in 0..MOST_LINKS {
        if let Ok(real) = fs::canonicalize(&place) {
            return Ok(real);
        }
        let folder = place.parent().ok_or(OutputError::NoFolder)?;
        if let Ok(target) = fs::read_link(&place) {
            place = folder.join(target);
            continue;
        }
        let name = place.file_name().ok_or(OutputError::NoFolder)?;
        return Ok(fs::canonicalize(folder)?.join(name));
    }
    Err(OutputError::NoFolder)
}

fn beside(place: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(place);
    name.push(ending);
    PathBuf::from(name)
}

/// How to work with a database that other programs use too: its own settings stay, and its views and triggers cannot
/// call what a program would not let them.
pub(super) fn shared(place: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(place)
        .create_if_missing(false)
        .foreign_keys(false)
        .pragma("trusted_schema", "OFF")
        .busy_timeout(PATIENCE)
        .statement_cache_capacity(4)
        .disable_statement_logging()
}

/// What a database says about itself. A program that keeps it open does not hide it, unlike the [`Mark`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sign {
    /// True when DataSmith wrote the database, for any project.
    pub is_ours: bool,
    /// The number that the last run gave to it.
    pub number: u32,
}

/// Asks a database for its [`Sign`]. `None` when there is no database.
///
/// # Errors
///
/// When the place has something else, or another program works with the database.
pub fn sign(place: &Path) -> Result<Option<Sign>, OutputError> {
    match fs::metadata(place) {
        Ok(about) if about.is_file() && about.len() == 0 => return Ok(None),
        Ok(about) if about.is_file() => {}
        Ok(_) => return Err(OutputError::NotADatabase),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let mut open = Open::new(&shared(place))?;
    let sql = "SELECT application_id & 0xffffffff, user_version & 0xffffffff FROM pragma_application_id, pragma_user_version";
    let [maker, number] = open.numbers(sql.to_owned(), SqliteArguments::default())?;
    Ok(Some(Sign {
        is_ours: u64::try_from(MAKER) == Ok(maker),
        number: u32::try_from(number).map_err(|_| OutputError::Write)?,
    }))
}

/// Lets SQLite complete what a crash of another program left in the files beside a database, and says if somebody works
/// with it. Without this, the files of a crash would look like a program that never ends.
fn settle(place: &Path) -> Result<(), OutputError> {
    let mut start = [0; MAGIC.len()];
    let is_database = File::open(place).and_then(|mut file| file.read_exact(&mut start));
    if is_database.is_err() || start != MAGIC {
        return Ok(());
    }
    let result = runtime()?.block_on(async {
        let mut connection = shared(place).connect().await?;
        for sql in ["BEGIN EXCLUSIVE", "ROLLBACK"] {
            sqlx::query(sql).execute(&mut connection).await?;
        }
        connection.close().await
    });
    match result.map_err(OutputError::from) {
        // A database that only can be read has nothing to complete if there are no other files.
        Err(error) if error == OutputError::InUse || is_waiting(place) => Err(error),
        _ => Ok(()),
    }
}

/// True when changes wait in the files beside a database. A journal whose first byte is zero is not in use: SQLite never
/// reads it back.
fn is_waiting(place: &Path) -> bool {
    let mut start = [0; 1];
    let journal = File::open(beside(place, "-journal"));
    let is_read = journal.and_then(|mut file| file.read_exact(&mut start));
    (is_read.is_ok() && start != [0]) || beside(place, "-wal").exists()
}

/// Looks at the place of a database. What a crash of another program left there is completed first.
///
/// A connection that waits and does nothing is only visible in some cases. On Windows it stops the replacement later.
///
/// # Errors
///
/// When the folder is not there, when the place has something else, or when another program works with the database.
pub fn look(place: &Path) -> Result<Found, OutputError> {
    settle(place)?;
    // Changes that wait in these files belong to the old database, and SQLite would put them into the new one.
    if is_waiting(place) {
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

/// A new name for an unfinished file beside the destination, on the same disk. The file is not there yet, so its name
/// can be written down before a crash can leave it.
///
/// # Errors
///
/// When the place has no folder, or the system gives no random numbers.
pub fn unfinished(place: &Path) -> Result<PathBuf, OutputError> {
    let folder = place.parent().ok_or(OutputError::NoFolder)?;
    let number = getrandom::u64().map_err(|_| OutputError::Write)?;
    Ok(folder.join(format!("{PREFIX}{number:016x}{ENDING}")))
}

/// Creates the empty unfinished file.
pub(crate) fn create(path: &Path, place: &Path) -> Result<(), OutputError> {
    File::options().write(true).create_new(true).open(path)?;
    // The new database is for the same people as the old one.
    if let Ok(old) = fs::metadata(place) {
        fs::set_permissions(path, old.permissions())?;
    }
    Ok(())
}

/// Removes an unfinished file, or an unfinished folder with its files, that a crash left. Another file is never touched.
///
/// # Errors
///
/// When the system does not allow it.
pub fn remove_temporary(path: &Path) -> Result<(), OutputError> {
    let name = path.file_name().and_then(|name| name.to_str());
    if !name.is_some_and(|name| name.starts_with(PREFIX) && name.ends_with(ENDING)) {
        return Ok(());
    }
    let is_folder = fs::symlink_metadata(path).is_ok_and(|about| about.is_dir());
    let result = if is_folder {
        remove_folder(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Removes a folder that only has files. A folder with folders stays, because no run makes one.
fn remove_folder(path: &Path) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::remove_file(entry.path())?;
        }
    }
    fs::remove_dir(path)
}

/// Writes a complete file to the disk, and not only to the memory of the system.
pub(crate) fn sync(path: &Path) -> io::Result<()> {
    File::options().write(true).open(path)?.sync_all()
}

/// Makes the new name of a file durable. Windows does it with the file.
pub(crate) fn sync_folder(place: &Path) {
    if cfg!(unix)
        && let Some(folder) = place.parent()
    {
        // The new database is there for every program. An error now would say the opposite, and the only thing in doubt
        // is a failure of the electricity in the next seconds, which leaves the complete old one.
        let _ = File::open(folder).and_then(|folder| folder.sync_all());
    }
}
