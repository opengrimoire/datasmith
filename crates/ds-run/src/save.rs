//! A complete run: it reads the files again, prepares the tables and saves them.
//!
//! The destination gets everything or stays as it was. A run ends with the new database, with a decision that a person
//! must take, or with an error. Its record says which.

use crate::added::{NewColumn, new_columns};
use crate::again::{beside_others, make_again};
use crate::compare::{Accepted, Asked, has_other_form, letters, other_way, sheets, size};
use crate::destination::{
    asks_about_numbers, asks_to_replace, describe, differs, last_inside, last_saved, structure,
};
use crate::evidence::repeated;
use crate::files::{FoundArea, Placed};
use crate::folder::Needs;
use crate::inside::{self, Kept, Put};
use crate::kept;
use crate::loads::{self, Loads, Numbering};
use crate::looks::{Unlike, other_look};
use crate::partners::partners;
use crate::prepare::{Context, Snapshot, open, wanted};
use crate::relations::{Ended, end_all};
use crate::renamed::{Missing, Same, can_be_absent, needed, no_columns};
use crate::run::{Run, State};
use crate::shares::{Compared, Measured, More, less_fits, measure, shares_before};
use crate::site::{Reach, Site, There};
use crate::tables::{self, Areas, Count, Stop, chain, finish_read, plan, stop};
use crate::written::{self, FILES};
use crate::{RunError, dictionary, folder, server};
use ds_engine::export::texts;
use ds_engine::facts::digits;
use ds_engine::rows::{Rows, keep_finished};
use ds_engine::{Work, cache};
use ds_import::ReadError;
use ds_output::OutputError;
use ds_output::compared::{Difference, Other};
use ds_output::files::Misfit;
use ds_output::sqlite::{
    Found, TableWriter, Writer, look, remove_temporary, resolve, sign, unfinished,
};
use ds_output::table::{Table, tables};
use ds_postgres::{Password, PostgresError};
use ds_project::runs::{Cause, Outcome, Record, RunId, Runs, TableCount};
use ds_recipe::check::ColumnType;
use ds_recipe::formula::Language;
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId};
use ds_recipe::place::Place;
use ds_recipe::private::{FolderFile, Looks, Portion, Private, Shape, Share};
use ds_recipe::recipe::{Action, Area, AreaColumn, AreaDoubt, Input, Key, Recipe, TypeChoice, Way};
use jiff::Timestamp;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// It changes when the same tables would become another database.
const DATABASE: u8 = 1;

/// Where a run saves.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    /// The file, the folder or the server.
    pub place: &'a Place,
    /// The password of the server.
    pub password: &'a Password,
    /// A file or a folder has its dictionary beside it. The one of a server goes beside this path.
    pub beside: &'a Path,
    /// The records of the project.
    pub runs: &'a Runs,
    /// What a person accepted already.
    pub accepted: &'a Accepted,
    /// The language of the dictionary.
    pub language: Language,
}

/// Writes down what a person accepted with a run that ended well: the content and the shape of each file. The next run
/// compares with it.
pub fn remember(private: &mut Private, recipe: &Recipe, learned: Learned) {
    let Learned {
        files,
        folders,
        shares,
        looks,
    } = learned;
    for file in &files {
        let mut sources = recipe.sources.iter();
        let source = sources.find(|source| source.areas.iter().any(|area| area.id == file.area));
        let Some(source) = source else {
            continue;
        };
        private.contents.insert(source.id, file.hash.clone());
        // Each file of a folder has its own shape.
        if !source.folder {
            let mut shape = file.found.remembered(&file.hash);
            if let Some(read) = file.files.first() {
                shape.shares.clone_from(&read.shares);
            }
            private.shapes.insert(file.area, shape);
        }
    }
    private.folders.extend(folders);
    private.tables = shares;
    let is_there = |id: TableId| recipe.tables.iter().any(|table| table.id == id);
    private.tables.retain(|id, _| is_there(*id));
    private.looks = looks;
}

/// Writes down the content of a source that a person read. What the runs learned about the content before it stays, so
/// the next run can still say that less of the new one can be used.
pub fn read_instead(
    private: &mut Private,
    source: SourceId,
    shapes: Vec<(AreaId, Shape)>,
    folder: Option<Vec<FolderFile>>,
) {
    for (area, mut shape) in shapes {
        if let Some(known) = private.shapes.get(&area) {
            let is_same = known.hash == shape.hash;
            shape.shares.clone_from(&known.shares);
            shape.unsaved = known.unsaved || (!is_same && !known.shares.is_empty());
        }
        private.shapes.insert(area, shape);
    }
    let Some(mut files) = folder else {
        return;
    };
    let earlier = private.folders.get(&source).map_or(&[][..], Vec::as_slice);
    let earlier: Vec<&FolderFile> = earlier.iter().filter(|file| !file.out).collect();
    for file in files.iter_mut().filter(|file| !file.out) {
        let same = earlier.iter().find(|known| known.hash == file.hash);
        let same_name = earlier.iter().find(|known| known.name == file.name);
        for (area, shape) in &mut file.shapes {
            if let Some(known) = same.and_then(|known| known.shapes.get(area)) {
                shape.shares.clone_from(&known.shares);
                shape.unsaved = known.unsaved;
                continue;
            }
            shape.shares = shares_before(&earlier, same_name.copied(), *area);
            shape.unsaved = !shape.shares.is_empty();
        }
    }
    private.folders.insert(source, files);
}

/// How a run ends when nothing fails.
#[derive(Clone, Debug)]
pub enum End {
    /// The destination has the new tables.
    Saved(Saved),
    /// The files and the decisions are the ones of the last run that saved, and its database is still there. The
    /// destination did not change.
    NothingNew(Learned),
    /// A person must decide. The destination did not change.
    Waits(Decision),
}

/// What a run saved.
#[derive(Clone, Debug)]
pub struct Saved {
    /// Where the rows of each table ended.
    pub tables: Vec<(TableId, Count)>,
    /// What it found out about the files.
    pub learned: Learned,
}

/// What a run found out about the files. The next run compares with it.
#[derive(Clone, Debug)]
pub struct Learned {
    /// The tables of the files.
    pub files: Vec<ReadArea>,
    /// The files of each folder.
    pub folders: Vec<(SourceId, Vec<FolderFile>)>,
    /// How much of its rows each table could use.
    pub shares: BTreeMap<TableId, Share>,
    /// How the values of each table of files are written.
    pub looks: BTreeMap<AreaId, Looks>,
}

/// A table of a file or of a folder, as a run read it.
#[derive(Clone, Debug)]
pub struct ReadArea {
    /// The table of the recipe.
    pub area: AreaId,
    /// The table that was found.
    pub found: FoundArea,
    /// The hash of the file, or of all files of the folder.
    pub hash: String,
    /// The files of the table, in the order of their rows.
    pub(crate) files: Vec<ReadFile>,
    /// What is not the same as the last time.
    pub(crate) changed: Vec<Changed>,
    /// A file of the last time is not a part of the folder anymore.
    pub(crate) has_lost: bool,
}

/// The rows of one file in a table of files.
#[derive(Clone, Debug)]
pub(crate) struct ReadFile {
    pub hash: String,
    /// All of them, also the ones that are no data.
    pub rows: u64,
    /// How much of it each table could use, when the run calculated them.
    pub shares: BTreeMap<TableId, Share>,
}

impl ReadFile {
    pub fn new(hash: &str, found: &FoundArea) -> Self {
        Self {
            hash: hash.to_owned(),
            rows: found.loaded.all_rows(),
            shares: BTreeMap::new(),
        }
    }
}

/// A table of a file that no run saved yet.
#[derive(Clone, Debug)]
pub(crate) struct Changed {
    /// The folder and the name of the file. A file that is a source on its own has none.
    pub file: Option<(SourceId, String)>,
    pub hash: String,
    pub found: FoundArea,
    /// How much each table could use the last time. A new file of a folder has the worst of the other ones.
    pub before: BTreeMap<TableId, Share>,
    /// The known columns have another order, or another writing, than in the file with this name before.
    pub has_other_form: bool,
}

/// Something that only a person can decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Guesses without an answer.
    Questions(usize),
    /// A file is not there or cannot be read.
    File {
        /// The file.
        source: SourceId,
        /// Why.
        error: ReadError,
    },
    /// The server of a source does not give its tables.
    Server {
        /// The source.
        source: SourceId,
        /// Why.
        error: PostgresError,
    },
    /// The letters of a file show another encoding than the one that the project reads.
    Letters {
        /// The file.
        source: SourceId,
        /// True when some letters are damaged in the file.
        damaged: bool,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A file does not have a table of the project anymore.
    NoTable(AreaId),
    /// Several tables of a file can be the one of the project.
    Unclear(AreaId),
    /// A file does not have columns that the project uses.
    NoColumns {
        /// The table of the file.
        area: AreaId,
        /// The columns. None of them, when the project goes on without the one of the pair too.
        columns: Vec<ColumnId>,
        /// A new column that can be one of the missing ones.
        same: Option<Same>,
        /// True when the file only gives fewer rows without them, because a step turns them into rows.
        can_miss: bool,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A file has new columns, and the project turns columns like them into rows.
    NewColumns {
        /// The table of the file.
        area: AreaId,
        /// The new columns.
        columns: Vec<NewColumn>,
        /// The most common values of the first one.
        examples: Vec<String>,
    },
    /// A file has less than half of the rows of the last time.
    FewRows {
        /// The table of the file.
        area: AreaId,
        /// The rows of the last time.
        before: u64,
        /// The rows now.
        now: u64,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A sheet has more rows with a value that are in no table.
    RowsOutside {
        /// The table of the file.
        area: AreaId,
        /// The rows of the last time.
        before: u64,
        /// The rows now.
        now: u64,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A sheet has more tables.
    MoreTables {
        /// The table of the file that the project has.
        area: AreaId,
        /// The tables of the last time.
        before: usize,
        /// The tables now.
        now: usize,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// The file has sheets that nobody saw before.
    MoreSheets {
        /// The file, or the folder.
        source: SourceId,
        /// Their names.
        names: Vec<String>,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// Values of a new file only fit the other order of the date, or the other decimal mark.
    OtherWay {
        /// The table of the file.
        area: AreaId,
        /// The table of the project.
        table: TableId,
        /// The step.
        step: StepId,
        /// The type with the other order or mark, when all values fit it and no other file needs the present one.
        turned: Option<TypeChoice>,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A file has rows of a kind that nobody saw in it before.
    Rows {
        /// The table of the file.
        area: AreaId,
        /// What the rows can be.
        doubts: Vec<AreaDoubt>,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A question about one file of a folder. The run can go on without that file.
    InFolder {
        /// The folder.
        source: SourceId,
        /// The name of the file.
        name: String,
        /// The hash of the file, to leave it out. It is empty when the file cannot be opened.
        hash: String,
        /// The question.
        why: Box<Self>,
    },
    /// Files of a folder are not there anymore, so their rows would disappear.
    FilesGone {
        /// The folder.
        source: SourceId,
        /// Their names.
        names: Vec<String>,
        /// The hash of the files that are there, to accept it.
        hash: String,
    },
    /// A step cannot use clearly more rows than the last time.
    NoFit {
        /// The table of the file. `None` when the rows of several files are in question.
        area: Option<AreaId>,
        /// The table of the step.
        table: TableId,
        /// The step.
        step: StepId,
        /// What it could not use the last time.
        before: Portion,
        /// What it cannot use now.
        now: Portion,
        /// Some of the values.
        examples: Vec<String>,
        /// The type that also reads all of these values, when there is only one.
        more: Option<Box<More>>,
        /// The hash of the file, or of all of them, to accept it.
        hash: String,
    },
    /// Values are written in another way than the last time, although the steps can read them.
    OtherLook {
        /// The table of the file.
        area: AreaId,
        /// The table that takes the columns.
        table: TableId,
        /// The columns with the same change.
        columns: Vec<ColumnId>,
        /// What is different.
        unlike: Unlike,
        /// The hash of the file, to accept it.
        hash: String,
    },
    /// A far smaller part of the rows arrives in a table than the last time.
    FewSaved {
        /// The table of the file. `None` when the rows of several files are in question.
        area: Option<AreaId>,
        /// The table.
        table: TableId,
        /// What arrived the last time. Nothing when no run saved the file before.
        before: Portion,
        /// What arrives now.
        now: Portion,
        /// The hash of the file, or of all of them, to accept it.
        hash: String,
    },
    /// Values do not fit, and the step says that the run must stop then.
    Misfits {
        /// The table.
        table: TableId,
        /// The step.
        step: StepId,
        /// Rows with such a value.
        rows: u64,
    },
    /// A rule does not hold, and its step says that the run must stop then.
    Rule {
        /// The table.
        table: TableId,
        /// The step.
        step: StepId,
        /// Rows that do not pass.
        rows: u64,
    },
    /// Rows have the key of an earlier row.
    Key {
        /// The table.
        table: TableId,
        /// How many.
        rows: u64,
    },
    /// A step looks in another table that has several rows with the same key.
    NotUnique {
        /// The table of the step.
        table: TableId,
        /// The step.
        step: StepId,
        /// Rows of the other table with the key of another one.
        rows: u64,
    },
    /// A step has rows with a value for the same new cell as another one, and no rule for them.
    Several {
        /// The table of the step.
        table: TableId,
        /// The step.
        step: StepId,
        /// How many.
        rows: u64,
    },
    /// Rows do not repeat what the table of a step says about their key, and nobody said yet what happens then.
    Conflicts {
        /// The table of the step.
        table: TableId,
        /// The step.
        step: StepId,
        /// Rows that say something else.
        rows: u64,
        /// Rows without a value that another row of the key has.
        filled: u64,
    },
    /// Rows refer to a row of another table that is not there, and nobody said yet what happens then.
    NoPartner {
        /// The table of the rows.
        table: TableId,
        /// The relation.
        relation: RelationId,
        /// How many.
        rows: u64,
        /// Some of the values that the other table does not have, for the screen.
        examples: Vec<String>,
    },
    /// Clearly more rows than before refer to a row of another table that is not there.
    FewPartners {
        /// The table of the file, when one file is the reason.
        area: Option<AreaId>,
        /// The table of the rows.
        table: TableId,
        /// The relation.
        relation: RelationId,
        /// Rows without a partner the last time.
        before: Portion,
        /// Rows without a partner now.
        now: Portion,
        /// Some of the values that the other table does not have, for the screen.
        examples: Vec<String>,
        /// The hash of what was compared.
        hash: String,
    },
    /// A step would make more rows than the program can work with.
    TooLarge {
        /// The table of the step.
        table: TableId,
        /// The step.
        step: StepId,
    },
    /// The numbers of a column are longer than before, so the database would keep them in another way.
    LongNumbers {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
        /// Other columns with the same change.
        more: usize,
        /// The hash of what the run would save, to accept it.
        hash: String,
    },
    /// The database keeps its rows, but its tables are not the ones of the recipe anymore. It can only be made again
    /// from the present files.
    Structure {
        /// The table that is different, when the recipe still has it.
        table: Option<TableId>,
        /// The column whose numbers got longer, when nothing else is different.
        longer: Option<ColumnId>,
        /// The mark of the database that goes away, to accept it.
        mark: String,
    },
    /// Rows of the database have other values than the rows of the files with the same key, and nobody said yet what
    /// happens then.
    OtherValues {
        /// The table.
        table: TableId,
        /// These rows.
        rows: u64,
        /// One cell of each of the first ones.
        examples: Vec<Difference>,
    },
    /// Cells of the files are empty where the database has a value, and nobody said yet what happens then.
    BlankValues {
        /// The table.
        table: TableId,
        /// Rows with such a cell.
        rows: u64,
        /// The first of these cells.
        examples: Vec<Difference>,
    },
    /// Somebody changed the database after the last run, and this run would change some of its rows.
    Overwrites {
        /// The table.
        table: TableId,
        /// Rows that would change.
        rows: u64,
        /// The hash of what was compared.
        hash: String,
    },
    /// The database has rows of a file already, or could have them, and no key says which ones.
    RowsThere {
        /// The table.
        table: TableId,
        /// The file, or its folder.
        source: SourceId,
        /// The name of the file in its folder.
        name: Option<String>,
        /// The rows that the file gives.
        rows: u64,
        /// How many of them the database has.
        there: u64,
        /// True when a run loaded the file before, and it gave other rows then.
        was_loaded: bool,
        /// True when the database can get all rows of the file, also the ones that it has.
        can_repeat: bool,
        /// What a person saw.
        hash: String,
    },
    /// The rows of a table say something about several files, so only a key can say which rows of the database change.
    NeedsKey {
        /// The table.
        table: TableId,
    },
    /// Things that other people made in the database do not fit the new tables.
    Others {
        /// These things.
        things: Box<[Other]>,
        /// What a person saw.
        hash: String,
    },
    /// The database has something of other people with the name of a new table or index.
    NameTaken {
        /// The name.
        name: String,
    },
    /// The tables of the server must change, and things of other people use them. The server would not allow it, or
    /// take these things away too.
    InTheWay {
        /// These things.
        things: Box<[Other]>,
    },
    /// Rows of the server would go away or get another key, and a table of other people refers to them.
    RowsInUse {
        /// The name of the table of other people.
        name: String,
        /// Its rows, when the user of the connection can read them.
        rows: Option<u64>,
    },
    /// A text has a character that a server cannot have.
    ZeroByte {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
    },
    /// A workbook cannot have a table.
    NotInExcel {
        /// The table.
        table: TableId,
        /// Why not.
        why: Misfit,
    },
    /// The folder for the files has something that no run wrote.
    StrangeFile {
        /// Its name.
        name: String,
    },
    /// The destination has a database that this project did not write, or that somebody changed after the last run.
    Destination {
        /// What to accept.
        mark: String,
        /// True when a run of this project wrote to this place before.
        changed: bool,
        /// True when only the tables of the project change, and what other people made stays.
        others_stay: bool,
    },
}

impl Decision {
    /// True when a person can say that the run goes on. For the others, the project or a file has to change.
    #[must_use]
    pub fn can_be_accepted(&self) -> bool {
        matches!(self, Self::Destination { .. } | Self::Structure { .. }) || self.asked().is_some()
    }

    /// True when the run can go on without the file that it asks about, or without the rows that the database has.
    #[must_use]
    pub fn can_be_left_out(&self) -> bool {
        match self {
            Self::InFolder { hash, .. } => !hash.is_empty(),
            Self::RowsThere { .. } => true,
            _ => false,
        }
    }

    /// Says that the question is about a file of a folder.
    pub(crate) fn in_folder(self, source: SourceId, name: &str, hash: &str) -> Self {
        Self::InFolder {
            source,
            name: name.to_owned(),
            hash: hash.to_owned(),
            why: Box::new(self),
        }
    }

    /// What a person can accept about a file, with the hash of its content.
    pub(crate) fn asked(&self) -> Option<(Asked, &str)> {
        match self {
            Self::Letters { source, hash, .. } => Some((Asked::Letters(*source), hash)),
            Self::FewRows { area, hash, .. } => Some((Asked::FewRows(*area), hash)),
            Self::RowsOutside { area, hash, .. } => Some((Asked::RowsOutside(*area), hash)),
            Self::MoreTables { area, hash, .. } => Some((Asked::MoreTables(*area), hash)),
            Self::MoreSheets { source, hash, .. } => Some((Asked::MoreSheets(*source), hash)),
            Self::OtherWay { step, hash, .. } => Some((Asked::OtherWay(*step), hash)),
            Self::NoColumns {
                area,
                can_miss: true,
                hash,
                ..
            } => Some((Asked::NoColumns(*area), hash)),
            Self::NoFit { step, hash, .. } => Some((Asked::NoFit(*step), hash)),
            Self::FewSaved { table, hash, .. } => Some((Asked::FewSaved(*table), hash)),
            Self::LongNumbers { hash, .. } => Some((Asked::LongNumbers, hash)),
            Self::Overwrites { table, hash, .. } => Some((Asked::Overwrites(*table), hash)),
            Self::Others { hash, .. } => Some((Asked::Others, hash)),
            Self::RowsThere {
                table,
                can_repeat: true,
                hash,
                ..
            } => Some((Asked::RowsThere(*table), hash)),
            Self::FewPartners { relation, hash, .. } => Some((Asked::NoPartner(*relation), hash)),
            Self::OtherLook {
                columns,
                unlike,
                hash,
                ..
            } => {
                let first = columns.first()?;
                Some((Asked::OtherLook(*first, unlike.reason()), hash))
            }
            Self::Rows { area, hash, .. } => Some((Asked::Rows(*area), hash)),
            Self::FilesGone { source, hash, .. } => Some((Asked::FilesGone(*source), hash)),
            Self::InFolder { why, .. } => why.asked(),
            Self::Questions(_)
            | Self::File { .. }
            | Self::Server { .. }
            | Self::NoTable(_)
            | Self::Unclear(_)
            | Self::NoColumns { .. }
            | Self::NewColumns { .. }
            | Self::Misfits { .. }
            | Self::Rule { .. }
            | Self::Key { .. }
            | Self::NotUnique { .. }
            | Self::Several { .. }
            | Self::Conflicts { .. }
            | Self::NoPartner { .. }
            | Self::TooLarge { .. }
            | Self::Structure { .. }
            | Self::OtherValues { .. }
            | Self::BlankValues { .. }
            | Self::RowsThere { .. }
            | Self::NeedsKey { .. }
            | Self::NameTaken { .. }
            | Self::InTheWay { .. }
            | Self::RowsInUse { .. }
            | Self::ZeroByte { .. }
            | Self::NotInExcel { .. }
            | Self::StrangeFile { .. }
            | Self::Destination { .. } => None,
        }
    }

    /// What kind of reason it is, without anything from the files.
    #[must_use]
    pub fn cause(&self) -> Cause {
        match self {
            Self::Questions(_) => Cause::Questions,
            Self::File { .. } => Cause::File,
            Self::Server { .. } => Cause::Server,
            Self::Letters { .. }
            | Self::NoTable(_)
            | Self::Unclear(_)
            | Self::NoColumns { .. }
            | Self::NewColumns { .. }
            | Self::FewRows { .. }
            | Self::RowsOutside { .. }
            | Self::MoreTables { .. }
            | Self::MoreSheets { .. }
            | Self::OtherWay { .. }
            | Self::NoFit { .. }
            | Self::FewSaved { .. }
            | Self::FewPartners { .. }
            | Self::OtherLook { .. }
            | Self::Rows { .. }
            | Self::FilesGone { .. } => Cause::Shape,
            Self::InFolder { why, .. } => why.cause(),
            Self::Misfits { .. } => Cause::Misfits,
            Self::Rule { .. } => Cause::Rule,
            Self::Key { .. } | Self::NotUnique { .. } | Self::NeedsKey { .. } => Cause::Key,
            Self::NoPartner { .. } | Self::Conflicts { .. } => Cause::Tables,
            Self::Several { .. } | Self::TooLarge { .. } => Cause::Step,
            Self::LongNumbers { .. }
            | Self::Structure { .. }
            | Self::OtherValues { .. }
            | Self::BlankValues { .. }
            | Self::Overwrites { .. }
            | Self::RowsThere { .. }
            | Self::Others { .. }
            | Self::NameTaken { .. }
            | Self::InTheWay { .. }
            | Self::RowsInUse { .. }
            | Self::ZeroByte { .. }
            | Self::StrangeFile { .. }
            | Self::Destination { .. } => Cause::Destination,
            Self::NotInExcel { .. } => Cause::Workbook,
        }
    }
}

/// The group of an error of a run, as the record of the run has it.
#[must_use]
pub const fn cause(error: RunError) -> Cause {
    match error {
        RunError::Read(_) => Cause::File,
        RunError::NeedsValues(_)
        | RunError::Value(_)
        | RunError::NotUnique(..)
        | RunError::Several(..)
        | RunError::TooLarge(_) => Cause::Step,
        RunError::NeedsHeader => Cause::Questions,
        RunError::IsSource
        | RunError::Output(OutputError::NotADatabase | OutputError::Changed)
        | RunError::Server(PostgresError::Changed | PostgresError::Needed) => Cause::Destination,
        RunError::Server(PostgresError::Full) | RunError::Output(_) => Cause::Write,
        RunError::Server(_) => Cause::Server,
        RunError::Unsure => Cause::Unsure,
        RunError::Engine(_)
        | RunError::Waits
        | RunError::Unknown
        | RunError::Unclear
        | RunError::Broken
        | RunError::Random
        | RunError::Record => Cause::Program,
    }
}

/// How far a run goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Depth {
    /// It reads and compares, and stops before anything of the destination or of the records changes.
    Check,
    /// It saves.
    Save,
}

/// The record of the present run.
pub(crate) struct Book<'a> {
    runs: &'a Runs,
    /// `None` for a check, which leaves no record.
    id: Option<RunId>,
    pub(crate) record: Record,
}

impl<'a> Book<'a> {
    /// Writes the record of a run that starts. Nothing else happens before that.
    pub(crate) fn start(runs: &'a Runs, record: Record) -> Result<Self, RunError> {
        let id = runs.start(&record).map_err(|_| RunError::Record)?;
        let id = Some(id);
        Ok(Self { runs, id, record })
    }

    /// The record of a check. Nobody writes it.
    pub(crate) const fn quiet(runs: &'a Runs, record: Record) -> Self {
        let id = None;
        Self { runs, id, record }
    }

    pub(crate) fn write(&self) -> Result<(), RunError> {
        let Some(id) = &self.id else {
            return Ok(());
        };
        let written = self.runs.write(id, &self.record);
        written.map_err(|_| RunError::Record)
    }

    fn close(self, result: &Result<End, RunError>) {
        let (outcome, cause) = match result {
            Ok(End::Saved(_)) => (Outcome::Saved, None),
            Ok(End::NothingNew(_)) => (Outcome::NothingNew, None),
            Ok(End::Waits(decision)) => (Outcome::NeedsDecision, Some(decision.cause())),
            Err(error) if error.is_stopped() => (Outcome::Cancelled, None),
            Err(error) => (Outcome::Failed, Some(cause(*error))),
        };
        self.end(outcome, cause);
    }

    /// Completes the record.
    pub(crate) fn end(mut self, outcome: Outcome, cause: Option<Cause>) {
        self.record.outcome = outcome;
        self.record.cause = cause;
        self.record.ended = Some(Timestamp::now());
        self.record.temporary = None;
        written::clear(&mut self.record);
        // The destination is what it is, also when the disk is full now. [`tidy`] completes the record later.
        let _ = self.write();
    }
}

/// Reads the files, prepares all tables and saves them. It uses nothing that was prepared before without a proof that
/// it comes from the same file and the same decisions.
///
/// # Errors
///
/// When something is wrong or a person stopped it. The destination did not change then.
pub fn save(
    run: &Run,
    work: &Work,
    snapshot: &Snapshot,
    context: Context,
    target: Target<'_>,
) -> Result<End, RunError> {
    // The copy of a server is from the last look, and new rows can be there now.
    run.read_servers_again();
    let (path, reach);
    let (site, place) = match target.place {
        Place::File(place) => {
            let real = resolve(place);
            path = real.clone().unwrap_or_else(|_| place.clone());
            (real.map(|_| Site::File(&path)), path.clone().into())
        }
        Place::Server(server) => {
            reach = Reach::new(
                server,
                target.password,
                snapshot.recipe.id.to_string(),
                Some(work),
            );
            (Ok(Site::Server(&reach)), target.place.clone())
        }
    };
    // This run is the only one, so an open record is of a run that a crash ended.
    tidy_with(target.runs, site.ok())?;
    let record = Record::new(Timestamp::now(), place);
    let mut book = Book::start(target.runs, record)?;
    let result = site.map_err(RunError::from).and_then(|site| {
        let place = (site, target);
        job(
            run,
            work,
            (snapshot, context),
            place,
            &mut book,
            Depth::Save,
        )
    });
    match (&result, site) {
        (Ok(End::Waits(_)), _) => run.wait(),
        (Ok(End::Saved(_)), _) => {
            book.record.dictionary = Some(dictionary::write(snapshot, &book.record, target));
        }
        // This run did not write down what the tables are, but the one that saved them did.
        (Ok(End::NothingNew(_)), Ok(site)) => {
            let saved = last_saved(target.runs, site).ok().flatten();
            let written = saved.map(|saved| dictionary::write(snapshot, &saved, target));
            book.record.dictionary = written;
        }
        _ => {}
    }
    book.close(&result);
    result
}

/// What a run would do now.
#[derive(Clone, Debug)]
pub enum Trial {
    /// It would save these rows. Some questions only appear while the destination is written.
    Ready(Vec<(TableId, Count)>),
    /// The destination has these files already.
    NothingNew,
    /// A person must decide first.
    Waits(Decision),
}

/// Reads the files and prepares all tables as [`save`] does, and stops before the destination changes. It writes no
/// record, and it learns nothing for the next run.
///
/// # Errors
///
/// When something is wrong or a person stopped it.
pub fn check(
    run: &Run,
    work: &Work,
    snapshot: &Snapshot,
    context: Context,
    target: Target<'_>,
) -> Result<Trial, RunError> {
    run.read_servers_again();
    let (path, reach);
    let (site, place) = match target.place {
        Place::File(place) => {
            path = resolve(place)?;
            (Site::File(&path), path.clone().into())
        }
        Place::Server(server) => {
            reach = Reach::new(
                server,
                target.password,
                snapshot.recipe.id.to_string(),
                Some(work),
            );
            (Site::Server(&reach), target.place.clone())
        }
    };
    let mut book = Book::quiet(target.runs, Record::new(Timestamp::now(), place));
    let project = (snapshot, context);
    let end = job(run, work, project, (site, target), &mut book, Depth::Check)?;
    Ok(match end {
        End::Saved(saved) => Trial::Ready(saved.tables),
        End::NothingNew(_) => Trial::NothingNew,
        End::Waits(decision) => Trial::Waits(decision),
    })
}

fn job(
    run: &Run,
    work: &Work,
    (snapshot, context): (&Snapshot, Context),
    (site, target): (Site<'_>, Target<'_>),
    book: &mut Book<'_>,
    depth: Depth,
) -> Result<End, RunError> {
    if site.file().is_none() != snapshot.recipe.is_on_server() {
        return Err(RunError::Unknown);
    }
    let questions = snapshot.checked.waiting(&snapshot.recipe);
    if questions > 0 {
        return Ok(End::Waits(Decision::Questions(questions)));
    }
    let files = snapshot.recipe.files().zip(site.file());
    if let Some(place) = site.file()
        && is_source(snapshot, place)
    {
        return Err(RunError::IsSource);
    }
    let way = snapshot.recipe.way();
    let there = if let Some((format, place)) = files {
        let recipe = snapshot.checked.usable(&snapshot.recipe);
        let tables = tables(recipe, |id| snapshot.checked.tables.get(&id), |_, _| 0);
        match written::before(&tables, (place, format), target)? {
            Ok(mark) => mark.map(|mark| There {
                mark: Some(mark.as_str().to_owned()),
                is_ours: true,
            }),
            Err(decision) => return Ok(End::Waits(decision)),
        }
    } else {
        site.there(way)?
    };
    let keeps_rows = files.is_none() && way != Way::Replace;
    // A database that is not there anymore has nobody who expects its form.
    let (last, known) = match &there {
        None => (None, None),
        Some(_) if keeps_rows => last_inside(target.runs, site)?,
        Some(_) => (last_saved(target.runs, site)?, None),
    };
    let known = known.as_ref();
    let mut kept = match (&there, &last) {
        (Some(there), Some(last)) if keeps_rows && there.is_ours => {
            Some(Kept { site, last, known })
        }
        _ => None,
    };
    let mark = there.as_ref().and_then(|there| there.mark.as_deref());
    if there.is_some() && kept.is_none() && files.is_none() {
        let mark = mark.ok_or(OutputError::InUse)?;
        if let Some(decision) = asks_to_replace(mark, last.as_ref(), (site, target))? {
            return Ok(End::Waits(decision));
        }
    }
    let mut is_made_again = false;
    if kept.is_some() {
        let recipe = snapshot.checked.usable(&snapshot.recipe);
        if let Some(table) = loads::needs_key(recipe) {
            return Ok(End::Waits(Decision::NeedsKey { table }));
        }
        if !loads::knows_all(recipe, known) {
            let mark = mark.ok_or(OutputError::InUse)?;
            if target.accepted.database.as_deref() != Some(mark) {
                return Ok(End::Waits(Decision::Destination {
                    mark: mark.to_owned(),
                    changed: true,
                    others_stay: site.others_stay(target.runs)?,
                }));
            }
            kept = None;
            is_made_again = true;
        }
    }
    let read = read(
        run,
        work,
        snapshot,
        context,
        (target.accepted, kept.is_some()),
    )?;
    let read = match read {
        Ok(read) => read,
        Err(decision) => return Ok(End::Waits(decision)),
    };
    let content = read.content(snapshot)?;
    if let Some(mark) = mark
        && let Some(last) = &last
        && last.mark.as_deref() == Some(mark)
        && last.content.as_ref() == Some(&content)
        && let Some(learned) = read.as_before(&snapshot.private)
    {
        return Ok(End::NothingNew(learned));
    }
    book.record.content = Some(content.clone());
    let mut areas = read.areas();
    // Someone can change a row of the database after this moment. The database proves all references at the end.
    if let Some(database) = kept {
        match kept::read(work, snapshot, database)? {
            Ok(tables) => areas.kept = tables,
            Err(table) => {
                let mark = mark.ok_or(OutputError::InUse)?;
                if target.accepted.database.as_deref() != Some(mark) {
                    return Ok(End::Waits(Decision::Structure {
                        table: Some(table),
                        longer: None,
                        mark: mark.to_owned(),
                    }));
                }
                kept = None;
                is_made_again = true;
            }
        }
    }
    let (finished, looks, described) = loop {
        let accepted = (target.accepted, &mut *book);
        let of_files = (&mut areas, &*read.files);
        let prepared = prepare(run, work, (snapshot, context), of_files, accepted)?;
        let (finished, looks) = match prepared {
            Ok(prepared) => prepared,
            Err(decision) => return Ok(End::Waits(decision)),
        };
        let described = describe(snapshot, &finished, (last.as_ref(), site))?;
        let different = kept.map(|kept| differs(kept, &described)).transpose()?;
        if let Some(different) = different.flatten() {
            let mark = mark.ok_or(OutputError::InUse)?;
            if target.accepted.database.as_deref() != Some(mark) {
                return Ok(End::Waits(Decision::Structure {
                    table: different.table,
                    longer: different.longer,
                    mark: mark.to_owned(),
                }));
            }
            kept = None;
            is_made_again = true;
            // The rows found partners that the new database will not have.
            if !std::mem::take(&mut areas.kept).is_empty() {
                continue;
            }
        }
        break (finished, looks, described);
    };
    if files.is_none()
        && kept.is_none()
        && !is_made_again
        && let Some(decision) =
            asks_about_numbers(&described, last.as_ref(), (site, target, &content))
    {
        return Ok(End::Waits(decision));
    }
    if depth == Depth::Check {
        return Ok(End::Saved(Saved {
            tables: counts(&finished),
            learned: read.learned(&finished, looks),
        }));
    }
    let names = finished.values().map(|table| table.name.clone());
    // The screen can still show rows of the tables between the steps.
    let names: Vec<String> = names.chain(areas.made()).collect();
    keep_finished(work, &names)?;
    book.record.other_form = read.with_other_form(&snapshot.recipe);
    let tables = (&*described, &finished);
    if let Some((format, place)) = files {
        let place = (place, format);
        let learn = || read.learned(&finished, looks);
        let known = (last.as_ref(), target);
        let written = written::write((run, work), place, tables, known, book, learn)?;
        return Ok(match written {
            Ok(learned) => End::Saved(Saved {
                tables: counts(&finished),
                learned,
            }),
            Err(decision) => End::Waits(decision),
        });
    }
    run.go(State::Saving);
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let loads = Loads::new(work, recipe, &areas, &read, tables)?;
    if let Some(kept) = kept {
        let answers = (target.accepted, &*content);
        let tables = (tables, loads);
        let put = match site {
            Site::File(place) => {
                let kept = (place, kept.last, kept.known);
                inside::put(work, recipe, tables, kept, answers, book)?
            }
            Site::Server(reach) => server::put(work, recipe, tables, (reach, kept), answers, book)?,
        };
        return Ok(match put {
            Put::Waits(decision) => End::Waits(decision),
            Put::Nothing => End::NothingNew(read.learned(&finished, looks)),
            Put::Saved => End::Saved(Saved {
                tables: counts(&finished),
                learned: read.learned(&finished, looks),
            }),
        });
    }
    let inside = match &there {
        Some(_) => last_inside(target.runs, site)?,
        None => (None, None),
    };
    // Nobody knows the numbers of a database that no run made.
    let is_unknown = there.is_some() && inside.1.is_none();
    let mut numbering = loads.number(site, tables, (inside.0.as_ref(), inside.1.as_ref()))?;
    for table in &mut book.record.tables {
        let numbering = numbering.get(&table.table);
        let is_new =
            |numbering: &Numbering| numbering.is_new || is_unknown && numbering.highest > 0;
        table.new_numbers = numbering.is_some_and(is_new);
    }
    book.record.loaded = loads.all(&numbering);
    let place = match site {
        Site::File(place) => place,
        Site::Server(reach) => {
            let known = (last.as_ref(), target);
            let waits = server::replace(work, tables, (loads, numbering), reach, known, book)?;
            return Ok(match waits {
                Some(decision) => End::Waits(decision),
                None => End::Saved(Saved {
                    tables: counts(&finished),
                    learned: read.learned(&finished, looks),
                }),
            });
        }
    };
    let beside = match &there {
        Some(_) => beside_others(target.runs, place)?,
        None => None,
    };
    if let Some(old) = beside {
        let known = (last.as_ref(), target, &*content);
        let waits = make_again(work, tables, (loads, numbering), (place, old), known, book)?;
        return Ok(match waits {
            Some(decision) => End::Waits(decision),
            None => End::Saved(Saved {
                tables: counts(&finished),
                learned: read.learned(&finished, looks),
            }),
        });
    }
    // Its name is in the record before the file is there, so a crash cannot leave a file that nobody knows.
    let temporary = unfinished(place)?;
    book.record.temporary = Some(temporary.clone());
    book.write()?;
    let mut writer = Writer::new(place, &temporary)?;
    if let Found::Database(mark) = writer.before()
        && let Some(decision) = asks_to_replace(mark.as_str(), last.as_ref(), (site, target))?
    {
        return Ok(End::Waits(decision));
    }
    write(work, tables, &mut numbering, &mut writer)?;
    drop(numbering);
    loads.close()?;
    let ready = writer.finish()?;
    book.record.structure = structure(&described, site);
    book.record.number = ready.mark().number();
    book.record.mark = Some(ready.mark().as_str().to_owned());
    book.write()?;
    let learned = read.learned(&finished, looks);
    // After this moment the new database is there, so nothing can stop or fail anymore.
    work.check()?;
    ready.replace()?;
    Ok(End::Saved(Saved {
        tables: counts(&finished),
        learned,
    }))
}

fn counts(finished: &BTreeMap<TableId, Finished>) -> Vec<(TableId, Count)> {
    let tables = finished.iter();
    tables.map(|(id, table)| (*id, table.count)).collect()
}

/// Whether the project reads what is at the place, or would read it in its next run.
pub(crate) fn is_source(snapshot: &Snapshot, place: &Path) -> bool {
    let same = |source: &Path| resolve(source).is_ok_and(|source| source == place);
    // The next run would read a database or a table that is in a folder of the project as one more file.
    let name = place.file_name().and_then(|name| name.to_str());
    let is_read = name.is_some_and(folder::is_read);
    let around = |folder: &Path| {
        let folder = folder.canonicalize().ok();
        is_read && folder.is_some() && folder.as_deref() == place.parent()
    };
    let mut places = snapshot.private.places.values().filter_map(Place::file);
    places.any(|source| same(source) || around(source))
        || (snapshot.recipe.files().is_some() && written::has_source(snapshot, place))
}

/// A file of a table: its source, its name when the source is a folder, and what the run read from it.
pub(crate) type FileOfTable<'a> = (SourceId, Option<&'a str>, &'a ReadFile);

/// What a run read.
pub(crate) struct Files {
    files: Vec<ReadArea>,
    folders: Vec<(SourceId, Vec<FolderFile>)>,
}

impl Files {
    /// What the run read from each file.
    pub(crate) fn files(&self) -> &[ReadArea] {
        &self.files
    }

    /// Its rows, for the tables.
    pub(crate) fn areas(&self) -> Areas {
        let files = self.files.iter();
        Areas {
            files: files.map(|file| (file.area, file.found.clone())).collect(),
            ..Areas::default()
        }
    }

    /// The files of a table of files, in the order of their rows.
    pub(crate) fn of_area(
        &self,
        recipe: &Recipe,
        area: AreaId,
    ) -> Result<Vec<FileOfTable<'_>>, RunError> {
        let mut sources = recipe.sources.iter();
        let source = sources.find(|source| source.areas.iter().any(|known| known.id == area));
        let source = source.ok_or(RunError::Unknown)?.id;
        let read = self.files.iter().find(|read| read.area == area);
        let files = read.ok_or(RunError::Unknown)?.files.iter();
        let files = files.map(|file| {
            let mut folders = self.folders.iter().filter(|(id, _)| *id == source);
            let named = folders.find_map(|(_, files)| {
                let found = files.iter().find(|known| known.hash == file.hash)?;
                Some(found.name.as_str())
            });
            (source, named, file)
        });
        Ok(files.collect())
    }

    /// A hash of everything that decides the content of the tables.
    fn content(&self, snapshot: &Snapshot) -> Result<String, RunError> {
        let recipe = serde_json::to_vec(&*snapshot.recipe).map_err(|_| RunError::Unknown)?;
        let values = serde_json::to_vec(&snapshot.private.values).map_err(|_| RunError::Unknown)?;
        let mut parts = vec![
            env!("CARGO_PKG_VERSION").as_bytes().to_vec(),
            vec![DATABASE, FILES],
            recipe,
            values,
        ];
        for file in &self.files {
            parts.push(file.area.to_string().into_bytes());
            parts.push(file.hash.clone().into_bytes());
        }
        let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        Ok(cache::name("run", &parts))
    }

    /// The same files with the measures of the last run. `None` when a file is not the one that the project knows.
    fn as_before(&self, private: &Private) -> Option<Learned> {
        let mut folders = self.folders.clone();
        for (source, files) in &mut folders {
            let known = private.folders.get(source)?;
            for file in files.iter_mut().filter(|file| !file.out) {
                let known = known.iter().find(|known| known.hash == file.hash)?;
                for (area, shape) in &mut file.shapes {
                    shape.shares.clone_from(&known.shapes.get(area)?.shares);
                }
            }
        }
        let in_folder = |area: AreaId| {
            let mut files = folders.iter().flat_map(|(_, files)| files);
            files.any(|file| file.shapes.contains_key(&area))
        };
        let mut files = self.files.clone();
        for read in files.iter_mut().filter(|read| !in_folder(read.area)) {
            let known = private.shapes.get(&read.area)?;
            if known.hash != read.hash {
                return None;
            }
            for file in &mut read.files {
                file.shares.clone_from(&known.shares);
            }
        }
        Some(Learned {
            files,
            folders,
            shares: private.tables.clone(),
            looks: private.looks.clone(),
        })
    }

    /// The sources that have a file with the known columns in another order, or written in another way.
    fn with_other_form(&self, recipe: &Recipe) -> Vec<SourceId> {
        let has_other_form = |area: AreaId| {
            let mut read = self.files.iter().filter(|read| read.area == area);
            read.any(|read| read.changed.iter().any(|file| file.has_other_form))
        };
        let sources = recipe.sources.iter();
        sources
            .filter(|source| source.areas.iter().any(|area| has_other_form(area.id)))
            .map(|source| source.id)
            .collect()
    }

    /// What the next run compares with, when this one ends well.
    fn learned(
        mut self,
        finished: &BTreeMap<TableId, Finished>,
        looks: BTreeMap<AreaId, Looks>,
    ) -> Learned {
        let shares = self.measured(finished);
        let Self { files, folders } = self;
        Learned {
            files,
            folders,
            shares,
            looks,
        }
    }

    /// Writes down how much of each file the tables could use, and gives the same for the tables.
    fn measured(&mut self, finished: &BTreeMap<TableId, Finished>) -> BTreeMap<TableId, Share> {
        for (table, finished) in finished {
            for (area, place, share) in finished.measured.files() {
                let read = self.files.iter_mut().find(|read| read.area == area);
                let Some(file) = read.and_then(|read| read.files.get_mut(place)) else {
                    continue;
                };
                file.shares.insert(*table, share.clone());
                let mut kept = self.folders.iter_mut().flat_map(|(_, files)| files);
                let shape = kept
                    .find(|kept| kept.hash == file.hash && kept.shapes.contains_key(&area))
                    .and_then(|kept| kept.shapes.get_mut(&area));
                if let Some(shape) = shape {
                    shape.shares.insert(*table, share.clone());
                }
            }
        }
        let tables = finished.iter();
        tables
            .map(|(id, table)| (*id, table.measured.table.clone()))
            .collect()
    }
}

/// Opens every file that a table needs, and compares it with the last time. `keeps` says that the database keeps the
/// rows of files that are not there anymore.
pub(crate) fn read(
    run: &Run,
    work: &Work,
    snapshot: &Snapshot,
    context: Context,
    (accepted, keeps): (&Accepted, bool),
) -> Result<Result<Files, Decision>, RunError> {
    let mut used: BTreeSet<AreaId> = BTreeSet::new();
    let needed = needed(&snapshot.recipe);
    for table in &snapshot.recipe.tables {
        if let Input::Areas { areas, .. } = &table.input {
            used.extend(areas);
        }
    }
    let mut files = Vec::with_capacity(used.len());
    let mut folders = Vec::new();
    for source in &snapshot.recipe.sources {
        let Some(first) = source.areas.iter().find(|area| used.contains(&area.id)) else {
            continue;
        };
        if source.folder {
            let needs = Needs {
                areas: &used,
                columns: &needed,
                looks: &snapshot.private.looks,
                accepted,
                keeps,
            };
            match folder::read(run, work, (snapshot, source), context, needs)? {
                Ok(read) => {
                    files.extend(read.areas);
                    folders.push((source.id, read.files));
                }
                Err(decision) => return Ok(Err(decision)),
            }
            continue;
        }
        let failed = |error: RunError| match error {
            RunError::Read(problem) if !error.is_stopped() => Ok(Err(Decision::File {
                source: source.id,
                error: problem,
            })),
            RunError::Server(problem) if !error.is_stopped() => Ok(Err(Decision::Server {
                source: source.id,
                error: problem,
            })),
            _ => Err(error),
        };
        let mut opened = match open(run, snapshot, source, context.limits) {
            Ok(opened) => opened,
            Err(error) => return failed(error),
        };
        let hash = opened.hash().to_owned();
        let shape = |area: &Area| snapshot.private.shapes.get(&area.id);
        let seen = (opened.letters(), hash.as_str());
        if let Some(decision) = letters(source.id, shape(first), seen, accepted) {
            return Ok(Err(decision));
        }
        let placed = match opened.areas(work, &wanted(snapshot, source)) {
            Ok(placed) => placed,
            Err(error) => return failed(error),
        };
        let first_new = files.len();
        for (area, placed) in source.areas.iter().zip(placed) {
            if !used.contains(&area.id) {
                continue;
            }
            let found = match placed {
                Placed::Found(found) => *found,
                Placed::Missing => return Ok(Err(Decision::NoTable(area.id))),
                Placed::Unclear => return Ok(Err(Decision::Unclear(area.id))),
            };
            let (recipe, of_file) = (&snapshot.recipe, (area, &found));
            let missing = Missing {
                needed: &needed,
                looks: snapshot.private.looks.get(&area.id),
                hash: &hash,
                accepted,
            };
            // The last file did not have this month either.
            let is_no_news = |column: &AreaColumn| {
                let has = |shape: &Shape| area.has(column.id, &shape.headers);
                can_be_absent(recipe, area.id, column.id)
                    && shape(area).is_some_and(|shape| !has(shape))
            };
            let mut asked = no_columns(work, recipe, context, of_file, missing, is_no_news)?;
            if asked.is_none() {
                asked = new_columns(work, recipe, context, of_file)?;
            }
            if let Some(decision) = asked {
                return Ok(Err(decision));
            }
            if let Some(decision) = size(area.id, shape(area), (&found, &hash), accepted) {
                return Ok(Err(decision));
            }
            let is_changed = shape(area).is_some_and(|shape| shape.hash != hash || shape.unsaved);
            let changed = is_changed.then(|| Changed {
                file: None,
                hash: hash.clone(),
                found: found.clone(),
                before: shape(area).map_or_else(BTreeMap::new, |shape| shape.shares.clone()),
                has_other_form: shape(area).is_some_and(|shape| has_other_form(shape, &found)),
            });
            files.push(ReadArea {
                area: area.id,
                files: vec![ReadFile::new(&hash, &found)],
                found,
                hash: hash.clone(),
                changed: changed.into_iter().collect(),
                has_lost: false,
            });
        }
        let found: Vec<&FoundArea> = files[first_new..].iter().map(|file| &file.found).collect();
        let before: Vec<&Shape> = shape(first).into_iter().collect();
        if let Some(decision) = sheets(source.id, (&found, &hash), &before, true, accepted) {
            return Ok(Err(decision));
        }
    }
    Ok(Ok(Files { files, folders }))
}

/// The finished tables, and how the values of the files are written.
pub(crate) type Prepared = (BTreeMap<TableId, Finished>, BTreeMap<AreaId, Looks>);

/// A table with its final types in the working data.
pub(crate) struct Finished {
    /// The working table.
    pub(crate) name: String,
    pub(crate) kinds: Vec<ColumnType>,
    /// The digits of the longest number of each column.
    pub(crate) digits: Vec<u8>,
    pub(crate) count: Count,
    /// The rows of each stage that made it.
    pub(crate) stages: Vec<Rows>,
    pub(crate) measured: Measured,
}

/// Asks when rows do not repeat what the table of a split says, and nobody said yet what happens then.
fn conflicts(
    work: &Work,
    decisions: tables::Decisions<'_>,
    areas: &Areas,
    id: TableId,
) -> Result<Option<Decision>, RunError> {
    let Some((table, step, found)) = tables::exceptions(work, decisions, areas, id)? else {
        return Ok(None);
    };
    let mut steps = decisions.0.tables.iter().flat_map(|table| &table.steps);
    let is_open = steps.any(|known| {
        known.id == step
            && matches!(
                known.action,
                Action::Split {
                    conflicts: None,
                    ..
                }
            )
    });
    let (rows, filled) = (found.conflicts, found.filled);
    Ok(
        (is_open && rows + filled > 0).then_some(Decision::Conflicts {
            table,
            step,
            rows,
            filled,
        }),
    )
}

pub(crate) fn prepare(
    run: &Run,
    work: &Work,
    (snapshot, context): (&Snapshot, Context),
    (areas, files): (&mut Areas, &[ReadArea]),
    (accepted, book): (&Accepted, &mut Book<'_>),
) -> Result<Result<Prepared, Decision>, RunError> {
    run.go(State::Preparing);
    let Snapshot {
        recipe,
        checked,
        private,
    } = snapshot;
    let decisions = snapshot.decisions();
    let known = |id: TableId| {
        let mut tables = checked.usable(recipe).tables.iter();
        tables.find(|table| table.id == id).ok_or(RunError::Unknown)
    };
    let mut counted = Vec::with_capacity(checked.order.len());
    // A run prepares its rows again when it learns that the old database cannot stay.
    book.record.tables.clear();
    for id in &checked.order {
        finish_read(work, decisions, areas, *id)?;
        let (stages, count) = match chain(work, decisions, areas, *id)?.whole() {
            Ok(counted) => counted,
            Err(RunError::NotUnique(step, rows)) => {
                let table = *id;
                return Ok(Err(Decision::NotUnique { table, step, rows }));
            }
            Err(RunError::Several(step, rows)) => {
                let table = *id;
                return Ok(Err(Decision::Several { table, step, rows }));
            }
            Err(RunError::TooLarge(step)) => {
                return Ok(Err(Decision::TooLarge { table: *id, step }));
            }
            Err(error) => return Err(error),
        };
        if let Some(decision) = conflicts(work, decisions, areas, *id)? {
            return Ok(Err(decision));
        }
        book.record.tables.push(TableCount {
            table: *id,
            name: known(*id)?.name.clone(),
            read: count.read,
            saved: count.saved,
            joined: count.joined,
            set_aside: count.set_aside,
            removed: count.removed,
            rows: count.rows,
            added: 0,
            changed: None,
            new_numbers: false,
            guarded: 0,
            as_text: Vec::new(),
        });
        counted.push((*id, stages, count));
    }
    let mut shares = BTreeMap::new();
    let mut looks = BTreeMap::new();
    for (id, stages, count) in &counted {
        let plans = (0..stages.len()).map(|stage| plan(decisions, areas, *id, stage));
        let plans = plans.collect::<Result<Vec<_>, _>>()?;
        if let Some(decision) = other_way(work, &plans, private, files, accepted)? {
            return Ok(Err(decision));
        }
        let measured = measure(work, (&plans, stages), count, files)?;
        let table = Compared {
            id: *id,
            plans: &plans,
            measured: &measured,
            read: files,
            this_year: context.this_year,
        };
        if let Some(decision) = less_fits(work, decisions, table, accepted)? {
            return Ok(Err(decision));
        }
        if let Some(first) = plans.first() {
            let decision = other_look(work, (recipe, first), files, accepted, &mut looks)?;
            if let Some(decision) = decision {
                return Ok(Err(decision));
            }
        }
        shares.insert(*id, measured);
    }
    let mut stops = counted
        .iter()
        .filter_map(|(id, stages, _)| Some((*id, stop(stages)?)));
    if let Some((table, stop)) = stops.next() {
        let Stop { step, rows, .. } = stop;
        return Ok(Err(if stop.by_rule {
            Decision::Rule { table, step, rows }
        } else {
            Decision::Misfits { table, step, rows }
        }));
    }
    run.go(State::Checking);
    let ended = end_all(work, decisions, areas, counted)?;
    for (id, table) in &ended {
        let mut records = book.record.tables.iter_mut();
        if let Some(record) = records.find(|record| record.table == *id) {
            record.saved = table.count.saved;
            record.joined = table.count.joined;
            record.set_aside = table.count.set_aside;
            record.rows = table.count.rows;
            record.added = table.count.added;
        }
        let measured = shares.entry(*id).or_default();
        let own = (*id, table);
        if let Some(decision) = partners(work, decisions, own, files, measured, accepted)? {
            return Ok(Err(decision));
        }
    }
    let mut finished = BTreeMap::new();
    for (id, ended) in ended {
        let Ended {
            stages,
            count,
            table,
            ..
        } = ended;
        let name = table.table;
        let columns = &checked.tables.get(&id).ok_or(RunError::Unknown)?.last;
        if let Some(Key::Columns { columns: key }) = &known(id)?.key {
            let rows = repeated(work, &name, columns, key)?;
            if rows > 0 {
                return Ok(Err(Decision::Key { table: id, rows }));
            }
        }
        let kinds: Vec<ColumnType> = columns.iter().map(|column| column.kind).collect();
        let exact = |place: &usize| matches!(kinds.get(*place), Some(ColumnType::Decimal { .. }));
        let exact: Vec<usize> = (0..kinds.len()).filter(exact).collect();
        let mut all = vec![0; kinds.len()];
        for (place, found) in exact.iter().zip(digits(work, &name, &exact)?) {
            if let Some(digits) = all.get_mut(*place) {
                *digits = found;
            }
        }
        let table = Finished {
            name,
            kinds,
            digits: all,
            count,
            stages,
            measured: shares.remove(&id).unwrap_or_default(),
        };
        finished.insert(id, table);
    }
    Ok(Ok((finished, looks)))
}

pub(crate) fn write(
    work: &Work,
    (described, finished): (&[Table], &BTreeMap<TableId, Finished>),
    numbering: &mut BTreeMap<TableId, Numbering>,
    writer: &mut Writer,
) -> Result<(), RunError> {
    for table in described {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        let numbers = numbering.get_mut(&table.id);
        fill(work, ready, numbers, writer.table(table)?)?;
    }
    Ok(())
}

/// What takes the rows of a table.
pub(crate) trait RowWriter {
    /// Writes a row. `unsaid` has the places of the columns that its file does not have.
    fn row(&mut self, cells: &[Option<&str>], unsaid: Option<&str>) -> Result<(), RunError>;

    /// Writes a row of a table with generated numbers.
    fn numbered(&mut self, number: i64, cells: &[Option<&str>]) -> Result<(), RunError>;

    /// Ends the table, and gives the count of its rows.
    fn finish(self) -> Result<u64, RunError>;
}

impl RowWriter for TableWriter<'_> {
    fn row(&mut self, cells: &[Option<&str>], unsaid: Option<&str>) -> Result<(), RunError> {
        Ok(self.row(cells, unsaid)?)
    }

    fn numbered(&mut self, number: i64, cells: &[Option<&str>]) -> Result<(), RunError> {
        Ok(self.numbered(number, cells, None)?)
    }

    fn finish(self) -> Result<u64, RunError> {
        Ok(self.finish()?)
    }
}

/// Writes all rows of a finished table, with their numbers when the table has generated ones.
pub(crate) fn fill(
    work: &Work,
    ready: &Finished,
    mut numbers: Option<&mut Numbering>,
    mut rows: impl RowWriter,
) -> Result<(), RunError> {
    let mut position = 0;
    texts::<RunError>(work, &ready.name, &ready.kinds, |cells| {
        match &mut numbers {
            Some(numbers) => rows.numbered(numbers.at(position)?, cells)?,
            None => rows.row(cells, None)?,
        }
        position += 1;
        Ok(())
    })?;
    if rows.finish()? != ready.count.rows {
        return Err(RunError::Unknown);
    }
    Ok(())
}

/// Looks if the destination has what a run wrote. Its number stays when somebody changed the database since then.
fn has_result(record: &Record, site: Option<Site<'_>>) -> Result<bool, RunError> {
    let Some(place) = record.destination.file() else {
        return server::has_result(record, site);
    };
    if let Some(format) = record.files {
        return Ok(written::has_result(record, (place, format))?);
    }
    if let Some(number) = record.number {
        let sign = sign(place)?;
        return Ok(sign.is_some_and(|sign| sign.is_ours && sign.number == number));
    }
    let found = look(place)?;
    Ok(matches!(&found, Found::Database(mark) if record.mark.as_deref() == Some(mark.as_str())))
}

/// Puts the records in order that a crash left open, or that say less than what happened: it removes the unfinished
/// file, and looks if the destination has the new database. Only the next save can ask a server, so until then nobody
/// knows if it has the tables. No run of the project can be active.
///
/// # Errors
///
/// When the records cannot be read or written. The next time tries it again.
pub fn tidy(runs: &Runs) -> Result<(), RunError> {
    tidy_with(runs, None)
}

/// When the last run saved in a place. The records name the real place of a file, without links, so the place is
/// compared in that form.
///
/// # Errors
///
/// When the records cannot be read.
pub fn last_saved_at(runs: &Runs, place: &Place) -> Result<Option<Timestamp>, RunError> {
    let real = match place {
        Place::File(file) => resolve(file).map_or_else(|_| place.clone(), Place::from),
        Place::Server(_) => place.clone(),
    };
    let saved = runs.last_saved_in(&real).map_err(|_| RunError::Record)?;
    Ok(saved.and_then(|run| run.ended))
}

pub(crate) fn tidy_with(runs: &Runs, site: Option<Site<'_>>) -> Result<(), RunError> {
    for (id, mut record) in runs.last(usize::MAX).map_err(|_| RunError::Record)? {
        let is_open = record.outcome == Outcome::Started;
        let is_finished = matches!(record.outcome, Outcome::Saved | Outcome::NothingNew);
        // A run that got this far could have changed the destination, and then failed to say so.
        let could_save = record.mark.is_some() || record.number.is_some();
        if is_finished || !(is_open || could_save) {
            let aside = record.aside.clone();
            written::recover(&record);
            written::clear(&mut record);
            if record.aside != aside {
                runs.write(&id, &record).map_err(|_| RunError::Record)?;
            }
            continue;
        }
        written::recover(&record);
        if let Some(temporary) = record.temporary.take() {
            // A disk that is not connected now does not come back only for this.
            let _ = remove_temporary(&temporary);
        }
        let there = could_save.then(|| has_result(&record, site));
        if matches!(there, Some(Ok(true))) {
            record.outcome = Outcome::Saved;
            record.cause = None;
        } else {
            if is_open {
                let is_unsure = record.destination.server().is_some() && could_save;
                record.outcome = Outcome::Failed;
                record.cause = Some(if is_unsure {
                    Cause::Unsure
                } else {
                    Cause::Program
                });
            }
            // The answer does not change anymore. A place that cannot be seen now is looked at the next time.
            if matches!(there, Some(Ok(_))) {
                record.mark = None;
                record.number = None;
                if record.cause == Some(Cause::Unsure) {
                    record.cause = Some(Cause::Server);
                }
            } else if !is_open {
                continue;
            }
        }
        written::clear(&mut record);
        runs.write(&id, &record).map_err(|_| RunError::Record)?;
    }
    Ok(())
}
