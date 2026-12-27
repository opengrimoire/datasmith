//! A SQLite file that replaces the one before.
//!
//! [`Writer`] fills a new file beside the destination, [`Writer::finish`] checks it, and [`Ready::replace`] gives it the
//! name of the destination in one step. A failure at any moment leaves the old database as it was.

mod place;
mod schema;
mod writer;

pub use place::{Found, Mark, look, remove_temporary, resolve, unfinished};
pub use schema::stored;
pub use writer::{Ready, TableWriter, Writer};

use crate::OutputError;
use tokio::runtime::{Builder, Runtime};

/// Runs the calls of one connection on the thread that asks for them.
fn runtime() -> Result<Runtime, OutputError> {
    let runtime = Builder::new_current_thread().enable_time().build();
    runtime.map_err(|_| OutputError::Write)
}

#[cfg(test)]
mod tests;
