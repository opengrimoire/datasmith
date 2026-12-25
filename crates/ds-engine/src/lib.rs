//! The only crate that knows DuckDB.

mod connection;
mod error;
pub mod pages;
pub mod quote;

pub use connection::{Resources, open};
pub use duckdb;
pub use error::EngineError;
