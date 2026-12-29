//! Failures of commands. The interface has a text for each code, in both languages.

use crate::asking::HelperProblem;
use crate::formula::FormulaFault;
use crate::view::ConnectionProblem;
use ds_engine::EngineError;
use ds_import::ReadError;
use ds_output::OutputError;
use ds_postgres::PostgresError;
use ds_project::project::ProjectError;
use ds_recipe::edit::NotThere;
use ds_recipe::ids::StepId;
use ds_run::RunError;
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
    /// The project changed after the interface looked at it. It has to look again.
    #[error("the project changed")]
    Stale,
    /// A project, a table or a step is not there any more.
    #[error("it is not there")]
    NotThere,
    /// The file is not a project, or it is damaged.
    #[error("the project is damaged")]
    Damaged,
    /// A newer version of the app made the project.
    #[error("a newer version made this project")]
    Newer,
    /// Another program changed the recipe.
    #[error("the recipe changed outside of the app")]
    ChangedOutside,
    /// The project is open in another window or program.
    #[error("the project is open in another place")]
    InUse,
    /// The disk is full.
    #[error("the disk is full")]
    DiskFull,
    /// The system does not allow to read or write the project.
    #[error("the project cannot be read or written")]
    Folder,
    /// The system kept the schedule of a project that must go.
    #[error("the schedule of the project could not be removed")]
    Schedule,
    /// The change does not fit with the other steps, for example because a later one needs the column.
    #[error("the change does not fit with the other steps")]
    DoesNotFit,
    /// Another column has this name already.
    #[error("another column has this name")]
    NameTaken,
    /// A person has to say which rows are the header.
    #[error("the table needs an answer about its header")]
    NeedsHeader,
    /// Several tables of a file can be the one of the project.
    #[error("several tables of the file can be the one of the project")]
    UnclearTable,
    /// The values of a step are not on this computer.
    #[error("a step needs its values")]
    NeedsValues,
    /// A value of a step is not of the type of its column.
    #[error("a value of a step does not fit the type of its column")]
    BadValue,
    /// A source file has a problem.
    #[error("a file cannot be used")]
    File {
        /// Which one.
        why: FileProblem,
    },
    /// A formula has a mistake.
    #[error("the formula has a mistake")]
    Formula {
        /// Where the wrong part starts, as the interface counts the letters.
        from: u64,
        /// Where it ends.
        to: u64,
        /// What is wrong.
        why: FormulaFault,
    },
    /// The database cannot be saved.
    #[error("the database cannot be saved")]
    Destination {
        /// Why.
        why: DestinationProblem,
    },
    /// A server cannot be used.
    #[error("the server cannot be used")]
    Connection {
        /// Why.
        why: ConnectionProblem,
    },
    /// A language model gave no answer.
    #[error("the model gave no answer")]
    Helper {
        /// Why.
        why: HelperProblem,
    },
    /// The work with a server did not end.
    #[error("the work with the server did not end")]
    Server {
        /// Why.
        why: ServerProblem,
    },
    /// More cells than another program can take.
    #[error("there are too many cells")]
    TooMany,
    /// The result of a step would have too many rows, or a sum with too many digits.
    #[error("the result of a step would be too large")]
    ResultTooLarge,
    /// Several rows have a value for the same new cell of a step, and nobody said what the cell says about them.
    #[error("{rows} rows have a value for the same cell")]
    Several {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// How many.
        rows: u64,
    },
    /// A step made the value or its row from others, and only those can be repaired.
    #[error("a step made the value from others")]
    MadeByStep,
    /// The project would be larger than what the app can read again.
    #[error("the project is too large")]
    TooLarge,
    /// The working data cannot be read.
    #[error("the working data cannot be read")]
    Storage,
    /// The table where a step looks has rows with the same key, so nobody can say which one is right.
    #[error("the other table of a step has {rows} rows with a repeated key")]
    NotUnique {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// Rows with the key of another one.
        rows: u64,
    },
    /// The computer does not have enough memory or disk space.
    #[error("there is not enough memory or disk space")]
    Resources,
    /// A person stopped the work.
    #[error("the work was stopped")]
    Stopped,
    /// Something that should not happen.
    #[error("the program made a mistake")]
    Internal,
}

/// What is wrong with a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum FileProblem {
    /// The system does not allow to read it.
    Unreadable,
    /// It is not there.
    Gone,
    /// Another program has it open.
    Locked,
    /// It changed while it was read.
    Changed,
    /// It has no table.
    NoTable,
    /// It is damaged.
    Broken,
    /// It is larger than the app allows.
    TooLarge,
    /// The folder has more files than the app allows.
    TooMany,
    /// It has a password.
    Password,
    /// The app cannot read this kind of file.
    Unsupported,
}

/// Why a database cannot be saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DestinationProblem {
    /// Its folder is not there.
    NoFolder,
    /// The place has something that is not a database.
    NotADatabase,
    /// The place has something else than the files that go there.
    Occupied,
    /// Another program uses it.
    InUse,
    /// Another program changed it during the work.
    Changed,
    /// The system does not allow to write there.
    Denied,
    /// It is a source file of the project.
    IsSource,
    /// It cannot be written for another reason.
    Write,
}

/// What went wrong with a server after the connection. Without `Unsure`, its tables are as they were.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ServerProblem {
    /// The connection ended.
    Lost,
    /// The connection ended in the last moment, so nobody knows if the tables were saved.
    Unsure,
    /// Another program holds the tables.
    InUse,
    /// The tables changed during the work.
    Changed,
    /// The user has no right for a part of the work.
    Denied,
    /// The server has no space.
    Full,
    /// A row has more than a server can keep in one.
    TooLarge,
    /// The server gave another reason.
    Other,
}

impl From<OutputError> for Problem {
    fn from(error: OutputError) -> Self {
        let why = match error {
            OutputError::Full => return Self::DiskFull,
            OutputError::Value => return Self::Internal,
            OutputError::NoFolder => DestinationProblem::NoFolder,
            OutputError::NotADatabase => DestinationProblem::NotADatabase,
            OutputError::Occupied => DestinationProblem::Occupied,
            OutputError::InUse => DestinationProblem::InUse,
            OutputError::Changed => DestinationProblem::Changed,
            OutputError::Denied => DestinationProblem::Denied,
            OutputError::Write => DestinationProblem::Write,
        };
        Self::Destination { why }
    }
}

impl From<PostgresError> for Problem {
    fn from(error: PostgresError) -> Self {
        let why = match error {
            PostgresError::Refused(why) => return Self::Connection { why: why.into() },
            PostgresError::Stopped => return Self::Stopped,
            PostgresError::Lost => ServerProblem::Lost,
            PostgresError::InUse => ServerProblem::InUse,
            PostgresError::Denied => ServerProblem::Denied,
            PostgresError::Full => ServerProblem::Full,
            PostgresError::TooLarge => ServerProblem::TooLarge,
            PostgresError::Changed | PostgresError::Needed => ServerProblem::Changed,
            PostgresError::Other(_) => ServerProblem::Other,
            PostgresError::Value | PostgresError::Zero(_) => return Self::Internal,
        };
        Self::Server { why }
    }
}

impl From<ReadError> for Problem {
    fn from(error: ReadError) -> Self {
        let why = match error {
            ReadError::Stopped => return Self::Stopped,
            ReadError::Unreadable => FileProblem::Unreadable,
            ReadError::Gone => FileProblem::Gone,
            ReadError::Locked => FileProblem::Locked,
            ReadError::Changed => FileProblem::Changed,
            ReadError::NoTable => FileProblem::NoTable,
            ReadError::Broken => FileProblem::Broken,
            ReadError::TooLarge => FileProblem::TooLarge,
            ReadError::TooMany => FileProblem::TooMany,
            ReadError::Password => FileProblem::Password,
            ReadError::Unsupported => FileProblem::Unsupported,
        };
        Self::File { why }
    }
}

impl From<EngineError> for Problem {
    fn from(error: EngineError) -> Self {
        match error {
            EngineError::Resources => Self::Resources,
            EngineError::Storage => Self::Storage,
            EngineError::Interrupted => Self::Stopped,
            EngineError::Value | EngineError::Query => Self::Internal,
        }
    }
}

impl From<RunError> for Problem {
    fn from(error: RunError) -> Self {
        match error {
            RunError::Read(error) => error.into(),
            RunError::Engine(error) => error.into(),
            RunError::NeedsValues(_) => Self::NeedsValues,
            RunError::Value(_) => Self::BadValue,
            RunError::NotUnique(step, rows) => Self::NotUnique { step, rows },
            RunError::Several(step, rows) => Self::Several { step, rows },
            RunError::TooLarge(_) => Self::ResultTooLarge,
            RunError::NeedsHeader => Self::NeedsHeader,
            RunError::Unclear => Self::UnclearTable,
            RunError::Output(error) => error.into(),
            RunError::Server(error) => error.into(),
            RunError::Unsure => Self::Server {
                why: ServerProblem::Unsure,
            },
            RunError::IsSource => Self::Destination {
                why: DestinationProblem::IsSource,
            },
            RunError::Record => Self::Folder,
            // The table with the values from above is made with the count, and a question before that is too early.
            RunError::Waits => Self::Stale,
            RunError::Unknown | RunError::Broken | RunError::Random => Self::Internal,
        }
    }
}

impl From<ds_engine::rows::Problem> for Problem {
    fn from(problem: ds_engine::rows::Problem) -> Self {
        RunError::from(problem).into()
    }
}

impl From<ProjectError> for Problem {
    fn from(error: ProjectError) -> Self {
        match error {
            ProjectError::NotFound => Self::NotThere,
            ProjectError::Damaged => Self::Damaged,
            ProjectError::Newer => Self::Newer,
            ProjectError::Faults(_) => Self::DoesNotFit,
            ProjectError::ChangedOutside => Self::ChangedOutside,
            ProjectError::InUse => Self::InUse,
            ProjectError::TooLarge => Self::TooLarge,
            ProjectError::Full => Self::DiskFull,
            ProjectError::Storage => Self::Folder,
        }
    }
}

impl From<NotThere> for Problem {
    fn from(_: NotThere) -> Self {
        Self::NotThere
    }
}
