//! The place of the tables of a run: a file, or a schema of a server.

use crate::again::beside_others;
use crate::error::RunError;
use crate::inside::see;
use ds_engine::Work;
use ds_output::OutputError;
use ds_output::sqlite::{self, Found, look, sign};
use ds_output::table::Table;
use ds_postgres::{Home, Password, PostgresError, Purpose, Session, Stop, connect, never};
use ds_project::runs::Runs;
use ds_recipe::check::ColumnType;
use ds_recipe::place::{Place, Server};
use ds_recipe::recipe::Way;
use std::path::Path;
use std::sync::Arc;

/// All that a run needs to talk with a server. Each look at it is a connection of its own, so nothing waits there while
/// the run reads files.
pub(crate) struct Reach {
    server: Server,
    password: Password,
    home: Home,
    stop: Stop,
}

impl Reach {
    /// The tables of one owner on a server: a project or a protected copy. When the work stops, a statement there stops
    /// too.
    pub(crate) fn new(
        server: &Server,
        password: &Password,
        owner: String,
        work: Option<&Work>,
    ) -> Self {
        let stop: Stop = match work.map(Work::stopper) {
            Some(stopper) => Arc::new(move || stopper.is_stopped()),
            None => never(),
        };
        Self {
            server: server.clone(),
            password: password.clone(),
            home: Home {
                schema: server.schema.clone(),
                project: owner,
            },
            stop,
        }
    }

    /// True when these are the tables of a schema of another connection.
    pub(crate) fn is_at(&self, other: &Server) -> bool {
        let own = &self.server;
        own.host.eq_ignore_ascii_case(&other.host)
            && own.port == other.port
            && own.database == other.database
            && own.schema == other.schema
    }

    fn session(&self, stop: Stop) -> Result<Session, PostgresError> {
        connect(&self.server, &self.password, Purpose::Destination, stop)
    }

    /// Looks at the tables that are there.
    pub(crate) fn before(&self) -> Result<ds_postgres::Before, PostgresError> {
        ds_postgres::Before::new(self.session(self.stop.clone())?, self.home.clone())
    }

    /// Looks if the server has what a run wrote before the connection ended. Nobody can stop this, because a person
    /// needs the answer.
    pub(crate) fn was_saved(&self, number: u32) -> Result<bool, PostgresError> {
        ds_postgres::was_saved(self.session(never())?, &self.home, number)
    }
}

/// Where a run saves.
#[derive(Clone, Copy)]
pub(crate) enum Site<'a> {
    /// A file, or a folder of files.
    File(&'a Path),
    /// A schema of a server.
    Server(&'a Reach),
}

/// The tables that are at a place.
pub(crate) struct There {
    /// A text that changes with the tables. It is `None` when a program has the file open: nobody can say then if
    /// somebody changed it.
    pub(crate) mark: Option<String>,
    /// Whether a run of this program made them.
    pub(crate) is_ours: bool,
}

impl<'a> Site<'a> {
    /// Whether a record is about this place.
    pub(crate) fn is(self, place: &Place) -> bool {
        match self {
            Self::File(own) => place.file() == Some(own),
            Self::Server(reach) => place.server().is_some_and(|it| it.is_same(&reach.server)),
        }
    }

    /// The path, when it is not a server.
    pub(crate) const fn file(self) -> Option<&'a Path> {
        match self {
            Self::File(place) => Some(place),
            Self::Server(_) => None,
        }
    }

    /// What is there, or `None` when no table has to go away or to stay. The mark of a file is only unknown when the
    /// run keeps the rows of the database.
    pub(crate) fn there(self, way: Way) -> Result<Option<There>, RunError> {
        let place = match self {
            Self::File(place) => place,
            Self::Server(reach) => {
                let before = reach.before()?;
                let mark = before.mark().map(str::to_owned);
                before.leave();
                // Other tables of the schema are not a part of this place.
                let mark = mark.map(|mark| There {
                    mark: Some(mark),
                    is_ours: true,
                });
                return Ok(mark);
            }
        };
        let found = match way {
            Way::Replace => match look(place)? {
                Found::Nothing => None,
                Found::Database(mark) => Some(Some(mark)),
            },
            Way::Add | Way::Update => see(place)?,
        };
        Ok(found.map(|mark| There {
            is_ours: mark.as_ref().is_none_or(sqlite::Mark::is_ours),
            mark: mark.map(|mark| mark.as_str().to_owned()),
        }))
    }

    /// The number of the last run that wrote there. `None` when no run did.
    pub(crate) fn number(self) -> Result<Option<u32>, RunError> {
        match self {
            Self::File(place) => {
                let sign = sign(place)?.filter(|sign| sign.is_ours);
                Ok(sign.map(|sign| sign.number))
            }
            Self::Server(reach) => {
                let before = reach.before()?;
                let number = before.number();
                before.leave();
                Ok(number)
            }
        }
    }

    /// Opens the tables for reading.
    pub(crate) fn before(self) -> Result<Before, RunError> {
        Ok(match self {
            Self::File(place) => Before::File(sqlite::Before::new(place)?),
            Self::Server(reach) => Before::Server(Box::new(reach.before()?)),
        })
    }

    /// Reads the keys of all rows of a table. False when the table does not have these columns.
    pub(crate) fn keys(
        self,
        table: &str,
        columns: &[(&str, ColumnType)],
        see: impl FnMut(&[Option<&str>]) -> Result<(), RunError>,
    ) -> Result<bool, RunError> {
        match self {
            Self::File(place) => sqlite::keys::<RunError>(place, table, columns, see),
            Self::Server(reach) => {
                let mut before = reach.before()?;
                let is_there = before.keys::<RunError>(table, columns, see)?;
                before.leave();
                Ok(is_there)
            }
        }
    }

    /// Finds a table that is not there as the recipe wants it. The outer `None` says that all are.
    pub(crate) fn misfit(self, tables: &[Table]) -> Result<Option<Option<&Table>>, RunError> {
        let one = std::slice::from_ref;
        match self {
            Self::File(place) => {
                if sqlite::has_tables(place, tables)? {
                    return Ok(None);
                }
                for table in tables {
                    if !sqlite::has_tables(place, one(table))? {
                        return Ok(Some(Some(table)));
                    }
                }
                Ok(Some(None))
            }
            Self::Server(reach) => {
                let before = reach.before()?;
                let mut all = tables.iter();
                let misfit = all.find(|table| !before.fits(one(table)));
                before.leave();
                Ok(misfit.map(Some))
            }
        }
    }

    /// Whether a run that replaces the tables leaves alone what other people made in the same database.
    pub(crate) fn others_stay(self, runs: &Runs) -> Result<bool, RunError> {
        match self {
            Self::File(place) => Ok(beside_others(runs, place)?.is_some()),
            Self::Server(_) => Ok(true),
        }
    }

    /// How a column keeps its values.
    pub(crate) fn stored(self, kind: ColumnType, digits: u8) -> String {
        match self {
            Self::File(_) => sqlite::stored(kind, digits),
            Self::Server(_) => ds_postgres::stored(kind),
        }
    }
}

/// Tables that are open for reading. The ones of a server do not let others change their structure in this time, so a
/// run leaves them soon.
pub(crate) enum Before {
    File(sqlite::Before),
    Server(Box<ds_postgres::Before>),
}

impl Before {
    /// The highest number of a column, or zero.
    pub(crate) fn highest(&mut self, table: &str, column: &str) -> Result<i64, RunError> {
        Ok(match self {
            Self::File(before) => before.highest(table, column)?,
            Self::Server(before) => before.highest(table, column)?,
        })
    }

    /// Reads the number and the content of each row, without some columns, in the order of the numbers.
    pub(crate) fn rows(
        &mut self,
        table: &Table,
        without: &[ds_recipe::ids::ColumnId],
        see: impl FnMut(i64, &[u8]) -> Result<(), RunError>,
    ) -> Result<(), RunError> {
        match self {
            Self::File(before) => before.rows::<RunError>(table, without, see),
            Self::Server(before) => before.rows::<RunError>(table, without, see),
        }
    }

    /// Ends it.
    pub(crate) fn leave(self) {
        if let Self::Server(before) = self {
            before.leave();
        }
    }
}

/// Whether the tables have other columns than a run expects.
pub(crate) const fn is_changed(error: &RunError) -> bool {
    matches!(
        error,
        RunError::Output(OutputError::Changed) | RunError::Server(PostgresError::Changed)
    )
}
