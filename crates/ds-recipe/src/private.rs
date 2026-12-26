//! The part of a project that never leaves this computer with the recipe: the values of its steps, the paths of its
//! files and what the files looked like the last time.

use crate::ids::{AreaId, SourceId, ValueId};
use crate::reading::Stored;
use crate::reading::text::Encoding;
use crate::recipe::AreaDoubt;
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
    /// Where the files are.
    pub places: BTreeMap<SourceId, PathBuf>,
    /// The SHA-256 of the content of each file that the present tables come from.
    pub contents: BTreeMap<SourceId, String>,
    /// What each table of a file looked like when a person accepted it or a run saved it.
    pub shapes: BTreeMap<AreaId, Shape>,
    /// The files of each folder when a person accepted them or a run saved them, in the order of their rows.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<SourceId, Vec<FolderFile>>,
    /// Where the tables go.
    pub destination: Option<PathBuf>,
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
            .field("destination", &self.destination.is_some())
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
    /// Which of the tables with these columns it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twin: Option<Twin>,
    /// What the reading was not sure about. `None` when nobody wrote it down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doubts: Option<Vec<AreaDoubt>>,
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
    use crate::ids::{SourceId, ValueId};
    use crate::reading::Stored;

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
        private.places.insert(SourceId(2), "/planted".into());
        private.destination = Some("/planted".into());
        let values: Vec<&Value> = private.values.values().collect();
        let text = format!("{private:?} {values:?} {:?}", Value::Text("planted".into()));
        assert!(!text.contains("planted"), "{text}");
    }
}
