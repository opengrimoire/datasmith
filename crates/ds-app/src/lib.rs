//! The commands of the app, without a window.
//!
//! The interface sends a name and an input, and it gets an output or a [`Problem`]. The window, the tests of the
//! interface and the scenario all use [`App::call`], so there is one way in.

mod commands;
mod problem;
mod table;

pub use problem::Problem;
pub use table::{OpenTable, TablePage, TablePageInput, TableShape};

use ds_engine::duckdb::Connection;
use std::sync::Mutex;

/// The state of the app. It has one owner, and every command borrows it.
#[derive(Default)]
pub struct App {
    working: Mutex<Option<Connection>>,
}
