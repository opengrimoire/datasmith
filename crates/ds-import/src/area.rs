//! The tables of a sheet, and finding one of them again in a later file.
//!
//! The next file can have a title with one line more, so the headers describe a table, and not its place.

use crate::cell::Row;
use crate::error::ReadError;
use crate::layout::{Outline, Start, Table};
use crate::limits::Limits;
use crate::source::Source;
use ds_recipe::recipe::Area;
use ds_recipe::words::plain;
use std::collections::HashSet;
use std::ops::ControlFlow;

/// Rows at the start of a sheet where the headers of a known table can be, when the guess does not find them.
const SEARCHED_ROWS: u64 = 10_000;

/// Finds the tables of a sheet.
///
/// # Errors
///
/// As [`Source::read_rows`].
pub fn tables(source: &mut Source, sheet: &str, limits: &Limits) -> Result<Vec<Table>, ReadError> {
    outline(source, sheet, limits, Outline::default(), |_| {})
}

/// Reads the tables when a person says where the first one starts. Two tables can stand side by side there.
///
/// # Errors
///
/// As [`Source::read_rows`].
pub fn tables_at(
    source: &mut Source,
    sheet: &str,
    start: Start,
    limits: &Limits,
) -> Result<Vec<Table>, ReadError> {
    outline(source, sheet, limits, Outline::starting_at(start), |_| {})
}

fn outline(
    source: &mut Source,
    sheet: &str,
    limits: &Limits,
    mut outline: Outline,
    mut see: impl FnMut(&Row),
) -> Result<Vec<Table>, ReadError> {
    let merges = source.merges(sheet)?;
    source.read_rows(sheet, limits, |row| {
        see(&row);
        outline.add(&row);
        ControlFlow::Continue(())
    })?;
    Ok(outline.tables(&merges))
}

/// A table of the recipe in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The table as it is in this file.
    pub table: Table,
    /// For each column of the recipe, its place in the columns of the table.
    pub places: Vec<Option<usize>>,
}

impl Found {
    /// Compares the headers without case, accents and extra spaces. A table without a header only has its order.
    fn of(area: &Area, table: Table) -> Self {
        let places = if area.header_rows == 0 {
            (0..area.columns.len())
                .map(|place| (place < table.columns.len()).then_some(place))
                .collect()
        } else {
            let names: Vec<String> = table
                .columns
                .iter()
                .map(|column| plain(&column.name))
                .collect();
            let mut used = HashSet::new();
            area.columns
                .iter()
                .map(|column| {
                    let wanted = plain(&column.header);
                    let place = names
                        .iter()
                        .enumerate()
                        .position(|(place, name)| *name == wanted && !used.contains(&place))?;
                    used.insert(place);
                    Some(place)
                })
                .collect()
        };
        Self { table, places }
    }

    /// Columns of the recipe that are here.
    fn count(&self) -> usize {
        self.places.iter().flatten().count()
    }

    /// Columns of the file that the recipe does not know.
    #[must_use]
    pub fn new_columns(&self) -> Vec<usize> {
        let known: HashSet<usize> = self.places.iter().flatten().copied().collect();
        (0..self.table.columns.len())
            .filter(|place| !known.contains(place))
            .collect()
    }
}

/// Finds a table of the recipe in a sheet, or gives `None` when less than half of its columns are there.
///
/// # Errors
///
/// As [`Source::read_rows`].
pub fn find(
    source: &mut Source,
    sheet: &str,
    area: &Area,
    limits: &Limits,
) -> Result<Option<Found>, ReadError> {
    let mut search = Search::new(area);
    let guessed = outline(source, sheet, limits, Outline::default(), |row| {
        search.see(row);
    })?;
    let all = area.columns.len();
    if area.header_rows == 0 {
        let Some(table) = guessed.into_iter().find(|table| table.columns.len() == all) else {
            return Ok(None);
        };
        // The person said that the first row is data, also when it looks like a header.
        let Some((row, _)) = table.header else {
            return Ok(Some(Found::of(area, table)));
        };
        let start = Start {
            row,
            header_rows: 0,
        };
        let tables = tables_at(source, sheet, start, limits)?;
        return Ok(best(area, tables));
    }
    let guessed = best(area, guessed);
    let complete = |found: &Found| found.count() == all;
    if guessed.as_ref().is_some_and(complete) {
        return Ok(guessed);
    }
    if let Some(start) = search.start() {
        let known = best(area, tables_at(source, sheet, start, limits)?);
        if known.as_ref().is_some_and(complete) {
            return Ok(known);
        }
    }
    Ok(guessed.filter(|found| found.count() * 2 >= all))
}

/// The table with the most columns of the recipe. The first one wins when two have the same number.
fn best(area: &Area, tables: Vec<Table>) -> Option<Found> {
    let mut best: Option<Found> = None;
    for table in tables {
        let found = Found::of(area, table);
        if best
            .as_ref()
            .is_none_or(|best| found.count() > best.count())
        {
            best = Some(found);
        }
    }
    best
}

/// Looks for the row with the headers of a table, for a file where the guess would choose another row.
struct Search {
    /// The headers, or their last words when the header has two rows.
    wanted: Vec<String>,
    header_rows: u8,
    found: Option<u64>,
}

impl Search {
    fn new(area: &Area) -> Self {
        Self {
            wanted: area
                .columns
                .iter()
                .map(|column| plain(&column.header))
                .collect(),
            header_rows: area.header_rows,
            found: None,
        }
    }

    fn see(&mut self, row: &Row) {
        if self.found.is_some() || self.header_rows == 0 || row.number > SEARCHED_ROWS {
            return;
        }
        let texts: Vec<String> = row
            .cells
            .iter()
            .filter(|cell| !cell.is_blank())
            .map(|cell| plain(&cell.text))
            .collect();
        // A header without a name got a number, and a repeated one got another name, so some can be different.
        let is_here = |wanted: &&String| {
            texts.iter().any(|text| {
                text == *wanted || (self.header_rows > 1 && wanted.ends_with(text.as_str()))
            })
        };
        let here = self.wanted.iter().filter(is_here).count();
        if texts.len() > 1 && here * 5 >= self.wanted.len() * 4 {
            self.found = Some(row.number);
        }
    }

    /// The start of the table. With two rows, the search found the lower one.
    fn start(&self) -> Option<Start> {
        let above = u64::from(self.header_rows.saturating_sub(1));
        Some(Start {
            row: self.found?.saturating_sub(above).max(1),
            header_rows: self.header_rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Found, find, tables, tables_at};
    use crate::error::ReadError;
    use crate::layout::{RowKind, Start};
    use crate::limits::Limits;
    use crate::source::Source;
    use crate::watch::Watch;
    use ds_recipe::ids::{AreaId, ColumnId};
    use ds_recipe::recipe::{Area, AreaColumn, RowChoice};
    use std::ops::ControlFlow;
    use std::path::PathBuf;
    use std::sync::Arc;

    struct Folder(tempfile::TempDir);

    impl Folder {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn write(&self, text: &str) -> PathBuf {
            let path = self.0.path().join("file.csv");
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    fn area(header_rows: u8, headers: &[&str]) -> Area {
        let column = |(id, header): (u32, &&str)| AreaColumn {
            id: ColumnId(id),
            header: (*header).to_owned(),
        };
        Area {
            id: AreaId(1),
            sheet: None,
            header_rows,
            columns: (10..).zip(headers).map(column).collect(),
            hidden_rows: RowChoice::Keep,
            doubtful_totals: RowChoice::Remove,
            single_cells: RowChoice::Keep,
            open: Vec::new(),
        }
    }

    fn find_in(text: &str, area: &Area) -> Option<Found> {
        let folder = Folder::new();
        let limits = Limits::default();
        let mut source = Source::open(&folder.write(text), &limits).unwrap();
        find(&mut source, "", area, &limits).unwrap()
    }

    #[test]
    fn a_table_is_found_when_it_moved_and_its_columns_changed_their_order() {
        let area = area(1, &["Fecha", "Teléfono", "Importe"]);
        let text = "Reporte de abril\nSucursal Norte\n\nimporte,FECHA,Telefono ,Nota\n5.5,2026-04-01,442,a\n6.5,2026-04-02,443,b\n";
        let found = find_in(text, &area).unwrap();
        assert_eq!(found.table.header, Some((4, 4)));
        assert_eq!(found.places, [Some(1), Some(2), Some(0)]);
        assert_eq!(found.new_columns(), [3]);
    }

    #[test]
    fn a_header_that_the_guess_does_not_choose_is_found_by_its_words() {
        // A person said that the header is the second row, and the names have numbers.
        let area = area(1, &["2024", "2025", "2026"]);
        let text = "Norte,Sur,Este\n2024,2025,2026\n1,2,3\n4,5,6\n";
        let found = find_in(text, &area).unwrap();
        assert_eq!(found.table.header, Some((2, 2)));
        assert_eq!(found.places, [Some(0), Some(1), Some(2)]);
    }

    #[test]
    fn a_missing_column_is_said_and_another_table_is_not_taken() {
        let area = area(1, &["Fecha", "Cliente", "Importe"]);
        let found = find_in("Fecha,Importe\n2026-04-01,5\n2026-04-02,6\n", &area).unwrap();
        assert_eq!(found.places, [Some(0), None, Some(1)]);
        assert_eq!(
            find_in("Clave,Puesto\n1,Caja\n2,Venta\n3,Venta\n", &area),
            None
        );
    }

    #[test]
    fn a_table_without_a_header_keeps_its_first_row() {
        let area = area(0, &["Column 1", "Column 2"]);
        let text = "Ana,Caja\nLuis,1\nEva,2\nJuan,3\n";
        let found = find_in(text, &area).unwrap();
        assert_eq!((found.table.header, found.table.rows.0), (None, 1));
    }

    #[test]
    fn a_person_can_say_where_the_table_starts() {
        let folder = Folder::new();
        let limits = Limits::default();
        let path = folder.write("a,b\nc,d\n1,2\n3,4\n");
        let mut source = Source::open(&path, &limits).unwrap();
        let start = |row, header_rows| Start { row, header_rows };
        let mut at = |start| {
            tables_at(&mut source, "", start, &limits)
                .unwrap()
                .remove(0)
        };
        let names = |table: &crate::layout::Table| -> Vec<String> {
            table
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect()
        };
        let second = at(start(2, 1));
        assert_eq!(
            (names(&second), second.rows),
            (vec!["c".to_owned(), "d".to_owned()], (3, 4))
        );
        assert!(second.doubts.is_empty());
        let two = at(start(1, 2));
        assert_eq!(
            (names(&two), two.rows),
            (vec!["a c".to_owned(), "b d".to_owned()], (3, 4))
        );
        let none = at(start(1, 0));
        assert_eq!((none.header, none.rows), (None, (1, 4)));
    }

    #[test]
    fn a_reading_can_be_stopped_and_says_how_far_it_is() {
        let folder = Folder::new();
        let limits = Limits::default();
        let path = folder.write(&format!("a,b\n{}", "1,2\n".repeat(200_000)));
        let watch = Arc::new(Watch::default());
        let mut source = Source::open_watched(&path, None, &limits, Arc::clone(&watch)).unwrap();
        let mut rows = 0;
        let result = source.read_rows("", &limits, |_| {
            rows += 1;
            if rows == 10 {
                watch.stop();
            }
            ControlFlow::Continue(())
        });
        assert_eq!((result, rows), (Err(ReadError::Stopped), 10));
        let progress = watch.progress();
        assert!(progress.done > 0 && progress.done < progress.all);
    }

    #[test]
    fn a_file_that_changes_while_it_is_read_is_not_used() {
        let folder = Folder::new();
        let limits = Limits::default();
        let path = folder.write("a,b\n1,2\n3,4\n");
        let mut source = Source::open(&path, &limits).unwrap();
        let hash = source.hash().unwrap();
        assert_eq!(hash.len(), 64);
        std::fs::write(&path, "a,b\n1,2\n3,4\n5,6\n").unwrap();
        assert_eq!(tables(&mut source, "", &limits), Err(ReadError::Changed));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(source.hash(), Err(ReadError::Gone));
    }

    #[test]
    fn rows_that_need_a_decision_have_their_own_kind() {
        let text = "Nombre,Pagos,Saldo\nAna,1,2\nsolo\nLuis,3,4\nEva,5,6\nTotal,8,8\n";
        let folder = Folder::new();
        let limits = Limits::default();
        let mut source = Source::open(&folder.write(text), &limits).unwrap();
        let table = tables(&mut source, "", &limits).unwrap().remove(0);
        let mut kinds = Vec::new();
        source
            .read_rows("", &limits, |row| {
                kinds.push(table.kind(&row));
                ControlFlow::Continue(())
            })
            .unwrap();
        let data = RowKind::Data;
        assert_eq!(
            kinds,
            [
                RowKind::Outside,
                data,
                RowKind::Single,
                data,
                data,
                RowKind::DoubtfulTotal
            ]
        );
    }
}
