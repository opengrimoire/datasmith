//! What a database that is there has, next to what the files say. SQLite and Postgres use the same words for it.

use ds_recipe::ids::ColumnId;

/// What the rows of a table are for the database, before anything changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    /// Rows that the database has.
    pub before: u64,
    /// Rows that come from the files.
    pub rows: u64,
    /// Rows whose key is not in the database.
    pub new: u64,
    /// Rows whose key is there, and the files have another value for it.
    pub others: u64,
    /// Rows whose key is there, and a cell is blank in the files and has a value in the database.
    pub blanks: u64,
    /// Rows whose key is there and that are one of these two, or both.
    pub changed: u64,
    /// Rows where the database has a value and the files say nothing about it. The value stays.
    pub unsaid: u64,
}

/// A cell that is not the same in the database and in the files, to show it to a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The columns that name the row, with their values.
    pub key: Vec<(ColumnId, String)>,
    /// The column of the cell.
    pub column: ColumnId,
    /// Its value in the database, if it has one.
    pub database: Option<String>,
    /// Its value in the files, if they have one.
    pub files: Option<String>,
}

/// What a thing of other people is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// A table, whose rows refer to rows of the run.
    Table,
    /// A view.
    View,
    /// An index on a table of the run.
    Index,
    /// A trigger.
    Trigger,
    /// A rule about who sees which rows.
    Policy,
    /// Something else that belongs to a table of the run.
    Other,
}

/// A thing of other people that does not fit the new tables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    /// What it is.
    pub kind: Kind,
    /// Its name.
    pub name: String,
    /// True when it goes away. Otherwise it stays, and does not work as before.
    pub is_lost: bool,
}
