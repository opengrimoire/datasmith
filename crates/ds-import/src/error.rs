//! Why a file cannot be read.

use serde::{Deserialize, Serialize};

/// Why a file cannot be read. The messages never have a value or a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReadError {
    /// The system does not let us open or read the file.
    #[error("the file cannot be opened")]
    Unreadable,
    /// The file is not there.
    #[error("the file is not there")]
    Gone,
    /// Another program has the file closed for others.
    #[error("another program uses the file")]
    Locked,
    /// The file changed while it was read.
    #[error("the file changed while it was read")]
    Changed,
    /// The person stopped it.
    #[error("the reading was stopped")]
    Stopped,
    /// The file has no table.
    #[error("the file has no table")]
    NoTable,
    /// The content is damaged, or it is not what the name says.
    #[error("the file is damaged, or its content is not what its name says")]
    Broken,
    /// The file is over a limit.
    #[error("the file is larger than the limit")]
    TooLarge,
    /// The folder has more files than the limit.
    #[error("the folder has more files than the limit")]
    TooMany,
    /// The file needs a password.
    #[error("the file needs a password")]
    Password,
    /// The app does not know this kind of file.
    #[error("this kind of file is not supported")]
    Unsupported,
}

impl From<&std::io::Error> for ReadError {
    fn from(error: &std::io::Error) -> Self {
        // Windows has two codes for a file that another program does not share.
        const NOT_SHARED: [i32; 2] = [32, 33];
        let locked = cfg!(windows)
            && error
                .raw_os_error()
                .is_some_and(|code| NOT_SHARED.contains(&code));
        if locked {
            Self::Locked
        } else if error.kind() == std::io::ErrorKind::NotFound {
            Self::Gone
        } else {
            Self::Unreadable
        }
    }
}
