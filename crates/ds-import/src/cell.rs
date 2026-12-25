//! A cell as text, with what the file knew about it.

pub use ds_recipe::reading::Stored;

/// One cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// The text. It is empty when the cell has no value.
    pub text: String,
    /// What the file knew about it.
    pub stored: Stored,
}

impl Cell {
    /// Creates a text cell.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            stored: Stored::Text,
        }
    }

    /// Creates a cell with a value that the file knew.
    pub fn new(text: impl Into<String>, stored: Stored) -> Self {
        Self {
            text: text.into(),
            stored,
        }
    }

    /// True when a person sees nothing in the cell.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.text.chars().all(is_space)
    }
}

/// True for spaces, and for characters that take no place but are not seen either.
#[must_use]
pub fn is_space(letter: char) -> bool {
    letter.is_whitespace() || is_hidden(letter)
}

/// True for characters that nobody sees, such as a zero width space or a soft hyphen.
#[must_use]
pub const fn is_hidden(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
    ) || (letter.is_ascii_control() && !matches!(letter, '\t' | '\n' | '\r'))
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
