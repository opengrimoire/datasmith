//! How a text file is read.

use serde::{Deserialize, Serialize};

/// How letters are stored in a text file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Encoding {
    /// UTF-8, with or without its mark at the start.
    #[default]
    Utf8,
    /// UTF-16 with the small byte first.
    Utf16Le,
    /// UTF-16 with the large byte first.
    Utf16Be,
    /// Windows for western languages. It contains Latin-1.
    Windows1252,
    /// Windows for central Europe.
    Windows1250,
    /// Old programs for DOS in western Europe and Latin America.
    Dos850,
    /// The old encoding of Macintosh.
    Macintosh,
}

/// How to read a text file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextFormat {
    /// How letters are stored.
    pub encoding: Encoding,
    /// The letter between two values. `None` when each line is one value.
    pub separator: Option<char>,
}
