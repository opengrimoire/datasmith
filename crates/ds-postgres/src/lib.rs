//! Connections to a Postgres server, and the tables that a project makes there.
//!
//! A connection never gets weaker than what the person chose, takes nothing from the settings of the shell, and says in
//! plain terms what is wrong. The messages of a server can have values, so only their codes are used.
//!
//! A run writes in one transaction. [`Before`] reads what is there, [`Staging`] takes the rows of the files,
//! [`Inside`] compares and changes the tables, and [`Finished`] makes the change final. It only touches tables that a
//! run of the same project made, which it knows from its own table of records.

mod before;
mod catalog;
mod connect;
mod error;
mod inside;
mod schema;
mod session;
mod shown;
mod source;
mod staging;
mod state;
#[cfg(feature = "testing")]
#[allow(
    clippy::unwrap_used,
    reason = "a server for tests that does not work must stop them"
)]
pub mod testing;

pub use before::{Before, Home, was_saved};
pub use connect::{Password, Purpose, connect};
pub use error::{Code, PostgresError, Refusal};
pub use inside::{Blocked, Finished, Inside};
pub use schema::stored;
pub use session::{Access, Session, Stop, never};
pub use shown::answer;
pub use source::{Part, SourceColumn, SourceReference, SourceTable, Unread, read};
pub use staging::{Aim, Staging, TableWriter};
