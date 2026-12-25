//! From the files of a project to its tables. The app and the runner use the same path.

pub mod error;
pub mod files;
pub mod join;
pub mod prepare;
pub mod propose;
pub mod run;
pub mod tables;

pub use error::RunError;

#[cfg(test)]
mod tests;
