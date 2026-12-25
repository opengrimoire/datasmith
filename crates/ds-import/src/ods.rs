//! Books of LibreOffice and other programs that use OpenDocument.

use crate::cell::{Cell, Row, Stored};
use crate::error::ReadError;
use crate::limits::Limits;
use crate::sheet::{Merge, Sheet, clock, iso_cell, number_text};
use crate::xml::{Piece, Tag, Xml};
use std::fs::File;
use std::io::BufReader;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

/// An open book.
pub struct Ods {
    path: PathBuf,
    sheets: Vec<String>,
}

/// What happened in the content of the book.
enum Event<'a> {
    Sheet(&'a str),
    Row(Row),
    Merge(Merge),
}

impl Ods {
    /// Opens a book.
    pub fn open(path: &Path) -> Result<Self, ReadError> {
        let mut book = Self {
            path: path.to_owned(),
            sheets: Vec::new(),
        };
        if book.has_password()? {
            return Err(ReadError::Password);
        }
        let mut sheets = Vec::new();
        book.read(|event| {
            if let Event::Sheet(name) = event {
                sheets.push(name.to_owned());
            }
            ControlFlow::Continue(())
        })?;
        book.sheets = sheets;
        Ok(book)
    }

    /// The sheets of the book.
    #[must_use]
    pub fn sheets(&self) -> Vec<Sheet> {
        self.sheets
            .iter()
            .map(|name| Sheet {
                name: name.clone(),
                hidden: false,
            })
            .collect()
    }

    /// The merged cells of a sheet.
    pub fn merges(&self, sheet: &str) -> Result<Vec<Merge>, ReadError> {
        let mut found = Vec::new();
        self.read_sheet(sheet, |event| {
            if let Event::Merge(merge) = event {
                found.push(merge);
            }
            ControlFlow::Continue(())
        })?;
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
            let Event::Row(row) = event else {
                return ControlFlow::Continue(());
            };
            rows += 1;
            result = limits.check(rows, &row);
            if result.is_err() {
                ControlFlow::Break(())
            } else {
                sink(row)
            }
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
            Event::Sheet(_) if inside => ControlFlow::Break(()),
            Event::Sheet(name) => {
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

    fn read(&self, mut sink: impl FnMut(Event<'_>) -> ControlFlow<()>) -> Result<(), ReadError> {
        let mut archive = self.archive()?;
        let file = archive
            .by_name("content.xml")
            .map_err(|_| ReadError::Broken)?;
        let mut xml = Xml::new(BufReader::new(file));
        let mut place = Place::default();
        while let Some(piece) = xml.piece()? {
            if place.piece(&piece, &mut sink)?.is_break() {
                break;
            }
        }
        Ok(())
    }
}

/// The largest row and column that a sheet can have. A repetition above it is an error of the file.
const LARGEST_ROW: u64 = 1 << 24;
const LARGEST_COLUMN: usize = 1 << 14;

/// The place in the document, and the row that is being read.
#[derive(Default)]
struct Place {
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
                Ok(ControlFlow::Continue(()))
            }
        }
    }

    fn open(
        &mut self,
        tag: &Tag<'_>,
        empty: bool,
        sink: &mut impl FnMut(Event<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        match tag.name {
            "table:table" => {
                self.depth += 1;
                if self.depth == 1 {
                    self.row = Row::default();
                    return sink(Event::Sheet(
                        &tag.attribute("table:name").unwrap_or_default(),
                    ));
                }
            }
            "table:table-row" if self.depth == 1 => {
                let visibility = tag.attribute("table:visibility");
                self.row.hidden = matches!(visibility.as_deref(), Some("collapse" | "filter"));
                self.row.number += 1;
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
        let end = self.column.saturating_add(open.repeats);
        let cell = open.cell();
        if !cell.text.is_empty() {
            if end > LARGEST_COLUMN {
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
        let hidden = self.row.hidden;
        let cells = std::mem::take(&mut self.row.cells);
        self.row.number = last;
        if cells.is_empty() {
            return Ok(ControlFlow::Continue(()));
        }
        if last > LARGEST_ROW {
            return Err(ReadError::TooLarge);
        }
        for number in first..=last {
            let row = Row {
                number,
                cells: cells.clone(),
                hidden,
                broken: false,
            };
            if sink(Event::Row(row)).is_break() {
                return Ok(ControlFlow::Break(()));
            }
        }
        Ok(ControlFlow::Continue(()))
    }
}

impl Open {
    fn cell(self) -> Cell {
        let Some(value) = self.value else {
            return Cell::text(self.shown);
        };
        match self.kind.as_str() {
            "float" | "currency" | "percentage" => {
                // A code such as `00042` is stored as the number 42.
                let digits = self.shown.bytes().all(|byte| byte.is_ascii_digit());
                if digits && self.shown.len() > 1 && self.shown.starts_with('0') {
                    return Cell::text(self.shown);
                }
                value.parse().map_or_else(
                    |_| Cell::text(self.shown),
                    |number| Cell::new(number_text(number), Stored::Number),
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
