//! A workbook in memory, for the three spreadsheet formats.

/// A cell as it is stored.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    /// Nothing.
    Empty,
    /// Text.
    Text(String),
    /// A number with its number format, such as `General`, `0.00` or `dd/mm/yyyy`. Dates are numbers too.
    Number(f64, &'static str),
    /// Yes or no.
    Boolean(bool),
    /// An error, such as `#REF!`.
    Error(&'static str),
    /// A formula, with the result that the spreadsheet saved.
    Formula(String, Box<Cell>),
}

impl Cell {
    /// Creates a text cell.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// Creates a number without a format.
    #[must_use]
    pub const fn general(value: f64) -> Self {
        Self::Number(value, "General")
    }

    /// Creates a number of cents with two decimals.
    #[must_use]
    pub fn cents(value: i64) -> Self {
        Self::Number(value as f64 / 100.0, "#,##0.00")
    }

    /// Creates a whole number.
    #[must_use]
    pub const fn whole(value: i64) -> Self {
        Self::Number(value as f64, "General")
    }

    /// The cell that has the value: for a formula, its saved result.
    #[must_use]
    pub fn shown(&self) -> &Self {
        match self {
            Self::Formula(_, result) => result,
            other => other,
        }
    }
}

impl From<&str> for Cell {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

/// A rectangle of merged cells: first row, first column, last row, last column, from 0.
pub type Merge = (usize, usize, usize, usize);

/// One sheet.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// Its name.
    pub name: String,
    /// The rows, from the first one. A row can be shorter than the others.
    pub rows: Vec<Vec<Cell>>,
    /// Merged cells. Only the first cell of each one has a value.
    pub merges: Vec<Merge>,
    /// Hidden rows, from 0.
    pub hidden_rows: Vec<usize>,
    /// True when the sheet is hidden.
    pub hidden: bool,
}

impl Sheet {
    /// Creates a sheet with rows.
    pub fn new(name: impl Into<String>, rows: Vec<Vec<Cell>>) -> Self {
        Self {
            name: name.into(),
            rows,
            ..Self::default()
        }
    }

    pub(crate) fn width(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }
}

/// A complete file.
#[derive(Clone, Debug, Default)]
pub struct Workbook {
    /// Its sheets.
    pub sheets: Vec<Sheet>,
    /// True for the date system that starts in 1904.
    pub system_1904: bool,
}

impl Workbook {
    /// Creates a file with one sheet.
    #[must_use]
    pub fn one(sheet: Sheet) -> Self {
        Self {
            sheets: vec![sheet],
            system_1904: false,
        }
    }

    /// Every number format of the file, `General` first.
    pub(crate) fn formats(&self) -> Vec<&'static str> {
        let mut formats = vec!["General"];
        for cell in self
            .sheets
            .iter()
            .flat_map(|sheet| sheet.rows.iter().flatten())
        {
            if let Cell::Number(_, format) = cell.shown()
                && !formats.contains(format)
            {
                formats.push(format);
            }
        }
        formats
    }
}

/// The name of a cell, such as `B3`.
pub(crate) fn reference(row: usize, column: usize) -> String {
    let mut letters = Vec::new();
    let mut rest = column + 1;
    while rest > 0 {
        letters.push(char::from(
            b'A' + u8::try_from((rest - 1) % 26).unwrap_or(0),
        ));
        rest = (rest - 1) / 26;
    }
    format!("{}{}", letters.iter().rev().collect::<String>(), row + 1)
}

#[cfg(test)]
mod tests {
    use super::reference;

    #[test]
    fn cells_have_the_names_of_a_spreadsheet() {
        assert_eq!(reference(0, 0), "A1");
        assert_eq!(reference(9, 25), "Z10");
        assert_eq!(reference(0, 26), "AA1");
        assert_eq!(reference(0, 702), "AAA1");
    }
}
