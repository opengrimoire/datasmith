//! Commands for the rows of a table.

use crate::session::{Listed, State, lock};
use crate::view::{CellState, ColumnKind, Taker, View};
use crate::{App, Problem};
use ds_engine::preview;
use ds_recipe::check::Column;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::Table;
use ds_run::tables::plan;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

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
    /// What it is.
    pub state: CellState,
}

/// It never says the text.
impl std::fmt::Debug for PageCell {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "PageCell({:?})", self.state)
    }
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

impl App {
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
            let mut state = session.state();
            state.is_current(input.revision)?;
            let steps = steps_of(table_of(&state, input.table)?, input.view)?;
            let found = find(&mut state, input.table, input.view)?;
            let (snapshot, areas) = (state.snapshot.clone(), Arc::clone(&state.areas));
            drop(state);
            let (listed, settled) = match found {
                Found::Rows(listed, settled) => (listed, settled),
                Found::None => {
                    return Ok(TablePage {
                        total: Some(0),
                        settled: true,
                        rows: Vec::new(),
                    });
                }
                Found::Later => {
                    session.shared.wake.notify_all();
                    return Ok(later);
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
            let columns = plan.columns(steps);
            let columns: Vec<ColumnId> = columns
                .iter()
                .skip(input.column)
                .take(input.columns)
                .map(|column| column.id)
                .collect();
            let rows = input.row..input.row.saturating_add(input.rows);
            let desk = lock(&session.desk);
            let page = preview::page(&desk, &plan, &listed.order, steps, rows, &columns)?;
            Ok(TablePage {
                total: Some(listed.order.rows),
                settled,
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
                    state: cell.state.into(),
                })
                .collect(),
        }
    }
}
