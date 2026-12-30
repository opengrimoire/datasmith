//! Writes finished tables into a database or into files that other programs use.
//!
//! The destination gets everything or nothing. It has names that need no quotes, a type and a check for each column,
//! and a key for each table.

pub mod compared;
pub mod dictionary;
pub mod files;
pub mod names;
pub mod report;
pub mod served;
pub mod sqlite;
pub mod table;

use std::io;

/// Why a destination cannot be written. It never has a name, a path or a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OutputError {
    /// The folder of the destination is not there.
    #[error("the folder of the destination is not there")]
    NoFolder,
    /// The place has something that is not a database.
    #[error("the place has something that is not a database")]
    NotADatabase,
    /// The place has something else than the files that go there.
    #[error("the place has something else")]
    Occupied,
    /// Another program uses the database, or stopped in the middle of its work.
    #[error("another program uses the database")]
    InUse,
    /// Somebody changed the database while the new one was written.
    #[error("the database changed during the work")]
    Changed,
    /// The system does not allow to write there.
    #[error("the system does not allow to write there")]
    Denied,
    /// The disk has no space.
    #[error("the disk is full")]
    Full,
    /// A value does not fit the table that was created for it.
    #[error("a value does not fit its table")]
    Value,
    /// The new database is not complete, or it cannot be written for another reason.
    #[error("the database cannot be written")]
    Write,
}

impl From<io::Error> for OutputError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Self::NoFolder,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Self::Denied,
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Full,
            io::ErrorKind::ResourceBusy | io::ErrorKind::ExecutableFileBusy => Self::InUse,
            _ => Self::Write,
        }
    }
}
