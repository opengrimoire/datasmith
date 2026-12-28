//! The report of a protected copy: what somebody can still find, join and learn, in sentences with counts. It never has
//! a value of a row, and it never says that a copy is safe.

mod page;
#[cfg(test)]
mod tests;

use crate::OutputError;
use crate::dictionary::{self, Changed};
use ds_recipe::copies::Receiver;
use ds_recipe::formula::Language;
use std::path::Path;

/// The name of the report in a folder of the copy.
pub const NAME: &str = "report.html";
/// How the report starts, to know it again. The app never writes over a file that starts in another way.
pub(crate) const START: &str = "<!doctype html>\n<!-- DataSmith report -->\n";

/// A column of the copy, by the names that the copy has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// The name of its table.
    pub table: String,
    /// Its own name.
    pub column: String,
}

/// Whether somebody can find a person.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find {
    /// The columns that describe a person.
    pub descriptions: Vec<Named>,
    /// People whose descriptions nobody else has.
    pub alone: u64,
    /// People in a group smaller than the chosen size, with the ones that are alone.
    pub few: u64,
    /// The people that the copy leaves out, and the rows that left with them.
    pub left_out: (u64, u64),
    /// The columns with events.
    pub events: Vec<Named>,
    /// People with events that were tried.
    pub tried: u64,
    /// The people among them that one, two or three known events point to.
    pub found: [u64; 3],
}

/// The key of a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// It was used one time and not kept.
    Once,
    /// It is kept, and this many copies were made with it, with this one.
    Kept {
        /// The copies.
        copies: u64,
    },
}

/// Whether somebody can join the copy with other data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Join {
    /// The columns with a secret code in place of each value.
    pub codes: Vec<Named>,
    /// The key.
    pub key: Keys,
    /// People that somebody with the original finds in the copy.
    pub matched: u64,
}

/// Whether somebody can learn something about a person without finding them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Learn {
    /// The columns with something sensitive.
    pub secrets: Vec<Named>,
    /// People in a group where all have the same sensitive value.
    pub same: u64,
}

/// A column of the copy beside the original one.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    /// The column.
    pub column: Named,
    /// The rows with a value, in the original and in the copy.
    pub filled: (u64, u64),
    /// The different values, in the original and in the copy.
    pub different: (u64, u64),
    /// The average, in the original and in the copy. The page only says how much it changed.
    pub average: Option<(f64, f64)>,
    /// How far the numbers are from their average, in the original and in the copy. The page only says how much it
    /// changed.
    pub spread: Option<(f64, f64)>,
}

/// How two number columns of one table go together, from -1 to 1, in the original and in the copy.
#[derive(Clone, Debug, PartialEq)]
pub struct Related {
    /// The first column.
    pub one: Named,
    /// The second column, of the same table.
    pub other: String,
    /// The correlation in the original and in the copy.
    pub together: (f64, f64),
}

/// Everything that the report of a copy says.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The name of the copy.
    pub name: String,
    /// Who the copy is for.
    pub receiver: Receiver,
    /// A group of fewer people is small.
    pub group: u32,
    /// All people of the copy.
    pub people: u64,
    /// Whether somebody can find a person.
    pub find: Find,
    /// Whether somebody can join the copy with other data.
    pub join: Join,
    /// Whether somebody can learn something about a person.
    pub learn: Learn,
    /// What happened to each column of the copy.
    pub columns: Vec<(Named, Option<Changed>)>,
    /// The columns of the original that the copy does not have.
    pub removed: u64,
    /// What the columns still say.
    pub still: Vec<Still>,
    /// The pairs of number columns.
    pub related: Vec<Related>,
}

impl Report {
    /// The report as a page that works without a network and has no script.
    #[must_use]
    pub fn page(&self, language: Language) -> String {
        page::page(self, language)
    }

    /// Writes the page for a copy, and gives its name. A page that is already the same stays as it is.
    ///
    /// # Errors
    ///
    /// When another file has the name, or the system does not allow to write there.
    pub fn write(&self, place: &Path, language: Language) -> Result<String, OutputError> {
        let path = dictionary::beside(place, NAME)?;
        dictionary::write_own(place, &path, START, &self.page(language))?;
        let name = path.file_name().ok_or(OutputError::NoFolder)?;
        Ok(name.to_string_lossy().into_owned())
    }
}
