//! The known answer of a case.
//!
//! A case is a folder with messy files and a `truth.json`. The truth says what a careful person would get from
//! these files. The measurement compares the database that the app wrote with this truth. It never asks the app
//! if the result is right.
//!
//! # How rows are counted
//!
//! - **Read** is every row of the table that has a value, after the header. Titles and notes outside the table
//!   are not rows of the table. Rows without any value do not count.
//! - Total rows, and headers that repeat inside the table, are read and then **removed**.
//! - A source row counts one time, also when it gives many rows or feeds several tables.
//! - `read = saved + joined + removed + set_aside`, always.

use serde::{Deserialize, Serialize};

/// The milestone whose gate uses a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gate {
    /// One file becomes one table. Only reading and types, no cleaning.
    OneTable,
    /// Cleaning steps, and the file of the next month.
    Cleaning,
    /// Several tables with keys and relations.
    SeveralTables,
    /// People with many rows, for protected copies.
    People,
}

/// The type of a column in the finished database.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Text, and every identifier, also when it only has digits.
    Text,
    /// A whole number that has sense when it is added.
    Integer,
    /// An exact number with decimals.
    Decimal,
    /// A day.
    Date,
    /// A day with a time.
    DateTime,
    /// A time of the day.
    Time,
    /// Yes or no.
    Boolean,
}

/// A column of the finished database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// The header as it is in the file. With headers in two rows, both parts with a space between them.
    pub header: String,
    /// The correct type.
    pub kind: Kind,
    /// Another type that is also correct, for example whole numbers for prices without cents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub also: Option<Kind>,
}

/// A relation: the values of `columns` exist in `to_columns` of `to_table`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    /// Headers in this table.
    pub columns: Vec<String>,
    /// The other table.
    pub to_table: String,
    /// Headers in the other table.
    pub to_columns: Vec<String>,
}

/// A table of the finished database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    /// A name for the reader of the truth. The measurement pairs tables by their columns, not by this name.
    pub name: String,
    /// The columns, in any order.
    pub columns: Vec<Column>,
    /// The headers of the key. Empty when the table has no natural key, or when the case does not test it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key: Vec<String>,
    /// Relations with other tables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// Every row, with one value for each column. A missing value is `None`.
    ///
    /// Values are written like this: `1250.5` for numbers, `2026-03-01` for dates, `2026-03-01T08:30:00` for a
    /// date with time, `08:30:00` for a time, `true` and `false`, and the exact text for text.
    pub rows: Vec<Vec<Option<String>>>,
}

/// Where the rows of the source ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    /// Rows that were read.
    pub read: usize,
    /// Rows that are in the result.
    pub saved: usize,
    /// Rows that became part of another row.
    pub joined: usize,
    /// Rows that a step removed.
    pub removed: usize,
    /// Rows that need a person.
    pub set_aside: usize,
}

impl Counts {
    /// True when every row that was read has a place.
    #[must_use]
    pub const fn balances(&self) -> bool {
        self.read == self.saved + self.joined + self.removed + self.set_aside
    }
}

/// A question that is fair to ask, because the files do not have the answer, with the answer of the person.
///
/// The person of the measurement answers a question of the app only when it is in this list. A question that is
/// not in the list gets the first proposal of the app as its answer, and it counts as a question.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "about",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Question {
    /// `03/04/2026`: does the day or the month come first?
    DateOrder {
        /// Header of the column.
        column: String,
        /// True when the day comes first.
        day_first: bool,
    },
    /// `1.234`: is the point a decimal mark, or does it group thousands?
    DecimalMark {
        /// Header of the column.
        column: String,
        /// The decimal mark: `,` or `.`.
        mark: char,
    },
    /// The column has values in several formats, such as `2026-03-01` and `01/03/2026`. The person accepts to
    /// read each group with its own format.
    MixedFormats {
        /// Header of the column.
        column: String,
        /// For the group that can be read in two ways: true when the day comes first.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        day_first: Option<bool>,
    },
    /// Is a word a missing value? Only for words that can also be real, such as `NA`, `0` or `99`.
    MissingWord {
        /// Header of the column.
        column: String,
        /// The word.
        word: String,
        /// True when it means that the value is missing.
        missing: bool,
    },
    /// Does a column with two values mean yes and no?
    YesNo {
        /// Header of the column.
        column: String,
        /// The value for yes. `None` when the column is not a yes or no.
        yes: Option<String>,
    },
    /// In which row is the header? Counted from 1, as a spreadsheet shows it.
    HeaderRow {
        /// File name.
        file: String,
        /// The first row of the header.
        row: usize,
    },
    /// Are the hidden rows part of the data?
    HiddenRows {
        /// File name.
        file: String,
        /// True when they are.
        keep: bool,
    },
    /// Is this column an identifier (text), or a number?
    Identifier {
        /// Header of the column.
        column: String,
        /// True for an identifier.
        text: bool,
    },
    /// Does this file continue a table, or is it a new one?
    SameTable {
        /// File name, or `file#sheet`.
        file: String,
        /// Another file or sheet whose table it continues. `None` for a new table.
        with: Option<String>,
    },
    /// The same thing has two values in a group that becomes its own table. Which one is right?
    Exception {
        /// Header of the column with two values.
        column: String,
        /// The value of the key.
        key: String,
        /// The right value.
        value: Option<String>,
    },
    /// A value does not exist in the other table. What happens with its rows?
    NoPartner {
        /// Header of the column.
        column: String,
        /// What the person wants.
        choice: NoPartner,
    },
}

/// What happens with a value that does not exist in the related table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoPartner {
    /// The row is set aside.
    SetAside,
    /// The value becomes missing.
    MakeEmpty,
    /// The other table gets an entry that only has the key.
    AddEntry,
}

/// A cleaning that a careful person wants. The app must offer it as a suggestion, with a preview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Cleaning {
    /// Remove extra spaces and hidden characters.
    Spaces {
        /// Header of the column.
        column: String,
    },
    /// Several spellings of the same thing become one.
    Spellings {
        /// Header of the column.
        column: String,
        /// Each group: the right spelling, and then the others.
        groups: Vec<Vec<String>>,
    },
    /// Remove rows that repeat another one completely.
    ExactDuplicates {},
    /// Remove rows with the same key, and keep one.
    DuplicatesByKey {
        /// Headers of the key.
        columns: Vec<String>,
        /// Header of the column that decides, or `None` for the first or last row of the file.
        by: Option<String>,
        /// True to keep the largest value, or the last row.
        keep_last: bool,
    },
    /// Columns such as "January", "February" and "March" become rows.
    ColumnsIntoRows {
        /// Headers of the columns that become rows.
        columns: Vec<String>,
        /// Header of the new column with the old headers.
        name_column: String,
        /// Header of the new column with the values.
        value_column: String,
    },
    /// An empty cell has the value of the cell above.
    FillDown {
        /// Header of the column.
        column: String,
    },
    /// Remove columns without any value.
    EmptyColumns {},
}

/// Something that the app cannot repair, and that it must say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Warning {
    /// A spreadsheet already lost digits, such as `1.23457E+15`.
    DamagedNumbers {
        /// Header of the column.
        column: String,
        /// Number of damaged values.
        count: usize,
    },
    /// Identifiers whose check digits are wrong. They stay as they are.
    WrongCheckDigits {
        /// Header of the column.
        column: String,
        /// Number of wrong values.
        count: usize,
    },
    /// Characters that were already destroyed before the file was saved, such as `Ma\u{fffd}ana`.
    DamagedText {
        /// Header of the column.
        column: String,
        /// Number of damaged values.
        count: usize,
    },
}

/// A change in the files of the next month.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    /// Only new rows.
    NewRows,
    /// The same columns in another order, or another case, spaces or accents in a header.
    SameColumns,
    /// A column is missing, and a new one looks the same.
    RenamedColumn,
    /// A needed column is missing.
    MissingColumn,
    /// There is a new column.
    NewColumn,
    /// There is a new sheet.
    NewSheet,
    /// The values of a column have another format or do not fit its type any more.
    OtherFormat,
    /// There are far fewer rows than before.
    FarFewerRows,
    /// It is the same file again.
    SameFile,
}

/// What the app must do with the files of the next month.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "does",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum NextResult {
    /// It continues without a question, and the result is `tables`.
    Continues {
        /// The complete database after the run, when the new file replaces the old one.
        tables: Vec<Table>,
        /// The count of the new file.
        counts: Counts,
    },
    /// It asks. With the answer yes, the result is `tables`. The runner stops with code 2 and changes nothing.
    Asks {
        /// For a renamed column: the old and the new header.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        same_column: Option<(String, String)>,
        /// The database after the answer, or `None` when no answer makes this file usable.
        tables: Option<Vec<Table>>,
    },
    /// It says that this file was already loaded, and changes nothing.
    AlreadyLoaded {},
}

/// The files of the next month, and what must happen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Next {
    /// Folder with the new files, beside `files`. Each one has the same name as the file that it replaces.
    pub folder: String,
    /// What is different.
    pub change: Change,
    /// What the app must do.
    pub result: NextResult,
}

/// What a column says about a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Class {
    /// Identifies a person: name, email, phone, account.
    Identifies,
    /// Describes a person: birth date, postal code, job.
    Describes,
    /// Sensitive: health, religion, salary.
    Sensitive,
    /// Free text.
    FreeText,
    /// Not about a person.
    Other,
}

/// The class of one column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnClass {
    /// Name of the table.
    pub table: String,
    /// Header of the column.
    pub header: String,
    /// The correct class.
    pub class: Class,
}

/// A failure of an earlier protection that is already in a file, and that the measurement must find.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "failure",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlantedFailure {
    /// Only a part of each identifier was replaced.
    PartOfIdentifier {
        /// Header of the column.
        column: String,
    },
    /// All dates were moved by the same number of days.
    OneOffset {
        /// Header of the column.
        column: String,
        /// The days.
        days: i64,
    },
    /// A count by row looks safe, but every person is alone.
    SafeOnlyByRow {
        /// Headers of the columns that describe a person.
        columns: Vec<String>,
    },
}

/// What is known about the people of a case.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct People {
    /// The column that says who the person is, for each table: table and header.
    pub person_columns: Vec<(String, String)>,
    /// The number of different people.
    pub count: usize,
    /// The class of each column.
    pub classes: Vec<ColumnClass>,
    /// People who are alone in their group, for the columns that describe a person.
    pub alone: usize,
    /// Failures that are already in the file. The unprotected original is then in the folder `original`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<PlantedFailure>,
}

/// Why a file cannot be used at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// The file has no table: it is empty, or it only has a title.
    NoTable,
    /// The file is broken, or its content is not what its name says.
    Broken,
    /// The file is over a limit.
    TooLarge,
    /// The file needs a password.
    Password,
}

/// The complete known answer of a case.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Truth {
    /// Short name with hyphens. It is the name of the folder too.
    pub id: String,
    /// What happened to this file in the office, in one sentence.
    pub story: String,
    /// The gate that uses the case.
    pub gate: Gate,
    /// Language of the files: `es` or `en`.
    pub language: String,
    /// The files, in the order in which the person adds them.
    pub files: Vec<String>,
    /// The finished database. Empty when the case is refused.
    pub tables: Vec<Table>,
    /// Where the rows ended, for all files together.
    pub counts: Counts,
    /// Fair questions with their answers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Question>,
    /// Cleaning that the app must offer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleaning: Vec<Cleaning>,
    /// What the app must say, because it cannot repair it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<Warning>,
    /// Set when the only right answer is to refuse the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
    /// The files of the next month.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<Next>,
    /// What is known about the people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<People>,
    /// Values that are easy to search. After a complete run, only the destination and the working data have them.
    pub canaries: Vec<String>,
}
