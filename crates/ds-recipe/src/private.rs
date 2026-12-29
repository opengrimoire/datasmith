//! The part of a project that never leaves this computer with the recipe: the values of its steps, the paths of its
//! files and what the files looked like the last time.

use crate::ids::{AreaId, ColumnId, CopyId, RelationId, SourceId, StepId, TableId, ValueId};
use crate::place::Place;
use crate::reading::Stored;
use crate::reading::text::Encoding;
use crate::recipe::AreaDoubt;
use crate::schedule::Start;
use crate::words::plain;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Formatter};
use std::path::PathBuf;

/// The private part of a recipe.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Private {
    /// The values that steps compare and write.
    pub values: BTreeMap<ValueId, Value>,
    /// Where the files and the databases are.
    pub places: BTreeMap<SourceId, Place>,
    /// The SHA-256 of the content of each file that the present tables come from.
    pub contents: BTreeMap<SourceId, String>,
    /// What each table of a file looked like when a person accepted it or a run saved it.
    pub shapes: BTreeMap<AreaId, Shape>,
    /// The files of each folder when a person accepted them or a run saved them, in the order of their rows.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<SourceId, Vec<FolderFile>>,
    /// How much of its rows each table could use in the last run that saved it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tables: BTreeMap<TableId, Share>,
    /// How the values of each table of files were written in the last run that saved them, for each column that takes
    /// them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<AreaId, Looks>,
    /// Where the tables go.
    pub destination: Option<Place>,
    /// Where each protected copy goes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub copies: BTreeMap<CopyId, Place>,
    /// The folder that runs the project without the app, when the person made one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pipeline: Option<PathBuf>,
    /// When the folder runs by itself on this computer, as the person chose it. The system has the schedule.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Start>,
}

/// It says how much there is, and never what.
impl Debug for Private {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Private")
            .field("values", &self.values.len())
            .field("places", &self.places.len())
            .field("shapes", &self.shapes.len())
            .field("folders", &self.folders.len())
            .field("tables", &self.tables.len())
            .field("looks", &self.looks.len())
            .field("destination", &self.destination.is_some())
            .field("copies", &self.copies.len())
            .field("pipeline", &self.pipeline.is_some())
            .field("schedule", &self.schedule.is_some())
            .finish()
    }
}

/// The content of a [`ValueId`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Value {
    /// One text. A number or a date is in its canonical form.
    Text(String),
    /// A list of texts.
    Texts(Vec<String>),
    /// Old and new values.
    Pairs(Vec<Pair>),
}

/// It says the kind and the size, and never the content.
impl Debug for Value {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(_) => formatter.write_str("Text"),
            Self::Texts(texts) => write!(formatter, "Texts({})", texts.len()),
            Self::Pairs(pairs) => write!(formatter, "Pairs({})", pairs.len()),
        }
    }
}

impl Value {
    /// True for a text with something to look for. An accent or a space alone would be in every text.
    #[must_use]
    pub fn can_be_searched(&self) -> bool {
        matches!(self, Self::Text(text) if !plain(text).is_empty())
    }

    /// The kind of the value.
    #[must_use]
    pub const fn kind(&self) -> ValueKind {
        match self {
            Self::Text(_) => ValueKind::Text,
            Self::Texts(_) => ValueKind::Texts,
            Self::Pairs(_) => ValueKind::Pairs,
        }
    }
}

/// The kind of a value that a step needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ValueKind {
    /// One text.
    Text,
    /// A list of texts.
    Texts,
    /// Old and new values.
    Pairs,
}

/// An old value and its new value.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pair {
    /// The complete old value.
    pub from: String,
    /// What the file knew about the old value. The text `1.234` and the number `1.234` can be different values.
    #[serde(default, skip_serializing_if = "is_text")]
    pub stored: Stored,
    /// The new value, or `None` to leave it empty.
    pub to: Option<String>,
}

fn is_text(stored: &Stored) -> bool {
    *stored == Stored::Text
}

impl Debug for Pair {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("Pair")
    }
}

/// What a table of a file looked like, to notice that the next file is different.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Shape {
    /// The headers, in their order.
    pub headers: Vec<String>,
    /// The rows of data.
    pub rows: u64,
    /// SHA-256 of the file, in hexadecimal.
    pub hash: String,
    /// The alphabet that the letters of a text file showed, whatever a person chose. A file with only plain letters shows
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letters: Option<Encoding>,
    /// Rows of the sheet with a value that are in no table. `None` when nobody counted them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<u64>,
    /// Tables of the sheet, also the ones that are not in the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tables: Option<usize>,
    /// The visible sheets of the file that are not empty. `None` when nobody noted them, and for a text file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheets: Option<Vec<String>>,
    /// Which of the tables with these columns it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<Twin>,
    /// What the reading was not sure about. `None` when nobody wrote it down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubts: Option<Vec<AreaDoubt>>,
    /// How much of it each table could use. Empty until a run saved it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shares: BTreeMap<TableId, Share>,
    /// True when a person read this content in the place of another one, and no run saved it yet. Then the shares are the
    /// ones of the content before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsaved: bool,
}

/// A part of some rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Portion {
    /// The rows of the part.
    pub rows: u64,
    /// All rows.
    pub of: u64,
}

/// How much of a file, or of a table, the steps could use.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Share {
    /// The rows of data.
    pub rows: u64,
    /// Rows that arrived in the table, also inside of a row that says the same.
    pub arrived: u64,
    /// Rows that a step could not use, among the ones that no filter took. A step that is not here could use all.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub steps: BTreeMap<StepId, Portion>,
    /// Rows that refer to nothing, among the ones that are there after the steps, for each relation with a decision. A
    /// relation that is not here had no decision then.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub relations: BTreeMap<RelationId, Portion>,
}

impl Share {
    /// The part of the rows that arrived.
    #[must_use]
    pub const fn whole(&self) -> Portion {
        Portion {
            rows: self.arrived,
            of: self.rows,
        }
    }
}

/// How the values of some columns are written.
pub type Looks = BTreeMap<ColumnId, Look>;

/// How the values of a column are written, to notice that another file writes them in another way. It has no value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Look {
    /// Says the steps that prepared the values. After other steps, only what `base` allows can be compared.
    pub steps: String,
    /// Says the steps before the type, and what kind of type it is. When only the way to read the type is another one, a
    /// part of the look can still be compared. Empty for a text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base: String,
    /// Rows with a value.
    pub values: u64,
    /// The rows in which the column is not empty, of all rows. A value that does not fit is one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filled: Option<Portion>,
    /// The most common forms of a text, the first one with most rows. Empty when there are too many.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forms: Vec<Form>,
    /// The digits in the first number of a text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digits: Option<Digits>,
    /// Rows of a number column with a decimal mark in the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_mark: Option<Portion>,
    /// The months of a date column in which each date can be read in two ways.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub months: Option<Months>,
    /// A small number for each common value. Different values can have the same one, so nobody can read a value here,
    /// but two columns with the same values have the same numbers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<u16>,
    /// A small number for each word, exactly as it is written, of a column with only a few of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<u16>,
    /// Rows of the numbers or dates that `spread` is about.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub numbers: u64,
    /// How many digits the numbers have before the decimal mark, or the years of the dates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<Spread>,
    /// The rows of the values with each feature, of all rows with a value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub features: BTreeMap<Feature, Portion>,
    /// The rows of the texts with each style. Empty when the column has only a few different texts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub styles: BTreeMap<Style, Portion>,
    /// The hours of the times, one bit for each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<u32>,
    /// The rows of texts with letters that a program saved wrong.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub broken: u64,
}

/// Something that some values of a column have. When many had it and none has it now, the values lost it on the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Feature {
    /// A number below zero.
    Negative,
    /// A date with a time that is not midnight.
    Timed,
    /// A time from 13:00 on.
    Afternoon,
    /// A text with a letter that English does not have.
    Accented,
}

/// A way to write a text that all values of a column can share. It belongs to the program that wrote the file, and not
/// to one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// A text with letters has a small one.
    Small,
    /// A text with letters has a capital one.
    Capital,
    /// The text has a comma.
    Comma,
    /// The text has a space.
    Spaced,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde gives a reference")]
const fn is_zero(rows: &u64) -> bool {
    *rows == 0
}

/// Where most of some numbers are. The rarest ones at each end are not in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spread {
    /// Nearly no number is smaller.
    pub least: i32,
    /// Half of them are smaller.
    pub middle: i32,
    /// Nearly no number is larger.
    pub most: i32,
}

/// A way to write a value, without its letters and digits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Form {
    /// One sign for some letters or digits together, so `N-00012` is `A-0`.
    pub form: String,
    /// One of the values with a sign for each letter and digit, such as `A-00000`.
    pub shape: String,
    /// Its rows.
    pub rows: u64,
}

/// How long the numbers in a text are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Digits {
    /// The digits of the shortest one.
    pub least: usize,
    /// The digits of the longest one.
    pub most: usize,
    /// Rows where it starts with a zero before another digit.
    pub with_zeros: u64,
}

/// The different months of some dates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Months {
    /// As the column reads them.
    pub now: usize,
    /// With the day and the month in the other order.
    pub turned: usize,
}

/// A file of a folder.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FolderFile {
    /// Its name. It can be personal, so it is only here.
    pub name: String,
    /// SHA-256 of its content, in hexadecimal.
    pub hash: String,
    /// What each of its tables looked like.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shapes: BTreeMap<AreaId, Shape>,
    /// True when a person continues without this content.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub out: bool,
}

/// It says the size, and never the name.
impl Debug for FolderFile {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "FolderFile({} tables, out: {})",
            self.shapes.len(),
            self.out
        )
    }
}

/// One of the tables of a sheet that have the same columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Twin {
    /// Its place, from 0.
    pub place: usize,
    /// How many there are.
    pub of: usize,
}

/// It says the sizes, and never the headers.
impl Debug for Shape {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Shape({} x {})", self.rows, self.headers.len())
    }
}

impl Private {
    /// Forgets the values that no step uses.
    pub fn keep_only(&mut self, used: &BTreeSet<ValueId>) {
        self.values.retain(|id, _| used.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::{Pair, Private, Value};
    use crate::ids::{AreaId, SourceId, ValueId};
    use crate::reading::Stored;
    use std::path::PathBuf;

    #[test]
    fn the_debug_text_has_no_values() {
        let mut private = Private::default();
        private.values.insert(
            ValueId(1),
            Value::Pairs(vec![Pair {
                from: "planted".to_owned(),
                stored: Stored::Text,
                to: Some("planted".to_owned()),
            }]),
        );
        private
            .places
            .insert(SourceId(2), PathBuf::from("/planted").into());
        private.destination = Some(PathBuf::from("/planted").into());
        let values: Vec<&Value> = private.values.values().collect();
        let text = format!("{private:?} {values:?} {:?}", Value::Text("planted".into()));
        assert!(!text.contains("planted"), "{text}");
    }

    #[test]
    fn a_file_without_later_fields_is_read_and_written_the_same() {
        let shape = r#"{"headers":["Order"],"rows":3,"hash":"00"}"#;
        let old = format!(
            r#"{{"values":{{}},"places":{{}},"contents":{{}},"shapes":{{"a2":{shape}}},"destination":null}}"#
        );
        let private: Private = serde_json::from_str(&old).unwrap();
        assert!(private.tables.is_empty());
        assert!(private.shapes[&AreaId(2)].shares.is_empty());
        assert_eq!(serde_json::to_string(&private).unwrap(), old);
        // A place was always a path before it could be a server.
        let old = old.replace(":null", r#":"/shop.sqlite""#);
        let private: Private = serde_json::from_str(&old).unwrap();
        let place = PathBuf::from("/shop.sqlite").into();
        assert_eq!(private.destination, Some(place));
        assert_eq!(serde_json::to_string(&private).unwrap(), old);
    }
}
