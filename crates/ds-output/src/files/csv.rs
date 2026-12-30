//! A text file with commas that a spreadsheet and a program read in the same way.

use crate::OutputError;
use crate::table::Table;
use ds_recipe::check::ColumnType;
use std::borrow::Cow;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// Without it, Excel reads the letters with accents in another encoding.
const START: &[u8] = b"\xEF\xBB\xBF";

/// The mark that turns the start of a formula into text.
const MARK: char = '\'';

/// A file while its rows arrive.
pub struct CsvFile {
    file: BufWriter<File>,
    kinds: Vec<ColumnType>,
    guarded: u64,
}

/// True for a text that a spreadsheet can run as a formula, also when it has marks already. So the marks can be taken
/// away again without a doubt: one goes from each text that starts with marks and one of these characters.
fn is_formula(text: &str) -> bool {
    let rest = text.trim_start_matches(MARK);
    rest.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

fn guarded(text: &str) -> Cow<'_, str> {
    if is_formula(text) {
        Cow::Owned(format!("{MARK}{text}"))
    } else {
        Cow::Borrowed(text)
    }
}

fn write(file: &mut impl Write, text: &str) -> Result<(), OutputError> {
    // An empty text is not the same as no value.
    let needs_quotes = text.is_empty()
        || text.starts_with(' ')
        || text.ends_with(' ')
        || text.contains(['"', ',', ';', '\n', '\r', '\t']);
    if needs_quotes {
        write!(file, "\"{}\"", text.replace('"', "\"\""))?;
    } else {
        file.write_all(text.as_bytes())?;
    }
    Ok(())
}

impl CsvFile {
    pub(super) fn new(path: &Path, table: &Table) -> Result<Self, OutputError> {
        let file = File::options().write(true).create_new(true).open(path)?;
        let mut file = BufWriter::new(file);
        file.write_all(START)?;
        let columns = table.columns.iter().map(|column| column.title.as_str());
        for (place, title) in table
            .generated
            .as_deref()
            .into_iter()
            .chain(columns)
            .enumerate()
        {
            if place > 0 {
                file.write_all(b",")?;
            }
            write(&mut file, &guarded(title))?;
        }
        file.write_all(b"\r\n")?;
        Ok(Self {
            file,
            kinds: table.columns.iter().map(|column| column.kind).collect(),
            guarded: 0,
        })
    }

    pub(super) fn row(
        &mut self,
        number: Option<u64>,
        cells: &[Option<&str>],
    ) -> Result<(), OutputError> {
        if cells.len() != self.kinds.len() {
            return Err(OutputError::Value);
        }
        if let Some(number) = number {
            write!(self.file, "{number}")?;
        }
        for (place, (cell, kind)) in cells.iter().zip(&self.kinds).enumerate() {
            if place > 0 || number.is_some() {
                self.file.write_all(b",")?;
            }
            let Some(text) = cell else {
                if cells.len() == 1 && number.is_none() {
                    // Programs skip a line without anything, and the row with it.
                    self.file.write_all(b"\"\"")?;
                }
                continue;
            };
            match kind {
                ColumnType::Raw | ColumnType::Text => {
                    let text = guarded(text);
                    self.guarded += u64::from(matches!(text, Cow::Owned(_)));
                    write(&mut self.file, &text)?;
                }
                // Spreadsheets do not know the letter between the day and the time.
                ColumnType::DateTime => write!(self.file, "{}", text.replace('T', " "))?,
                _ => self.file.write_all(text.as_bytes())?,
            }
        }
        self.file.write_all(b"\r\n")?;
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<u64, OutputError> {
        self.file.flush()?;
        Ok(self.guarded)
    }
}

#[cfg(test)]
mod tests {
    use super::{guarded, is_formula, write};

    #[test]
    fn a_text_that_looks_like_a_formula_gets_a_mark_that_can_go_away_again() {
        for text in ["=1+1", "+52 55", "-", "@a", "\tx", "\rx", "'=1", "''-x"] {
            let marked = guarded(text);
            assert_eq!(marked.strip_prefix('\''), Some(text));
            assert!(is_formula(&marked));
        }
        for text in ["a=1", "'a", "'", "", "1-2", " =1"] {
            assert_eq!(guarded(text), text);
        }
    }

    #[test]
    fn quotes_are_only_there_when_they_are_needed() {
        let written = |text: &str| {
            let mut file = Vec::new();
            write(&mut file, text).unwrap();
            String::from_utf8(file).unwrap()
        };
        assert_eq!(written("plain text"), "plain text");
        assert_eq!(written("a,b"), "\"a,b\"");
        assert_eq!(written("5\" pipe"), "\"5\"\" pipe\"");
        assert_eq!(written("two\nlines"), "\"two\nlines\"");
        assert_eq!(written(""), "\"\"");
        assert_eq!(written(" a"), "\" a\"");
    }
}
