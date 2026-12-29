//! The one thing that the API serves: the database of the project or one protected copy, never both. The tables
//! and columns are the ones that the last run wrote, not what the database says about itself.

use super::problem::Problem;
use ds_output::served::{Answer, Ask, Shown, ShownColumn};
use ds_postgres::{Password, Purpose, Session};
use ds_project::pipeline::{Pipeline, PipelineError, Thing};
use ds_project::runs::{Runs, SavedTable};
use ds_recipe::check::ColumnType;
use ds_recipe::place::Place;
use ds_recipe::recipe::Destination;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// For how long the tables of the last run are known without reading its record again.
const FRESH: Duration = Duration::from_secs(2);
/// The word of the settings for the database of the project.
pub const ORIGINAL: &str = "original";

/// What is served.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Label {
    /// The database of the project.
    Original,
    /// A protected copy, with its name.
    Copy(String),
}

/// Why the folder has nothing that the API can serve.
#[derive(Debug)]
pub enum Unserved {
    /// The folder cannot be read, or the settings do not say where the thing is.
    Folder(PipelineError),
    /// The project has protected copies, and the settings do not say what to serve.
    Choose,
    /// The settings name something that the project does not have, or a name that several copies have.
    Unknown,
    /// The destination is files, not a database.
    Files,
}

impl From<PipelineError> for Unserved {
    fn from(error: PipelineError) -> Self {
        Self::Folder(error)
    }
}

/// A table that the last run wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Its name, columns and key.
    pub shown: Shown,
    /// For each column, true when every row has a value.
    pub required: Vec<bool>,
}

impl Table {
    fn of(saved: &SavedTable, is_file: bool) -> Self {
        let mut columns = Vec::new();
        let mut required = Vec::new();
        // The number that the program gives to each row is a column too, and then it is the key.
        if let Some(name) = &saved.generated {
            columns.push(ShownColumn {
                name: name.clone(),
                kind: ColumnType::Integer,
                stored: if is_file { "INTEGER" } else { "bigint" }.to_owned(),
            });
            required.push(true);
        }
        let first = columns.len();
        for column in &saved.columns {
            columns.push(ShownColumn {
                name: column.name.clone(),
                kind: column.kind,
                stored: column.stored.clone(),
            });
            required.push(column.required);
        }
        let place = |id| saved.columns.iter().position(|column| column.column == id);
        let key = if first > 0 {
            vec![0]
        } else {
            let own = saved.key.iter().map(|id| place(*id));
            own.collect::<Option<Vec<usize>>>().unwrap_or_default()
        };
        Self {
            shown: Shown {
                name: saved.name.clone(),
                columns,
                key,
            },
            required,
        }
    }
}

type Known = Option<(Instant, Arc<Vec<Table>>)>;

/// Reads the served thing.
pub struct Reader {
    label: Label,
    place: Place,
    runs: Runs,
    password: Password,
    stop: ds_postgres::Stop,
    session: Mutex<Option<Session>>,
    known: Mutex<Known>,
}

impl Reader {
    /// Finds what the folder serves.
    ///
    /// # Errors
    ///
    /// When the folder does not say it clearly, or the thing is not a database.
    pub fn open(pipeline: &Pipeline, stop: ds_postgres::Stop) -> Result<Self, Unserved> {
        let recipe = pipeline.recipe()?;
        let private = pipeline.private(&recipe)?;
        let asked = pipeline.settings().api.serves.as_deref();
        let copy = match asked {
            None if recipe.copies.is_empty() => None,
            None => return Err(Unserved::Choose),
            // A copy with this name is what a person means, and it is the answer that shows less.
            Some(ORIGINAL) if recipe.copies.iter().all(|copy| copy.name != ORIGINAL) => None,
            Some(asked) => {
                let is_asked = |copy: &&ds_recipe::copies::ProtectedCopy| {
                    copy.name == asked || copy.id.to_string() == asked
                };
                let mut found = recipe.copies.iter().filter(is_asked);
                match (found.next(), found.next()) {
                    (Some(copy), None) => Some(copy),
                    _ => return Err(Unserved::Unknown),
                }
            }
        };
        let (label, thing, place, runs) = if let Some(copy) = copy {
            let thing = Thing::Copy(copy.id);
            let place = private.copies.get(&copy.id).cloned();
            let runs = pipeline.runs_of(copy.id);
            (Label::Copy(copy.name.clone()), thing, place, runs)
        } else {
            if matches!(recipe.destination, Some(Destination::Files { .. })) {
                return Err(Unserved::Files);
            }
            let place = private.destination.clone();
            (Label::Original, Thing::Destination, place, pipeline.runs())
        };
        let place = place.ok_or(PipelineError::NoPlace(thing))?;
        let password = match place {
            Place::Server(_) => pipeline.password(thing)?,
            Place::File(_) => None,
        };
        Ok(Self {
            label,
            place,
            runs,
            password: password.map(Password::new).unwrap_or_default(),
            stop,
            session: Mutex::new(None),
            known: Mutex::new(None),
        })
    }

    /// What is served.
    pub const fn label(&self) -> &Label {
        &self.label
    }

    /// True when the database is a file of SQLite.
    pub const fn is_file(&self) -> bool {
        matches!(self.place, Place::File(_))
    }

    /// The tables of the last run that saved in this place.
    ///
    /// # Errors
    ///
    /// When no run saved yet, or the records cannot be read.
    pub fn tables(&self) -> Result<Arc<Vec<Table>>, Problem> {
        let mut known = self.known.lock().map_err(|_| Problem::Unavailable)?;
        if let Some((read, tables)) = known.as_ref()
            && read.elapsed() < FRESH
        {
            return Ok(Arc::clone(tables));
        }
        let real = match &self.place {
            Place::File(file) => {
                ds_output::sqlite::resolve(file).map_or_else(|_| self.place.clone(), Place::from)
            }
            Place::Server(_) => self.place.clone(),
        };
        let saved = self.runs.last_saved_in(&real);
        let record = saved.map_err(|_| Problem::Unavailable)?;
        let record = record.ok_or(Problem::NotSaved)?;
        let tables = record.structure.iter();
        let tables: Vec<Table> = tables
            .map(|saved| Table::of(saved, self.is_file()))
            .collect();
        let tables = Arc::new(tables);
        *known = Some((Instant::now(), Arc::clone(&tables)));
        Ok(tables)
    }

    /// Answers a question about one table.
    ///
    /// # Errors
    ///
    /// When the database cannot be read now.
    pub fn answer(&self, ask: &Ask<'_>) -> Result<Answer, Problem> {
        let server = match &self.place {
            Place::File(file) => {
                return ds_output::sqlite::answer(file, ask).map_err(|_| Problem::Unavailable);
            }
            Place::Server(server) => server,
        };
        let mut kept = self.session.lock().map_err(|_| Problem::Unavailable)?;
        let mut session = match kept.take() {
            Some(session) => session,
            None => {
                let stop = Arc::clone(&self.stop);
                ds_postgres::connect(server, &self.password, Purpose::Source, stop)
                    .map_err(|_| Problem::Unavailable)?
            }
        };
        // After an error, the connection is not good for another question, so it is not kept.
        let answer = ds_postgres::answer(&mut session, &server.schema, ask);
        let answer = answer.map_err(|_| Problem::Unavailable)?;
        *kept = Some(session);
        drop(kept);
        Ok(answer)
    }
}
