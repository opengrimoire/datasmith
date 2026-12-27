//! Failures of a run. They never have a value.

use ds_engine::EngineError;
use ds_engine::rows::Problem;
use ds_import::ReadError;
use ds_output::OutputError;
use ds_postgres::PostgresError;
use ds_recipe::ids::StepId;

/// Why a file or a table cannot be prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// The file.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// The engine.
    #[error(transparent)]
    Engine(#[from] EngineError),
    /// The values of a step are not on this computer.
    #[error("a step needs its values")]
    NeedsValues(StepId),
    /// A limit or a list of a step has a value that is not of the type of the column.
    #[error("a value of a step does not fit the type of its column")]
    Value(StepId),
    /// The table where a step looks has these rows with the same key as another one.
    #[error("the other table of a step has {1} rows with a repeated key")]
    NotUnique(StepId, u64),
    /// A step has rows with a value for the same new cell as another one, and no rule for them.
    #[error("{1} rows have a value for the same cell")]
    Several(StepId, u64),
    /// A step would make more rows than the app can work with.
    #[error("a step would make too many rows")]
    TooLarge(StepId),
    /// Nobody said yet which rows are the header, so values could enter the recipe as names of columns.
    #[error("a table needs an answer about its header")]
    NeedsHeader,
    /// The recipe names something that the files or the working data do not have.
    #[error("the recipe and the files do not match")]
    Unknown,
    /// Several tables of a file can be the one of the project.
    #[error("several tables of the file can be the one of the project")]
    Unclear,
    /// The program made a mistake.
    #[error("the program made a mistake")]
    Broken,
    /// The destination.
    #[error(transparent)]
    Output(#[from] OutputError),
    /// The destination on a server.
    #[error(transparent)]
    Server(#[from] PostgresError),
    /// The connection ended while the server saved, so nobody knows yet if it did.
    #[error("the server did not say if it saved the tables")]
    Unsure,
    /// The destination is a file that the project reads.
    #[error("the destination is a file of the project")]
    IsSource,
    /// The record of the run cannot be written, so nothing was saved.
    #[error("the record of the run cannot be written")]
    Record,
    /// A cell needs a calculation that is not finished.
    #[error("a value was not calculated yet")]
    Waits,
    /// The computer cannot give a random number.
    #[error("the system cannot make a random number")]
    Random,
}

impl RunError {
    /// True when a person stopped the work, so nothing is wrong.
    #[must_use]
    pub const fn is_stopped(self) -> bool {
        matches!(
            self,
            Self::Read(ReadError::Stopped)
                | Self::Engine(EngineError::Interrupted)
                | Self::Server(PostgresError::Stopped)
        )
    }

    /// True when only one table cannot be calculated, and the others can.
    pub(crate) const fn is_of_table(&self) -> bool {
        matches!(
            self,
            Self::NeedsValues(_)
                | Self::Value(_)
                | Self::NotUnique(..)
                | Self::Several(..)
                | Self::TooLarge(_)
                | Self::Unknown
        )
    }
}

impl From<Problem> for RunError {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Engine(error) => Self::Engine(error),
            Problem::NeedsValues(step) => Self::NeedsValues(step),
            Problem::Value(step) => Self::Value(step),
            Problem::Waits => Self::Waits,
            Problem::NotUnique(step, rows) => Self::NotUnique(step, rows),
            Problem::Several(step, rows) => Self::Several(step, rows),
            Problem::TooLarge(step) => Self::TooLarge(step),
        }
    }
}
