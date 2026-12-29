//! A SQLite file that other programs use.
//!
//! There are two ways to save. [`Writer`] fills a new file beside the destination, [`Writer::finish`] checks it, and
//! [`Ready::replace`] gives it the name of the destination in one step. [`Staging`] takes the rows into a file of the
//! project, and [`Staged::begin`] opens one transaction in the database that is there, for a database that keeps its
//! rows. [`Staged::again`] does the same for new tables beside things of other people. A failure at any moment leaves
//! the old database as it was.

mod inside;
mod keys;
mod others;
mod place;
mod prints;
mod rows;
mod schema;
mod shown;
mod writer;

pub use inside::{Inside, Staged, Staging, has_tables};
pub use keys::keys;
pub use others::{Again, Old, has_others};
pub(crate) use place::{ENDING, PREFIX, create, sync, sync_folder};
pub use place::{Found, Mark, Sign, look, remove_temporary, resolve, sign, unfinished};
pub use prints::{Before, Prints};
pub use rows::TableWriter;
pub use schema::stored;
pub use shown::{answer, is_text_number};
pub use writer::{Ready, Writer};

use crate::OutputError;
use tokio::runtime::{Builder, Runtime};

/// Runs the calls of one connection on the thread that asks for them.
fn runtime() -> Result<Runtime, OutputError> {
    let runtime = Builder::new_current_thread().enable_time().build();
    runtime.map_err(|_| OutputError::Write)
}

#[cfg(test)]
mod tests;
