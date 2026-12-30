//! A workbook with a sheet for each table.
//!
//! Excel keeps a number with 15 digits, has no day before 1900, and cuts what is too long. So [`misfit`] refuses a table
//! that does not fit, and [`is_exact`] says which columns have to go as texts. Nothing is cut or rounded.

use crate::OutputError;
use crate::table::Table;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::{ColumnId, TableId};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook, Worksheet, XlsxError};
use std::collections::HashSet;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// Rows of a sheet, without the one of the headers.
const MOST_ROWS: u64 = 1_048_575;
const MOST_COLUMNS: usize = 16_384;
/// Units of UTF-16 in a cell and in the name of a sheet.
const LONGEST_CELL: u64 = 32_767;
const LONGEST_NAME: usize = 31;
/// Digits that Excel keeps of a number.
const DIGITS: usize = 15;
/// Excel believes that 1900 had a day more in February, so other programs read the days before in another way.
const FIRST_DAY: &str = "1900-03-01";
/// Letters of a moment and of a time without parts of a second. Excel shows them without a word when there are more.
const MOMENT: u64 = 19;
const TIME: u64 = 8;
/// Rows that say how wide a column is.
const SEEN: u32 = 200;
const NARROWEST: usize = 8;
const WIDEST: usize = 60;

/// How far the values of a column go, as texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    /// Units of UTF-16 of the longest one.
    pub longest: u64,
    /// The lowest number or day.
    pub low: Option<String>,
    /// The highest number or day.
    pub high: Option<String>,
}

/// Why a table does not fit in a workbook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// A sheet cannot have its name.
    Name,
    /// Another table has the same name for Excel.
    SameName,
    /// It has too many rows.
    Rows,
    /// It has too many columns.
    Columns,
    /// A text of this column is too long.
    Cell(ColumnId),
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && units(name) <= LONGEST_NAME
        && !name.contains(['[', ']', ':', '*', '?', '/', '\\'])
        && !name.contains(char::is_control)
        && !name.starts_with('\'')
        && !name.ends_with('\'')
        && name.to_lowercase() != "history"
}

/// The first table whose name or columns do not fit in a workbook. It needs no rows, so it can be asked early.
#[must_use]
pub fn unfit<'a>(tables: impl IntoIterator<Item = &'a Table>) -> Option<(TableId, Misfit)> {
    let mut names = HashSet::new();
    tables.into_iter().find_map(|table| {
        let columns = table.columns.len() + usize::from(table.generated.is_some());
        let why = if !is_name(&table.title) {
            Misfit::Name
        } else if !names.insert(table.title.to_lowercase()) {
            Misfit::SameName
        } else if columns > MOST_COLUMNS {
            Misfit::Columns
        } else {
            return None;
        };
        Some((table.id, why))
    })
}

/// Why the rows of a table do not fit in a sheet. `extents` has the columns of the table in their order.
#[must_use]
pub fn misfit(table: &Table, rows: u64, extents: &[Extent]) -> Option<Misfit> {
    if rows > MOST_ROWS {
        return Some(Misfit::Rows);
    }
    let mut columns = table.columns.iter().zip(extents);
    let long = columns.find(|(_, extent)| extent.longest > LONGEST_CELL);
    long.map(|(column, _)| Misfit::Cell(column.id))
}

/// True when Excel keeps every value of the column as it is. The values of another column go as texts.
#[must_use]
pub fn is_exact(kind: ColumnType, extent: &Extent) -> bool {
    let both = |is_good: fn(&str) -> bool| {
        let mut ends = [&extent.low, &extent.high].into_iter().flatten();
        ends.all(|text| is_good(text))
    };
    let is_day = |text: &str| text.as_bytes().get(4) == Some(&b'-') && text >= FIRST_DAY;
    match kind {
        ColumnType::Raw | ColumnType::Text | ColumnType::Boolean => true,
        ColumnType::Integer | ColumnType::Decimal { .. } => both(|text| {
            let digits = text.trim_start_matches(['-', '0', '.']).bytes();
            digits.filter(u8::is_ascii_digit).count() <= DIGITS
        }),
        ColumnType::Date => both(is_day),
        ColumnType::DateTime => extent.longest <= MOMENT && both(is_day),
        ColumnType::Time => extent.longest <= TIME,
    }
}

fn error(error: XlsxError) -> OutputError {
    match error {
        XlsxError::IoError(error) => error.into(),
        XlsxError::RowColumnLimitError | XlsxError::MaxStringLengthExceeded => OutputError::Value,
        _ => OutputError::Write,
    }
}

/// A workbook while its sheets arrive.
pub(super) struct Book(Workbook);

impl Book {
    /// Starts a workbook. The rows wait in files of this folder, and not in the memory.
    pub(super) fn new(cache: &Path) -> Result<Self, OutputError> {
        let mut book = Workbook::new();
        book.set_tempdir(cache).map_err(error)?;
        Ok(Self(book))
    }

    pub(super) fn sheet(
        &mut self,
        table: &Table,
        as_text: &[usize],
    ) -> Result<SheetWriter<'_>, OutputError> {
        let sheet = self.0.add_worksheet_with_constant_memory().map_err(error)?;
        sheet.set_name(&table.title).map_err(error)?;
        sheet.set_freeze_panes(1, 0).map_err(error)?;
        let bold = Format::new().set_bold();
        let titles = table.columns.iter().map(|column| column.title.as_str());
        let mut widths = Vec::new();
        for (place, title) in (0..).zip(table.generated.as_deref().into_iter().chain(titles)) {
            sheet
                .write_string_with_format(0, place, title, &bold)
                .map_err(error)?;
            widths.push(units(title));
        }
        let kinds = table.columns.iter().enumerate().map(|(place, column)| {
            let kind = if as_text.contains(&place) {
                ColumnType::Text
            } else {
                column.kind
            };
            (kind, format(kind))
        });
        Ok(SheetWriter {
            sheet,
            kinds: kinds.collect(),
            number: format(ColumnType::Integer),
            widths,
            row: 0,
        })
    }

    /// Writes the workbook into a file that is there and empty.
    pub(super) fn save(mut self, path: &Path) -> Result<(), OutputError> {
        let file = File::options().write(true).open(path)?;
        let mut file = BufWriter::new(file);
        self.0.save_to_writer(&mut file).map_err(error)?;
        file.into_inner()
            .map_err(|error| OutputError::from(error.into_error()))?;
        Ok(())
    }
}

fn format(kind: ColumnType) -> Format {
    let shape = match kind {
        ColumnType::Raw | ColumnType::Text => "@".to_owned(),
        ColumnType::Integer | ColumnType::Decimal { scale: 0 } => "0".to_owned(),
        ColumnType::Decimal { scale } => format!("0.{}", "0".repeat(usize::from(scale))),
        ColumnType::Date => "yyyy-mm-dd".to_owned(),
        ColumnType::DateTime => "yyyy-mm-dd hh:mm:ss".to_owned(),
        ColumnType::Time => "hh:mm:ss".to_owned(),
        ColumnType::Boolean => return Format::new(),
    };
    Format::new().set_num_format(shape)
}

/// A sheet while its rows arrive.
pub struct SheetWriter<'a> {
    sheet: &'a mut Worksheet,
    kinds: Vec<(ColumnType, Format)>,
    number: Format,
    widths: Vec<usize>,
    row: u32,
}

impl SheetWriter<'_> {
    pub(super) fn row(
        &mut self,
        number: Option<u64>,
        cells: &[Option<&str>],
    ) -> Result<(), OutputError> {
        let first = usize::from(number.is_some());
        if cells.len() != self.kinds.len() || cells.len() + first != self.widths.len() {
            return Err(OutputError::Value);
        }
        self.row += 1;
        let (sheet, row) = (&mut *self.sheet, self.row);
        if let Some(number) = number {
            let number = u32::try_from(number).map_err(|_| OutputError::Value)?;
            sheet
                .write_number_with_format(row, 0, number, &self.number)
                .map_err(error)?;
        }
        for (place, (cell, (kind, format))) in cells.iter().zip(&self.kinds).enumerate() {
            let Some(text) = *cell else { continue };
            let place = place + first;
            if row <= SEEN
                && let Some(width) = self.widths.get_mut(place)
            {
                *width = units(text).max(*width);
            }
            let place = u16::try_from(place).map_err(|_| OutputError::Value)?;
            match kind {
                ColumnType::Raw | ColumnType::Text => {
                    sheet.write_string_with_format(row, place, text, format)
                }
                ColumnType::Integer | ColumnType::Decimal { .. } => {
                    let number: f64 = text.parse().map_err(|_| OutputError::Value)?;
                    sheet.write_number_with_format(row, place, number, format)
                }
                ColumnType::Date | ColumnType::DateTime | ColumnType::Time => {
                    let time = ExcelDateTime::parse_from_str(text);
                    let time = time.map_err(|_| OutputError::Value)?;
                    sheet.write_datetime_with_format(row, place, &time, format)
                }
                ColumnType::Boolean => {
                    let value = text.parse().map_err(|_| OutputError::Value)?;
                    sheet.write_boolean(row, place, value)
                }
            }
            .map_err(error)?;
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<(), OutputError> {
        for (place, width) in (0..).zip(&self.widths) {
            // A little more than the letters, because the headers are bold.
            let width = u16::try_from((width + 2).clamp(NARROWEST, WIDEST));
            let width = width.map_err(|_| OutputError::Write)?;
            self.sheet.set_column_width(place, width).map_err(error)?;
        }
        Ok(())
    }
}
