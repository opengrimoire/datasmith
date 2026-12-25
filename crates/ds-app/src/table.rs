//! Commands of the table on the screen.

use crate::{App, Problem};
use ds_engine::{Resources, duckdb::Connection, pages};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::PoisonError;

/// The working data and the table to open.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct OpenTable {
    /// The folder with the working data.
    pub folder: PathBuf,
    /// The file of the engine in this folder.
    pub file: String,
    /// The table.
    pub table: String,
}

/// The size of a table.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TableShape {
    /// Number of rows.
    pub rows: u64,
}

/// Which cells the screen needs.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TablePageInput {
    /// The table.
    pub table: String,
    /// The first row, from 0.
    pub row: u64,
    /// Number of rows.
    pub rows: u64,
    /// The first column, from 0.
    pub column: usize,
    /// Number of columns.
    pub columns: usize,
}

/// Cells of a table, column by column. A missing value is `null`.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TablePage {
    /// For each column, the cells of its rows.
    pub cells: Vec<Vec<Option<String>>>,
}

/// What the engine can use while the table is on the screen.
const RESOURCES: Resources = Resources {
    memory_mb: 512,
    threads: 2,
    disk_mb: 4096,
};

impl App {
    pub(crate) fn open_table(&self, input: OpenTable) -> Result<TableShape, Problem> {
        let connection = ds_engine::open(&input.folder, &input.file, RESOURCES)?;
        let rows = pages::count(&connection, &input.table)?;
        *self.working.lock().unwrap_or_else(PoisonError::into_inner) = Some(connection);
        Ok(TableShape { rows })
    }

    pub(crate) fn table_page(&self, input: TablePageInput) -> Result<TablePage, Problem> {
        let rows = input.row..input.row.saturating_add(input.rows);
        let columns = input.column..input.column.saturating_add(input.columns);
        let connection = self.connection()?;
        Ok(TablePage {
            cells: pages::page(&connection, &input.table, rows, columns)?,
        })
    }

    /// A second connection to the open data, so that one slow command does not stop the others.
    fn connection(&self) -> Result<Connection, Problem> {
        let working = self.working.lock().unwrap_or_else(PoisonError::into_inner);
        let connection = working.as_ref().ok_or(Problem::NothingOpen)?;
        connection.try_clone().map_err(|_| Problem::Resources)
    }
}
