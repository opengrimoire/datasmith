//! The only crate that knows DuckDB.

mod batch;
pub mod borders;
pub mod cache;
pub mod column;
mod connection;
pub mod copied;
mod duplicates;
mod error;
pub mod export;
pub mod facts;
pub mod files;
mod filter;
pub mod fit;
mod groups;
pub mod inputs;
pub mod kept;
pub mod lookup;
pub mod pages;
pub mod preview;
pub mod prints;
pub mod quote;
pub mod relations;
pub mod risk;
pub mod rows;
pub mod share;
pub mod source;
pub mod splits;
pub mod table;
#[cfg(test)]
mod tests;
pub mod values;
pub mod who;
mod work;

pub use connection::{Resources, open};
pub use duckdb;
pub use error::EngineError;
pub use work::{Stopper, Work};
