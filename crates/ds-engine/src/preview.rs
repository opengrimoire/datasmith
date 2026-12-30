//! A page of a table after some of its steps.
//!
//! It takes the raw cells of the page and runs the same programs as the complete run, so it is fast before anything
//! was converted, and a person never sees another value than the one that is saved.

use crate::column::{STATE, STORED, VALUE};
use crate::inputs::{Inputs, Place};
use crate::pages::{LIMITS, POSITION, column};
use crate::rows::{ORIGIN, Order, PART, Problem};
use crate::source::{LINE, stored};
use crate::table::Plan;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::ids::ColumnId;
use ds_recipe::program::{Cell, Program};
use ds_recipe::reading::Stored;
use duckdb::{Row, params};
use std::borrow::Cow;
use std::ops::Range;

/// A cell of a page.
#[derive(Clone, PartialEq, Eq)]
pub struct PageCell {
    /// Its text, cut when it is very long.
    pub text: Option<String>,
    /// What it is, or nothing while the values above it that decide it were not calculated.
    pub state: Option<State>,
}

/// It says the state, and never the text.
impl std::fmt::Debug for PageCell {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "PageCell({:?})", self.state)
    }
}

/// A row of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRow {
    /// The place of its source table in the plan.
    pub part: usize,
    /// The number of the row in the file.
    pub line: u64,
    /// The name of its file, when the table is a folder.
    pub file: Option<String>,
    /// The cells, in the order of the columns that were asked.
    pub cells: Vec<PageCell>,
}

/// Reads some rows and columns after the first steps. Ranges beyond the limits are cut.
///
/// # Errors
///
/// When a step has no values, or the engine fails.
pub fn page(
    work: &Work,
    plan: &Plan<'_>,
    order: &Order,
    steps: usize,
    rows: Range<u64>,
    columns: &[ColumnId],
) -> Result<Vec<PageRow>, Problem> {
    let end = rows.end.min(rows.start.saturating_add(LIMITS.rows));
    let columns = columns.get(..LIMITS.columns).unwrap_or(columns);
    let found = read(work, plan, order, steps, rows.start..end, columns, show)?;
    Ok(found
        .into_iter()
        .map(
            |FoundRow {
                 part,
                 line,
                 file,
                 cells,
             }| {
                let waits = PageCell {
                    text: None,
                    state: None,
                };
                let cells = cells.into_iter().map(|cell| cell.unwrap_or(waits.clone()));
                PageRow {
                    part,
                    line,
                    file,
                    cells: cells.collect(),
                }
            },
        )
        .collect())
}

/// Reads the complete text of one cell after the first steps, and how it was stored. An empty cell has no text.
///
/// # Errors
///
/// When a step has no values, the row is not there, the cell waits for another calculation, or the engine fails.
pub fn cell(
    work: &Work,
    plan: &Plan<'_>,
    order: &Order,
    steps: usize,
    row: u64,
    column: ColumnId,
) -> Result<(Option<String>, Stored), Problem> {
    let whole = |outcome: Outcome<'_>| (outcome.text.map(Cow::into_owned), outcome.stored);
    let rows = row..row.saturating_add(1);
    let found = read(work, plan, order, steps, rows, &[column], whole)?;
    let first = found.into_iter().flat_map(|row| row.cells).next();
    first.ok_or(EngineError::Query)?.ok_or(Problem::Waits)
}

/// Reads the complete texts of some rows and columns after the first steps. A cell without a value has no text.
/// Ranges beyond the limits are cut, so a caller asks several times for a large part.
///
/// # Errors
///
/// When a step has no values, a cell waits for another calculation, or the engine fails.
pub fn whole(
    work: &Work,
    plan: &Plan<'_>,
    order: &Order,
    steps: usize,
    rows: Range<u64>,
    columns: &[ColumnId],
) -> Result<Vec<Vec<Option<String>>>, Problem> {
    let end = rows.end.min(rows.start.saturating_add(LIMITS.rows));
    let columns = columns.get(..LIMITS.columns).unwrap_or(columns);
    let text = |outcome: Outcome<'_>| outcome.text.map(Cow::into_owned);
    let found = read(work, plan, order, steps, rows.start..end, columns, text)?;
    let cells = |row: FoundRow<_>| {
        let cells = row.cells.into_iter();
        let cells = cells.map(|cell: Option<_>| cell.ok_or(Problem::Waits));
        cells.collect()
    };
    found.into_iter().map(cells).collect()
}

/// A row of a range. A cell that needs a table which is not there has nothing.
struct FoundRow<T> {
    /// The place of its source table.
    part: usize,
    /// Its number in the file.
    line: u64,
    /// The name of its file, when the source table is a folder.
    file: Option<String>,
    cells: Vec<Option<T>>,
}

/// An input of the programs of a page, with its first column in the query.
struct Read {
    place: Place,
    first: usize,
}

/// What the query of a page reads from a source table.
#[derive(Default)]
struct Reads {
    all: Vec<Read>,
    /// The columns, after the ones that are always there.
    wanted: String,
    /// The tables beside the source table.
    from: String,
    /// How many columns there are.
    width: usize,
}

impl Reads {
    /// Adds an input one time and gives its place in the list.
    fn add(&mut self, place: Place, with_stored: bool) -> usize {
        if let Some(known) = self.all.iter().position(|known| known.place == place) {
            return known;
        }
        let index = self.all.len();
        let first = self.width;
        match &place {
            Place::Always(_) => {}
            Place::Column(place) => {
                let name = quote::name(&column(*place));
                self.wanted.push_str(&format!(", s.{name}"));
                self.width += 1;
                if with_stored {
                    let name = quote::name(&stored(*place));
                    self.wanted.push_str(&format!(", s.{name}"));
                    self.width += 1;
                }
            }
            Place::Table(table) => {
                self.wanted.push_str(&format!(
                    ", v{index}.{VALUE}, v{index}.{STORED}, v{index}.{STATE}"
                ));
                self.from.push_str(&format!(
                    " JOIN {} AS v{index} ON v{index}.{POSITION} = i.{ORIGIN}",
                    quote::name(table)
                ));
                self.width += 3;
            }
        }
        self.all.push(Read { place, first });
        index
    }

    /// The texts of all inputs in a row, so that the cells can point to them.
    fn texts(&self, row: &Row<'_>) -> Result<Vec<Option<String>>, EngineError> {
        let text = |read: &Read| match read.place {
            Place::Always(_) => Ok(None),
            _ => Ok(row.get(read.first)?),
        };
        self.all.iter().map(text).collect()
    }

    fn cells<'a>(
        &'a self,
        row: &Row<'_>,
        texts: &'a [Option<String>],
        with_stored: bool,
    ) -> Result<Vec<Cell<'a>>, EngineError> {
        let known = |place| Stored::of_number(row.get(place)?).ok_or(EngineError::Storage);
        let cell = |(read, text): (&'a Read, &'a Option<String>)| {
            let text = text.as_deref().unwrap_or_default();
            Ok(match &read.place {
                Place::Always(always) => always.cell(),
                Place::Column(_) if with_stored => Cell::of(text, known(read.first + 1)?),
                Place::Column(_) => Cell::of(text, Stored::Text),
                Place::Table(_) => Cell {
                    text,
                    stored: known(read.first + 1)?,
                    state: State::of_number(row.get(read.first + 2)?)
                        .ok_or(EngineError::Storage)?,
                },
            })
        };
        self.all.iter().zip(texts).map(cell).collect()
    }
}

fn read<T>(
    work: &Work,
    plan: &Plan<'_>,
    order: &Order,
    steps: usize,
    rows: Range<u64>,
    columns: &[ColumnId],
    show: impl Fn(Outcome<'_>) -> T,
) -> Result<Vec<FoundRow<T>>, Problem> {
    let programs = columns
        .iter()
        .map(|column| plan.program(*column, steps))
        .collect::<Result<Vec<_>, _>>()?;
    let mut page = Vec::new();
    for (place, part) in plan.parts.iter().enumerate() {
        let with_stored = part.shape.with_stored;
        let mut inputs = Inputs::new(work, plan, part);
        let mut reads = Reads {
            width: 2,
            ..Reads::default()
        };
        // For each column, its inputs in the list, or nothing when one of them is not there.
        let mut wanted = Vec::with_capacity(programs.len());
        for program in &programs {
            let places = match inputs.places(program) {
                Ok(places) => places,
                Err(Problem::Waits) => {
                    wanted.push(None);
                    continue;
                }
                Err(problem) => return Err(problem),
            };
            let mut there = true;
            for place in &places {
                if let Place::Table(table) = place {
                    there &= work.has(table)?;
                }
            }
            wanted.push(there.then(|| {
                let places = places.into_iter();
                places
                    .map(|place| reads.add(place, with_stored))
                    .collect::<Vec<_>>()
            }));
        }
        let file = part.area.file.and_then(|file| part.places.get(&file));
        let file = file.map_or("NULL::VARCHAR".to_owned(), |&place| {
            format!("s.{}", quote::name(&column(place)))
        });
        let sql = format!(
            "SELECT s.{LINE}, {file}{} FROM {} AS i JOIN {} AS s ON s.{POSITION} = i.{ORIGIN}{}
             WHERE i.{POSITION} >= ? AND i.{POSITION} < ? AND i.{PART} = ? ORDER BY i.{POSITION}",
            reads.wanted,
            quote::name(&order.table),
            quote::name(&part.source),
            reads.from,
        );
        let mut read = work.connection().prepare(&sql).map_err(EngineError::from)?;
        let mut found = read
            .query(params![rows.start, rows.end, place as u64])
            .map_err(EngineError::from)?;
        while let Some(row) = found.next().map_err(EngineError::from)? {
            let texts = reads.texts(row)?;
            let all = reads.cells(row, &texts, with_stored)?;
            let one = |(program, wanted): (&Program, &Option<Vec<usize>>)| {
                let places = wanted.as_ref()?.iter();
                let cells: Vec<Cell<'_>> = places
                    .filter_map(|&place| all.get(place).copied())
                    .collect();
                Some(show(program.run(&cells)))
            };
            let cells = programs.iter().zip(&wanted).map(one).collect();
            page.push(FoundRow {
                part: place,
                line: row.get(0).map_err(EngineError::from)?,
                file: row.get(1).map_err(EngineError::from)?,
                cells,
            });
        }
    }
    Ok(page)
}

fn show(outcome: Outcome<'_>) -> PageCell {
    let most = LIMITS.characters as usize;
    PageCell {
        text: outcome
            .text
            .map(|text| match text.char_indices().nth(most) {
                Some((end, _)) => text[..end].to_owned(),
                None => text.into_owned(),
            }),
        state: Some(outcome.state),
    }
}
