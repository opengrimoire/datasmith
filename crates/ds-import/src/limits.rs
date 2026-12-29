//! Limits, so that a hostile or broken file cannot take the computer.

use crate::cell::Row;
use crate::error::ReadError;

/// The largest things that the app reads.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Size of a file.
    pub file_bytes: u64,
    /// Rows of one table.
    pub rows: u64,
    /// Columns of one table.
    pub columns: usize,
    /// Tables of a database or of a JSON file.
    pub tables: usize,
    /// Different keys of a JSON file. Two objects can have the same key at two places.
    pub places: usize,
    /// Objects and lists of a JSON file that are inside one another.
    pub depth: usize,
    /// Size of a row of a JSON file, with the rows of its lists while they wait for its name.
    pub row_bytes: usize,
    /// Length of one cell.
    pub cell_bytes: usize,
    /// Size of the content of an archive, such as an Excel file.
    pub unpacked_bytes: u64,
    /// How many times larger the content of an archive can be than the archive.
    pub expansion: u64,
    /// Size of a part of an Excel file that is complete in memory while the file is read, such as the list of its
    /// texts. The rows of a sheet are not such a part.
    pub kept_bytes: u64,
    /// Size of a book of Excel before 2007, which is complete in memory.
    pub old_book_bytes: u64,
    /// Cells of such a book, with the empty ones between two others.
    pub old_book_cells: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 4 * 1024 * 1024 * 1024,
            rows: 50_000_000,
            columns: 2_000,
            tables: ds_recipe::check::limits::LISTS,
            places: 20_000,
            depth: 64,
            row_bytes: 64 * 1024 * 1024,
            cell_bytes: 1024 * 1024,
            unpacked_bytes: 4 * 1024 * 1024 * 1024,
            expansion: 1_000,
            kept_bytes: 256 * 1024 * 1024,
            old_book_bytes: 200 * 1024 * 1024,
            old_book_cells: 12_000_000,
        }
    }
}

impl Limits {
    /// Checks the number of rows until now, and the size of a row.
    pub fn check(&self, rows: u64, row: &Row) -> Result<(), ReadError> {
        if rows > self.rows
            || row.cells.len() > self.columns
            || row
                .cells
                .iter()
                .any(|cell| cell.text.len() > self.cell_bytes)
        {
            return Err(ReadError::TooLarge);
        }
        Ok(())
    }
}
