//! A cell as text, with what the file knew about it.

pub use ds_recipe::reading::Stored;
pub use ds_recipe::words::{is_hidden, is_space};
use std::fmt::{self, Debug, Formatter};

/// One cell.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Cell {
    /// The text. It is empty when the cell has no value.
    pub text: String,
    /// What the file knew about it.
    pub stored: Stored,
    /// Decimals that a number always shows. In the format `0.00`, 150 is shown as `150.00`.
    pub decimals: u8,
}

/// It says the kind and the length, and never the text.
impl Debug for Cell {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Cell({:?}, {})", self.stored, self.text.len())
    }
}

impl Cell {
    /// Creates a text cell.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            stored: Stored::Text,
            decimals: 0,
        }
    }

    /// Creates a cell with a value that the file knew.
    pub fn new(text: impl Into<String>, stored: Stored) -> Self {
        Self {
            text: text.into(),
            stored,
            decimals: 0,
        }
    }

    /// The same cell with the decimals that it shows.
    #[must_use]
    pub const fn showing(mut self, decimals: u8) -> Self {
        self.decimals = decimals;
        self
    }

    /// True when a person sees nothing in the cell.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        ds_recipe::words::is_blank(&self.text)
    }
}

/// A row with its place in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// The number that a spreadsheet or a text editor shows, from 1.
    pub number: u64,
    /// The cells. A row can be shorter than the others.
    pub cells: Vec<Cell>,
    /// True when the spreadsheet hides the row.
    pub hidden: bool,
    /// True when a quote opens and never closes, so the end of a value is unknown.
    pub broken: bool,
}

impl Row {
    /// True when no cell has a value.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.cells.iter().all(Cell::is_blank)
    }
}
