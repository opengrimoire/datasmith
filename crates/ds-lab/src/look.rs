//! Prints what the app guesses about any file, to look at public files by eye.

use crate::THIS_YEAR;
use ds_import::layout::{Outline, RowKind, Table};
use ds_import::{Limits, ReadError, Source};
use ds_model::{ColumnProfile, guess_columns};
use std::fmt::Write as _;
use std::ops::ControlFlow;
use std::path::Path;

/// Describes the tables and columns of a file. The text has values of the file.
///
/// # Errors
///
/// When the file cannot be read.
pub fn look(path: &Path) -> Result<String, ReadError> {
    let limits = Limits::default();
    let mut source = Source::open(path, &limits)?;
    let mut text = String::new();
    for sheet in source.sheets() {
        let merges = source.merges(&sheet.name)?;
        let mut outline = Outline::default();
        source.read_rows(&sheet.name, &limits, |row| {
            outline.add(&row);
            ControlFlow::Continue(())
        })?;
        for table in outline.tables(&merges) {
            describe(&mut source, &sheet.name, &table, &limits, &mut text)?;
        }
    }
    Ok(text)
}

fn describe(
    source: &mut Source,
    sheet: &str,
    table: &Table,
    limits: &Limits,
    text: &mut String,
) -> Result<(), ReadError> {
    let mut profiles = vec![ColumnProfile::default(); table.columns.len()];
    let mut kinds = [0_u64; 4];
    source.read_rows(sheet, limits, |row| {
        match table.kind(&row) {
            RowKind::Data | RowKind::Single => {
                kinds[0] += 1;
                for (column, profile) in table.columns.iter().zip(&mut profiles) {
                    match row.cells.get(column.place) {
                        Some(cell) => profile.add(&cell.text, cell.stored),
                        None => profile.add("", ds_import::Stored::Text),
                    }
                }
            }
            RowKind::RepeatedHeader => kinds[1] += 1,
            RowKind::Total | RowKind::DoubtfulTotal => kinds[2] += 1,
            RowKind::Broken => kinds[3] += 1,
            RowKind::Outside => {}
        }
        ControlFlow::Continue(())
    })?;
    // Writing to a text cannot fail.
    let _ = writeln!(
        text,
        "sheet {sheet:?}, header {:?}, rows {:?}: {} of data, {} headers again, {} totals, {} set aside, doubts {:?}",
        table.header, table.rows, kinds[0], kinds[1], kinds[2], kinds[3], table.doubts
    );
    let named: Vec<(&str, &ColumnProfile)> = table
        .columns
        .iter()
        .map(|column| column.name.as_str())
        .zip(&profiles)
        .collect();
    for ((header, profile), guess) in named.iter().zip(guess_columns(&named, THIS_YEAR)) {
        let mut examples: Vec<&String> = profile.distinct.keys().collect();
        examples.sort_by_key(|value| std::cmp::Reverse(profile.distinct[*value]));
        let examples: Vec<String> = examples
            .iter()
            .take(4)
            .map(|value| value.chars().take(24).collect())
            .collect();
        let _ = writeln!(
            text,
            "  {header:?}: {:?} {:?} {:?} missing {:?}, blank {}, examples {examples:?}",
            guess.reading, guess.questions, guess.warnings, guess.missing, profile.blank
        );
    }
    Ok(())
}
