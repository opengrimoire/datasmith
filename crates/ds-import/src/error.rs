//! Why a file cannot be read.

use serde::{Deserialize, Serialize};

/// Why a file cannot be read. The messages never have a value or a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadError {
    /// The system does not let us open or read the file.
    #[error("the file cannot be opened")]
    Unreadable,
    /// The file has no table.
    #[error("the file has no table")]
    NoTable,
    /// The content is damaged, or it is not what the name says.
    #[error("the file is damaged, or its content is not what its name says")]
    Broken,
    /// The file is over a limit.
    #[error("the file is larger than the limit")]
    TooLarge,
    /// The file needs a password.
    #[error("the file needs a password")]
    Password,
    /// The app does not know this kind of file.
    #[error("this kind of file is not supported")]
    Unsupported,
}
