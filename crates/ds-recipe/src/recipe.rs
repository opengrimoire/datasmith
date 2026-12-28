//! A recipe: every decision of a project, without one value of its data.
//!
//! A value that a step compares or writes is a [`ValueId`]. Its content is in [`crate::private::Private`].

use crate::about::About;
use crate::check::limits;
use crate::copies::ProtectedCopy;
use crate::formula::Formula;
use crate::ids::{AreaId, ColumnId, ProjectId, RelationId, SourceId, StepId, TableId, ValueId};
use crate::reading::JsonFormat;
use crate::reading::date::{DateFormat, ShortYears};
use crate::reading::number::{Mark, Unit};
use crate::reading::text::TextFormat;
use crate::words::{joined, plain};
use serde::{Deserialize, Serialize};

/// The number of the format that this version writes and reads.
pub const FORMAT: u32 = 1;

/// The decisions of a project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recipe {
    /// The number of the format.
    pub format: u32,
    /// Which project it is, to find its private part.
    pub id: ProjectId,
    /// The name of the project.
    pub name: String,
    /// The number of the next id. An id is never used again.
    pub next_id: u32,
    /// The files.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// The tables of the result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<Table>,
    /// The relations between them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// Where the tables go, or `None` when nobody saved them yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<Destination>,
    /// Protected copies of the result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<ProtectedCopy>,
}

/// A place that gets the tables. Its path is in the private part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Destination {
    /// A database in one file.
    Sqlite {
        /// What happens with the rows that are there.
        way: Way,
    },
    /// A schema of a Postgres server.
    Postgres {
        /// What happens with the rows that are there.
        way: Way,
    },
    /// Files, for a spreadsheet or for other programs. New ones always replace the old ones.
    Files {
        /// The kind of files.
        format: FilesFormat,
    },
}

/// A kind of files that a run can write.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilesFormat {
    /// A folder with one text file for each table.
    Csv,
    /// One workbook with a sheet for each table.
    Excel,
    /// A folder with one Parquet file for each table.
    Parquet,
}

impl FilesFormat {
    /// How the name of each file ends, without the point.
    #[must_use]
    pub const fn ending(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Excel => "xlsx",
            Self::Parquet => "parquet",
        }
    }

    /// True when the tables go into a folder of their own.
    #[must_use]
    pub const fn is_folder(self) -> bool {
        match self {
            Self::Csv | Self::Parquet => true,
            Self::Excel => false,
        }
    }
}

/// What a run does with the rows that a destination has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    /// The new tables replace the old ones.
    #[default]
    Replace,
    /// The database keeps its rows, and gets the ones whose key it does not have.
    Add,
    /// As `Add`, and a row whose key is there gets the values of the files.
    Update,
}

/// What a person decided about the rows of a table that the database has already. Without an answer, a run asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Existing {
    /// A row of the files has the key of a row of the database, and other values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub others: Option<Others>,
    /// A cell of the files is empty, and the database has a value there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blanks: Option<Blanks>,
}

impl Existing {
    /// True when nobody decided anything.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.others.is_none() && self.blanks.is_none()
    }
}

/// What happens with a row of the database when the files have other values for its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Others {
    /// It stays as it is.
    Keep,
    /// It gets the values of the files.
    Update,
}

/// What happens with a value of the database when the cell of the files is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Blanks {
    /// It stays.
    Keep,
    /// It goes away.
    Empty,
}

/// A file, or a folder with files of the same shape. Its path is in the private part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    /// Its id.
    pub id: SourceId,
    /// The name that a person sees.
    pub name: String,
    /// How to read it.
    pub format: FileFormat,
    /// True for a folder. Its files are read as one, one below the other, and a new file does not change the recipe.
    #[serde(default, skip_serializing_if = "is_false")]
    pub folder: bool,
    /// The tables inside.
    pub areas: Vec<Area>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde gives a reference to every field."
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// How to read a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum FileFormat {
    /// Text with separators.
    Text {
        /// Encoding and separator.
        read: TextFormat,
    },
    /// A spreadsheet of Excel or LibreOffice. The content of the file says which one.
    Book {},
    /// A SQLite database.
    Database {},
    /// A JSON file, or one with a JSON value on each line.
    Json {
        /// Its lists.
        read: JsonFormat,
    },
}

/// A table inside a file. The next file can have it some rows lower, so its headers describe it, and not its place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Area {
    /// Its id.
    pub id: AreaId,
    /// The sheet, or `None` in a text file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// Rows of the header. Zero means that the columns only have their order.
    pub header_rows: u8,
    /// The columns.
    pub columns: Vec<AreaColumn>,
    /// The name of the file of each row, as a column that no file has. Each table of a folder has it, and no other one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<ColumnId>,
    /// The columns with the position of a row in its file, which join lists that have no identifier. The same row has
    /// other values in the next file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<ColumnId>,
    /// What happens with the rows that need a decision.
    #[serde(default)]
    pub rows: RowChoices,
    /// What the app guessed about this table and nobody confirmed. A run needs an answer first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<AreaDoubt>,
    /// Headers of the file that a person does not want in the project. Nobody says anymore that they are new.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored: Vec<String>,
}

impl Area {
    /// The columns that say where a row was, and nothing about what it is.
    pub fn places_of_rows(&self) -> impl Iterator<Item = ColumnId> {
        self.file.into_iter().chain(self.positions.iter().copied())
    }

    /// For each column, its place in the headers of a file. Without a header row, a column only has its order. The
    /// main header of a column comes before the other ones, for all columns. At the end, a column without a place gets
    /// the only header that is the same in the writing of another program, such as `order_date` for `Order date`.
    #[must_use]
    pub fn places(&self, headers: &[String]) -> Vec<Option<usize>> {
        if self.header_rows == 0 {
            return (0..self.columns.len())
                .map(|place| (place < headers.len()).then_some(place))
                .collect();
        }
        let names: Vec<String> = headers.iter().map(|name| plain(name)).collect();
        let mut free = vec![true; names.len()];
        let mut take = |wanted: &str| {
            let wanted = plain(wanted);
            let mut all = names.iter().zip(&mut free).enumerate();
            let (place, (_, free)) = all.find(|(_, (name, free))| **free && **name == wanted)?;
            *free = false;
            Some(place)
        };
        let mut found: Vec<Option<usize>> = self
            .columns
            .iter()
            .map(|column| take(&column.header))
            .collect();
        for (column, place) in self.columns.iter().zip(&mut found) {
            if place.is_none() {
                *place = column.also.iter().find_map(|header| take(header));
            }
        }
        self.place_joined(headers, &mut found);
        found
    }

    fn place_joined(&self, headers: &[String], found: &mut [Option<usize>]) {
        if found.iter().all(Option::is_some) {
            return;
        }
        let is_free = |place: &usize| !found.contains(&Some(*place));
        let free = (0..headers.len()).filter(is_free);
        let free = free.map(|place| (place, joined(&headers[place])));
        let mut free: Vec<(usize, String)> = free.filter(|(_, name)| !name.is_empty()).collect();
        free.retain(|(place, _)| !self.ignores(&headers[*place]));
        let mut fits: Vec<(usize, usize)> = Vec::new();
        for (index, column) in self.columns.iter().enumerate() {
            if found[index].is_some() {
                continue;
            }
            let names: Vec<String> = column.headers().map(joined).collect();
            let places = free.iter().filter(|(_, name)| names.contains(name));
            fits.extend(places.map(|(place, _)| (index, *place)));
        }
        let is_alone = |(index, place): &&(usize, usize)| {
            let same = |(one, other): &&(usize, usize)| one == index || other == place;
            fits.iter().filter(same).count() == 1
        };
        for (index, place) in fits.iter().filter(is_alone) {
            found[*index] = Some(*place);
        }
    }

    /// True when a file with these headers has the column.
    #[must_use]
    pub fn has(&self, column: ColumnId, headers: &[String]) -> bool {
        let mut places = self.columns.iter().zip(self.places(headers));
        places.any(|(known, place)| known.id == column && place.is_some())
    }

    /// True when a person said that they do not want this column of the file.
    #[must_use]
    pub fn ignores(&self, header: &str) -> bool {
        let header = plain(header);
        self.ignored.iter().any(|known| plain(known) == header)
    }

    /// The ids of the columns, and at the end the name of the file in a folder. The places of a table that was found in
    /// a file have the same order.
    pub fn ids(&self) -> impl Iterator<Item = ColumnId> {
        self.columns.iter().map(|column| column.id).chain(self.file)
    }
}

/// A guess about a table of a file that can be wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AreaDoubt {
    /// The alphabet of a text file. A wrong one changes letters.
    Letters,
    /// Which rows are the header.
    Header,
    /// What hidden rows are.
    HiddenRows,
    /// What rows are that have the label of a total, but whose numbers are not the sum of the others.
    DoubtfulTotals,
    /// What rows inside the table are that only have one value.
    SingleCells,
}

/// What happens with rows that need a decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowChoice {
    /// They are data.
    #[default]
    Keep,
    /// They are not data.
    Remove,
    /// A person must look at each one.
    SetAside,
}

/// The decisions about the rows of a table of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct RowChoices {
    /// Hidden rows.
    pub hidden_rows: RowChoice,
    /// Rows that have the label of a total, but whose numbers are not the sum of the others.
    pub doubtful_totals: RowChoice,
    /// Rows inside the table that only have one value.
    pub single_cells: RowChoice,
}

impl RowChoices {
    /// What the app proposes for a new file.
    pub const PROPOSED: Self = Self {
        hidden_rows: RowChoice::Keep,
        doubtful_totals: RowChoice::Remove,
        single_cells: RowChoice::Keep,
    };
}

/// A column of a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AreaColumn {
    /// Its id.
    pub id: ColumnId,
    /// The header as it is written.
    pub header: String,
    /// Other headers that a person said are the same column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// Headers that a person said are another column, so nobody is asked about them again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<String>,
}

impl AreaColumn {
    /// A column with one header.
    #[must_use]
    pub const fn new(id: ColumnId, header: String) -> Self {
        Self {
            id,
            header,
            also: Vec::new(),
            never: Vec::new(),
        }
    }

    /// All headers of the column, the main one first.
    pub fn headers(&self) -> impl Iterator<Item = &str> {
        let main = std::iter::once(self.header.as_str());
        main.chain(self.also.iter().map(String::as_str))
    }

    /// True when a header of a file names this column. Case, accents and extra spaces do not count.
    #[must_use]
    pub fn is(&self, header: &str) -> bool {
        let header = plain(header);
        self.headers().any(|known| plain(known) == header)
    }

    /// True when a person said that a header is another column.
    #[must_use]
    pub fn is_never(&self, header: &str) -> bool {
        let header = plain(header);
        self.never.iter().any(|known| plain(known) == header)
    }

    /// True when a header is the same name in the writing of another program, such as `order_id` for `Order ID`.
    #[must_use]
    pub fn is_like(&self, header: &str) -> bool {
        let header = joined(header);
        !header.is_empty() && self.headers().any(|known| joined(known) == header)
    }
}

/// A table of the result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Table {
    /// Its id.
    pub id: TableId,
    /// The name in the database.
    pub name: String,
    /// Where its rows come from.
    pub input: Input,
    /// What happens to them, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// The columns that name a row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    /// Columns that must have a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<ColumnId>,
    /// What the table and its columns mean, for the person who receives the database.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// Suggestions that a person does not want to see again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<Refused>,
    /// What happens with rows that the database has already.
    #[serde(default, skip_serializing_if = "Existing::is_open")]
    pub existing: Existing,
    /// What the table says about people, which all protected copies share.
    #[serde(default, skip_serializing_if = "About::is_empty")]
    pub about: About,
}

impl Table {
    /// What a person wrote about the table, or about one of its columns. Empty when nobody did.
    #[must_use]
    pub fn meaning(&self, column: Option<ColumnId>) -> &str {
        let note = self.notes.iter().find(|note| note.column == column);
        note.map_or("", |note| note.text.as_str())
    }
}

/// A suggestion about a column or a table that a person refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Refused {
    /// Extra spaces go away.
    Spaces {
        /// The column.
        column: ColumnId,
    },
    /// The column goes away, because it has no value.
    Empty {
        /// The column.
        column: ColumnId,
    },
    /// The column is a month, a quarter or a year, and becomes rows.
    Periods {
        /// The column.
        column: ColumnId,
    },
    /// An empty cell gets the value above it.
    Fill {
        /// The column.
        column: ColumnId,
    },
    /// Several spellings of the same thing become one.
    Spellings {
        /// The column.
        column: ColumnId,
    },
    /// The rows go below the rows of another table with the same columns.
    Same {
        /// The other table.
        with: TableId,
    },
    /// Columns move to a table of their own.
    Split {
        /// A column of the key.
        column: ColumnId,
    },
    /// The column refers to a row of another table.
    Relation {
        /// A column of the relation.
        column: ColumnId,
        /// The other table.
        to: TableId,
    },
    /// Only one of several equal rows stays.
    Copies {},
    /// Only one of several rows with the same key stays.
    Repeated {
        /// A column of the key.
        column: ColumnId,
    },
}

impl Refused {
    /// The column that it is about.
    #[must_use]
    pub const fn column(self) -> Option<ColumnId> {
        match self {
            Self::Spaces { column }
            | Self::Empty { column }
            | Self::Periods { column }
            | Self::Fill { column }
            | Self::Spellings { column }
            | Self::Split { column }
            | Self::Relation { column, .. }
            | Self::Repeated { column } => Some(column),
            Self::Same { .. } | Self::Copies {} => None,
        }
    }
}

/// Where the rows of a table come from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Input {
    /// One or more tables of files, one below the other.
    Areas {
        /// The tables, in order.
        areas: Vec<AreaId>,
        /// The columns.
        columns: Vec<InputColumn>,
    },
    /// Columns that a step of another table moved here. The columns keep their ids.
    Split {
        /// The other table.
        table: TableId,
        /// Its step.
        step: StepId,
    },
}

/// A column at the start of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputColumn {
    /// Its id.
    pub id: ColumnId,
    /// The name in the database.
    pub name: String,
    /// The columns of the files that fill it, at most one for each area. An area without one leaves it empty.
    pub from: Vec<ColumnId>,
}

/// The columns that name a row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Key {
    /// Columns of the table.
    Columns {
        /// The columns, in order.
        columns: Vec<ColumnId>,
    },
    /// A number that the app gives, because no column can name a row.
    Generated {
        /// The new column.
        column: NewColumn,
    },
}

/// A text of a person about a table or a column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Note {
    /// The column, or `None` for the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<ColumnId>,
    /// The text.
    pub text: String,
}

/// A column that a step creates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewColumn {
    /// Its id.
    pub id: ColumnId,
    /// Its name in the database.
    pub name: String,
}

/// A relation: each value of some columns is the key of a row in another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Relation {
    /// Its id.
    pub id: RelationId,
    /// The table with the reference.
    pub from: TableId,
    /// Its columns, in the order of the key.
    pub columns: Vec<ColumnId>,
    /// The table with the key.
    pub to: TableId,
    /// What happens to a row whose value is not there. Without it nobody saw one yet, and a run asks when it happens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub without_partner: Option<WithoutPartner>,
}

/// What happens to a row that refers to nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WithoutPartner {
    /// The row waits for a person.
    SetAside,
    /// The row stays, and the reference becomes empty.
    Empty,
    /// The other table gets a row that only has its key.
    Add,
}

/// One change of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    /// Its id.
    pub id: StepId,
    /// True when the person turned it off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// True while the app is not sure of its guess and nobody answered. A run needs an answer first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    /// What it does.
    pub action: Action,
}

/// What a step does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    /// Gives a column another name.
    Rename {
        /// The column.
        column: ColumnId,
        /// The name.
        name: String,
    },
    /// Takes columns away.
    Remove {
        /// The columns.
        columns: Vec<ColumnId>,
    },
    /// Changes how text is written, before it gets a type.
    Clean {
        /// The columns.
        columns: Vec<ColumnId>,
        /// The changes.
        how: Clean,
    },
    /// Says which words mean that there is no value.
    Missing {
        /// The column.
        column: ColumnId,
        /// The words, as a list of texts.
        words: ValueId,
    },
    /// Changes complete values. A repair of a value is one of these too, so it also works in the next run.
    Replace {
        /// The column.
        column: ColumnId,
        /// The old and the new values, as a list of pairs.
        pairs: ValueId,
    },
    /// Turns the text of a column into values.
    SetType {
        /// The column.
        column: ColumnId,
        /// The type.
        to: TypeChoice,
        /// What happens to a value that does not fit.
        misfits: Misfits,
    },
    /// Makes a second column with the same cells.
    Copy {
        /// The column. It stays.
        column: ColumnId,
        /// The new column.
        to: NewColumn,
    },
    /// Puts the values of some columns together as one text. Columns without a value are left out.
    Join {
        /// The columns, in the order of the text. They stay.
        columns: Vec<ColumnId>,
        /// What goes between two values.
        between: Separator,
        /// The new column.
        to: NewColumn,
    },
    /// Calculates a new column from others. A row without a result does not fit, and waits for a person.
    Formula {
        /// What to calculate. Its columns stay.
        formula: Formula,
        /// The new column.
        to: NewColumn,
    },
    /// Cuts the text of a column into new columns.
    Cut {
        /// The column. It stays.
        column: ColumnId,
        /// Where to cut.
        at: Separator,
        /// The side where the count of the parts starts.
        from: Side,
        /// The new columns, in the order of the text. The one at the other side gets everything that is left.
        to: Vec<NewColumn>,
    },
    /// Gives an empty cell the value of the last row above it that has one, for files that write a group one time.
    Fill {
        /// The columns.
        columns: Vec<ColumnId>,
    },
    /// Keeps the rows that a condition describes, or removes them.
    Filter {
        /// True to keep them, and false to remove them.
        keep: bool,
        /// The condition.
        condition: Condition,
    },
    /// Keeps one of the rows that say the same, and removes the others.
    Duplicates {
        /// The columns that must be the same. An empty list means every column. A row without a value in one of them is
        /// never a duplicate, because nobody knows what it says. With every column, two missing values are the same.
        columns: Vec<ColumnId>,
        /// The row that stays.
        keep: Kept,
    },
    /// Brings columns from another table. A row finds its partner there by the columns that say the same. Without a
    /// partner, the new columns have no value.
    Lookup {
        /// The other table, as it is at its end.
        table: TableId,
        /// The columns that must say the same. In the other table they name a row, so no two rows say the same.
        pairs: Vec<Match>,
        /// The columns that come from there.
        take: Vec<Taken>,
    },
    /// Makes one row for each of some columns, for files that have a column for each month. The other columns repeat.
    Unpivot {
        /// The columns. They go away.
        columns: Vec<ColumnId>,
        /// The new column with their names.
        label: NewColumn,
        /// The new column with their values.
        value: NewColumn,
        /// What happens with a cell that has no value.
        missing: NoValue,
    },
    /// Makes one row for all the rows that say the same in some columns. The rows come in the order in which their
    /// groups start. The other columns go away.
    Group {
        /// The columns that must say the same. Two missing values are the same.
        columns: Vec<ColumnId>,
        /// What the new row says about the rows of its group.
        figures: Vec<Figure>,
    },
    /// Makes one column for each value of a column, for files that have a row for each month. Rows that say the same in
    /// some columns become one, in the order in which these groups start. The other columns go away.
    Pivot {
        /// The columns that must say the same. Two missing values are the same.
        columns: Vec<ColumnId>,
        /// The column whose values become columns.
        label: ColumnId,
        /// The column with the cells of the new columns.
        value: ColumnId,
        /// The new columns.
        to: Vec<NewColumn>,
        /// The value of `label` for each new column, in the same order. A row with another value waits for a person.
        labels: ValueId,
        /// What a cell says about several values. Without it there can be only one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        several: Option<Summary>,
    },
    /// Says what must be true. It holds at its place in the list, for the rows that are there.
    Rule {
        /// What must be true.
        rule: Rule,
        /// What happens to a row where it is not.
        otherwise: Misfits,
    },
    /// Moves columns that repeat with a key to their own table, where each key is there one time.
    Split {
        /// The other table.
        into: TableId,
        /// The columns that name a row there. They stay here too.
        key: Vec<ColumnId>,
        /// The columns that leave this table.
        columns: Vec<ColumnId>,
        /// What happens when one key has different values. Without it nobody saw that yet, and a run asks when it happens.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conflicts: Option<Conflicts>,
    },
}

impl Action {
    /// True when the step gives the table other rows, so a row after it is not a row before it.
    #[must_use]
    pub const fn changes_shape(&self) -> bool {
        matches!(
            self,
            Self::Unpivot { .. } | Self::Group { .. } | Self::Pivot { .. }
        )
    }

    /// True when a row after the step can say something about many rows before it.
    #[must_use]
    pub const fn joins_rows(&self) -> bool {
        matches!(self, Self::Group { .. } | Self::Pivot { .. })
    }
}

/// What a rule asks. Only the first two are about rows. The others are about a value, so a cell without one is good.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Rule {
    /// The column has a value.
    NotEmpty {
        /// The column.
        column: ColumnId,
    },
    /// No other row says the same. When rows say the same, all of them fail, because nobody knows which one is right. A
    /// row without a value in one of the columns repeats nothing.
    Unique {
        /// The columns that together say something different in each row.
        columns: Vec<ColumnId>,
    },
    /// The value is not less than a limit, and not more than another one. It has at least one of them.
    Range {
        /// The column.
        column: ColumnId,
        /// The smallest good value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        least: Option<ValueId>,
        /// The largest good value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<ValueId>,
    },
    /// The value is in a list.
    List {
        /// The column.
        column: ColumnId,
        /// The list, in canonical form.
        values: ValueId,
    },
    /// The text has one of some shapes. See [`crate::rules::shape`].
    Like {
        /// The column.
        column: ColumnId,
        /// The shapes. A shape can say something about the values, so it is private too.
        shapes: ValueId,
    },
    /// The text is written like an email address.
    Email {
        /// The column.
        column: ColumnId,
    },
    /// Some row of another table has the same value.
    Exists {
        /// The column.
        column: ColumnId,
        /// The other table, as it is at its end.
        table: TableId,
        /// The column there.
        there: ColumnId,
    },
}

impl Rule {
    /// The column of a rule about a value. `None` for a rule about rows.
    #[must_use]
    pub const fn value_column(&self) -> Option<ColumnId> {
        match self {
            Self::NotEmpty { .. } | Self::Unique { .. } => None,
            Self::Range { column, .. }
            | Self::List { column, .. }
            | Self::Like { column, .. }
            | Self::Email { column }
            | Self::Exists { column, .. } => Some(*column),
        }
    }

    /// The columns of its own table.
    #[must_use]
    pub fn columns(&self) -> Vec<ColumnId> {
        match self {
            Self::Unique { columns } => columns.clone(),
            Self::NotEmpty { column } => vec![*column],
            _ => self.value_column().into_iter().collect(),
        }
    }
}

/// One new column of a group of rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Figure {
    /// What it says.
    pub what: Summary,
    /// The column that it speaks about. Only a number of rows has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<ColumnId>,
    /// The new column.
    pub to: NewColumn,
}

/// What a value says about the rows of a group. Cells without a value do not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Summary {
    /// The number of rows, or of cells with a value when there is a column.
    Count,
    /// The sum.
    Sum,
    /// The average.
    Average,
    /// The smallest value, or the earliest one.
    Smallest,
    /// The largest value, or the latest one.
    Largest,
    /// The first value, in the order of the rows.
    First,
    /// The last value, in the order of the rows.
    Last,
}

/// What happens with a cell that has no value, when each cell becomes a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoValue {
    /// It becomes a row without a value.
    #[default]
    Keep,
    /// It becomes no row.
    LeaveOut,
}

/// A column here and a column of another table that must say the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Match {
    /// The column here.
    pub own: ColumnId,
    /// The column of the other table.
    pub other: ColumnId,
}

/// A column that comes from another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Taken {
    /// The column of the other table.
    pub from: ColumnId,
    /// The new column here.
    pub to: NewColumn,
}

/// What stands between two parts of a text. The list is closed, so a recipe never has a text of a person here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Separator {
    /// Nothing. It cannot cut.
    Nothing,
    /// Spaces.
    Space,
    /// A comma.
    Comma,
    /// A semicolon.
    Semicolon,
    /// A dash of any length. A dash at the start of a part is its minus sign.
    Dash,
    /// A slash.
    Slash,
    /// A point.
    Point,
    /// A colon.
    Colon,
    /// An underscore.
    Underscore,
    /// A vertical line.
    Bar,
    /// The end of a line inside the cell.
    Line,
}

/// A side of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    /// Where the text starts.
    Start,
    /// Where it ends.
    End,
}

/// Changes of the way that text is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Clean {
    /// Removes spaces at the ends, joins several spaces, and removes characters that nobody sees.
    pub spaces: bool,
    /// Removes accents.
    pub accents: bool,
    /// Changes the case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<Case>,
}

/// The case of letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Case {
    /// `ana lópez`
    Lower,
    /// `ANA LÓPEZ`
    Upper,
    /// `Ana López`
    Words,
}

/// What happens to a value that does not fit the type of its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Misfits {
    /// The row waits for a person.
    SetAside,
    /// The row stays, and the value becomes empty.
    Empty,
    /// The run stops.
    Stop,
}

/// What happens when one key has different values in a split.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Conflicts {
    /// The values that are together in most rows stay. With the same count, the first ones.
    MostCommon,
    /// The values of the last row stay.
    Last,
    /// The rows with other values than the most common ones wait for a person.
    SetAside,
}

/// The type of a column. It is a [`crate::reading::Reading`] whose words are in the private part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TypeChoice {
    /// Text, as it is.
    Text {},
    /// A whole number.
    Integer {
        /// The decimal mark. The other one groups thousands.
        mark: Mark,
        /// The currency or the percent sign that the values can have. Without it, a value with one does not fit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<Unit>,
    },
    /// An exact number with decimals.
    Decimal {
        /// The decimal mark.
        mark: Mark,
        /// The number of decimals.
        scale: u8,
        /// The currency or the percent sign that the values can have. Without it, a value with one does not fit.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<Unit>,
    },
    /// A day.
    Date {
        /// The formats that the person accepted.
        formats: Vec<DateFormat>,
        /// The years that two digits can mean. Without them, a year needs four digits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        short_years: Option<ShortYears>,
    },
    /// A day with a time.
    DateTime {
        /// The formats of the day.
        formats: Vec<DateFormat>,
        /// The years that two digits can mean. Without them, a year needs four digits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        short_years: Option<ShortYears>,
    },
    /// A time of the day.
    Time {},
    /// Yes or no.
    Boolean {
        /// The text for yes and the text for no, as a list of texts. Without it, the common words. A list with one
        /// text means that an empty value is no.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        words: Option<ValueId>,
    },
}

impl TypeChoice {
    /// The type for values with the other order of the day and the month, or with the other decimal mark. A whole number
    /// becomes one with decimals, because the other mark can start them.
    #[must_use]
    pub fn other_way(&self) -> Option<Self> {
        let turn = |formats: &[DateFormat]| {
            let is_order = |format: &DateFormat| {
                matches!(format, DateFormat::DayFirst | DateFormat::MonthFirst)
            };
            let other = |format: &DateFormat| match format {
                DateFormat::DayFirst => DateFormat::MonthFirst,
                DateFormat::MonthFirst => DateFormat::DayFirst,
                format => *format,
            };
            let has_order = formats.iter().any(is_order);
            has_order.then(|| formats.iter().map(other).collect::<Vec<_>>())
        };
        match self {
            Self::Integer { mark, unit } | Self::Decimal { mark, unit, .. } => {
                Some(Self::Decimal {
                    mark: match mark {
                        Mark::Point => Mark::Comma,
                        Mark::Comma => Mark::Point,
                    },
                    scale: limits::DIGITS,
                    unit: *unit,
                })
            }
            Self::Date {
                formats,
                short_years,
            } => Some(Self::Date {
                formats: turn(formats)?,
                short_years: *short_years,
            }),
            Self::DateTime {
                formats,
                short_years,
            } => Some(Self::DateTime {
                formats: turn(formats)?,
                short_years: *short_years,
            }),
            Self::Text {} | Self::Time {} | Self::Boolean { .. } => None,
        }
    }

    /// The type of a date that also reads one more way to write it, for each way that it does not read yet. An order
    /// of the day and the month is one only when the type has none, so no date that fits now gets another meaning.
    #[must_use]
    pub fn with_more(&self) -> Vec<Self> {
        let (Self::Date { formats, .. } | Self::DateTime { formats, .. }) = self else {
            return Vec::new();
        };
        let orders = [DateFormat::DayFirst, DateFormat::MonthFirst];
        let has_order = formats.iter().any(|format| orders.contains(format));
        let ways = [
            DateFormat::YearFirst,
            DateFormat::Named,
            DateFormat::DayFirst,
            DateFormat::MonthFirst,
        ];
        ways.into_iter()
            .filter(|way| !formats.contains(way) && !(has_order && orders.contains(way)))
            .map(|way| {
                let mut more = self.clone();
                if let Self::Date { formats, .. } | Self::DateTime { formats, .. } = &mut more {
                    formats.push(way);
                }
                more
            })
            .collect()
    }
}

/// The row that stays when more than one says the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Kept {
    /// The first one, in the order of the files.
    First {},
    /// The last one.
    Last {},
    /// The one with the largest value. Rows with the same largest value and other differences are set aside.
    Largest {
        /// The column of the value.
        column: ColumnId,
    },
    /// The one with the smallest value. Rows with the same smallest value and other differences are set aside.
    Smallest {
        /// The column of the value.
        column: ColumnId,
    },
}

impl Kept {
    /// The column that decides, if there is one.
    #[must_use]
    pub const fn column(&self) -> Option<ColumnId> {
        match self {
            Self::First {} | Self::Last {} => None,
            Self::Largest { column } | Self::Smallest { column } => Some(*column),
        }
    }
}

/// What a row must have.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Condition {
    /// All of these.
    All {
        /// The parts.
        of: Vec<Condition>,
    },
    /// At least one of these.
    Any {
        /// The parts.
        of: Vec<Condition>,
    },
    /// The column has no value.
    Empty {
        /// The column.
        column: ColumnId,
    },
    /// The column has a value.
    NotEmpty {
        /// The column.
        column: ColumnId,
    },
    /// The value is in a list of texts.
    OneOf {
        /// The column.
        column: ColumnId,
        /// The list. Numbers and dates are in their canonical form.
        values: ValueId,
    },
    /// The value is not in a list. A row without a value is not in it either.
    NotOneOf {
        /// The column.
        column: ColumnId,
        /// The list.
        values: ValueId,
    },
    /// The text has this part, without looking at case and accents.
    Contains {
        /// The column.
        column: ColumnId,
        /// The part.
        text: ValueId,
    },
    /// The value is this one or more.
    AtLeast {
        /// The column.
        column: ColumnId,
        /// The limit.
        limit: ValueId,
    },
    /// The value is this one or less.
    AtMost {
        /// The column.
        column: ColumnId,
        /// The limit.
        limit: ValueId,
    },
}

/// Something that a person must answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Question {
    /// About a table of a file.
    Area(AreaId, AreaDoubt),
    /// About the guess that a step has.
    Step(TableId, StepId),
}

impl Recipe {
    /// A project without files.
    #[must_use]
    pub const fn new(id: ProjectId, name: String) -> Self {
        Self {
            format: FORMAT,
            id,
            name,
            next_id: 1,
            sources: Vec::new(),
            tables: Vec::new(),
            relations: Vec::new(),
            destination: None,
            copies: Vec::new(),
        }
    }

    /// Everything that a person must answer before a run, in the order of the files and tables.
    pub fn questions(&self) -> impl Iterator<Item = Question> {
        let areas = self.sources.iter().flat_map(|source| &source.areas);
        let areas = areas.flat_map(|area| {
            area.open
                .iter()
                .map(|doubt| Question::Area(area.id, *doubt))
        });
        let steps = self.tables.iter().flat_map(|table| {
            let open = table.steps.iter().filter(|step| step.open && !step.off);
            open.map(|step| Question::Step(table.id, step.id))
        });
        areas.chain(steps)
    }

    /// A number that no part of this recipe has, and that no removed part had.
    pub const fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = id.saturating_add(1);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::{AreaDoubt, DateFormat, Question, TypeChoice};
    use crate::check::tests::orders;

    #[test]
    fn a_step_that_is_off_asks_nothing() {
        let mut recipe = orders();
        assert_eq!(recipe.questions().count(), 0);
        recipe.sources[0].areas[0].open.push(AreaDoubt::HiddenRows);
        for step in &mut recipe.tables[1].steps {
            step.open = true;
        }
        let area = recipe.sources[0].areas[0].id;
        let table = recipe.tables[1].id;
        let last = recipe.tables[1].steps.len() - 1;
        recipe.tables[1].steps[last].off = true;
        let mut expected = vec![Question::Area(area, AreaDoubt::HiddenRows)];
        let open = &recipe.tables[1].steps[..last];
        expected.extend(open.iter().map(|step| Question::Step(table, step.id)));
        assert_eq!(recipe.questions().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_type_of_dates_never_reads_both_orders() {
        let date = |formats: &[DateFormat]| TypeChoice::Date {
            formats: formats.to_vec(),
            short_years: None,
        };
        use DateFormat::{DayFirst, MonthFirst, Named, YearFirst};
        assert_eq!(
            date(&[DayFirst]).with_more(),
            [date(&[DayFirst, YearFirst]), date(&[DayFirst, Named])]
        );
        assert_eq!(
            date(&[YearFirst, Named]).with_more(),
            [
                date(&[YearFirst, Named, DayFirst]),
                date(&[YearFirst, Named, MonthFirst])
            ]
        );
        assert!(TypeChoice::Text {}.with_more().is_empty());
    }
}
