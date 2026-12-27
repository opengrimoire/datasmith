//! JSON files, with one document or with one on each line. A list is a table, and a list inside its items is a table
//! that belongs to it. An object inside another one gives columns such as `customer.name`.

mod rows;
mod scan;
mod shape;
#[cfg(test)]
mod tests;

use crate::cell::Row;
use crate::database::{LeftOut, Links, WhyOut};
use crate::error::ReadError;
use crate::layout::Table;
use crate::limits::Limits;
use crate::sheet::Sheet;
use crate::text::{Encoding, Letters};
use ds_recipe::reading::{JsonFormat, JsonTable};
use rows::Wanted;
use scan::{Scanner, Token};
use sha2::{Digest, Sha256};
use shape::Shape;
pub use shape::{PLACE, ROW, VALUE};
use std::cell::RefCell;
use std::io::Read;
use std::ops::ControlFlow;

/// Letters of the hash that mark the positions of a file.
const MARK: usize = 16;

/// An open JSON file, with its tables.
pub struct Json {
    encoding: Encoding,
    hash: String,
    is_many: bool,
    shape: Shape,
    /// The tables of the recipe that have no rows in this file.
    absent: Vec<JsonTable>,
}

impl Json {
    /// Reads a file two times, to check that all of it is JSON and to find its tables. `open` gives its bytes from the
    /// start, and `known` are the tables that the recipe has.
    pub(crate) fn open<R: Read>(
        open: impl Fn() -> Result<R, ReadError>,
        encoding: Encoding,
        known: Option<&JsonFormat>,
        limits: &Limits,
    ) -> Result<Self, ReadError> {
        // JSON is always Unicode. Letters in another encoding would be read wrong without a sign.
        if !matches!(
            encoding,
            Encoding::Utf8 | Encoding::Utf16Le | Encoding::Utf16Be
        ) {
            return Err(ReadError::Broken);
        }
        let hash = RefCell::new(Sha256::new());
        let input = Hashed {
            input: open()?,
            hash: &hash,
        };
        let mut scanner = Scanner::new(Letters::new(input, encoding), limits.cell_bytes);
        let mut count = 0;
        loop {
            match scanner.next()? {
                Token::End => break,
                token => scanner.skip(token, limits.depth)?,
            }
            count += 1;
        }
        drop(scanner);
        let is_many = count > 1;
        let known: &[JsonTable] = known.map_or(&[], |known| &known.tables);
        let scanner = Scanner::new(Letters::new(open()?, encoding), limits.cell_bytes);
        let shape = shape::shape(scanner, is_many, known, limits)?;
        let is_there = |path: &str| {
            let left = |left: &LeftOut| left.why == WhyOut::Lists && left.table == path;
            shape.tables.iter().any(|table| table.path == path) || shape.left_out.iter().any(left)
        };
        let absent = known.iter().filter(|known| !is_there(&known.path));
        Ok(Self {
            encoding,
            hash: crate::database::code_text(&hash.into_inner().finalize()),
            is_many,
            absent: absent.cloned().collect(),
            shape,
        })
    }

    /// The hash of the bytes of the file.
    pub(crate) fn hash(&self) -> &str {
        &self.hash
    }

    /// How to find the same tables in the next file.
    #[must_use]
    pub fn format(&self) -> JsonFormat {
        let tables = self.shape.tables.iter().map(|table| JsonTable {
            path: table.path.clone(),
            name: table.name.clone(),
        });
        JsonFormat {
            tables: tables.chain(self.absent.iter().cloned()).collect(),
        }
    }

    /// The tables that have rows.
    #[must_use]
    pub fn filled(&self) -> Vec<String> {
        let tables = self.shape.tables.iter();
        tables.map(|table| table.path.clone()).collect()
    }

    pub(crate) fn sheets(&self) -> Vec<Sheet> {
        let tables = self.shape.tables.iter().map(|table| &table.path);
        let absent = self.absent.iter().map(|table| &table.path);
        tables
            .chain(absent)
            .map(|path| Sheet {
                name: path.clone(),
                hidden: false,
            })
            .collect()
    }

    pub(crate) fn left_out(&self) -> &[LeftOut] {
        &self.shape.left_out
    }

    fn table(&self, path: &str) -> Option<&shape::Table> {
        self.shape.tables.iter().find(|table| table.path == path)
    }

    fn is_absent(&self, path: &str) -> bool {
        self.absent.iter().any(|table| table.path == path)
    }

    /// The table at a path. One that has no rows in this file has no columns either.
    pub(crate) fn declared(&self, path: &str) -> Option<Table> {
        if self.is_absent(path) {
            return Some(Table::declared(&[], 0));
        }
        let table = self.table(path)?;
        Some(Table::declared(&table.headers, table.rows))
    }

    pub(crate) fn links(&self, path: &str) -> Option<&Links> {
        Some(&self.table(path)?.links)
    }

    /// Reads the rows of a table. The first one has the headers.
    pub(crate) fn read_rows(
        &self,
        input: impl Read,
        path: &str,
        limits: &Limits,
        mut sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        if self.is_absent(path) {
            let _ = sink(Row {
                number: 1,
                ..Row::default()
            });
            return Ok(());
        }
        let mut tables = self.shape.tables.iter();
        let table = tables.position(|table| table.path == path);
        let wanted = Wanted {
            shape: &self.shape,
            table: table.ok_or(ReadError::NoTable)?,
            mark: self.hash.get(..MARK).unwrap_or_default(),
            is_many: self.is_many,
        };
        let scanner = Scanner::new(Letters::new(input, self.encoding), limits.cell_bytes);
        rows::rows(scanner, &wanted, limits, sink)
    }
}

/// True when the first letters of a text can only be JSON. A table can also start with `[` or `{`, so what follows
/// decides. An object with `'` is no JSON, but it is no table either, so it is read as a damaged file.
pub fn is_json(sample: &str) -> bool {
    let after = |text: &str| text.trim_start().chars().next();
    let text = sample.trim_start();
    if let Some(rest) = text.strip_prefix('{') {
        return matches!(after(rest), Some('"' | '}' | '\''));
    }
    let Some(rest) = text.strip_prefix('[') else {
        return false;
    };
    if matches!(after(rest), Some('{' | '[' | ']')) {
        return true;
    }
    let mut scanner = Scanner::new(Letters::new(rest.as_bytes(), Encoding::Utf8), rest.len());
    let first = scanner.next();
    let is_plain = matches!(
        first,
        Ok(Token::Text | Token::Number | Token::True | Token::False | Token::Null)
    );
    is_plain
        && match scanner.next() {
            Ok(Token::Comma) => true,
            // `[2025],[2026]` are headers.
            Ok(Token::EndList) => !matches!(scanner.next(), Ok(Token::Comma)),
            _ => false,
        }
}

/// An input whose bytes also go to a hash.
struct Hashed<'a, R> {
    input: R,
    hash: &'a RefCell<Sha256>,
}

impl<R: Read> Read for Hashed<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.input.read(buffer)?;
        let bytes = buffer.get(..read).unwrap_or_default();
        self.hash.borrow_mut().update(bytes);
        Ok(read)
    }
}
