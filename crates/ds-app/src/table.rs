//! Commands for the rows of a table.

use crate::session::{Listed, Session, State, lock};
use crate::steps::{Trial, TrialNumber, changes_in_place};
use crate::view::{CellState, ColumnChange, ColumnKind, Taker, View};
use crate::{App, Problem};
use ds_engine::pages::LIMITS;
use ds_engine::preview;
use ds_engine::rows::{Reason, Rows, reasons};
use ds_engine::table::Plan;
use ds_recipe::check::Column;
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_recipe::recipe::{Action, Table};
use ds_run::RunError;
use ds_run::prepare::Snapshot;
use ds_run::tables::{Areas, plan_after};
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
    /// The name of its file, when the source is a folder.
    pub file: Option<String>,
    /// What the step that a person tries does with it.
    pub goes: Option<RowEnd>,
    /// Its cells.
    pub cells: Vec<PageCell>,
}

/// Where a step puts a row that it takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum RowEnd {
    /// It is not wanted.
    Removed,
    /// It waits for a person.
    SetAside,
}

/// A cell of a table.
#[derive(PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PageCell {
    /// The value, or the text that does not fit. It is cut when it is very long.
    pub text: Option<String>,
    /// What it is, or nothing while the app still calculates it.
    pub state: Option<CellState>,
    /// What it was before the step that a person tries, when the step changes it.
    pub before: Option<CellBefore>,
}

/// A cell before a step.
#[derive(PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct CellBefore {
    /// The value, or the text that does not fit.
    pub text: Option<String>,
    /// What it was.
    pub state: CellState,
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
    /// What the step that a person tries does with it.
    pub change: Option<ColumnChange>,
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
        View::After { step } | View::Alone { step } => until(step),
        View::Taken {
            by: Taker::Step { step } | Taker::Tie { step } | Taker::NoKey { step },
        } => {
            let after = until(step)?;
            // Rows that never became other rows are still in the table before the step, and so are the values that
            // would move to another table.
            let action = &table.steps[after - 1].action;
            let is_before = action.changes_shape() || matches!(action, Action::Split { .. });
            Ok(after - usize::from(is_before))
        }
        View::Taken {
            by: Taker::Reading { .. },
        } => Ok(0),
        View::All {}
        | View::SameKey {}
        | View::Cells { .. }
        | View::Taken {
            by: Taker::Required { .. } | Taker::NoPartner { .. },
        } => Ok(table.steps.len()),
        View::Trial { .. } => Err(Problem::Request),
    }
}

/// Where the cells of a view are read.
#[derive(Clone, Copy)]
enum Place {
    /// After this number of steps.
    After(usize),
    /// Before and after the step that a person tries, which has this place, from 0.
    Trial(usize),
    /// After the step that a person tries, which has this place. Its rows are others than the ones before.
    Others(usize),
}

impl Place {
    /// The place of a tried step.
    fn of(trial: &Trial) -> Option<Self> {
        let place = trial.place()?;
        Some(if trial.gives_others() {
            Self::Others(place)
        } else {
            Self::Trial(place)
        })
    }

    /// The number of steps that say in which table the rows are.
    const fn steps(self) -> usize {
        match self {
            Self::After(steps) => steps,
            Self::Trial(step) => step,
            Self::Others(step) => step + 1,
        }
    }
}

/// A column of a view, and where its cells are read.
struct Head {
    column: Column,
    /// The number of steps that already happened to its cells.
    steps: usize,
    change: Option<ColumnChange>,
}

impl From<Head> for ColumnHead {
    fn from(head: Head) -> Self {
        Self {
            id: head.column.id,
            name: head.column.name,
            kind: head.column.kind.into(),
            change: head.change,
        }
    }
}

/// All columns of a view. For a trial they are the ones before and after the step together.
fn heads(snapshot: &Snapshot, table: TableId, place: Place) -> Result<Vec<Head>, Problem> {
    let mut tables = snapshot.recipe.tables.iter();
    let table = tables.find(|known| known.id == table);
    let table = table.ok_or(Problem::NotThere)?;
    let states = snapshot.checked.tables.get(&table.id);
    let states = states.ok_or(Problem::NotThere)?;
    let head = |steps, change| {
        move |column| Head {
            column,
            steps,
            change,
        }
    };
    let step = match place {
        Place::After(steps) => {
            let columns = states.after(table, steps).into_owned().into_iter();
            return Ok(columns.map(head(steps, None)).collect());
        }
        Place::Others(step) => {
            let before = states.after(table, step).into_owned();
            let after = states.after(table, step + 1).into_owned().into_iter();
            let heads = after.map(|column| {
                let is_new = !before.iter().any(|known| known.id == column.id);
                head(step + 1, is_new.then_some(ColumnChange::New))(column)
            });
            return Ok(heads.collect());
        }
        Place::Trial(step) => step,
    };
    let action = &table.steps.get(step).ok_or(Problem::NotThere)?.action;
    let touched = changes_in_place(action);
    let before = states.after(table, step).into_owned();
    let is_new = |column: &Column| !before.iter().any(|known| known.id == column.id);
    let after = states.after(table, step + 1).into_owned();
    let mut after = after.into_iter().peekable();
    let mut heads = Vec::with_capacity(before.len() + after.len());
    for column in &before {
        while let Some(new) = after.next_if(is_new) {
            heads.push(head(step + 1, Some(ColumnChange::New))(new));
        }
        heads.push(match after.next_if(|next| next.id == column.id) {
            Some(same) => {
                let is_touched = touched.contains(&same.id);
                head(step + 1, is_touched.then_some(ColumnChange::Touched))(same)
            }
            None => head(step, Some(ColumnChange::Gone))(column.clone()),
        });
    }
    heads.extend(after.map(head(step + 1, Some(ColumnChange::New))));
    Ok(heads)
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
            (Some(rows), _) => Ok(Found::Rows(rows.clone(), prepared.count.is_some())),
            (None, Some(problem)) => Err(problem),
            (None, None) => Ok(Found::Later),
        };
    }
    if let View::Taken {
        by: Taker::NoPartner { relation },
    } = view
    {
        let mut known = state.snapshot.recipe.relations.iter();
        if !known.any(|known| known.id == relation && known.from == table) {
            return Err(Problem::NotThere);
        }
        let mut related = prepared.related.iter();
        return match (related.find(|(id, _)| *id == relation), problem) {
            (Some((_, rows)), _) => Ok(Found::Rows(rows.clone(), true)),
            (None, Some(problem)) => Err(problem),
            // A relation that waits for a decision looks for nothing.
            (None, None) if state.is_broken(relation) => Ok(Found::None),
            (None, None) => Ok(Found::Later),
        };
    }
    match state.views.get(&(table, view)) {
        Some(Ok(Some(rows))) => Ok(Found::Rows(rows.clone(), true)),
        Some(Ok(None)) => Ok(Found::None),
        Some(Err(problem)) => Err(*problem),
        None => {
            // A step that cannot run hides only the rows after it.
            let steps = steps_of(table_of(state, table)?, view)?;
            let stage = state.snapshot.checked.stage_after(table, steps).0;
            let stages = prepared.stages.as_ref().map_or(0, |stages| stages.len());
            if stage >= stages {
                return problem.map_or(Ok(Found::Later), Err);
            }
            if !state.wanted.contains(&(table, view)) {
                state.wanted.push_back((table, view));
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
    place: Place,
    /// What takes the rows of a trial, and its step.
    fates: Option<(Arc<Rows>, StepId)>,
}

impl Ready {
    /// The plan that reads the rows, and how many steps are before it.
    fn plan(&self, table: TableId) -> Result<(Plan<'_>, usize), RunError> {
        let decisions = self.snapshot.decisions();
        plan_after(decisions, &self.areas, table, self.place.steps())
    }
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
    if let View::Trial { number, touched } = input.view {
        return see_trial(&state, input.table, number, touched);
    }
    let steps = steps_of(table_of(&state, input.table)?, input.view)?;
    let found = find(&mut state, input.table, input.view)?;
    Ok(match found {
        Found::Rows(listed, settled) => Seen::Ready(Box::new(Ready {
            snapshot: state.snapshot.clone(),
            areas: Arc::clone(&state.areas),
            listed,
            settled,
            place: Place::After(steps),
            fates: None,
        })),
        Found::None => Seen::Empty,
        Found::Later => {
            session.shared.wake(&state);
            Seen::Later
        }
    })
}

/// The trial with this number, and the place of its step.
fn trial_of(state: &State, table: TableId, number: u64) -> Result<(&Trial, Place), Problem> {
    let trial = state.trial.as_ref();
    let trial = trial.filter(|trial| trial.number == number && trial.input.table == table);
    let trial = trial.ok_or(Problem::Stale)?;
    let place = Place::of(trial).ok_or(Problem::NotThere)?;
    Ok((trial, place))
}

/// Finds the rows that reach a tried step, or only the ones that it changes.
fn see_trial(state: &State, table: TableId, number: u64, touched: bool) -> Result<Seen, Problem> {
    let (trial, place) = trial_of(state, table, number)?;
    let listed = if touched {
        trial.touched.as_ref()
    } else {
        trial.rows.as_ref()
    };
    match (listed, trial.problem) {
        (Some(listed), _) => Ok(Seen::Ready(Box::new(Ready {
            snapshot: trial.snapshot.clone(),
            areas: Arc::clone(trial.areas.as_ref().unwrap_or(&state.areas)),
            listed: listed.clone(),
            settled: trial.knows_rows(),
            place,
            // The rows that a step makes are not the rows that it takes.
            fates: match place {
                Place::Others(_) => None,
                _ => trial.fates.clone().map(|fates| (fates, trial.step)),
            },
        }))),
        (None, Some(problem)) => Err(problem),
        (None, None) => Ok(Seen::Later),
    }
}

/// The columns of a view that were asked.
fn asked(ready: &Ready, input: &TablePageInput) -> Result<Vec<Head>, Problem> {
    let heads = heads(&ready.snapshot, input.table, ready.place)?.into_iter();
    Ok(heads.skip(input.column).take(input.columns).collect())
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
    let (plan, first) = ready.plan(input.table)?;
    if !ready.listed.fits(&plan) {
        return Err(Problem::Stale);
    }
    let heads = asked(&ready, input)?;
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
        put_row(
            &mut text,
            heads.iter().map(|head| head.column.name.as_str()),
        );
    }
    let same_place = heads.chunk_by(|one, other| one.steps == other.steps);
    let pieces: Vec<(usize, Vec<ColumnId>)> = same_place
        .flat_map(|heads| heads.chunks(LIMITS.columns))
        .filter_map(|heads| {
            let columns = heads.iter().map(|head| head.column.id).collect();
            Some((heads.first()?.steps.checked_sub(first)?, columns))
        })
        .collect();
    let mut row = input.row;
    while row < end {
        let next = end.min(row + LIMITS.rows);
        let mut block =
            vec![Vec::with_capacity(heads.len()); usize::try_from(next - row).unwrap_or(0)];
        for (steps, columns) in &pieces {
            let desk = lock(&session.desk);
            let order = &ready.listed.order;
            let found = preview::whole(&desk, &plan, order, *steps, row..next, columns)?;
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
            let heads = if let View::Trial { number, .. } = input.view {
                let (trial, place) = trial_of(&state, input.table, number)?;
                heads(&trial.snapshot, input.table, place)?
            } else {
                let steps = steps_of(table_of(&state, input.table)?, input.view)?;
                heads(&state.snapshot, input.table, Place::After(steps))?
            };
            Ok(heads.into_iter().map(ColumnHead::from).collect())
        })
    }

    pub(crate) fn trial_columns(&self, input: TrialNumber) -> Result<Vec<ColumnHead>, Problem> {
        self.with(|session| {
            let state = session.state();
            let trial = state.trial.as_ref();
            let trial = trial.filter(|trial| trial.number == input.number);
            let trial = trial.ok_or(Problem::Stale)?;
            let step = trial.place().ok_or(Problem::NotThere)?;
            let heads = heads(&trial.snapshot, trial.input.table, Place::After(step))?;
            Ok(heads.into_iter().map(ColumnHead::from).collect())
        })
    }

    pub(crate) fn table_page(&self, input: TablePageInput) -> Result<TablePage, Problem> {
        self.with(|session| {
            let later = TablePage {
                total: None,
                settled: false,
                rows: Vec::new(),
            };
            let ready = match see(session, &input)? {
                Seen::Ready(ready) => ready,
                Seen::Later => return Ok(later),
                Seen::Empty => {
                    return Ok(TablePage {
                        total: Some(0),
                        settled: true,
                        rows: Vec::new(),
                    });
                }
            };
            // The file of an old table can be away, or read in another way.
            let Ok((plan, first)) = ready.plan(input.table) else {
                return Ok(later);
            };
            let order = &ready.listed.order;
            if !ready.listed.fits(&plan) {
                return Ok(later);
            }
            let heads = asked(&ready, &input)?;
            let rows = input.row..input.row.saturating_add(input.rows);
            let desk = lock(&session.desk);
            let page = |steps: usize, columns: &[ColumnId]| {
                let steps = steps.saturating_sub(first);
                preview::page(&desk, &plan, order, steps, rows.clone(), columns)
            };
            let mut page = match ready.place {
                Place::After(_) | Place::Others(_) => {
                    let steps = ready.place.steps();
                    let columns: Vec<ColumnId> = heads.iter().map(|head| head.column.id).collect();
                    page(steps, &columns)?.into_iter().map(as_read).collect()
                }
                Place::Trial(step) => {
                    let read = |of: &dyn Fn(&Head) -> bool| -> Vec<ColumnId> {
                        let heads = heads.iter().filter(|head| of(head));
                        heads.map(|head| head.column.id).collect()
                    };
                    let after = page(step + 1, &read(&|head| head.steps > step))?;
                    let before = read(&|head| head.steps == step || head.is_touched());
                    let before = if before.is_empty() {
                        Vec::new()
                    } else {
                        page(step, &before)?
                    };
                    compare(&heads, after, before)
                }
            };
            if let Some((fates, step)) = &ready.fates {
                let end = rows.end.min(rows.start.saturating_add(LIMITS.rows));
                let found = reasons(&desk, fates, order, rows.start..end)?;
                for (row, reason) in page.iter_mut().zip(found) {
                    row.goes = reason
                        .filter(|reason| reason.step() == Some(*step))
                        .map(RowEnd::of);
                }
            }
            let mut cells = page.iter().flat_map(|row: &PageRow| &row.cells);
            let is_ready = cells.all(|cell| cell.state.is_some());
            Ok(TablePage {
                total: Some(order.rows),
                settled: ready.settled && is_ready,
                rows: page,
            })
        })
    }
}

impl RowEnd {
    fn of(reason: Reason) -> Self {
        if reason.waits() {
            Self::SetAside
        } else {
            Self::Removed
        }
    }
}

impl Head {
    fn is_touched(&self) -> bool {
        self.change == Some(ColumnChange::Touched)
    }
}

impl PageCell {
    fn read(cell: preview::PageCell) -> Self {
        Self {
            text: cell.text,
            state: cell.state.map(Into::into),
            before: None,
        }
    }
}

fn as_read(row: preview::PageRow) -> PageRow {
    PageRow {
        part: row.part,
        line: row.line,
        file: row.file,
        goes: None,
        cells: row.cells.into_iter().map(PageCell::read).collect(),
    }
}

/// Puts the cells before and after a step together. Each side has its cells in the order of the columns.
fn compare(
    heads: &[Head],
    after: Vec<preview::PageRow>,
    before: Vec<preview::PageRow>,
) -> Vec<PageRow> {
    let mut before = before.into_iter();
    let row = |row: preview::PageRow| {
        let mut old = before.next().map(|row| row.cells).unwrap_or_default();
        let mut old = old.drain(..).map(PageCell::read);
        let mut new = row.cells.into_iter().map(PageCell::read);
        let cells = heads.iter().filter_map(|head| {
            if head.change == Some(ColumnChange::Gone) {
                return old.next();
            }
            let mut cell = new.next()?;
            if head.is_touched()
                && let Some(PageCell {
                    text,
                    state: Some(state),
                    ..
                }) = old.next()
                && (&text, Some(state)) != (&cell.text, cell.state)
            {
                cell.before = Some(CellBefore { text, state });
            }
            Some(cell)
        });
        PageRow {
            part: row.part,
            line: row.line,
            file: row.file,
            goes: None,
            cells: cells.collect(),
        }
    };
    after.into_iter().map(row).collect()
}
