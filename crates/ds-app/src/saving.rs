//! Commands that save the open project into a database, and what a screen shows about it.

use crate::changes::set_key;
use crate::destination::{DestinationKind, chosen, decided, place, written};
use crate::projects::{FilePath, Nothing};
use crate::server::{ServerInput, ServerView};
use crate::session::{KeyLook, SaveRequest, Session, State, Subject};
use crate::view::{
    AreaDoubt, BlanksChoice, ColumnKind, Feature, KeyChoice, Language, OthersChoice, RunCause,
    RunOutcome, ThingKind, WayChoice,
};
use crate::{App, Folders, Problem, view};
use ds_output::compared::Other;
use ds_output::files::Misfit;
use ds_postgres::{Purpose, connect, never};
use ds_project::runs::{Cause, Dictionary};
use ds_project::secrets::Secrets;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId};
use ds_recipe::place::Place;
use ds_recipe::private::{Portion, Private};
use ds_recipe::recipe::{Action, Destination, Input, Key, Recipe, Way};
use ds_run::evidence::KeyFacts;
use ds_run::save::Decision;
use ds_run::settle::settle;
use ds_run::{Difference, More, RunError, Same, Unlike, has_rows_of_files};
use serde::{Deserialize, Serialize};

/// How many runs a screen shows.
const RUNS: usize = 20;

/// How the project is saved, and what happened before.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SavingView {
    /// What a run makes.
    pub kind: DestinationKind,
    /// The file, or the folder of the files.
    pub place: String,
    /// True when a person chose the place, or a run used it already.
    pub chosen: bool,
    /// The server, when the tables go to one and a person said which.
    pub server: Option<ServerView>,
    /// What a run does with a database that is already there.
    pub way: WayChoice,
    /// True when each table has a key or a proposal, so a run can start.
    pub ready: bool,
    /// The tables of the database.
    pub tables: Vec<TableKeyView>,
    /// What the last run needs. The database did not change.
    pub decision: Option<DecisionView>,
    /// The number of that decision, when a person can accept it, or go on without the file that it is about.
    pub asked: Option<u64>,
    /// Why the last run failed. The database did not change.
    pub problem: Option<Problem>,
    /// The last runs, with the newest first.
    pub runs: Vec<RunView>,
}

/// What names each row of a table.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TableKeyView {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The key, or nothing while the app looks for one.
    pub key: Option<KeyView>,
    /// True when the key is a decision, and false when it is a proposal.
    pub chosen: bool,
    /// Rows with the key of an earlier row, when they are counted.
    pub repeated: Option<u64>,
    /// Why nobody can count them.
    pub problem: Option<Problem>,
    /// True when a step puts rows of several files together. A run can only add to the table with columns as its key.
    pub joins: bool,
    /// What happens with rows that have other values in the database, when a person decided it.
    pub others: Option<OthersChoice>,
    /// What happens with a value of the database when the cell of the files is empty, when a person decided it.
    pub blanks: Option<BlanksChoice>,
}

/// A key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum KeyView {
    /// Columns of the table.
    Columns {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// A number that the app gives.
    Generated {
        /// The name of its column, when it is decided.
        name: Option<String>,
    },
}

/// Something that other people made in the database and that does not fit the new tables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct OtherView {
    /// What it is.
    pub kind: ThingKind,
    /// Its name.
    pub name: String,
    /// True when it goes away. Otherwise it stays, and does not work as before.
    pub is_lost: bool,
}

impl From<&Other> for OtherView {
    fn from(other: &Other) -> Self {
        Self {
            kind: other.kind.into(),
            name: other.name.clone(),
            is_lost: other.is_lost,
        }
    }
}

/// A cell that is not the same in the database and in the files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DifferenceView {
    /// The values that name its row.
    pub key: Vec<NamedCell>,
    /// The column of the cell.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// Its value in the database.
    pub database: Option<String>,
    /// Its value in the files.
    pub files: Option<String>,
}

/// The value of a column that names a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct NamedCell {
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// The value.
    pub value: String,
}

impl From<&Difference> for DifferenceView {
    fn from(found: &Difference) -> Self {
        let named = |(column, value): &(ColumnId, String)| NamedCell {
            column: *column,
            value: value.clone(),
        };
        Self {
            key: found.key.iter().map(named).collect(),
            column: found.column,
            database: found.database.clone(),
            files: found.files.clone(),
        }
    }
}

/// Something that a run needs from a person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DecisionView {
    /// Guesses without an answer.
    Questions {
        /// How many.
        count: usize,
    },
    /// A file is not there or cannot be read.
    File {
        /// The file.
        #[cfg_attr(test, ts(as = "String"))]
        source: SourceId,
        /// Why.
        problem: Problem,
    },
    /// The letters of a file are of another encoding than the project reads. A person can accept it.
    Letters {
        /// The file.
        #[cfg_attr(test, ts(as = "String"))]
        source: SourceId,
        /// True when some letters are damaged.
        damaged: bool,
    },
    /// A file does not have a table of the project anymore.
    NoTable {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
    },
    /// Several tables of a file can be the one of the project.
    Unclear {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
    },
    /// A file does not have columns that the project uses.
    NoColumns {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The names of the columns.
        columns: Vec<String>,
        /// A new column that can be one of the missing ones. Only a person can say it.
        same: Option<SameView>,
        /// True when a person can accept that the file does not have them.
        #[serde(rename = "canMiss")]
        can_miss: bool,
    },
    /// A file has new columns beside others that become rows. Only a person can say if they become rows too.
    NewColumns {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The headers of the new columns.
        columns: Vec<String>,
        /// The header of a column that becomes rows.
        beside: String,
        /// Some values of the first new one.
        examples: Vec<String>,
    },
    /// A file has far fewer rows than the last time. A person can accept it.
    FewRows {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The rows of the last time.
        before: u64,
        /// The rows now.
        now: u64,
    },
    /// A sheet has more rows outside of its tables. A person can accept it.
    RowsOutside {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The rows of the last time.
        before: u64,
        /// The rows now.
        now: u64,
    },
    /// A sheet has more tables. A person can accept it.
    MoreTables {
        /// The table of the file that the project has.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The tables of the last time.
        before: usize,
        /// The tables now.
        now: usize,
    },
    /// The file has sheets that nobody saw before. A person can accept it.
    MoreSheets {
        /// The file, or the folder.
        #[cfg_attr(test, ts(as = "String"))]
        source: SourceId,
        /// Their names.
        names: Vec<String>,
    },
    /// A step cannot use clearly more rows than the last time. A person can accept it.
    NoFit {
        /// The table of the file. `null` when the rows of several files are in question.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        area: Option<AreaId>,
        /// The table of the project.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// The rows of the last time.
        before: PortionView,
        /// The rows now.
        now: PortionView,
        /// Some of the values, when the step is about one value.
        examples: Vec<String>,
        /// What "yes" does with these values from now on. `null` when no type reads all of them in only one way.
        more: Option<MoreView>,
    },
    /// A far smaller part of the rows arrives in a table than the last time. A person can accept it.
    FewSaved {
        /// The table of the file. `null` when the rows of several files are in question.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        area: Option<AreaId>,
        /// The table of the project.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// What arrived the last time.
        before: PortionView,
        /// What arrives now.
        now: PortionView,
    },
    /// Rows refer to a row of another table that is not there. Somebody must say what happens then.
    NoPartner {
        /// The table of the rows.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The relation.
        #[cfg_attr(test, ts(as = "String"))]
        relation: RelationId,
        /// How many.
        rows: u64,
        /// Some of the values that the other table does not have.
        examples: Vec<String>,
    },
    /// Clearly more rows refer to a row of another table that is not there. A person can accept it.
    FewPartners {
        /// The table of the file. `null` when the rows of several files are in question.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        area: Option<AreaId>,
        /// The table of the rows.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The relation.
        #[cfg_attr(test, ts(as = "String"))]
        relation: RelationId,
        /// Rows without a partner the last time.
        before: PortionView,
        /// Rows without a partner now.
        now: PortionView,
        /// Some of the values that the other table does not have.
        examples: Vec<String>,
    },
    /// Values of a new file only fit the other order of the date, or the other decimal mark. A person can accept it.
    OtherWay {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The table of the project.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// True when the column can be read the other way from now on.
        #[serde(rename = "canTurn")]
        can_turn: bool,
    },
    /// Values of a new file are written in another way, although the steps can read them. A person can accept it.
    OtherLook {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// The table of the project.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The names of the columns.
        columns: Vec<String>,
        /// What is different.
        why: LookView,
        /// True when the column can be read the other way from now on.
        #[serde(rename = "canTurn")]
        can_turn: bool,
    },
    /// A file has rows of a kind that it did not have before. A person can accept it.
    Rows {
        /// The table of the file.
        #[cfg_attr(test, ts(as = "String"))]
        area: AreaId,
        /// What the rows can be.
        doubts: Vec<AreaDoubt>,
    },
    /// A question about one file of a folder.
    #[serde(rename_all = "camelCase")]
    InFolder {
        /// The folder.
        #[cfg_attr(test, ts(as = "String"))]
        source: SourceId,
        /// The name of the file.
        name: String,
        /// True when no run used a file with this name before.
        is_new: bool,
        /// True when the run can go on without the file.
        can_leave_out: bool,
        /// True when the run can go on with the file as it is.
        can_accept: bool,
        /// The question.
        #[cfg_attr(test, ts(type = "DecisionView"))]
        why: Box<Self>,
    },
    /// Files of a folder are not there anymore. A person can accept it.
    FilesGone {
        /// The folder.
        #[cfg_attr(test, ts(as = "String"))]
        source: SourceId,
        /// Their names.
        names: Vec<String>,
    },
    /// Values do not fit, and a step says that the run must stop then.
    Misfits {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// Rows with such a value.
        rows: u64,
    },
    /// A rule does not hold, and its step says that the run must stop then.
    Rule {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// Rows that do not pass.
        rows: u64,
    },
    /// Rows have the key of an earlier row.
    Key {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// How many.
        rows: u64,
    },
    /// A step looks in another table that has rows with the same key.
    NotUnique {
        /// The table of the step.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// Rows of the other table with the key of another one.
        rows: u64,
    },
    /// Several rows have a value for the same new cell of a step.
    Several {
        /// The table of the step.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// How many.
        rows: u64,
    },
    /// Rows do not repeat what the table of a step says about their key, and nobody said yet what happens then.
    Conflicts {
        /// The table of the step.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
        /// The columns of the key, in the table of the step.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        key: Vec<ColumnId>,
        /// Rows that say something else.
        rows: u64,
        /// Rows without a value that another row of the key has.
        filled: u64,
    },
    /// The result of a step would have too many rows, or a sum with too many digits.
    ResultTooLarge {
        /// The table of the step.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// The numbers of a column are longer than before, so the database would keep them as text. A person can accept it.
    LongNumbers {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// Other columns with the same change.
        more: usize,
    },
    /// The tables of the database are not like the ones of this run. A person can accept to make it again.
    Structure {
        /// The table, or nothing when the database has other tables.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        table: Option<TableId>,
        /// A column with longer numbers than the database can keep exact.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        longer: Option<ColumnId>,
    },
    /// Rows of the database have other values than the files. The table needs a choice.
    OtherValues {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// How many rows.
        rows: u64,
        /// One cell of each of the first ones.
        examples: Vec<DifferenceView>,
    },
    /// The files have empty cells where the database has a value. The table needs a choice.
    BlankValues {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// How many rows.
        rows: u64,
        /// The first of these cells.
        examples: Vec<DifferenceView>,
    },
    /// Somebody changed the database after the last run, and this run changes rows of it. A person can accept it.
    Overwrites {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// How many rows.
        rows: u64,
    },
    /// The database can have rows of a file already, and no key says which ones. A person can leave them out.
    RowsThere {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The file, or its folder.
        #[cfg_attr(test, ts(as = "String"))]
        source: SourceId,
        /// The name of the file in its folder.
        name: Option<String>,
        /// The rows that the file gives.
        rows: u64,
        /// How many of them the database has.
        there: u64,
        /// True when the file was saved before, and it gave other rows then.
        #[serde(rename = "wasLoaded")]
        was_loaded: bool,
        /// True when a person can add all of them, also the ones that are there.
        #[serde(rename = "canRepeat")]
        can_repeat: bool,
    },
    /// The rows of a table join rows of several files, so they need a key before a database can get more of them.
    NeedsKey {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
    },
    /// Things that other people made in the database do not fit the new tables. A person can accept it.
    Others {
        /// These things.
        things: Vec<OtherView>,
    },
    /// Other people made something in the database with a name that this project needs.
    NameTaken {
        /// The name.
        name: String,
    },
    /// The tables of the server must change, and things of other people use them.
    InTheWay {
        /// These things.
        things: Vec<OtherView>,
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
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// A workbook cannot have a table.
    NotInExcel {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// Why not.
        why: ExcelLimit,
        /// The column with a text that is too long.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        column: Option<ColumnId>,
    },
    /// The folder for the files has something that no run wrote.
    StrangeFile {
        /// Its name.
        name: String,
    },
    /// The place has another database. A person can accept to replace it.
    Destination {
        /// True when this project wrote it, and somebody changed it after that.
        changed: bool,
        /// True when only the tables of this project change.
        #[serde(rename = "othersStay")]
        others_stay: bool,
    },
}

/// What a workbook cannot have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ExcelLimit {
    /// The name of the table as the name of a sheet.
    Name,
    /// Two sheets with the same name.
    SameName,
    /// So many rows.
    Rows,
    /// So many columns.
    Columns,
    /// A text that is so long.
    Cell,
}

/// One run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    /// When it started, as `2026-01-31T08:00:00Z`.
    pub started: String,
    /// When it ended.
    pub ended: Option<String>,
    /// How it ended.
    pub outcome: RunOutcome,
    /// Why it did not save.
    pub cause: Option<RunCause>,
    /// What it made.
    pub kind: DestinationKind,
    /// The file, or the folder of the files.
    pub destination: String,
    /// The names of the sources whose columns came in another order, or with another writing, than before.
    pub other_form: Vec<String>,
    /// What happened with the page that says what the tables are, when the run saved them.
    pub dictionary: Option<DictionaryView>,
    /// The tables, when they were counted.
    pub tables: Vec<RunTableView>,
}

/// The page that says what the saved tables are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DictionaryView {
    /// It is with the tables.
    Written {
        /// The name of its file.
        name: String,
        /// Its folder, when it is not with the tables because they are on a server.
        folder: Option<String>,
    },
    /// It could not be written.
    Failed {},
}

impl From<Dictionary> for DictionaryView {
    fn from(dictionary: Dictionary) -> Self {
        match dictionary {
            Dictionary::Written { name, folder } => Self::Written {
                name,
                folder: folder.map(|folder| written(&folder.into())),
            },
            Dictionary::Failed {} => Self::Failed {},
        }
    }
}

/// A table of a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RunTableView {
    /// Its name then.
    pub name: String,
    /// Where its rows ended.
    pub count: view::Count,
    /// What changed in a database that was already there, when the run did not replace it.
    pub changed: Option<ChangedView>,
    /// True when no row could keep the number that it had in the old database.
    #[serde(rename = "newNumbers")]
    pub new_numbers: bool,
    /// Texts that start with a mark now, so that a spreadsheet does not run them as formulas.
    pub guarded: u64,
    /// Columns whose numbers or days went to a workbook as texts, because it would change them.
    #[serde(rename = "asText")]
    pub as_text: Vec<String>,
}

/// What a run changed in a table of a database that was already there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ChangedView {
    /// Rows that the database did not have.
    pub inserted: u64,
    /// Rows that got other values.
    pub updated: u64,
    /// Rows that the database had already.
    pub there: u64,
    /// Rows with other values in the files, where the database keeps its own ones.
    pub kept: u64,
    /// All rows of the table after the run.
    pub total: u64,
}

/// A part of some rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PortionView {
    /// The rows of the part.
    pub rows: u64,
    /// All rows.
    pub of: u64,
}

impl From<&Portion> for PortionView {
    fn from(portion: &Portion) -> Self {
        Self {
            rows: portion.rows,
            of: portion.of,
        }
    }
}

/// A value that did not fit, and what it becomes when the column reads such values too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MoreView {
    /// The value in the file.
    pub example: String,
    /// The value in the table, as the engine writes it.
    pub value: String,
    /// The type of the column then.
    pub kind: ColumnKind,
}

impl From<&More> for MoreView {
    fn from(more: &More) -> Self {
        Self {
            example: more.example.clone(),
            value: more.value.clone(),
            kind: ColumnType::from(&more.to).into(),
        }
    }
}

/// How the values of a column are written now, and were not before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LookView {
    /// The values have another form.
    Written {
        /// The form of the last time, for example `A00000`.
        before: String,
        /// A value of the file.
        example: String,
    },
    /// The values have zeros at the start and had none, or the other way round.
    Zeros {
        /// True when they had zeros before.
        are_gone: bool,
        /// A value of the file.
        example: String,
    },
    /// The numbers had a decimal part, and now none has one.
    NoMark {
        /// A value of the file.
        example: String,
    },
    /// Every date can be read in two ways, and the other one is far less spread.
    Dates {
        /// In how many months the dates are now.
        now: usize,
        /// In how many months they are with the day and the month the other way round.
        turned: usize,
    },
    /// The dates are in years far from the ones until now.
    Years {
        /// The first and the last year until now, without a few strange ones.
        before: [i32; 2],
        /// The first and the last year of the file.
        now: [i32; 2],
    },
    /// The numbers are many times larger or smaller.
    Size {
        /// True when they are larger now.
        is_larger: bool,
        /// A value of the file, as it is saved.
        example: String,
    },
    /// None of the few words of the column came again.
    Words {
        /// A value of the file.
        example: String,
    },
    /// Most rows had a value, and most of them have none in the file.
    Empty,
    /// Many values had something, and none has it in the file.
    Lost {
        /// What it is.
        feature: Feature,
    },
    /// A program saved the letters of some texts wrong.
    Broken {
        /// A value of the file.
        example: String,
    },
    /// Nearly all texts are written in another way, such as in capital letters.
    Rewritten {
        /// A value of the file.
        example: String,
    },
}

impl From<&Unlike> for LookView {
    fn from(unlike: &Unlike) -> Self {
        match unlike {
            Unlike::Written { before, example } => Self::Written {
                before: before.clone(),
                example: example.clone(),
            },
            Unlike::Zeros { are_gone, example } => Self::Zeros {
                are_gone: *are_gone,
                example: example.clone(),
            },
            Unlike::NoMark { example } => Self::NoMark {
                example: example.clone(),
            },
            Unlike::Dates { months, .. } => Self::Dates {
                now: months.now,
                turned: months.turned,
            },
            Unlike::Years { before, now } => Self::Years {
                before: [before.least, before.most],
                now: [now.least, now.most],
            },
            Unlike::Size {
                before,
                now,
                example,
            } => Self::Size {
                is_larger: now.middle > before.middle,
                example: example.clone(),
            },
            Unlike::Words { example } => Self::Words {
                example: example.clone(),
            },
            Unlike::Empty => Self::Empty,
            Unlike::Lost(feature) => Self::Lost {
                feature: (*feature).into(),
            },
            Unlike::Broken { example } => Self::Broken {
                example: example.clone(),
            },
            Unlike::Rewritten { example, .. } => Self::Rewritten {
                example: example.clone(),
            },
        }
    }
}

/// A column that is missing, and a new one that has the same kind of values.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SameView {
    /// The header of the missing column.
    pub missing: String,
    /// The header of the new one.
    pub new: String,
    /// A few values of the new one.
    pub examples: Vec<String>,
    /// True when the project goes on without the column too.
    pub can_miss: bool,
}

/// What a person says to a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Say {
    /// The file is good as it is.
    Accept,
    /// The run goes on without the file.
    Without,
    /// Yes, now and in the next runs.
    Yes,
    /// No, now and in the next runs.
    No,
}

/// The answer to a decision.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AnswerInput {
    /// The number of the decision that the person saw.
    pub number: u64,
    /// What the person says.
    pub say: Say,
}

/// The start of a run.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SaveInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// What the person says to the decision of the last run, or nothing.
    pub answer: Option<AnswerInput>,
    /// The name of the column that numbers the rows of a table without a key.
    pub number: String,
    /// The language of the dictionary, which is a page beside the tables.
    pub language: Language,
}

fn decision_view(recipe: &Recipe, private: &Private, decision: &Decision) -> DecisionView {
    match decision {
        Decision::Questions(count) => DecisionView::Questions { count: *count },
        Decision::File { source, error } => DecisionView::File {
            source: *source,
            problem: (*error).into(),
        },
        Decision::Letters {
            source, damaged, ..
        } => DecisionView::Letters {
            source: *source,
            damaged: *damaged,
        },
        Decision::NoTable(area) => DecisionView::NoTable { area: *area },
        Decision::Unclear(area) => DecisionView::Unclear { area: *area },
        Decision::NoColumns {
            area,
            columns,
            same,
            can_miss,
            ..
        } => {
            let areas = recipe.sources.iter().flat_map(|source| &source.areas);
            let of_area = areas.filter(|known| known.id == *area);
            let known: Vec<_> = of_area.flat_map(|area| &area.columns).collect();
            let missing = |same: &Same| {
                let mut known = known.iter();
                let column = known.find(|column| column.id == same.column)?;
                Some(SameView {
                    missing: column.header.clone(),
                    new: same.header.clone(),
                    examples: same.examples.clone(),
                    can_miss: same.can_miss,
                })
            };
            DecisionView::NoColumns {
                area: *area,
                can_miss: *can_miss,
                same: same.as_ref().and_then(missing),
                columns: known
                    .iter()
                    .filter(|column| columns.contains(&column.id))
                    .map(|column| column.header.clone())
                    .collect(),
            }
        }
        Decision::NewColumns {
            area,
            columns,
            examples,
        } => {
            let areas = recipe.sources.iter().flat_map(|source| &source.areas);
            let mut known = areas.flat_map(|area| &area.columns);
            let beside = known.find(|known| columns.iter().any(|one| one.beside == known.id));
            DecisionView::NewColumns {
                area: *area,
                columns: columns.iter().map(|one| one.header.clone()).collect(),
                beside: beside.map_or_else(String::new, |known| known.header.clone()),
                examples: examples.clone(),
            }
        }
        Decision::FewRows {
            area, before, now, ..
        } => DecisionView::FewRows {
            area: *area,
            before: *before,
            now: *now,
        },
        Decision::RowsOutside {
            area, before, now, ..
        } => DecisionView::RowsOutside {
            area: *area,
            before: *before,
            now: *now,
        },
        Decision::MoreTables {
            area, before, now, ..
        } => DecisionView::MoreTables {
            area: *area,
            before: *before,
            now: *now,
        },
        Decision::MoreSheets { source, names, .. } => DecisionView::MoreSheets {
            source: *source,
            names: names.clone(),
        },
        Decision::OtherWay {
            area, table, step, ..
        } => DecisionView::OtherWay {
            area: *area,
            table: *table,
            step: *step,
            can_turn: decision.can_be_settled(true),
        },
        Decision::OtherLook {
            area,
            table,
            columns,
            unlike,
            ..
        } => DecisionView::OtherLook {
            area: *area,
            table: *table,
            columns: columns.iter().map(|id| name_of(recipe, *id)).collect(),
            why: unlike.into(),
            can_turn: decision.can_be_settled(true),
        },
        Decision::NoFit {
            area,
            table,
            step,
            before,
            now,
            examples,
            more,
            ..
        } => DecisionView::NoFit {
            area: *area,
            table: *table,
            step: *step,
            before: before.into(),
            now: now.into(),
            examples: examples.clone(),
            more: more.as_deref().map(MoreView::from),
        },
        Decision::FewSaved {
            area,
            table,
            before,
            now,
            ..
        } => DecisionView::FewSaved {
            area: *area,
            table: *table,
            before: before.into(),
            now: now.into(),
        },
        Decision::NoPartner {
            table,
            relation,
            rows,
            examples,
        } => DecisionView::NoPartner {
            table: *table,
            relation: *relation,
            rows: *rows,
            examples: examples.clone(),
        },
        Decision::FewPartners {
            area,
            table,
            relation,
            before,
            now,
            examples,
            ..
        } => DecisionView::FewPartners {
            area: *area,
            table: *table,
            relation: *relation,
            before: before.into(),
            now: now.into(),
            examples: examples.clone(),
        },
        Decision::Rows { area, doubts, .. } => DecisionView::Rows {
            area: *area,
            doubts: doubts.iter().map(|&doubt| doubt.into()).collect(),
        },
        Decision::InFolder {
            source, name, why, ..
        } => DecisionView::InFolder {
            source: *source,
            name: name.clone(),
            is_new: !private
                .folders
                .get(source)
                .into_iter()
                .flatten()
                .any(|file| !file.out && file.name == *name),
            can_leave_out: decision.can_be_left_out(),
            can_accept: why.can_be_accepted(),
            why: Box::new(decision_view(recipe, private, why)),
        },
        Decision::FilesGone { source, names, .. } => DecisionView::FilesGone {
            source: *source,
            names: names.clone(),
        },
        Decision::Misfits { table, step, rows } => DecisionView::Misfits {
            table: *table,
            step: *step,
            rows: *rows,
        },
        Decision::Rule { table, step, rows } => DecisionView::Rule {
            table: *table,
            step: *step,
            rows: *rows,
        },
        Decision::Key { table, rows } => DecisionView::Key {
            table: *table,
            rows: *rows,
        },
        Decision::NotUnique { table, step, rows } => DecisionView::NotUnique {
            table: *table,
            step: *step,
            rows: *rows,
        },
        Decision::Several { table, step, rows } => DecisionView::Several {
            table: *table,
            step: *step,
            rows: *rows,
        },
        Decision::Conflicts {
            table,
            step,
            rows,
            filled,
        } => DecisionView::Conflicts {
            table: *table,
            step: *step,
            key: key_of(recipe, *step),
            rows: *rows,
            filled: *filled,
        },
        Decision::TooLarge { table, step } => DecisionView::ResultTooLarge {
            table: *table,
            step: *step,
        },
        Decision::LongNumbers {
            table,
            column,
            more,
            ..
        } => DecisionView::LongNumbers {
            table: *table,
            column: *column,
            more: *more,
        },
        Decision::Structure { table, longer, .. } => DecisionView::Structure {
            table: *table,
            longer: *longer,
        },
        Decision::OtherValues {
            table,
            rows,
            examples,
        } => DecisionView::OtherValues {
            table: *table,
            rows: *rows,
            examples: examples.iter().map(Into::into).collect(),
        },
        Decision::BlankValues {
            table,
            rows,
            examples,
        } => DecisionView::BlankValues {
            table: *table,
            rows: *rows,
            examples: examples.iter().map(Into::into).collect(),
        },
        Decision::Overwrites { table, rows, .. } => DecisionView::Overwrites {
            table: *table,
            rows: *rows,
        },
        Decision::RowsThere {
            table,
            source,
            name,
            rows,
            there,
            was_loaded,
            can_repeat,
            ..
        } => DecisionView::RowsThere {
            table: *table,
            source: *source,
            name: name.clone(),
            rows: *rows,
            there: *there,
            was_loaded: *was_loaded,
            can_repeat: *can_repeat,
        },
        Decision::NeedsKey { table } => DecisionView::NeedsKey { table: *table },
        Decision::Others { things, .. } => DecisionView::Others {
            things: things.iter().map(OtherView::from).collect(),
        },
        Decision::NameTaken { name } => DecisionView::NameTaken { name: name.clone() },
        Decision::InTheWay { things } => DecisionView::InTheWay {
            things: things.iter().map(OtherView::from).collect(),
        },
        Decision::RowsInUse { name, rows } => DecisionView::RowsInUse {
            name: name.clone(),
            rows: *rows,
        },
        Decision::ZeroByte { table, column } => DecisionView::ZeroByte {
            table: *table,
            column: *column,
        },
        Decision::NotInExcel { table, why } => {
            let (why, column) = match why {
                Misfit::Name => (ExcelLimit::Name, None),
                Misfit::SameName => (ExcelLimit::SameName, None),
                Misfit::Rows => (ExcelLimit::Rows, None),
                Misfit::Columns => (ExcelLimit::Columns, None),
                Misfit::Cell(column) => (ExcelLimit::Cell, Some(*column)),
            };
            DecisionView::NotInExcel {
                table: *table,
                why,
                column,
            }
        }
        Decision::StrangeFile { name } => DecisionView::StrangeFile { name: name.clone() },
        Decision::Destination {
            changed,
            others_stay,
            ..
        } => DecisionView::Destination {
            changed: *changed,
            others_stay: *others_stay,
        },
    }
}

/// The columns that name each row of the table that a step takes out of another one.
fn key_of(recipe: &Recipe, id: StepId) -> Vec<ColumnId> {
    let mut steps = recipe.tables.iter().flat_map(|table| &table.steps);
    let action = steps.find(|step| step.id == id).map(|step| &step.action);
    match action {
        Some(Action::Split { key, .. }) => key.clone(),
        _ => Vec::new(),
    }
}

/// The name of a column that a table takes from a file.
fn name_of(recipe: &Recipe, id: ColumnId) -> String {
    let steps = recipe.tables.iter().flat_map(|table| &table.steps).rev();
    let mut renamed = steps
        .filter(|step| !step.off)
        .filter_map(|step| match &step.action {
            Action::Rename { column, name } if *column == id => Some(name),
            _ => None,
        });
    let mut taken = recipe.tables.iter().flat_map(|table| match &table.input {
        Input::Areas { columns, .. } => columns.as_slice(),
        Input::Split { .. } => &[],
    });
    let name = renamed.next();
    let name = name.or_else(|| Some(&taken.find(|column| column.id == id)?.name));
    name.cloned().unwrap_or_default()
}

/// What the rows say about the key of a table, when they are counted.
fn facts(state: &State, table: TableId) -> Option<&Result<Option<KeyFacts>, RunError>> {
    match &state.keys {
        KeyLook::Done(keys) => keys.get(&table),
        _ => None,
    }
}

fn key_view(state: &State, table: &ds_recipe::recipe::Table) -> TableKeyView {
    let facts = facts(state, table.id);
    let found = match facts {
        Some(Ok(Some(found))) => Some(found),
        _ => None,
    };
    let key = match (&table.key, facts) {
        (Some(Key::Columns { columns }), _) => Some(KeyView::Columns {
            columns: columns.clone(),
        }),
        (Some(Key::Generated { column }), _) => Some(KeyView::Generated {
            name: Some(column.name.clone()),
        }),
        (None, Some(Ok(Some(found)))) => Some(KeyView::Columns {
            columns: found.columns.clone(),
        }),
        (None, Some(Ok(None))) => Some(KeyView::Generated { name: None }),
        (None, Some(Err(_)) | None) => None,
    };
    TableKeyView {
        table: table.id,
        key,
        chosen: table.key.is_some(),
        repeated: found.map(|found| found.repeated),
        problem: match facts {
            Some(Err(error)) => Some((*error).into()),
            _ => None,
        },
        joins: !has_rows_of_files(table),
        others: table.existing.others.map(Into::into),
        blanks: table.existing.blanks.map(Into::into),
    }
}

fn is_ready(state: &State) -> bool {
    let tables = &state.snapshot.recipe.tables;
    let is_known = |table: &ds_recipe::recipe::Table| {
        // A step that cannot run is a question of the run, so the person can get to it.
        table.key.is_some()
            || matches!(
                facts(state, table.id),
                Some(
                    Ok(_)
                        | Err(RunError::NotUnique(..)
                            | RunError::Several(..)
                            | RunError::TooLarge(_))
                )
            )
    };
    !tables.is_empty() && tables.iter().all(is_known) && has_place(state)
}

/// Nobody can guess a server, so a person has to say which one.
fn has_place(state: &State) -> bool {
    DestinationKind::of(&state.snapshot.recipe) != DestinationKind::Postgres
        || decided(&state.snapshot).is_some()
}

fn saving(state: &State, folders: &Folders) -> Result<SavingView, Problem> {
    let recipe = &state.snapshot.recipe;
    let runs = state.project.runs().last(RUNS)?.into_iter();
    let kind = DestinationKind::of(recipe);
    let decided = decided(&state.snapshot);
    let server = decided.and_then(Place::server);
    Ok(SavingView {
        kind,
        place: match (kind, server) {
            (DestinationKind::Postgres, None) => String::new(),
            (_, Some(server)) => written(&server.clone().into()),
            _ => place(state, folders).to_string_lossy().into_owned(),
        },
        chosen: decided.is_some(),
        server: server.map(|server| ServerView::new(server, folders)),
        way: recipe.way().into(),
        ready: is_ready(state),
        tables: usable(state)
            .tables
            .iter()
            .map(|table| key_view(state, table))
            .collect(),
        decision: state
            .decision
            .as_ref()
            .map(|asked| decision_view(recipe, &state.snapshot.private, &asked.decision)),
        asked: state
            .decision
            .as_ref()
            .filter(|asked| {
                let decision = &asked.decision;
                let is_settled = |yes| decision.can_be_settled(yes);
                decision.can_be_accepted()
                    || decision.can_be_left_out()
                    || is_settled(true)
                    || is_settled(false)
            })
            .map(|asked| asked.number),
        problem: state.save_problem,
        runs: runs
            .map(|(_, record)| RunView {
                started: record.started.to_string(),
                ended: record.ended.map(|ended| ended.to_string()),
                outcome: record.outcome.into(),
                cause: record.cause.map(Into::into),
                kind: DestinationKind::of_run(&record),
                destination: written(&record.destination),
                other_form: record
                    .other_form
                    .iter()
                    .filter_map(|id| recipe.sources.iter().find(|source| source.id == *id))
                    .map(|source| source.name.clone())
                    .collect(),
                dictionary: record.dictionary.map(Into::into),
                tables: record
                    .tables
                    .into_iter()
                    .map(|table| RunTableView {
                        count: view::Count {
                            read: table.read,
                            saved: table.saved,
                            joined: table.joined,
                            set_aside: table.set_aside,
                            removed: table.removed,
                            rows: table.rows,
                            added: table.added,
                        },
                        changed: table.changed.map(|changed| ChangedView {
                            inserted: changed.inserted,
                            updated: changed.updated,
                            there: changed.there,
                            kept: changed.kept,
                            total: changed.total,
                        }),
                        new_numbers: table.new_numbers,
                        guarded: table.guarded,
                        as_text: table.as_text,
                        name: table.name,
                    })
                    .collect(),
            })
            .collect(),
    })
}

/// The recipe without its broken parts. A key with a column that is gone counts as no key.
fn usable(state: &State) -> &Recipe {
    state.snapshot.checked.usable(&state.snapshot.recipe)
}

/// The keys that a run needs and that nobody decided. The first one that does not name each row is a question, and
/// also a step that finds two rows of another table for one of this one.
fn missing_keys(state: &State, number: &str) -> Result<Vec<(TableId, KeyChoice)>, Decision> {
    let mut keys = Vec::new();
    let tables = usable(state).tables.iter();
    for table in tables.filter(|table| table.key.is_none()) {
        let key = match facts(state, table.id) {
            Some(Ok(Some(found))) if found.repeated > 0 => {
                return Err(Decision::Key {
                    table: table.id,
                    rows: found.repeated,
                });
            }
            Some(Err(RunError::NotUnique(step, rows))) => {
                return Err(Decision::NotUnique {
                    table: table.id,
                    step: *step,
                    rows: *rows,
                });
            }
            Some(Err(RunError::Several(step, rows))) => {
                return Err(Decision::Several {
                    table: table.id,
                    step: *step,
                    rows: *rows,
                });
            }
            Some(Err(RunError::TooLarge(step))) => {
                return Err(Decision::TooLarge {
                    table: table.id,
                    step: *step,
                });
            }
            Some(Ok(Some(found))) => KeyChoice::Columns {
                columns: found.columns.clone(),
            },
            _ => KeyChoice::Generated {
                name: number.to_owned(),
            },
        };
        keys.push((table.id, key));
    }
    Ok(keys)
}

/// Remembers what a person answers to the last run. An answer about another question is not one about this. "Yes" and
/// "no" are changes of the project, so a person can undo them.
fn answer(state: &mut State, input: AnswerInput) -> Result<(), Problem> {
    let asked = state.decision.take_if(|asked| asked.number == input.number);
    let asked = asked.ok_or(Problem::Stale)?;
    let yes = input.say == Say::Yes;
    let is_known = match input.say {
        Say::Accept => state.accepted.accept(&asked.decision),
        Say::Without => state.accepted.leave_out(&asked.decision),
        Say::Yes | Say::No => asked.decision.can_be_settled(yes),
    };
    if !is_known {
        state.decision = Some(asked);
        return Err(Problem::Stale);
    }
    if matches!(input.say, Say::Yes | Say::No) {
        state.change(|recipe, _| Ok(settle(recipe, &asked.decision, yes)?))?;
    }
    Ok(())
}

/// Starts a run with the present decisions. Proposals become decisions, because the person saw them.
fn start(state: &mut State, folders: &Folders, input: &SaveInput) -> Result<(), Problem> {
    state.is_current(input.revision)?;
    if state.is_saving() {
        return Ok(());
    }
    if let Some(input) = input.answer {
        answer(state, input)?;
    }
    if !is_ready(state) {
        // A change of the project is there, also when its keys are not known yet.
        let is_changed = state.revision != input.revision;
        return is_changed.then_some(()).ok_or(Problem::Stale);
    }
    state.changes += 1;
    let keys = match missing_keys(state, &input.number) {
        Ok(keys) => keys,
        Err(decision) => {
            state.ask(decision);
            state.save_problem = None;
            return Ok(());
        }
    };
    let beside = place(state, folders);
    let server = decided(&state.snapshot).and_then(Place::server);
    let place = server.map_or_else(|| beside.clone().into(), |server| server.clone().into());
    if state.snapshot.private.destination.as_ref() != Some(&place) {
        let place = place.clone();
        state
            .project
            .change_private(|private| private.destination = Some(place))?;
        state.refresh_private();
    }
    // What a person chose stays. Only a project that never saved gets the usual way.
    let destination = state.snapshot.recipe.destination;
    let destination = Some(destination.unwrap_or(Destination::Sqlite { way: Way::Replace }));
    if !keys.is_empty() || state.snapshot.recipe.destination != destination {
        state.change(|recipe, _| {
            for (table, key) in keys {
                set_key(recipe, table, key)?;
            }
            recipe.destination = destination;
            Ok(())
        })?;
    }
    state.decision = None;
    state.save_problem = None;
    state.save = Some(SaveRequest {
        revision: state.revision,
        snapshot: state.snapshot.clone(),
        place,
        beside,
        accepted: state.accepted.clone(),
        language: input.language.into(),
    });
    state.stop(Subject::Tables);
    state.stop(Subject::Trial);
    Ok(())
}

impl App {
    /// Shows how the project is saved. The first question after a decision starts to look at the keys.
    pub(crate) fn saving(&self, _: Nothing) -> Result<SavingView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let has_tables = !state.snapshot.recipe.tables.is_empty();
            if has_tables && matches!(state.keys, KeyLook::Unasked) {
                state.keys = KeyLook::Asked;
                session.shared.wake(&state);
            }
            saving(&state, &self.folders)
        })
    }

    pub(crate) fn save(&self, input: SaveInput) -> Result<SavingView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            start(&mut state, &self.folders, &input)?;
            session.shared.wake(&state);
            saving(&state, &self.folders)
        })
    }

    /// Changes the file of the database. The next run writes there.
    pub(crate) fn save_to(&self, input: FilePath) -> Result<SavingView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let kind = DestinationKind::of(&state.snapshot.recipe);
            if kind == DestinationKind::Postgres {
                return Err(Problem::Request);
            }
            let place = chosen(&input.path, kind)?;
            goes_to(&mut state, place.into())?;
            saving(&state, &self.folders)
        })
    }

    /// Looks if a server can be used, and then keeps it with its password. The next run writes there.
    pub(crate) fn use_server(&self, input: ServerInput) -> Result<SavingView, Problem> {
        let key = |session: &Session| session.state().snapshot.recipe.id;
        let project = self.with(|session| Ok(key(session)))?;
        let secrets = Secrets::new(&self.folders.data);
        let (server, password) = input.read(&secrets)?;
        // A server can take long to answer, so nothing waits for it here.
        connect(&server, &password, Purpose::Destination, never())?.close();
        self.with(|session| {
            if key(session) != project {
                return Err(Problem::Stale);
            }
            let mut state = session.state();
            if DestinationKind::of(&state.snapshot.recipe) != DestinationKind::Postgres {
                return Err(Problem::Stale);
            }
            match password.reveal() {
                "" => secrets.forget(&server)?,
                text => secrets.save(&server, text)?,
            }
            goes_to(&mut state, server.into())?;
            saving(&state, &self.folders)
        })
    }
}

/// Remembers where the next run writes.
fn goes_to(state: &mut State, place: Place) -> Result<(), Problem> {
    state
        .project
        .change_private(|private| private.destination = Some(place))?;
    state.refresh_private();
    state.changes += 1;
    // What the last run said about another place is not about this one.
    state
        .decision
        .take_if(|asked| asked.decision.cause() == Cause::Destination);
    state.save_problem = None;
    Ok(())
}
