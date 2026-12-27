//! The tables of a sheet, and finding one of them again in a later file.
//!
//! The next file can have a title with one line more, so the headers describe a table, and not its place.

use crate::cell::Row;
use crate::error::ReadError;
use crate::layout::{Outline, Start, Table};
use crate::limits::Limits;
use crate::source::Source;
use ds_recipe::private::Twin;
use ds_recipe::recipe::Area;
use ds_recipe::words::joined;
use serde::{Deserialize, Serialize};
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
    if let Some(table) = source.declared(sheet) {
        return Ok(vec![table]);
    }
    let merges = source.merges(sheet)?;
    source.read_rows(sheet, limits, |row| {
        see(&row);
        outline.add(&row);
        ControlFlow::Continue(())
    })?;
    Ok(outline.tables(&merges))
}

/// A table of the first reading of a sheet, as far as it is needed to know it from the others.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sketch {
    /// Its first row, with the header.
    pub row: u64,
    /// Its first column.
    pub place: usize,
    /// The headers.
    pub headers: Vec<String>,
}

impl Sketch {
    /// Describes a table.
    #[must_use]
    pub fn of(table: &Table) -> Self {
        let columns = table.columns.iter();
        Self {
            row: table.header.map_or(table.rows.0, |(first, _)| first),
            place: columns.map(|column| column.place).min().unwrap_or(0),
            headers: table
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect(),
        }
    }
}

/// A table of the recipe in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The table as it is in this file.
    pub table: Table,
    /// For each column of the recipe, its place in the columns of the table.
    pub places: Vec<Option<usize>>,
    /// Which of the tables with all these columns it is.
    pub twin: Option<Twin>,
}

fn headers(table: &Table) -> Vec<String> {
    let columns = table.columns.iter();
    columns.map(|column| column.name.clone()).collect()
}

impl Found {
    fn of(area: &Area, table: Table, twin: Option<Twin>) -> Self {
        let places = area.places(&headers(&table));
        Self {
            table,
            places,
            twin,
        }
    }

    /// Columns of the recipe that are here.
    fn count(&self) -> usize {
        self.places.iter().flatten().count()
    }

    /// True when the file names the table itself, so a part of its columns is enough. Without rows it needs none.
    fn is_sure(&self) -> bool {
        let (first, last) = self.table.rows;
        self.table.is_declared() && (self.count() > 0 || last < first)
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

/// The tables of the first reading that have all columns of a table of the recipe.
fn complete(area: &Area, guessed: &[Sketch]) -> Vec<usize> {
    let all = area.columns.len();
    let has_all = |sketch: &Sketch| match area.header_rows {
        // Without headers, only the number of columns says something.
        0 => sketch.headers.len() == all,
        _ => area.places(&sketch.headers).iter().flatten().count() == all,
    };
    (0..guessed.len())
        .filter(|&place| guessed.get(place).is_some_and(has_all))
        .collect()
}

/// Says which of the tables with the same columns a person chose, to take the same one in the next file.
/// `None` when the first reading has no such table, and no number of tables when it has only other ones.
#[must_use]
pub fn twin(area: &Area, guessed: &[Sketch], row: u64, place: usize) -> Option<Twin> {
    let same = complete(area, guessed);
    if same.is_empty() {
        return None;
    }
    let is_it = |at: &usize| {
        let sketch = guessed.get(*at);
        sketch.is_some_and(|sketch| (sketch.row, sketch.place) == (row, place))
    };
    let place = same.iter().position(is_it);
    Some(place.map_or(Twin { place: 0, of: 0 }, |place| Twin {
        place,
        of: same.len(),
    }))
}

/// What a sheet has for the tables of a recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// One answer for each table of the recipe.
    pub found: Vec<Search>,
    /// Tables of the sheet that no table of the recipe takes.
    pub others: Vec<Table>,
    /// All tables of the first reading.
    pub guessed: Vec<Sketch>,
}

/// The answer for one table of the recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    /// It is here.
    Found(Box<Found>),
    /// Less than half of its columns are here.
    Missing,
    /// Several tables can be it, and nothing says which one.
    Unclear,
}

/// Finds the tables of a recipe that are in one sheet. Each one takes another table. `known` says which of the tables
/// with the same columns each one was the last time.
///
/// # Errors
///
/// As [`Source::read_rows`].
pub fn find(
    source: &mut Source,
    sheet: &str,
    wanted: &[(&Area, Option<Twin>)],
    limits: &Limits,
) -> Result<Sheet, ReadError> {
    let mut lookouts: Vec<Lookout> = wanted.iter().map(|(area, _)| Lookout::new(area)).collect();
    let tables = outline(source, sheet, limits, Outline::default(), |row| {
        lookouts.iter_mut().for_each(|lookout| lookout.see(row));
    })?;
    let guessed: Vec<Sketch> = tables.iter().map(Sketch::of).collect();
    let mut found: Vec<Option<Search>> = vec![None; wanted.len()];
    let mut taken: HashSet<usize> = HashSet::new();
    let same: Vec<Vec<usize>> = wanted
        .iter()
        .map(|(area, _)| complete(area, &guessed))
        .collect();
    for (at, (area, known)) in wanted.iter().enumerate() {
        let Some(tied) = same.get(at).filter(|tied| !tied.is_empty()) else {
            continue;
        };
        let place = match known {
            Some(known) => (known.of == tied.len()).then_some(known.place),
            None => {
                let equal = same.iter().filter(|other| *other == tied).count();
                let before = same.iter().take(at).filter(|other| *other == tied);
                (equal == tied.len()).then(|| before.count())
            }
        };
        let place = place.and_then(|place| tied.get(place).copied().map(|table| (place, table)));
        let free = place.filter(|(_, table)| taken.insert(*table));
        let answer = match free.and_then(|(place, at)| Some((place, tables.get(at)?))) {
            Some((place, table)) => {
                let twin = Twin {
                    place,
                    of: tied.len(),
                };
                let table = without_header(source, sheet, limits, area, table)?;
                table.map_or(Search::Missing, |table| {
                    Search::Found(Box::new(Found::of(area, table, Some(twin))))
                })
            }
            None => Search::Unclear,
        };
        if let Some(slot) = found.get_mut(at) {
            *slot = Some(answer);
        }
    }
    // The first reading does not have these ones, or not with all their columns.
    for (at, (area, _)) in wanted.iter().enumerate() {
        if found.get(at).is_some_and(Option::is_some) || area.header_rows == 0 {
            continue;
        }
        let all = area.columns.len();
        let mut best: Vec<Found> = Vec::new();
        if let Some(start) = lookouts.get(at).and_then(Lookout::start) {
            let known = tables_at(source, sheet, start, limits)?.into_iter();
            let is_free = |table: &Table| !found.iter().flatten().any(|one| one.is_over(table));
            best = known
                .filter(is_free)
                .map(|table| Found::of(area, table, None))
                .filter(|found| found.count() == all)
                .collect();
        }
        if best.is_empty() {
            let left = tables.iter().enumerate();
            let left = left.filter(|(place, _)| !taken.contains(place));
            let mut most: Vec<Found> = left
                .map(|(_, table)| Found::of(area, table.clone(), None))
                .filter(|found| found.count() * 2 >= all || found.is_sure())
                .collect();
            let count = most.iter().map(Found::count).max();
            most.retain(|found| Some(found.count()) == count);
            best = most;
        }
        let answer = match best.len() {
            0 => Search::Missing,
            1 => best
                .pop()
                .map_or(Search::Missing, |found| Search::Found(Box::new(found))),
            _ => Search::Unclear,
        };
        if let Search::Found(one) = &answer {
            let place = tables.iter().position(|table| is_over(&one.table, table));
            taken.extend(place);
        }
        if let Some(slot) = found.get_mut(at) {
            *slot = Some(answer);
        }
    }
    let found: Vec<Search> = found
        .into_iter()
        .map(|answer| answer.unwrap_or(Search::Missing))
        .collect();
    let others = tables
        .into_iter()
        .filter(|table| !found.iter().any(|one| one.is_over(table)))
        .collect();
    Ok(Sheet {
        found,
        others,
        guessed,
    })
}

impl Search {
    /// True when it is found and has cells of another table.
    fn is_over(&self, table: &Table) -> bool {
        matches!(self, Self::Found(found) if is_over(&found.table, table))
    }
}

/// True when two tables have a cell in common.
fn is_over(one: &Table, other: &Table) -> bool {
    let first = |table: &Table| table.header.map_or(table.rows.0, |(first, _)| first);
    let last = |table: &Table| table.rows.1.max(first(table));
    let share_rows = first(one) <= last(other) && first(other) <= last(one);
    let has = |place: usize| other.columns.iter().any(|column| column.place == place);
    share_rows && one.columns.iter().any(|column| has(column.place))
}

/// Reads a table again from its first row when a person said that this row is data, also when it looks like a header.
fn without_header(
    source: &mut Source,
    sheet: &str,
    limits: &Limits,
    area: &Area,
    table: &Table,
) -> Result<Option<Table>, ReadError> {
    let (0, Some((row, _))) = (area.header_rows, table.header) else {
        return Ok(Some(table.clone()));
    };
    let start = Start {
        row,
        header_rows: 0,
    };
    let mut tables = tables_at(source, sheet, start, limits)?;
    tables.retain(|again| is_over(again, table) && again.columns.len() == area.columns.len());
    Ok((!tables.is_empty()).then(|| tables.remove(0)))
}

/// Looks for the row with the headers of a table, for a file where the guess would choose another row.
struct Lookout {
    /// The headers that each column can have, without what programs change when they write them.
    wanted: Vec<Vec<String>>,
    header_rows: u8,
    found: Option<u64>,
}

impl Lookout {
    fn new(area: &Area) -> Self {
        Self {
            wanted: area
                .columns
                .iter()
                .map(|column| column.headers().map(joined).collect())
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
            .map(|cell| joined(&cell.text))
            .filter(|text| !text.is_empty())
            .collect();
        // A header without a name got a number, and a repeated one got another name, so some can be different.
        let is_header = |wanted: &String| {
            texts.iter().any(|text| {
                text == wanted || (self.header_rows > 1 && wanted.ends_with(text.as_str()))
            })
        };
        let is_here = |wanted: &&Vec<String>| wanted.iter().any(is_header);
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
    use super::{Found, Search, Sheet, Sketch, find, tables, tables_at, twin};
    use crate::error::ReadError;
    use crate::layout::{RowKind, Start};
    use crate::limits::Limits;
    use crate::source::Source;
    use crate::watch::Watch;
    use ds_recipe::ids::{AreaId, ColumnId};
    use ds_recipe::private::Twin;
    use ds_recipe::recipe::{Area, AreaColumn, RowChoices};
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
        let column =
            |(id, header): (u32, &&str)| AreaColumn::new(ColumnId(id), (*header).to_owned());
        Area {
            id: AreaId(1),
            sheet: None,
            header_rows,
            columns: (10..).zip(headers).map(column).collect(),
            rows: RowChoices::PROPOSED,
            file: None,
            open: Vec::new(),
            ignored: Vec::new(),
            positions: Vec::new(),
        }
    }

    fn find_in(text: &str, area: &Area) -> Option<Found> {
        let folder = Folder::new();
        match search_in(&folder.write(text), &[(area, None)])
            .found
            .remove(0)
        {
            Search::Found(found) => Some(*found),
            Search::Missing => None,
            Search::Unclear => panic!("several tables"),
        }
    }

    fn search_in(path: &std::path::Path, wanted: &[(&Area, Option<Twin>)]) -> Sheet {
        let limits = Limits::default();
        let mut source = Source::open(path, &limits).unwrap();
        find(&mut source, "", wanted, &limits).unwrap()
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
    fn a_table_is_found_when_another_program_wrote_its_headers() {
        let area = area(1, &["Order date", "Unit price", "City"]);
        let text = "Report,of,2026\ncity,unit_price,order_date\nA,2,2026-01-02\nB,3,2026-01-03\n";
        let found = find_in(text, &area).unwrap();
        assert_eq!(found.places, [Some(2), Some(1), Some(0)]);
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

    /// Two months, side by side, with the same headers.
    const TWO_MONTHS: &str = "Fecha,Importe,,Fecha,Importe\n2026-01-01,5,,2026-02-01,7\n2026-01-02,6,,2026-02-02,8\n2026-01-03,6,,2026-02-03,8\n,,,2026-02-04,8\n,,,2026-02-05,8\n,,,2026-02-06,9\n";

    fn starts(sheet: &Sheet) -> Vec<Option<usize>> {
        let first = |search: &Search| match search {
            Search::Found(found) => Some(Sketch::of(&found.table).place),
            Search::Missing | Search::Unclear => None,
        };
        sheet.found.iter().map(first).collect()
    }

    #[test]
    fn two_tables_with_the_same_headers_go_to_two_areas() {
        let folder = Folder::new();
        let path = folder.write(TWO_MONTHS);
        let area = area(1, &["Fecha", "Importe"]);
        let sheet = search_in(&path, &[(&area, None), (&area, None)]);
        assert_eq!(starts(&sheet), [Some(0), Some(3)]);
        assert!(sheet.others.is_empty());
    }

    #[test]
    fn one_of_two_equal_tables_is_only_taken_when_a_person_chose_it() {
        let folder = Folder::new();
        let path = folder.write(TWO_MONTHS);
        let area = area(1, &["Fecha", "Importe"]);
        let sheet = search_in(&path, &[(&area, None)]);
        assert_eq!(sheet.found, [Search::Unclear]);
        let chosen = twin(&area, &sheet.guessed, 1, 3);
        assert_eq!(chosen, Some(Twin { place: 1, of: 2 }));
        let sheet = search_in(&path, &[(&area, chosen)]);
        assert_eq!((starts(&sheet), sheet.others.len()), (vec![Some(3)], 1));
        let path = folder.write("Fecha,Importe\n2026-01-01,5\n2026-01-02,6\n");
        assert_eq!(
            search_in(&path, &[(&area, chosen)]).found,
            [Search::Unclear]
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
