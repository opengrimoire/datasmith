//! Connections to a Postgres server.
//!
//! A connection never gets weaker than what the person chose, takes nothing from the settings of the shell, and says in
//! plain terms what is wrong. The messages of a server can have values, so only their codes are used.

mod connect;
mod error;
mod session;
#[cfg(feature = "testing")]
#[allow(
    clippy::unwrap_used,
    reason = "a server for tests that does not work must stop them"
)]
pub mod testing;

pub use connect::{Password, Purpose, connect};
pub use error::{Code, PostgresError, Refusal};
pub use session::{Access, Session, Stop, never};
