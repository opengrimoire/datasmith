//! Spreadsheets: Excel (new and old) and LibreOffice.
//!
//! `calamine` reads the cells of Excel. This module adds what a person sees and the crate does not say: the hidden
//! rows, and the shown text of a code such as `00042` whose stored value is the number 42.

use crate::cell::{Cell, Row, Stored};
use crate::error::ReadError;
use crate::limits::Limits;
use crate::ods::Ods;
use crate::xls::{self, Shown};
use crate::xml::{Piece, Xml};
use calamine::{
    Data, DataRef, Dimensions, Reader, SheetType, SheetVisible, Xls, XlsError, XlsOptions, Xlsx,
    XlsxError,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, Read, Seek};
use std::ops::ControlFlow;
use std::path::Path;

/// Cells that are shown as one. All numbers count from 1 for rows, as a spreadsheet does, and from 0 for columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merge {
    /// First and last row.
    pub rows: (u64, u64),
    /// First and last column.
    pub columns: (usize, usize),
}

impl From<Dimensions> for Merge {
    fn from(area: Dimensions) -> Self {
        Self {
            rows: (u64::from(area.start.0) + 1, u64::from(area.end.0) + 1),
            columns: (area.start.1 as usize, area.end.1 as usize),
        }
    }
}

/// A sheet of a book.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// The name.
    pub name: String,
    /// True when the book hides it.
    pub hidden: bool,
}

/// An open book.
pub enum Book {
    /// Excel since 2007.
    Xlsx(Box<Xlsx<BufReader<File>>>, std::path::PathBuf),
    /// Excel before 2007.
    Xls(Box<Xls<Cursor<Vec<u8>>>>, Vec<Shown>),
    /// LibreOffice.
    Ods(Ods),
}

impl Book {
    /// Opens a book of Excel since 2007.
    pub fn xlsx(path: &Path) -> Result<Self, ReadError> {
        let book = Xlsx::new(open(path)?).map_err(|error| xlsx_error(&error))?;
        Ok(Self::Xlsx(Box::new(book), path.to_owned()))
    }

    /// Opens a book of Excel before 2007.
    pub fn xls(path: &Path, limits: &Limits) -> Result<Self, ReadError> {
        // The complete file is in memory, because its parts are in any order.
        let mut bytes = Vec::new();
        open(path)?
            .take(limits.old_book_bytes + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| ReadError::Unreadable)?;
        if bytes.len() as u64 > limits.old_book_bytes {
            return Err(ReadError::TooLarge);
        }
        let shown = match xls::shown(&bytes) {
            // A new book with a password has the outer format of an old one.
            Err(ReadError::Broken) => {
                return match Xlsx::new(Cursor::new(bytes)) {
                    Err(XlsxError::Password) => Err(ReadError::Password),
                    _ => Err(ReadError::Broken),
                };
            }
            shown => shown?,
        };
        let mut options = XlsOptions::default();
        options.max_cells = limits.old_book_cells;
        match Xls::new_with_options(Cursor::new(bytes), options) {
            Ok(book) => Ok(Self::Xls(Box::new(book), shown)),
            Err(XlsError::Password) => Err(ReadError::Password),
            Err(XlsError::CellLimitExceeded { .. }) => Err(ReadError::TooLarge),
            Err(_) => Err(ReadError::Broken),
        }
    }

    /// The sheets with cells, in the order of the book.
    #[must_use]
    pub fn sheets(&self) -> Vec<Sheet> {
        let metadata = match self {
            Self::Xlsx(book, _) => book.sheets_metadata(),
            Self::Xls(book, _) => book.sheets_metadata(),
            Self::Ods(book) => return book.sheets(),
        };
        metadata
            .iter()
            .filter(|sheet| sheet.typ == SheetType::WorkSheet)
            .map(|sheet| Sheet {
                name: sheet.name.clone(),
                hidden: sheet.visible != SheetVisible::Visible,
            })
            .collect()
    }

    /// The merged cells of a sheet.
    pub fn merges(&mut self, sheet: &str) -> Result<Vec<Merge>, ReadError> {
        let areas = match self {
            Self::Xlsx(book, _) => book
                .merge_cells_by_sheet_name(sheet)
                .map_err(|error| xlsx_error(&error))?,
            Self::Xls(book, _) => book
                .merge_cells_by_sheet_name(sheet)
                .map_err(|_| ReadError::Broken)?,
            Self::Ods(book) => return book.merges(sheet),
        };
        Ok(areas.into_iter().map(Merge::from).collect())
    }

    /// Reads the rows of a sheet that have a value.
    pub fn read_rows(
        &mut self,
        sheet: &str,
        limits: &Limits,
        mut sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        match self {
            Self::Xlsx(book, path) => {
                let hidden = hidden_rows(path, sheet)?;
                let mut reader = book
                    .worksheet_cells_reader(sheet)
                    .map_err(|error| xlsx_error(&error))?;
                let formats: Vec<NumberFormat> = reader
                    .styles()
                    .iter()
                    .map(|style| {
                        style
                            .number_format
                            .as_ref()
                            .map(|format| NumberFormat::of(&format.format_code))
                            .unwrap_or_default()
                    })
                    .collect();
                let mut rows = Rows::new(limits, hidden);
                loop {
                    let next = reader
                        .next_cell_with_style_id()
                        .map_err(|error| xlsx_error(&error))?;
                    let Some((cell, style)) = next else { break };
                    let (row, column) = cell.get_position();
                    let format = formats.get(style).copied().unwrap_or_default();
                    let value = excel_cell(cell.get_value(), format);
                    if rows
                        .add(u64::from(row) + 1, column as usize, value, &mut sink)?
                        .is_break()
                    {
                        return Ok(());
                    }
                }
                rows.finish(&mut sink)
            }
            Self::Xls(book, shown) => {
                let place = book
                    .sheets_metadata()
                    .iter()
                    .position(|known| known.name == sheet);
                let shown = place
                    .and_then(|place| shown.get(place))
                    .ok_or(ReadError::Broken)?;
                let range = book.worksheet_range(sheet).map_err(|_| ReadError::Broken)?;
                let Some((first_row, first_column)) = range.start() else {
                    return Ok(());
                };
                let mut rows = Rows::new(limits, shown.hidden.clone());
                for (row, column, value) in range.used_cells() {
                    let row = u64::from(first_row) + row as u64;
                    let column = first_column as usize + column;
                    let place = u32::try_from(row).ok().zip(u16::try_from(column).ok());
                    let format = place.and_then(|place| shown.formats.get(&place));
                    let value = excel_cell(&borrowed(value), format.copied().unwrap_or_default());
                    if rows.add(row + 1, column, value, &mut sink)?.is_break() {
                        return Ok(());
                    }
                }
                rows.finish(&mut sink)
            }
            Self::Ods(book) => book.read_rows(sheet, limits, sink),
        }
    }
}

fn open(path: &Path) -> Result<BufReader<File>, ReadError> {
    File::open(path)
        .map(BufReader::new)
        .map_err(|_| ReadError::Unreadable)
}

const fn xlsx_error(error: &XlsxError) -> ReadError {
    match error {
        XlsxError::Password => ReadError::Password,
        XlsxError::Io(_) => ReadError::Unreadable,
        _ => ReadError::Broken,
    }
}

/// Collects cells into rows.
struct Rows<'a> {
    limits: &'a Limits,
    hidden: BTreeSet<u64>,
    row: Row,
    count: u64,
}

impl<'a> Rows<'a> {
    const fn new(limits: &'a Limits, hidden: BTreeSet<u64>) -> Self {
        let row = Row {
            number: 0,
            cells: Vec::new(),
            hidden: false,
            broken: false,
        };
        Self {
            limits,
            hidden,
            row,
            count: 0,
        }
    }

    fn add(
        &mut self,
        number: u64,
        column: usize,
        cell: Cell,
        sink: &mut impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, ReadError> {
        if cell.text.is_empty() {
            return Ok(ControlFlow::Continue(()));
        }
        if column >= self.limits.columns {
            return Err(ReadError::TooLarge);
        }
        if number != self.row.number {
            if self.send(sink)?.is_break() {
                return Ok(ControlFlow::Break(()));
            }
            self.row.number = number;
            self.row.hidden = self.hidden.contains(&number);
        }
        if self.row.cells.len() <= column {
            self.row.cells.resize_with(column + 1, Cell::default);
        }
        if let Some(place) = self.row.cells.get_mut(column) {
            *place = cell;
        }
        Ok(ControlFlow::Continue(()))
    }

    fn send(
        &mut self,
        sink: &mut impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, ReadError> {
        if self.row.cells.is_empty() {
            return Ok(ControlFlow::Continue(()));
        }
        self.count += 1;
        self.limits.check(self.count, &self.row)?;
        Ok(sink(std::mem::take(&mut self.row)))
    }

    fn finish(&mut self, sink: &mut impl FnMut(Row) -> ControlFlow<()>) -> Result<(), ReadError> {
        self.send(sink).map(|_| ())
    }
}

fn borrowed(value: &Data) -> DataRef<'_> {
    match value {
        Data::Int(number) => DataRef::Int(*number),
        Data::Float(number) => DataRef::Float(*number),
        Data::String(text) => DataRef::SharedString(text),
        Data::Bool(value) => DataRef::Bool(*value),
        Data::DateTime(value) => DataRef::DateTime(*value),
        Data::DateTimeIso(text) => DataRef::DateTimeIso(text.clone()),
        Data::DurationIso(text) => DataRef::DurationIso(text.clone()),
        Data::Error(error) => DataRef::Error(error.clone()),
        Data::Empty => DataRef::Empty,
    }
}

/// What the format of a cell says about its number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NumberFormat {
    /// The digits of a format such as `00000`, which shows a code. Zero for any other format.
    code_digits: u8,
    /// The decimals that a format such as `#,##0.00` always shows.
    decimals: u8,
}

impl NumberFormat {
    /// Reads the code of a format.
    pub fn of(format: &str) -> Self {
        let code = format.trim_matches('"');
        if code.len() > 1 && code.bytes().all(|byte| byte == b'0') {
            return Self {
                code_digits: u8::try_from(code.len()).unwrap_or(0),
                decimals: 0,
            };
        }
        // Text between quotes, colors between brackets, and the letter after these marks are only decoration.
        let mut marks = String::new();
        let mut letters = format.chars();
        while let Some(letter) = letters.next() {
            match letter {
                ';' => break,
                '"' => drop(letters.find(|&letter| letter == '"')),
                '[' => drop(letters.find(|&letter| letter == ']')),
                '\\' | '_' | '*' => drop(letters.next()),
                _ => marks.push(letter),
            }
        }
        // The number of a share or of a scientific format has more decimals than it shows.
        let is_plain = !marks.contains(['%', 'E', 'e', '/']);
        let decimals = marks.split_once('.').filter(|_| is_plain);
        let decimals = decimals.map_or(0, |(_, end)| {
            end.bytes().take_while(|&byte| byte == b'0').count()
        });
        Self {
            code_digits: 0,
            decimals: u8::try_from(decimals).unwrap_or(0),
        }
    }

    /// The formats that a program knows by their number, so an old file does not write them.
    pub const fn built_in(number: u16) -> Self {
        let decimals = match number {
            2 | 4 | 7 | 8 | 39 | 40 | 43 | 44 => 2,
            _ => 0,
        };
        Self {
            code_digits: 0,
            decimals,
        }
    }
}

/// The decimals of a number that is shown as `$ 1,250.00`. Zero when the mark can separate groups.
pub fn shown_decimals(text: &str) -> u8 {
    let Some((start, end)) = text.trim().rsplit_once(['.', ',']) else {
        return 0;
    };
    let digits = end.bytes().take_while(u8::is_ascii_digit).count();
    let after = end.get(digits..).unwrap_or_default();
    let is_plain = start.bytes().any(|byte| byte.is_ascii_digit())
        && !after.contains(['%', '/', ':'])
        && !after.starts_with(['E', 'e'])
        && matches!(digits, 1 | 2);
    if is_plain {
        u8::try_from(digits).unwrap_or(0)
    } else {
        0
    }
}

fn excel_cell(value: &DataRef<'_>, format: NumberFormat) -> Cell {
    match value {
        DataRef::Empty => Cell::default(),
        DataRef::String(text) => Cell::text(text.clone()),
        DataRef::SharedString(text) => Cell::text(*text),
        DataRef::Int(number) => number_cell(*number as f64, format),
        DataRef::Float(number) => number_cell(*number, format),
        DataRef::Bool(value) => Cell::new(value.to_string(), Stored::Boolean),
        DataRef::Error(error) => Cell::new(error.to_string(), Stored::Error),
        DataRef::DateTime(value) => {
            if value.is_duration() {
                return duration_cell(value.as_f64());
            }
            let (year, month, day, hour, minute, second, thousandth) = value.to_ymd_hms_milli();
            moment_cell(
                value.as_f64(),
                (year, month, day),
                (hour, minute, second),
                thousandth,
            )
        }
        DataRef::DateTimeIso(text) => iso_cell(text),
        DataRef::DurationIso(text) => {
            Cell::new(clock(text).unwrap_or_else(|| text.clone()), Stored::Time)
        }
    }
}

/// A number as a person expects it. In a number with decimals, the digits after the first 15 are noise of the binary
/// format. In a whole number they are part of an identifier.
pub fn number_text(number: f64) -> String {
    if number.fract() == 0.0 && number != 0.0 {
        return format!("{number}");
    }
    let rounded = format!("{number:.14e}").parse().unwrap_or(number);
    let text = format!("{rounded}");
    if text == "-0" { "0".to_owned() } else { text }
}

fn number_cell(number: f64, format: NumberFormat) -> Cell {
    let text = number_text(number);
    let digits = usize::from(format.code_digits);
    if digits > 0 && text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Cell::text(format!("{text:0>digits$}"));
    }
    Cell::new(text, Stored::Number).showing(format.decimals)
}

fn moment_cell(value: f64, day: (u16, u8, u8), clock: (u8, u8, u8), thousandth: u16) -> Cell {
    let date = format!("{:04}-{:02}-{:02}", day.0, day.1, day.2);
    let time = format!("{:02}:{:02}:{:02}", clock.0, clock.1, clock.2);
    let time = if thousandth == 0 {
        time
    } else {
        format!("{time}.{thousandth:03}")
    };
    if (0.0..1.0).contains(&value) {
        Cell::new(time, Stored::Time)
    } else if clock == (0, 0, 0) && thousandth == 0 {
        Cell::new(date, Stored::Date)
    } else {
        Cell::new(format!("{date}T{time}"), Stored::DateTime)
    }
}

/// A length of time, such as `26:30:00`. Below one day, it is the same as a time of the day.
fn duration_cell(days: f64) -> Cell {
    let seconds = (days * 86_400.0).round() as i64;
    let sign = if seconds < 0 { "-" } else { "" };
    let seconds = seconds.unsigned_abs();
    let text = format!(
        "{sign}{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    if days < 1.0 && sign.is_empty() {
        Cell::new(text, Stored::Time)
    } else {
        Cell::text(text)
    }
}

/// A date as LibreOffice and some versions of Excel write it.
pub fn iso_cell(text: &str) -> Cell {
    let text = text.trim_end_matches('Z');
    match text.split_once('T') {
        Some((day, time)) if time.trim_matches(['0', ':', '.']).is_empty() => {
            Cell::new(day, Stored::Date)
        }
        Some((day, time)) => {
            let time = if time.len() == 5 {
                format!("{time}:00")
            } else {
                time.to_owned()
            };
            Cell::new(format!("{day}T{time}"), Stored::DateTime)
        }
        None => Cell::new(text, Stored::Date),
    }
}

/// Turns `PT08H30M00S` into `08:30:00`. Parts of a second stay.
pub fn clock(text: &str) -> Option<String> {
    let (hours, rest) = text.strip_prefix("PT")?.split_once('H')?;
    let (minutes, rest) = rest.split_once('M')?;
    let seconds = rest.strip_suffix('S')?;
    let (seconds, parts) = seconds.split_once(['.', ',']).unwrap_or((seconds, ""));
    let parts = parts.trim_end_matches('0');
    if !parts.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let dot = if parts.is_empty() { "" } else { "." };
    let part = |digits: &str| digits.parse::<u32>().ok();
    Some(format!(
        "{:02}:{:02}:{:02}{dot}{parts}",
        part(hours)?,
        part(minutes)?,
        part(seconds)?
    ))
}

/// The hidden rows of a sheet of Excel. A filter hides rows too.
fn hidden_rows(path: &Path, sheet: &str) -> Result<BTreeSet<u64>, ReadError> {
    let mut archive = zip::ZipArchive::new(open(path)?).map_err(|_| ReadError::Broken)?;
    let Some(part) = sheet_part(&mut archive, sheet)? else {
        return Ok(BTreeSet::new());
    };
    let mut hidden = BTreeSet::new();
    let mut number = 0;
    let file = archive.by_name(&part).map_err(|_| ReadError::Broken)?;
    let mut xml = Xml::new(BufReader::new(file));
    while let Some(piece) = xml.piece()? {
        match piece {
            Piece::Open(tag, _) if local(tag.name) == "row" => {
                number = tag
                    .number("r")
                    .map_or(u64::saturating_add(number, 1), |row| row as u64);
                if matches!(tag.attribute("hidden").as_deref(), Some("1" | "true")) {
                    hidden.insert(number);
                }
            }
            Piece::Close(name) if local(name) == "sheetData" => break,
            _ => {}
        }
    }
    Ok(hidden)
}

/// The name of an element without its prefix.
pub fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, local)| local)
}

/// The path of a sheet inside the archive.
fn sheet_part<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    sheet: &str,
) -> Result<Option<String>, ReadError> {
    let mut id = None;
    each_tag(archive, "xl/workbook.xml", |tag| {
        if local(tag.name) == "sheet" && tag.attribute("name").as_deref() == Some(sheet) {
            id = tag.prefixed("id");
        }
    })?;
    let mut targets = BTreeMap::new();
    each_tag(archive, "xl/_rels/workbook.xml.rels", |tag| {
        if let (Some(id), Some(target)) = (tag.attribute("Id"), tag.attribute("Target")) {
            targets.insert(id, target);
        }
    })?;
    Ok(id.and_then(|id| targets.remove(&id)).map(|target| {
        target
            .strip_prefix('/')
            .map_or_else(|| format!("xl/{target}"), str::to_owned)
    }))
}

fn each_tag<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    part: &str,
    mut visit: impl FnMut(crate::xml::Tag<'_>),
) -> Result<(), ReadError> {
    let Ok(file) = archive.by_name(part) else {
        return Ok(());
    };
    let mut xml = Xml::new(BufReader::new(file));
    while let Some(piece) = xml.piece()? {
        if let Piece::Open(tag, _) = piece {
            visit(tag);
        }
    }
    Ok(())
}

/// The folder of an Excel file with the rows of its sheets.
const SHEETS: &str = "xl/worksheets/";

/// Checks that the content of an archive is not far larger than the archive, by reading it.
///
/// An archive says the size of its content, but a hostile one can lie. A part that waits complete in memory has a
/// lower limit than the rows of a sheet.
pub fn check_archive(path: &Path, limits: &Limits) -> Result<Vec<String>, ReadError> {
    let mut archive = zip::ZipArchive::new(open(path)?).map_err(|_| ReadError::Broken)?;
    let mut names = Vec::new();
    let mut total = 0_u64;
    for place in 0..archive.len() {
        let mut file = archive.by_index(place).map_err(|error| match error {
            zip::result::ZipError::UnsupportedArchive(zip::result::ZipError::PASSWORD_REQUIRED) => {
                ReadError::Password
            }
            _ => ReadError::Broken,
        })?;
        let name = file.name().map_err(|_| ReadError::Broken)?.into_owned();
        let allowed = (file.compressed_size().max(1024) * limits.expansion)
            .min(limits.unpacked_bytes - total);
        // Only the rows of a sheet are read one after the other. Every other part waits complete in memory.
        let allowed = if name.starts_with(SHEETS) {
            allowed
        } else {
            allowed.min(limits.kept_bytes)
        };
        total += count_bytes(&mut BufReader::new(&mut file), allowed)?;
        names.push(name);
    }
    Ok(names)
}

fn count_bytes(input: &mut impl BufRead, allowed: u64) -> Result<u64, ReadError> {
    let mut total = 0;
    loop {
        let length = input.fill_buf().map_err(|_| ReadError::Broken)?.len();
        if length == 0 {
            return Ok(total);
        }
        input.consume(length);
        total += length as u64;
        if total > allowed {
            return Err(ReadError::TooLarge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        NumberFormat, check_archive, clock, duration_cell, iso_cell, number_cell, number_text,
        shown_decimals,
    };
    use crate::cell::Stored;
    use crate::error::ReadError;
    use crate::limits::Limits;
    use std::io::Write;

    #[test]
    fn a_part_that_waits_in_memory_has_a_lower_limit_than_the_rows_of_a_sheet() {
        let folder = tempfile::tempdir().unwrap();
        let book = |part: &str| {
            let path = folder
                .path()
                .join(format!("{}.xlsx", part.replace('/', "-")));
            let mut archive = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            archive.start_file(part, options).unwrap();
            archive.write_all(&vec![b'0'; 1 << 16]).unwrap();
            archive.finish().unwrap();
            path
        };
        let limits = Limits {
            kept_bytes: 1 << 10,
            ..Limits::default()
        };
        let texts = check_archive(&book("xl/sharedStrings.xml"), &limits);
        assert_eq!(texts, Err(ReadError::TooLarge));
        let rows = check_archive(&book("xl/worksheets/sheet1.xml"), &limits);
        assert_eq!(rows, Ok(vec!["xl/worksheets/sheet1.xml".to_owned()]));
    }

    #[test]
    fn an_archive_that_grows_too_much_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("book.xlsx");
        let mut archive = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        archive.start_file("xl/workbook.xml", options).unwrap();
        let zeros = vec![b'0'; 1 << 20];
        for _ in 0..8 {
            archive.write_all(&zeros).unwrap();
        }
        archive.finish().unwrap();
        let limits = Limits::default();
        let refused = [
            Limits {
                expansion: 10,
                ..limits
            },
            Limits {
                unpacked_bytes: 1 << 20,
                ..limits
            },
        ];
        for limits in refused {
            assert_eq!(check_archive(&path, &limits), Err(ReadError::TooLarge));
        }
        let limits = Limits {
            expansion: 10_000,
            ..limits
        };
        assert_eq!(check_archive(&path, &limits).unwrap().len(), 1);
    }

    #[test]
    fn numbers_lose_the_noise_of_the_binary_format() {
        assert_eq!(number_text(25_492.8 + 1e-11), "25492.8");
        assert_eq!(number_text(0.1 + 0.2), "0.3");
        assert_eq!(number_text(-0.0), "0");
        assert_eq!(number_text(123_456_789_012_345.0), "123456789012345");
        assert_eq!(number_text(1_234_567_890_123_456.0), "1234567890123456");
    }

    #[test]
    fn a_format_of_zeros_shows_a_code() {
        let digits = |format| NumberFormat::of(format).code_digits;
        assert_eq!((digits("00000"), digits("0"), digits("0.00")), (5, 0, 0));
        let cell = number_cell(42.0, NumberFormat::of("00000"));
        assert_eq!((cell.text.as_str(), cell.stored), ("00042", Stored::Text));
    }

    #[test]
    fn a_format_can_always_show_decimals() {
        for (format, decimals) in [
            ("0.00", 2),
            ("#,##0.00", 2),
            ("_-\"$\"* #,##0.00_-;\\-\"$\"* #,##0.00_-", 2),
            ("[$€-40A] #,##0.0;[Red]-#,##0.00", 1),
            ("0.000", 3),
            ("General", 0),
            ("0.##", 0),
            ("0.00%", 0),
            ("0.00E+00", 0),
            ("0 \"kg.00\"", 0),
        ] {
            assert_eq!(NumberFormat::of(format).decimals, decimals, "{format}");
        }
        let cell = number_cell(150.0, NumberFormat::of("0.00"));
        assert_eq!((cell.text.as_str(), cell.decimals), ("150", 2));
    }

    #[test]
    fn a_shown_number_has_decimals_when_its_mark_is_sure() {
        for (text, decimals) in [
            ("150.00", 2),
            ("$ 1.250,00", 2),
            ("1,250.5 euros", 1),
            ("1.5E+06", 0),
            ("1,250", 0),
            ("150", 0),
            ("15.00%", 0),
            ("", 0),
        ] {
            assert_eq!(shown_decimals(text), decimals, "{text}");
        }
    }

    #[test]
    fn times_and_dates_have_one_form() {
        assert_eq!(clock("PT08H05M00S").as_deref(), Some("08:05:00"));
        assert_eq!(clock("PT08H05M00.2500S").as_deref(), Some("08:05:00.25"));
        assert_eq!(clock("PT08H05M00.000S").as_deref(), Some("08:05:00"));
        assert_eq!(iso_cell("2026-03-01T00:00:00").text, "2026-03-01");
        assert_eq!(iso_cell("2026-03-01T08:30").text, "2026-03-01T08:30:00");
        assert_eq!(duration_cell(1.5).text, "36:00:00");
    }
}
