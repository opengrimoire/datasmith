//! What happened in the runs of a project: times, counts, versions and decisions, and never a value.
//!
//! Each run has a file. It is written before the run changes anything, so a run that a crash ended can be put in order
//! the next time.

use crate::files::{self, Readers};
use crate::project::ProjectError;
use crate::store::storage;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, SourceId, TableId};
use ds_recipe::place::Place;
use ds_recipe::recipe::FilesFormat;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::PathBuf;

const FORMAT: u32 = 1;
const ENDING: &str = ".json";
/// Runs that a project remembers.
const KEPT: usize = 200;
/// Bytes of a record. It has one line for each table.
const LARGEST: usize = 16 * 1024 * 1024;

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// It did not end yet, or a crash ended it.
    Started,
    /// The destination has the new tables.
    Saved,
    /// The files and the decisions are the ones of the last run that saved, so the destination did not change.
    NothingNew,
    /// It waits for an answer. The destination did not change.
    NeedsDecision,
    /// Something is wrong. The destination did not change.
    Failed,
    /// A person stopped it. The destination did not change.
    Cancelled,
}

/// What a run needs or what was wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cause {
    /// Questions are open.
    Questions,
    /// A file is not there or cannot be read.
    File,
    /// A file does not look like the one before.
    Shape,
    /// Values do not fit, and a step says that the run must stop then.
    Misfits,
    /// A rule does not hold, and its step says that the run must stop then.
    Rule,
    /// Rows have the same key.
    Key,
    /// Rows do not fit with the rows of another table.
    Tables,
    /// The destination has something that this project did not write.
    Destination,
    /// A workbook cannot have one of the tables.
    Workbook,
    /// The destination cannot be written.
    Write,
    /// The server refused the connection or the change, or the connection ended. The tables did not change.
    Server,
    /// The connection ended while the server saved, so nobody knows yet if it did.
    Unsure,
    /// A step has no values on this computer, or a value that does not fit.
    Step,
    /// A protected copy would show too much, or nobody accepted yet what it shows.
    Protection,
    /// The program, its working data or the computer.
    Program,
}

/// Where the rows of a table ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableCount {
    /// The table.
    pub table: TableId,
    /// Its name then.
    pub name: String,
    /// All rows of the files.
    pub read: u64,
    /// Rows of the files that are in the database.
    pub saved: u64,
    /// Rows that became one with another row.
    pub joined: u64,
    /// Rows that wait for a person.
    pub set_aside: u64,
    /// Rows that a step or a decision removed.
    pub removed: u64,
    /// Rows of the database. One row of a file can become several, and several can become one.
    pub rows: u64,
    /// Rows of the database that no file has: their key was needed by another table.
    #[serde(default, skip_serializing_if = "is_none")]
    pub added: u64,
    /// What happened with the rows that the database had. Only a run that keeps them says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Changed>,
    /// True when the rows had numbers from the app before, and none of them could keep its own, because the columns of
    /// the table are not the same anymore.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new_numbers: bool,
    /// Texts of a file that got a mark, so that a spreadsheet does not run them as formulas.
    #[serde(default, skip_serializing_if = "is_none")]
    pub guarded: u64,
    /// The names of the columns whose numbers or days went as texts, because a workbook would change them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub as_text: Vec<String>,
}

/// What a run did with a table of a database that keeps its rows. [`TableCount::rows`] is the sum of the first three.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    /// Rows that the database did not have.
    pub inserted: u64,
    /// Rows that got the values of the files.
    pub updated: u64,
    /// Rows that were there and stayed as they were.
    pub there: u64,
    /// Of these three, the ones where the files have another value or an empty cell, and a decision keeps the value of
    /// the database.
    pub kept: u64,
    /// Rows where the database has a value and the files say nothing about it.
    pub unsaid: u64,
    /// All rows that the database has now.
    pub total: u64,
}

/// A column as a run left it in a database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedColumn {
    /// The column of the recipe.
    pub column: ColumnId,
    /// Its name in the database.
    pub name: String,
    /// What its values are.
    pub kind: ColumnType,
    /// The type that the database has for it. The same kind can have several, because of the length of the numbers.
    pub stored: String,
    /// True when every row has a value.
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
}

/// Columns of a table that refer to another table.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedReference {
    /// The columns.
    pub columns: Vec<ColumnId>,
    /// The other table.
    pub to: TableId,
}

/// A table as a run left it in a database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedTable {
    /// The table of the recipe.
    pub table: TableId,
    /// Its name in the database.
    pub name: String,
    /// Its columns, without the generated one.
    pub columns: Vec<SavedColumn>,
    /// The name of the column with a number for each row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<String>,
    /// The columns of its key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key: Vec<ColumnId>,
    /// Its references.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<SavedReference>,
}

/// The rows that a file gave to a table. Their order does not matter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedFile {
    /// The hash of its content.
    pub hash: String,
    /// The number of its rows.
    pub rows: u64,
    /// The first half of a sum over all values of the rows.
    pub high: u64,
    /// The second half.
    pub low: u64,
}

/// What a table without a key of its own got since its database is there. Only this says which rows are in it already.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    /// The table of the recipe.
    pub table: TableId,
    /// The files. `None` when a step joined their rows, so no row belongs to one file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<LoadedFile>>,
    /// The highest number that a run gave to a row.
    #[serde(default)]
    pub highest: i64,
}

/// True when there is nothing to write down.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde gives a reference")]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// True when there is nothing to write down.
#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde gives a reference")]
const fn is_none(rows: &u64) -> bool {
    *rows == 0
}

/// A folder that a run replaces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aside {
    /// Its name while the new one gets its place.
    pub place: PathBuf,
    /// The names of the files that an earlier run wrote there.
    pub names: Vec<String>,
}

/// One run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    format: u32,
    /// When it started.
    pub started: Timestamp,
    /// When it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Timestamp>,
    /// How it ended.
    pub outcome: Outcome,
    /// Why it did not save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// The version of the program.
    pub version: String,
    /// The place of the tables.
    pub destination: Place,
    /// The kind of files that the run writes. A database has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<FilesFormat>,
    /// The names of the files in the folder after the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// The unfinished file or folder. A crash leaves it there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary: Option<PathBuf>,
    /// The old folder, which gets another name just before the new one gets its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aside: Option<Aside>,
    /// What says that a database is the one of this run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// The number that the run gave to the database. It stays when another program changes the database.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The tables of the database after the run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structure: Vec<SavedTable>,
    /// The files that the database has, for each table without a key of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loaded: Vec<Loaded>,
    /// A hash of everything that decides the content of the tables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// The sources whose columns came in another order, or with another writing, than before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_form: Vec<SourceId>,
    /// The tables, when they were counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<TableCount>,
    /// The dictionary of a run that ended well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dictionary: Option<Dictionary>,
    /// The report of a protected copy that was written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Dictionary>,
}

/// What happened to the page and the file that describe the tables. They come after the tables, so a problem with them
/// is not one of the run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Dictionary {
    /// They are there.
    Written {
        /// The name of the page. It is in the folder of the files, or beside the database.
        name: String,
        /// Its folder, when the tables are on a server.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<PathBuf>,
    },
    /// Another file has one of their names, or the system does not allow to write there.
    Failed {},
}

impl Record {
    /// A run that starts now.
    #[must_use]
    pub fn new(started: Timestamp, destination: Place) -> Self {
        Self {
            format: FORMAT,
            started,
            ended: None,
            outcome: Outcome::Started,
            cause: None,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            destination,
            files: None,
            names: Vec::new(),
            temporary: None,
            aside: None,
            mark: None,
            number: None,
            structure: Vec::new(),
            loaded: Vec::new(),
            content: None,
            other_form: Vec::new(),
            tables: Vec::new(),
            dictionary: None,
            report: None,
        }
    }
}

/// The name of the file of a run. The names have the order of the runs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RunId(String);

/// The runs of a project.
#[derive(Clone, Debug)]
pub struct Runs {
    folder: PathBuf,
}

impl Runs {
    /// The runs that have their records in this folder.
    #[must_use]
    pub const fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The names of all runs, with the oldest first.
    fn names(&self) -> Result<Vec<RunId>, ProjectError> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(ProjectError::Storage),
        };
        let mut names: Vec<RunId> = entries
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|name| name.ends_with(ENDING) && !name.starts_with('.'))
            .map(RunId)
            .collect();
        names.sort_unstable();
        Ok(names)
    }

    fn read(&self, id: &RunId) -> Option<Record> {
        let content = files::read(&self.folder.join(&id.0), LARGEST).ok()?;
        let record: Record = serde_json::from_slice(&content).ok()?;
        (record.format == FORMAT).then_some(record)
    }

    /// The last runs, with the newest first. A record that cannot be read is left out.
    ///
    /// # Errors
    ///
    /// When the folder cannot be read.
    pub fn last(&self, most: usize) -> Result<Vec<(RunId, Record)>, ProjectError> {
        let names = self.names()?.into_iter().rev();
        Ok(names
            .filter_map(|id| {
                let record = self.read(&id)?;
                Some((id, record))
            })
            .take(most)
            .collect())
    }

    /// The last run that saved in each place, with the newest first. Without it, nobody knows whose database is
    /// there.
    fn saved(&self) -> Result<Vec<(RunId, Record)>, ProjectError> {
        let mut places: Vec<Place> = Vec::new();
        let mut runs = self.last(usize::MAX)?;
        runs.retain(|(_, run)| {
            let is_known = |place: &Place| place.is_same(&run.destination);
            if run.outcome != Outcome::Saved || places.iter().any(is_known) {
                return false;
            }
            places.push(run.destination.clone());
            true
        });
        Ok(runs)
    }

    /// The last run that saved in a place.
    ///
    /// # Errors
    ///
    /// When the folder cannot be read.
    pub fn last_saved_in(&self, place: &Place) -> Result<Option<Record>, ProjectError> {
        let mut saved = self.saved()?.into_iter();
        Ok(saved
            .find(|(_, run)| run.destination.is_same(place))
            .map(|(_, run)| run))
    }

    fn last_saved(&self) -> Result<BTreeSet<RunId>, ProjectError> {
        Ok(self.saved()?.into_iter().map(|(id, _)| id).collect())
    }

    /// Takes in the last run that saved in each place from the runs of another program for the same project, when
    /// this list does not have a newer one for the place. After it, a run here knows who made what is in the place.
    ///
    /// # Errors
    ///
    /// When a folder cannot be read, or the disk cannot be written.
    pub fn take_saved(&self, other: &Self) -> Result<(), ProjectError> {
        let ours = self.saved()?;
        let theirs = other.saved()?;
        for (_, record) in theirs.into_iter().rev() {
            let is_known = |(_, own): &(RunId, Record)| {
                own.destination.is_same(&record.destination) && own.ended >= record.ended
            };
            if !ours.iter().any(is_known) {
                self.start(&record)?;
            }
        }
        Ok(())
    }

    /// Writes the record of a new run, and forgets the oldest ones.
    ///
    /// # Errors
    ///
    /// When the disk cannot be written.
    pub fn start(&self, record: &Record) -> Result<RunId, ProjectError> {
        files::private_folder(&self.folder).map_err(storage)?;
        let number = getrandom::u32().map_err(|_| ProjectError::Storage)?;
        // The clock of the computer can go back, but the order of the runs cannot.
        let mut moment = record.started.as_millisecond().max(0);
        let names = self.names()?;
        let last = names.last().and_then(|id| id.0.split('-').next());
        if let Some(last) = last.and_then(|text| text.parse::<i64>().ok()) {
            moment = moment.max(last.saturating_add(1));
        }
        let id = RunId(format!("{moment:015}-{number:08x}{ENDING}"));
        self.write(&id, record)?;
        let old = (names.len() + 1).saturating_sub(KEPT);
        if old == 0 {
            return Ok(id);
        }
        let needed = self.last_saved()?;
        for id in names.iter().take(old).filter(|id| !needed.contains(id)) {
            // It is tried again in the next run.
            let _ = fs::remove_file(self.folder.join(&id.0));
        }
        Ok(id)
    }

    /// Changes the record of a run.
    ///
    /// # Errors
    ///
    /// When the disk cannot be written.
    pub fn write(&self, id: &RunId, record: &Record) -> Result<(), ProjectError> {
        let content = serde_json::to_vec_pretty(record).map_err(|_| ProjectError::Storage)?;
        files::replace(&self.folder.join(&id.0), &content, Readers::Owner).map_err(storage)
    }
}

#[cfg(test)]
mod tests {
    use super::{KEPT, Outcome, Record, Runs};
    use ds_recipe::place::Place;
    use jiff::Timestamp;
    use std::path::PathBuf;

    #[test]
    fn the_last_runs_come_first_also_when_the_clock_goes_back() {
        let folder = tempfile::tempdir().unwrap();
        let runs = Runs::new(folder.path().join("runs"));
        assert!(runs.last(5).unwrap().is_empty());
        for second in [100, 200, 50] {
            let started = Timestamp::from_second(second).unwrap();
            runs.start(&Record::new(started, PathBuf::from("/a.sqlite").into()))
                .unwrap();
        }
        let last = runs.last(2).unwrap();
        let seconds = last.iter().map(|(_, run)| run.started.as_second());
        assert_eq!(seconds.collect::<Vec<_>>(), [50, 200]);
        let (id, mut record) = last.into_iter().next().unwrap();
        record.outcome = Outcome::Saved;
        runs.write(&id, &record).unwrap();
        assert_eq!(runs.last(1).unwrap(), [(id, record)]);
    }

    #[test]
    fn the_last_saved_run_of_each_place_comes_in_from_another_list_one_time() {
        let folder = tempfile::tempdir().unwrap();
        let app = Runs::new(folder.path().join("app"));
        let own = Runs::new(folder.path().join("own"));
        let saved = |runs: &Runs, second: i64, place: &str| {
            let started = Timestamp::from_second(second).unwrap();
            let mut record = Record::new(started, PathBuf::from(place).into());
            record.outcome = Outcome::Saved;
            record.ended = Some(started);
            runs.start(&record).unwrap();
        };
        saved(&app, 100, "/a.sqlite");
        saved(&app, 200, "/a.sqlite");
        saved(&app, 150, "/b.sqlite");
        // This one did not save, so it says nothing about the place.
        let asked = Timestamp::from_second(300).unwrap();
        app.start(&Record::new(asked, PathBuf::from("/c.sqlite").into()))
            .unwrap();
        // The folder saved in the first place after the app, and in the second one before.
        saved(&own, 250, "/a.sqlite");
        saved(&own, 120, "/b.sqlite");

        own.take_saved(&app).unwrap();
        let last = own.last(10).unwrap();
        let said = last
            .iter()
            .map(|(_, run)| (run.started.as_second(), run.destination.clone()));
        let (a, b): (Place, Place) = (
            PathBuf::from("/a.sqlite").into(),
            PathBuf::from("/b.sqlite").into(),
        );
        assert_eq!(
            said.collect::<Vec<_>>(),
            [(150, b.clone()), (120, b), (250, a)]
        );
        // The same list again brings nothing new.
        own.take_saved(&app).unwrap();
        assert_eq!(own.last(10).unwrap().len(), 3);
    }

    #[test]
    fn old_and_damaged_runs_do_not_stay_in_the_way() {
        let folder = tempfile::tempdir().unwrap();
        let runs = Runs::new(folder.path().join("runs"));
        for second in 0..=KEPT {
            let started = Timestamp::from_second(second.try_into().unwrap()).unwrap();
            runs.start(&Record::new(started, PathBuf::from("/a.sqlite").into()))
                .unwrap();
        }
        let last = runs.last(KEPT * 2).unwrap();
        assert_eq!(last.len(), KEPT);
        assert_eq!(last.last().unwrap().1.started.as_second(), 1);
        std::fs::write(folder.path().join("runs/999999999999999-0.json"), "{").unwrap();
        assert_eq!(runs.last(1).unwrap(), last[..1]);
    }

    #[test]
    fn the_last_run_that_saved_stays() {
        let folder = tempfile::tempdir().unwrap();
        let runs = Runs::new(folder.path().join("runs"));
        let mut saved = Record::new(Timestamp::UNIX_EPOCH, PathBuf::from("/a.sqlite").into());
        saved.outcome = Outcome::Saved;
        runs.start(&saved).unwrap();
        runs.start(&saved).unwrap();
        for _ in 0..=KEPT {
            let mut run = Record::new(Timestamp::UNIX_EPOCH, PathBuf::from("/a.sqlite").into());
            run.outcome = Outcome::NothingNew;
            runs.start(&run).unwrap();
        }
        let last = runs.last(usize::MAX).unwrap();
        let saved = last.iter().filter(|(_, run)| run.outcome == Outcome::Saved);
        assert_eq!(saved.count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_a_run() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let runs = Runs::new(folder.path().join("runs"));
        runs.start(&Record::new(
            Timestamp::UNIX_EPOCH,
            PathBuf::from("/a.sqlite").into(),
        ))
        .unwrap();
        for entry in std::fs::read_dir(folder.path().join("runs")).unwrap() {
            let mode = entry.unwrap().metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
    }
}
