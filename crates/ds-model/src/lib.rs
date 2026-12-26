//! Proposes types, tables, keys and relations from what the values of a file show.
//!
//! This crate has no input or output. Every proposal has its evidence, and doubt becomes a question.

pub mod checks;
pub mod choices;
pub mod guess;
pub mod names;
pub mod profile;
pub mod spellings;
pub mod structure;
pub mod suggestions;
pub mod summary;
pub mod wider;

pub use choices::readings;
pub use guess::{ColumnGuess, ColumnQuestion, ColumnWarning, guess_columns};
pub use profile::ColumnProfile;
pub use summary::ColumnSummary;
pub use wider::{Unread, wider};
