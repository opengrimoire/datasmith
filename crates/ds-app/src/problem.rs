//! Failures of commands. The interface has a text for each code, in both languages.

use ds_engine::EngineError;
use serde::Serialize;

/// Why a command did not work. It never has values, names or paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, thiserror::Error)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case", tag = "code")]
pub enum Problem {
    /// The command or its input is not known. It is a mistake of the program.
    #[error("the request is not valid")]
    Request,
    /// Nothing is open, so there is nothing to show.
    #[error("nothing is open")]
    NothingOpen,
    /// The working data cannot be read.
    #[error("the working data cannot be read")]
    Storage,
    /// The computer does not have enough memory or disk space.
    #[error("there is not enough memory or disk space")]
    Resources,
    /// Something that should not happen.
    #[error("the program made a mistake")]
    Internal,
}

impl From<EngineError> for Problem {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Resources => Self::Resources,
            EngineError::Storage => Self::Storage,
            EngineError::Value | EngineError::Interrupted | EngineError::Query => Self::Internal,
        }
    }
}
