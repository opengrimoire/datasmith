//! From the files of a project to its tables. The app and the runner use the same path.

mod added;
mod again;
pub mod compare;
pub mod copies;
mod declared;
mod destination;
mod dictionary;
pub mod error;
pub mod evidence;
pub mod files;
pub mod folder;
mod inside;
pub mod join;
pub mod kept;
mod lists;
mod loads;
mod looks;
pub mod made;
mod partners;
pub mod prepare;
pub mod proposals;
pub mod propose;
pub mod protect;
pub mod relations;
mod renamed;
pub mod run;
pub mod save;
mod server;
pub mod settle;
mod shares;
mod site;
pub mod suggest;
pub mod tables;
mod written;

pub use added::NewColumn;
pub use ds_output::compared::Difference;
pub use ds_postgres::{Password, PostgresError};
pub use error::RunError;
pub use lists::ListNames;
pub use loads::has_rows_of_files;
pub use looks::{Reason, Unlike};
pub use renamed::{Same, new_headers};
pub use shares::More;

#[cfg(test)]
mod tests;
