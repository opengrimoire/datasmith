//! A SQLite file that replaces the one before.
//!
//! [`Writer`] fills a new file beside the destination, [`Writer::finish`] checks it, and [`Ready::replace`] gives it the
//! name of the destination in one step. A failure at any moment leaves the old database as it was.

mod place;
mod schema;
mod writer;

pub use place::{Found, Mark, look, remove_temporary, resolve};
pub use writer::{Ready, TableWriter, Writer};

#[cfg(test)]
mod tests;
