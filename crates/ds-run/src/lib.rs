//! From the files of a project to its tables. The app and the runner use the same path.

pub mod compare;
pub mod error;
pub mod evidence;
pub mod files;
pub mod folder;
pub mod join;
pub mod made;
pub mod prepare;
pub mod propose;
pub mod run;
pub mod save;
pub mod suggest;
pub mod tables;

pub use error::RunError;

#[cfg(test)]
mod tests;
