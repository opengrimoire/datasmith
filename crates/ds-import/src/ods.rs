//! Books of LibreOffice and other programs that use OpenDocument.

use crate::cell::{Cell, Row, Stored};
use crate::error::ReadError;
use crate::limits::Limits;
use crate::sheet::{Merge, Sheet, clock, iso_cell, number_text, shown_decimals};
use crate::xml::{Piece, Tag, Xml};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

/// An open book.
pub struct Ods {
    path: PathBuf,
    sheets: Vec<Sheet>,
    limits: Limits,
}

/// The largest repeated text of one tag, in bytes.
const LARGEST_REPEAT: usize = 16 * 1024 * 1024;
/// The most merged cells of a sheet.
const MOST_MERGES: usize = 1_000_000;

/// What happened in the content of the book.
enum Event<'a> {
    /// The name of a sheet, and true when the book hides it.
    Sheet(&'a str, bool),
    /// A row, and the number of the last one of its repetitions.
    Row(Row, u64),
    Merge(Merge),
}

impl Ods {
    /// Opens a book.
    pub fn open(path: &Path, limits: &Limits) -> Result<Self, ReadError> {
        let mut book = Self {
            path: path.to_owned(),
            sheets: Vec::new(),
            limits: *limits,
        };
        if book.has_password()? {
            return Err(ReadError::Password);
        }
        let mut sheets = Vec::new();
        book.read(|event| {
            if let Event::Sheet(name, hidden) = event {
                sheets.push(Sheet {
                    name: name.to_owned(),
                    hidden,
                });
            }
            ControlFlow::Continue(())
        })?;
        book.sheets = sheets;
        Ok(book)
    }

    /// The sheets of the book.
    #[must_use]
    pub fn sheets(&self) -> Vec<Sheet> {
        self.sheets.clone()
    }

    /// The merged cells of a sheet.
    pub fn merges(&self, sheet: &str) -> Result<Vec<Merge>, ReadError> {
        let mut found = Vec::new();
        self.read_sheet(sheet, |event| {
            if let Event::Merge(merge) = event {
                found.push(merge);
            }
            if found.len() > MOST_MERGES {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        })?;
        if found.len() > MOST_MERGES {
            return Err(ReadError::TooLarge);
        }
        Ok(found)
    }

    /// Reads the rows of a sheet that have a value.
    pub fn read_rows(
        &self,
        sheet: &str,
        limits: &Limits,
        mut sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        let mut rows = 0;
        let mut result = Ok(());
        self.read_sheet(sheet, |event| {
            let Event::Row(row, last) = event else {
                return ControlFlow::Continue(());
            };
            // All repetitions count before the first one is made.
            rows += last - row.number + 1;
            result = limits.check(rows, &row);
            if result.is_err() {
                return ControlFlow::Break(());
            }
            for number in row.number..last {
                let copy = Row {
                    number,
                    ..row.clone()
                };
                if sink(copy).is_break() {
                    return ControlFlow::Break(());
                }
            }
            sink(Row {
                number: last,
                ..row
            })
        })?;
        result
    }

    fn read_sheet(
        &self,
        sheet: &str,
        mut sink: impl FnMut(Event<'_>) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        let mut inside = false;
        self.read(|event| match event {
            Event::Sheet(..) if inside => ControlFlow::Break(()),
            Event::Sheet(name, _) => {
                inside = name == sheet;
                ControlFlow::Continue(())
            }
            event if inside => sink(event),
            _ => ControlFlow::Continue(()),
        })
    }

    fn has_password(&self) -> Result<bool, ReadError> {
        let mut archive = self.archive()?;
        let Ok(file) = archive.by_name("META-INF/manifest.xml") else {
            return Ok(false);
        };
        let mut xml = Xml::new(BufReader::new(file));
        while let Some(piece) = xml.piece()? {
            if matches!(piece, Piece::Open(tag, _) if tag.name.ends_with("encryption-data")) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn archive(&self) -> Result<zip::ZipArchive<BufReader<File>>, ReadError> {
        let file = File::open(&self.path).map_err(|_| ReadError::Unreadable)?;
        zip::ZipArchive::new(BufReader::new(file)).map_err(|_| ReadError::Broken)
    }

    fn read(&self, sink: impl FnMut(Event<'_>) -> ControlFlow<()>) -> Result<(), ReadError> {
        let mut archive = self.archive()?;
        let file = archive
            .by_name("content.xml")
            .map_err(|_| ReadError::Broken)?;
        read_content(BufReader::new(file), &self.limits, sink)
    }
}

fn read_content(
    input: impl BufRead,
    limits: &Limits,
    mut sink: impl FnMut(Event<'_>) -> ControlFlow<()>,
) -> Result<(), ReadError> {
    let mut xml = Xml::new(input);
    let mut place = Place {
        columns: limits.columns.min(LARGEST_COLUMN),
        cell_bytes: limits.cell_bytes,
        ..Place::default()
    };
    while let Some(piece) = xml.piece()? {
        if place.piece(&piece, &mut sink)?.is_break() {
            break;
        }
    }
    Ok(())
}

/// The largest row and column that a sheet can have. A repetition above it is an error of the file.
const LARGEST_ROW: u64 = 1 << 24;
const LARGEST_COLUMN: usize = 1 << 14;

/// The place in the document, and the row that is being read.
#[derive(Default)]
struct Place {
    /// The most columns, and the longest cell.
    columns: usize,
    cell_bytes: usize,
    /// The style that is being read, and the styles that hide a sheet.
    style: String,
    hides: BTreeSet<String>,
    /// Tables inside a cell are not part of the sheet.
    depth: usize,
    row: Row,
    row_repeats: u64,
    column: usize,
    cell: Option<Open>,
    /// Inside a comment of a cell, whose text is not a value.
    comment: bool,
    paragraph: bool,
}

/// A cell that is being read.
struct Open {
    kind: String,
    value: Option<String>,
    shown: String,
    paragraphs: usize,
    repeats: usize,
}

impl Place {
    fn piece(
        &mut self,
        piece: &Piece<'_>,
        sink: &mut impl FnMut(Event<'_>) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, ReadError> {
        match piece {
            Piece::Open(tag, empty) => {
                let result = self.open(tag, *empty, sink);
                self.check_length()?;
                if *empty {
                    return if result.is_break() {
                        Ok(result)
                    } else {
                        self.close(tag.name, sink)
                    };
                }
                Ok(result)
            }
            Piece::Close(name) => self.close(name, sink),
            Piece::Text(text) => {
                if let Some(cell) = self
                    .cell
                    .as_mut()
                    .filter(|_| self.paragraph && !self.comment)
                {
                    cell.shown.push_str(text);
                }
                self.check_length()?;
                Ok(ControlFlow::Continue(()))
            }
        }
    }

    fn check_length(&self) -> Result<(), ReadError> {
        let long = self.cell.as_ref().map_or(0, |cell| cell.shown.len());
        if long > self.cell_bytes {
            return Err(ReadError::TooLarge);
        }
        Ok(())
    }

    fn open(
        &mut self,
        tag: &Tag<'_>,
        empty: bool,
        sink: &mut impl FnMut(Event<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        match tag.name {
            "style:style" => self.style = tag.attribute("style:name").unwrap_or_default(),
            "style:table-properties"
                if tag.attribute("table:display").as_deref() == Some("false") =>
            {
                self.hides.insert(self.style.clone());
            }
            "table:table" => {
                self.depth += 1;
                if self.depth == 1 {
                    self.row = Row::default();
                    let style = tag.attribute("table:style-name").unwrap_or_default();
                    return sink(Event::Sheet(
                        &tag.attribute("table:name").unwrap_or_default(),
                        self.hides.contains(&style),
                    ));
                }
            }
            "table:table-row" if self.depth == 1 => {
                let visibility = tag.attribute("table:visibility");
                self.row.hidden = matches!(visibility.as_deref(), Some("collapse" | "filter"));
                self.row.number = self.row.number.saturating_add(1);
                self.row_repeats =
                    tag.number("table:number-rows-repeated").unwrap_or(1).max(1) as u64;
                self.column = 0;
            }
            "table:table-cell" | "table:covered-table-cell" if self.depth == 1 => {
                let kind = tag.attribute("office:value-type").unwrap_or_default();
                let value = match kind.as_str() {
                    "date" => tag.attribute("office:date-value"),
                    "time" => tag.attribute("office:time-value"),
                    "boolean" => tag.attribute("office:boolean-value"),
                    "string" => tag.attribute("office:string-value"),
                    _ => tag.attribute("office:value"),
                };
                self.cell = Some(Open {
                    kind,
                    value,
                    shown: String::new(),
                    paragraphs: 0,
                    repeats: tag
                        .number("table:number-columns-repeated")
                        .unwrap_or(1)
                        .max(1),
                });
                let span = |name| tag.number(name).unwrap_or(1).max(1);
                let (rows, columns) = (
                    span("table:number-rows-spanned"),
                    span("table:number-columns-spanned"),
                );
                if rows > 1 || columns > 1 {
                    return sink(Event::Merge(Merge {
                        rows: (
                            self.row.number,
                            self.row.number.saturating_add(rows as u64 - 1),
                        ),
                        columns: (self.column, self.column.saturating_add(columns - 1)),
                    }));
                }
            }
            "office:annotation" => self.comment = !empty,
            "text:p" if !self.comment => {
                self.paragraph = !empty;
                if let Some(cell) = &mut self.cell {
                    if cell.paragraphs > 0 {
                        cell.shown.push('\n');
                    }
                    cell.paragraphs += 1;
                }
            }
            "text:s" | "text:tab" | "text:line-break" if !self.comment => {
                if let Some(cell) = &mut self.cell {
                    match tag.name {
                        "text:tab" => cell.shown.push('\t'),
                        "text:line-break" => cell.shown.push('\n'),
                        _ => {
                            let count = tag.number("text:c").unwrap_or(1).min(1024);
                            cell.shown.extend(std::iter::repeat_n(' ', count));
                        }
                    }
                }
            }
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn close(
        &mut self,
        name: &str,
        sink: &mut impl FnMut(Event<'_>) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, ReadError> {
        match name {
            "table:table" => self.depth = self.depth.saturating_sub(1),
            "office:annotation" => self.comment = false,
            "text:p" if !self.comment => self.paragraph = false,
            "table:table-cell" | "table:covered-table-cell" if self.depth == 1 => {
                self.finish_cell()?
            }
            "table:table-row" if self.depth == 1 => return self.finish_row(sink),
            _ => {}
        }
        Ok(ControlFlow::Continue(()))
    }

    fn finish_cell(&mut self) -> Result<(), ReadError> {
        let Some(open) = self.cell.take() else {
            return Ok(());
        };
        let open_repeats = open.repeats;
        let end = self.column.saturating_add(open_repeats);
        let cell = open.cell();
        if !cell.text.is_empty() {
            let bytes = cell.text.len().saturating_mul(open_repeats);
            if end > self.columns || cell.text.len() > self.cell_bytes || bytes > LARGEST_REPEAT {
                return Err(ReadError::TooLarge);
            }
            self.row.cells.resize_with(self.column, Cell::default);
            self.row.cells.resize(end, cell);
        }
        self.column = end;
        Ok(())
    }

    fn finish_row(
        &mut self,
        sink: &mut impl FnMut(Event<'_>) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, ReadError> {
        let first = self.row.number;
        let last = first.saturating_add(self.row_repeats - 1);
        let cells = std::mem::take(&mut self.row.cells);
        self.row.number = last;
        if cells.is_empty() {
            return Ok(ControlFlow::Continue(()));
        }
        if last > LARGEST_ROW {
            return Err(ReadError::TooLarge);
        }
        let row = Row {
            number: first,
            cells,
            hidden: self.row.hidden,
            broken: false,
        };
        Ok(sink(Event::Row(row, last)))
    }
}

impl Open {
    fn cell(self) -> Cell {
        let Some(value) = self.value else {
            return Cell::text(self.shown);
        };
        match self.kind.as_str() {
            // LibreOffice writes the error of a formula as an empty text that shows something.
            "string" if value.is_empty() && self.shown.starts_with('#') => {
                Cell::new(self.shown, Stored::Error)
            }
            "float" | "currency" | "percentage" => {
                // A code such as `00042` is stored as the number 42.
                let digits = self.shown.bytes().all(|byte| byte.is_ascii_digit());
                if digits && self.shown.len() > 1 && self.shown.starts_with('0') {
                    return Cell::text(self.shown);
                }
                let decimals = shown_decimals(&self.shown);
                value.parse().map_or_else(
                    |_| Cell::text(self.shown),
                    |number| Cell::new(number_text(number), Stored::Number).showing(decimals),
                )
            }
            "date" => iso_cell(&value),
            "time" => match clock(&value) {
                Some(time) => Cell::new(time, Stored::Time),
                None => Cell::text(self.shown),
            },
            "boolean" => Cell::new(value, Stored::Boolean),
            _ => Cell::text(value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Event, read_content};
    use crate::cell::Stored;
    use crate::error::ReadError;
    use crate::limits::Limits;
    use std::ops::ControlFlow;

    /// Reads the content of one sheet, and says what is in it.
    fn events(rows: &str) -> Result<Vec<String>, ReadError> {
        let text = format!(
            "<c><style:style style:name=\"s\"><style:table-properties table:display=\"false\"/></style:style>\
             <table:table table:name=\"A\" table:style-name=\"s\">{rows}</table:table></c>"
        );
        let mut found = Vec::new();
        read_content(text.as_bytes(), &Limits::default(), |event| {
            found.push(match event {
                Event::Sheet(name, hidden) => format!("{name} {hidden}"),
                Event::Merge(_) => "merge".to_owned(),
                Event::Row(row, last) => {
                    let cells = row.cells.iter().map(|cell| {
                        let error = if cell.stored == Stored::Error {
                            "!"
                        } else {
                            ""
                        };
                        format!("{error}{}", cell.text)
                    });
                    let cells: Vec<String> = cells.collect();
                    format!("{}-{last} {}", row.number, cells.join("/"))
                }
            });
            ControlFlow::Continue(())
        })?;
        Ok(found)
    }

    fn cell(attributes: &str, shown: &str) -> String {
        format!("<table:table-cell {attributes}><text:p>{shown}</text:p></table:table-cell>")
    }

    #[test]
    fn repetitions_hidden_sheets_and_errors_are_read() {
        let error = cell(
            "office:value-type=\"string\" office:string-value=\"\"",
            "#N/A",
        );
        let twice = cell("table:number-columns-repeated=\"2\"", "x");
        let rows = format!(
            "<table:table-row table:number-rows-repeated=\"3\">{twice}{error}</table:table-row>\
             <table:table-row>{twice}</table:table-row>"
        );
        assert_eq!(
            events(&rows).unwrap(),
            ["A true", "1-3 x/x/!#N/A", "4-4 x/x"]
        );
    }

    #[test]
    fn a_hostile_repetition_is_refused_before_it_takes_memory() {
        let row = |cell: &str| format!("<table:table-row>{cell}</table:table-row>");
        let wide = cell("table:number-columns-repeated=\"16000\"", "x");
        let long = cell(
            "table:number-columns-repeated=\"1900\"",
            &"x".repeat(1_000_000),
        );
        let spaces = cell("", &"<text:s text:c=\"1024\"/>".repeat(2_000));
        for cell in [&wide, &long, &spaces] {
            assert_eq!(events(&row(cell)), Err(ReadError::TooLarge));
        }
        let end = u64::MAX;
        let last = format!(
            "<table:table-row table:number-rows-repeated=\"{end}\"/>{}",
            row(&cell("", "x"))
        );
        assert_eq!(events(&last), Err(ReadError::TooLarge));
    }
}
