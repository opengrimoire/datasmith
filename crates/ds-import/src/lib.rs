//! Reads files that people have: text with separators and spreadsheets.
//!
//! Reading gives text cells with their place, and guesses about the shape of the file. It never changes a value
//! without a sign, and it never writes.

pub mod area;
pub mod cell;
pub mod error;
pub mod layout;
pub mod limits;
pub mod ods;
pub mod sheet;
pub mod source;
pub mod text;
pub mod watch;
pub mod xls;
pub mod xml;

pub use cell::{Cell, Row, Stored};
pub use error::ReadError;
pub use limits::Limits;
pub use source::Source;
pub use watch::Watch;
