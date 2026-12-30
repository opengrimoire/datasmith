//! How the lists of a JSON file become tables.

use serde::{Deserialize, Serialize};

/// How to find the same tables in the next JSON file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JsonFormat {
    /// The tables that a file had. A path that was a list one time is always one.
    pub tables: Vec<JsonTable>,
}

/// A list of a JSON file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JsonTable {
    /// The keys until the list, with a point between them. The first list of a file has none.
    pub path: String,
    /// What names a row, so that the lists inside it can say to which one they belong.
    pub name: RowName,
}

/// What names a row of a list. It is chosen one time, because rows of two files are only the same when both have the
/// same kind of name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RowName {
    /// Nothing, and no list needs it.
    None {},
    /// A value of the row.
    Column {
        /// Its header.
        column: String,
    },
    /// The position in the file. No other file has the same one.
    Position {},
}
