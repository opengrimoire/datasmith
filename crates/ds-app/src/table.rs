//! Commands for the rows of a table.

use crate::session::{Listed, Session, State, lock};
use crate::view::{CellState, ColumnKind, Taker, View};
use crate::{App, Problem};
use ds_engine::pages::LIMITS;
use ds_engine::preview;
use ds_engine::table::Plan;
use ds_recipe::check::Column;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::Table;
use ds_run::prepare::Snapshot;
use ds_run::tables::{Areas, plan};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Most cells of a copy. Other programs take long with more.
const MOST_CELLS: u64 = 500_000;
/// Most bytes of a copy.
const MOST_BYTES: usize = 32 * 1024 * 1024;

/// Which cells the screen needs.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TablePageInput {
    /// The revision that the screen shows.
    pub revision: u64,
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// Which of its rows.
    pub view: View,
    /// The first row, from 0.
    pub row: u64,
    /// Number of rows.
    pub rows: u64,
    /// The first column, from 0.
    pub column: usize,
    /// Number of columns.
    pub columns: usize,
}

/// Some rows of a table.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TablePage {
    /// All rows of the view, or nothing when they are not ready.
    pub total: Option<u64>,
    /// False when the rows are of the decisions before the last one, and the new ones are on the way.
    pub settled: bool,
    /// The rows.
    pub rows: Vec<PageRow>,
}

/// A row of a table.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PageRow {
    /// The place of its file in the table, from 0.
    pub part: usize,
    /// Its number in the file.
    pub line: u64,
    /// Its cells.
    pub cells: Vec<PageCell>,
}

/// A cell of a table.
#[derive(PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PageCell {
    /// The value, or the text that does not fit. It is cut when it is very long.
    pub text: Option<String>,
    /// What it is, or nothing while the app still calculates it.
    pub state: Option<CellState>,
}

/// It never says the text.
impl std::fmt::Debug for PageCell {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "PageCell({:?})", self.state)
    }
}

/// Cells for another program.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CopyCellsInput {
    /// The cells.
    pub cells: TablePageInput,
    /// True to start with the names of the columns.
    pub names: bool,
}

/// Rows of a table.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ViewInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// Which of its rows.
    pub view: View,
}

/// A column of a view.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ColumnHead {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: ColumnId,
    /// Its name.
    pub name: String,
    /// Its type.
    pub kind: ColumnKind,
}

/// The table with this id.
pub(crate) fn table_of(state: &State, id: TableId) -> Result<&Table, Problem> {
    let mut tables = state.snapshot.recipe.tables.iter();
    tables.find(|table| table.id == id).ok_or(Problem::NotThere)
}

/// The number of steps that already happened to the rows of a view. Rows that a step took show what it saw.
pub(crate) fn steps_of(table: &Table, view: View) -> Result<usize, Problem> {
    let until = |step| {
        let place = table.steps.iter().position(|known| known.id == step);
        place.map(|place| place + 1).ok_or(Problem::NotThere)
    };
    match view {
        View::After { step }
        | View::Taken {
            by: Taker::Step { step },
        } => until(step),
        View::Taken {
            by: Taker::Reading { .. },
        } => Ok(0),
        View::All {}
        | View::Cells { .. }
        | View::Taken {
            by: Taker::Required { .. },
        } => Ok(table.steps.len()),
    }
}

/// Rows that are ready.
pub(crate) enum Found {
    /// These ones. The second part is false when they are of older decisions.
    Rows(Listed, bool),
    /// There is no such row.
    None,
    /// The worker has to find them.
    Later,
}

/// The rows of a view. When they are not there, the worker gets the order to find them.
pub(crate) fn find(state: &mut State, table: TableId, view: View) -> Result<Found, Problem> {
    let Some(prepared) = state.tables.get(&table) else {
        return state.problem.map_or(Ok(Found::Later), Err);
    };
    let problem = prepared.problem.or(state.problem);
    if view == (View::All {}) {
        return match (&prepared.rows, problem) {
            (Some(rows), _) => Ok(Found::Rows(rows.clone(), prepared.counted.is_some())),
            (None, Some(problem)) => Err(problem),
            (None, None) => Ok(Found::Later),
        };
    }
    match state.views.get(&(table, view)) {
        Some(Ok(Some(rows))) => Ok(Found::Rows(rows.clone(), true)),
        Some(Ok(None)) => Ok(Found::None),
        Some(Err(problem)) => Err(*problem),
        None => {
            if prepared.counted.is_some() {
                if !state.wanted.contains(&(table, view)) {
                    state.wanted.push_back((table, view));
                }
            } else if let Some(problem) = problem {
                return Err(problem);
            }
            Ok(Found::Later)
        }
    }
}

/// A view whose cells can be read without the state.
struct Ready {
    snapshot: Snapshot,
    areas: Arc<Areas>,
    listed: Listed,
    settled: bool,
    steps: usize,
}

/// What is there of a view.
enum Seen {
    Ready(Box<Ready>),
    /// It has no rows.
    Empty,
    /// The worker is not ready.
    Later,
}

/// Finds the rows of a view for the decisions that the screen shows.
fn see(session: &Session, input: &TablePageInput) -> Result<Seen, Problem> {
    let mut state = session.state();
    state.is_current(input.revision)?;
    let steps = steps_of(table_of(&state, input.table)?, input.view)?;
    let found = find(&mut state, input.table, input.view)?;
    Ok(match found {
        Found::Rows(listed, settled) => Seen::Ready(Box::new(Ready {
            snapshot: state.snapshot.clone(),
            areas: Arc::clone(&state.areas),
            listed,
            settled,
            steps,
        })),
        Found::None => Seen::Empty,
        Found::Later => {
            session.shared.wake.notify_all();
            Seen::Later
        }
    })
}

/// The columns of a view that were asked, with their names.
fn heads(plan: &Plan<'_>, steps: usize, input: &TablePageInput) -> Vec<(ColumnId, String)> {
    let columns = plan.columns(steps);
    let columns = columns.iter().skip(input.column).take(input.columns);
    columns.map(|one| (one.id, one.name.clone())).collect()
}

/// Adds a cell as spreadsheets do: with quotes when it has a tab, a new line or a quote.
fn put_cell(text: &mut String, cell: &str) {
    if cell.contains(['\t', '\n', '\r', '"']) {
        text.push('"');
        text.push_str(&cell.replace('"', "\"\""));
        text.push('"');
    } else {
        text.push_str(cell);
    }
}

fn put_row<'a>(text: &mut String, cells: impl Iterator<Item = &'a str>) {
    for (place, cell) in cells.enumerate() {
        if place > 0 {
            text.push('\t');
        }
        put_cell(text, cell);
    }
    text.push('\n');
}

/// The cells of a view as text with tabs.
fn copy(session: &Session, input: &CopyCellsInput) -> Result<String, Problem> {
    let CopyCellsInput {
        cells: input,
        names,
    } = input;
    let ready = match see(session, input)? {
        Seen::Ready(ready) if ready.settled => ready,
        Seen::Empty => return Ok(String::new()),
        Seen::Ready(_) | Seen::Later => return Err(Problem::Stale),
    };
    let plan = plan(
        &ready.snapshot.recipe,
        &ready.snapshot.checked,
        &ready.snapshot.private,
        &ready.areas,
        input.table,
    )?;
    if !ready.listed.fits(&plan) {
        return Err(Problem::Stale);
    }
    let heads = heads(&plan, ready.steps, input);
    let end = input
        .row
        .saturating_add(input.rows)
        .min(ready.listed.order.rows);
    let rows = end.saturating_sub(input.row);
    if rows.saturating_mul(heads.len() as u64) > MOST_CELLS {
        return Err(Problem::TooMany);
    }
    let mut text = String::new();
    if *names {
        put_row(&mut text, heads.iter().map(|(_, name)| name.as_str()));
    }
    let columns: Vec<ColumnId> = heads.iter().map(|(id, _)| *id).collect();
    let mut row = input.row;
    while row < end {
        let next = end.min(row + LIMITS.rows);
        let mut block =
            vec![Vec::with_capacity(columns.len()); usize::try_from(next - row).unwrap_or(0)];
        for columns in columns.chunks(LIMITS.columns) {
            let desk = lock(&session.desk);
            let order = &ready.listed.order;
            let found = preview::whole(&desk, &plan, order, ready.steps, row..next, columns)?;
            drop(desk);
            for (all, some) in block.iter_mut().zip(found) {
                all.extend(some);
            }
        }
        for cells in &block {
            put_row(
                &mut text,
                cells.iter().map(|cell| cell.as_deref().unwrap_or("")),
            );
        }
        if text.len() > MOST_BYTES {
            return Err(Problem::TooMany);
        }
        row = next;
    }
    Ok(text)
}

impl App {
    /// Cells of a view for the clipboard, with their complete texts.
    pub(crate) fn copy_cells(&self, input: CopyCellsInput) -> Result<String, Problem> {
        self.with(|session| copy(session, &input))
    }

    /// The columns of a view, because a step can remove or rename them.
    pub(crate) fn columns(&self, input: ViewInput) -> Result<Vec<ColumnHead>, Problem> {
        self.with(|session| {
            let state = session.state();
            let table = table_of(&state, input.table)?;
            let steps = steps_of(table, input.view)?;
            let states = state.snapshot.checked.tables.get(&table.id);
            let columns = states.ok_or(Problem::NotThere)?.after(table, steps);
            let head = |column: &Column| ColumnHead {
                id: column.id,
                name: column.name.clone(),
                kind: column.kind.into(),
            };
            Ok(columns.iter().map(head).collect())
        })
    }

    pub(crate) fn table_page(&self, input: TablePageInput) -> Result<TablePage, Problem> {
        self.with(|session| {
            let later = TablePage {
                total: None,
                settled: false,
                rows: Vec::new(),
            };
            let Ready {
                snapshot,
                areas,
                listed,
                settled,
                steps,
            } = match see(session, &input)? {
                Seen::Ready(ready) => *ready,
                Seen::Later => return Ok(later),
                Seen::Empty => {
                    return Ok(TablePage {
                        total: Some(0),
                        settled: true,
                        rows: Vec::new(),
                    });
                }
            };
            let plan = plan(
                &snapshot.recipe,
                &snapshot.checked,
                &snapshot.private,
                &areas,
                input.table,
            );
            // The file of an old table can be away, or read in another way.
            let Ok(plan) = plan else { return Ok(later) };
            if !listed.fits(&plan) {
                return Ok(later);
            }
            let heads = heads(&plan, steps, &input);
            let columns: Vec<ColumnId> = heads.into_iter().map(|(id, _)| id).collect();
            let rows = input.row..input.row.saturating_add(input.rows);
            let desk = lock(&session.desk);
            let page = preview::page(&desk, &plan, &listed.order, steps, rows, &columns)?;
            let is_ready = page
                .iter()
                .all(|row| row.cells.iter().all(|cell| cell.state.is_some()));
            Ok(TablePage {
                total: Some(listed.order.rows),
                settled: settled && is_ready,
                rows: page.into_iter().map(Into::into).collect(),
            })
        })
    }
}

impl From<preview::PageRow> for PageRow {
    fn from(row: preview::PageRow) -> Self {
        let cells = row.cells.into_iter();
        Self {
            part: row.part,
            line: row.line,
            cells: cells
                .map(|cell| PageCell {
                    text: cell.text,
                    state: cell.state.map(Into::into),
                })
                .collect(),
        }
    }
}
