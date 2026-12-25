//! A page of a table after some of its steps.
//!
//! It takes the raw cells of the page and runs the same programs as the complete run, so it is fast before anything
//! was converted, and a person never sees another value than the one that is saved.

use crate::pages::{LIMITS, POSITION, column};
use crate::rows::{ORIGIN, Order, PART, Problem};
use crate::source::{LINE, stored};
use crate::table::Plan;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::ids::ColumnId;
use ds_recipe::reading::Stored;
use duckdb::params;
use std::borrow::Cow;
use std::ops::Range;

/// A cell of a page.
#[derive(Clone, PartialEq, Eq)]
pub struct PageCell {
    /// Its text, cut when it is very long.
    pub text: Option<String>,
    /// What it is.
    pub state: State,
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
        .map(|(part, line, cells)| PageRow { part, line, cells })
        .collect())
}

/// Reads the complete text of one cell after the first steps, and how it was stored. An empty cell has no text.
///
/// # Errors
///
/// When a step has no values, the row is not there, or the engine fails.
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
    let first = found.into_iter().flat_map(|(_, _, cells)| cells).next();
    Ok(first.ok_or(EngineError::Query)?)
}

/// Reads the complete texts of some rows and columns after the first steps. A cell without a value has no text.
/// Ranges beyond the limits are cut, so a caller asks several times for a large part.
///
/// # Errors
///
/// When a step has no values, or the engine fails.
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
    Ok(found.into_iter().map(|(_, _, cells)| cells).collect())
}

/// The rows of a range with the place of their source table, their number in the file and their cells.
type Found<T> = Vec<(usize, u64, Vec<T>)>;

fn read<T>(
    work: &Work,
    plan: &Plan<'_>,
    order: &Order,
    steps: usize,
    rows: Range<u64>,
    columns: &[ColumnId],
    show: impl Fn(Outcome<'_>) -> T,
) -> Result<Found<T>, Problem> {
    let programs = columns
        .iter()
        .map(|column| plan.program(*column, steps))
        .collect::<Result<Vec<_>, _>>()?;
    let mut page = Vec::new();
    for (place, part) in plan.parts.iter().enumerate() {
        let places: Vec<Option<usize>> = columns
            .iter()
            .map(|column| plan.place(part, *column))
            .collect();
        let mut cells = String::new();
        for place in places.iter().flatten() {
            cells.push_str(&format!(", s.{}", quote::name(&column(*place))));
            if part.shape.with_stored {
                cells.push_str(&format!(", s.{}", quote::name(&stored(*place))));
            }
        }
        let sql = format!(
            "SELECT s.{LINE}{cells} FROM {} AS i JOIN {} AS s ON s.{POSITION} = i.{ORIGIN}
             WHERE i.{POSITION} >= ? AND i.{POSITION} < ? AND i.{PART} = ? ORDER BY i.{POSITION}",
            quote::name(&order.table),
            quote::name(&part.source),
        );
        let mut read = work.connection().prepare(&sql).map_err(EngineError::from)?;
        let mut found = read
            .query(params![rows.start, rows.end, place as u64])
            .map_err(EngineError::from)?;
        while let Some(row) = found.next().map_err(EngineError::from)? {
            let mut next = 1;
            let mut cells = Vec::with_capacity(columns.len());
            for (place, program) in places.iter().zip(&programs) {
                if place.is_none() {
                    cells.push(show(program.absent()));
                    continue;
                }
                let text: Option<String> = row.get(next).map_err(EngineError::from)?;
                next += 1;
                let mut kind = Stored::Text;
                if part.shape.with_stored {
                    let number = row.get(next).map_err(EngineError::from)?;
                    kind = Stored::of_number(number).ok_or(EngineError::Storage)?;
                    next += 1;
                }
                let text = text.as_deref().unwrap_or("");
                cells.push(show(program.run(text, kind)));
            }
            page.push((place, row.get(0).map_err(EngineError::from)?, cells));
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
        state: outcome.state,
    }
}
