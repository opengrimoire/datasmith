//! What the cells of each column are after all steps: values, missing, or texts that do not fit.

use crate::filter::Sql;
use crate::pages::POSITION;
use crate::rows::{GONE, ORIGIN, Order, PART, Problem, Reason, Rows, gone_after, list};
use crate::table::{Maker, Plan, prepare};
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::cells::State;
use ds_recipe::ids::ColumnId;
use duckdb::params_from_iter;

/// Columns that one query counts, so that a wide table does not read the fate of its rows one time for each column.
const COLUMNS: usize = 16;

/// The cells of a column by what they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit {
    /// The column.
    pub column: ColumnId,
    /// The number of cells of each state, in the order of [`State::ALL`].
    pub states: [u64; State::ALL.len()],
    /// The letters of the longest value. A column that is not text has none, because its type says how wide it is.
    pub longest: Option<u64>,
}

impl Fit {
    /// The cells with this state.
    #[must_use]
    pub fn of(&self, state: State) -> u64 {
        self.states[usize::from(state.number())]
    }
}

/// Counts the cells of all columns after all steps. A row that a filter or a decision about reading took does not
/// count. A row that is set aside does, because its cells are the reason.
///
/// # Errors
///
/// When a step has no values, the work was stopped, or the engine fails.
pub fn fit(work: &Work, plan: &Plan<'_>, rows: &Rows) -> Result<Vec<Fit>, Problem> {
    let steps = plan.table.steps.len();
    let columns = plan.columns(steps);
    let mut fits: Vec<Fit> = columns
        .iter()
        .map(|column| Fit {
            column: column.id,
            states: [0; State::ALL.len()],
            longest: column.kind.is_text().then_some(0),
        })
        .collect();
    let mut makers = Vec::with_capacity(plan.parts.len());
    for part in &plan.parts {
        let mut maker = Maker::new(work, plan, part);
        maker.steps = steps;
        for column in columns.iter() {
            maker.cell(column.id)?;
        }
        makers.push(maker);
    }
    prepare(work, &makers)?;
    for (part, (fates, _)) in plan.parts.iter().zip(&rows.parts) {
        for some in fits.chunks_mut(COLUMNS) {
            work.check()?;
            let mut maker = Maker::new(work, plan, part);
            maker.steps = steps;
            let mut counts = Vec::with_capacity(some.len() * (State::ALL.len() + 1));
            let mut values = Vec::new();
            for fit in some.iter() {
                let cell = maker.cell(fit.column)?;
                let state = cell.state;
                counts.extend(State::ALL.map(|known| {
                    format!(
                        "CAST(count(*) FILTER (WHERE {state} = {}) AS UBIGINT)",
                        known.number()
                    )
                }));
                counts.push(match fit.longest {
                    Some(_) => {
                        values.extend(cell.value.values);
                        format!(
                            "CAST(coalesce(max(length({})), 0) AS UBIGINT)",
                            cell.value.text
                        )
                    }
                    None => "CAST(0 AS UBIGINT)".to_owned(),
                });
            }
            let sql = format!(
                "SELECT {} FROM {} WHERE {}",
                counts.join(", "),
                beside(&maker, fates),
                counts_here(rows)
            );
            let mut read = work.connection().prepare(&sql).map_err(EngineError::from)?;
            let mut found = read
                .query(params_from_iter(values))
                .map_err(EngineError::from)?;
            let row = found.next().map_err(EngineError::from)?;
            let row = row.ok_or(EngineError::Query)?;
            let mut place = 0;
            let mut next = || {
                place += 1;
                row.get::<_, u64>(place - 1).map_err(EngineError::from)
            };
            for fit in some {
                for count in &mut fit.states {
                    *count += next()?;
                }
                let longest = next()?;
                fit.longest = fit.longest.map(|known| known.max(longest));
            }
        }
    }
    Ok(fits)
}

/// Writes the order of the rows that have a cell with one of these states in a column, so a person can look at them.
///
/// # Errors
///
/// As [`fit`].
pub fn with_state(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    column: ColumnId,
    states: &[State],
) -> Result<Order, Problem> {
    let mut makers = Vec::with_capacity(plan.parts.len());
    let mut parts = Vec::with_capacity(plan.parts.len());
    let numbers: Vec<String> = states
        .iter()
        .map(|state| state.number().to_string())
        .collect();
    for (place, (part, (fates, _))) in plan.parts.iter().zip(&rows.parts).enumerate() {
        let mut maker = Maker::new(work, plan, part);
        maker.steps = plan.table.steps.len();
        let state = maker.cell(column)?.state;
        parts.push(format!(
            "SELECT CAST({place} AS UINTEGER) AS {PART}, o.{POSITION} AS {ORIGIN} FROM {}
             WHERE {} AND {state} IN ({})",
            beside(&maker, fates),
            counts_here(rows),
            numbers.join(", ")
        ));
        makers.push(maker);
    }
    prepare(work, &makers)?;
    let all = parts.join(" UNION ALL ");
    let expected = work
        .connection()
        .query_row(&format!("SELECT count(*) FROM ({all})"), [], |row| {
            row.get(0)
        })
        .map_err(EngineError::from)?;
    list(work, &all.into(), expected)
}

/// Finds the cells that one step changes in some columns: how many in each column, and the order of their rows. The step
/// has a place, from 0. Rows that are gone before it do not count.
///
/// # Errors
///
/// As [`fit`].
pub fn changed(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    step: usize,
    columns: &[ColumnId],
) -> Result<(Vec<(ColumnId, u64)>, Order), Problem> {
    let gone = gone_after(plan, rows, step);
    let mut makers = Vec::with_capacity(plan.parts.len());
    let mut queries = Vec::with_capacity(plan.parts.len());
    for (part, (fates, _)) in plan.parts.iter().zip(&rows.parts) {
        let mut maker = Maker::new(work, plan, part);
        let mut differs = Vec::with_capacity(columns.len());
        for column in columns {
            maker.steps = step;
            let before = maker.cell(*column)?;
            maker.steps = step + 1;
            let after = maker.cell(*column)?;
            let mut sql = Sql::from(format!("({} <> {} OR ", before.state, after.state));
            sql.add(&before.value);
            sql.push(" IS DISTINCT FROM ");
            sql.add(&after.value);
            sql.push(")");
            differs.push(sql);
        }
        let mut any = Sql::from("(false".to_owned());
        for sql in &differs {
            any.push(" OR ");
            any.add(sql);
        }
        any.push(")");
        let from = format!(
            "{} WHERE (o.{GONE} = 0 OR o.{GONE} > {gone})",
            beside(&maker, fates)
        );
        queries.push((differs, any, from));
        makers.push(maker);
    }
    prepare(work, &makers)?;
    let mut cells = vec![0; columns.len()];
    let mut expected = 0;
    let mut all = Sql::default();
    for (place, (differs, any, from)) in queries.iter().enumerate() {
        let mut sql = Sql::from("SELECT ".to_owned());
        for one in differs.iter().chain([any]) {
            sql.push("count(*) FILTER (WHERE ");
            sql.add(one);
            sql.push("), ");
        }
        sql.push(&format!("0 FROM {from}"));
        let mut statement = work
            .connection()
            .prepare(&sql.text)
            .map_err(EngineError::from)?;
        let mut found = statement
            .query(params_from_iter(&sql.values))
            .map_err(EngineError::from)?;
        let row = found.next().map_err(EngineError::from)?;
        let row = row.ok_or(EngineError::Query)?;
        for (place, count) in cells.iter_mut().enumerate() {
            *count += row.get::<_, u64>(place).map_err(EngineError::from)?;
        }
        expected += row
            .get::<_, u64>(columns.len())
            .map_err(EngineError::from)?;
        if place > 0 {
            all.push(" UNION ALL ");
        }
        all.push(&format!(
            "SELECT CAST({place} AS UINTEGER) AS {PART}, o.{POSITION} AS {ORIGIN} FROM {from} AND "
        ));
        all.add(any);
    }
    let order = list(work, &all, expected)?;
    Ok((columns.iter().copied().zip(cells).collect(), order))
}

/// The rows of a part with their cells and their fate, side by side.
pub(crate) fn beside(maker: &Maker<'_, '_>, fates: &str) -> String {
    format!(
        "{} POSITIONAL JOIN {} AS o",
        maker.from(),
        quote::name(fates)
    )
}

/// The condition for the rows whose cells count.
pub(crate) fn counts_here(rows: &Rows) -> String {
    let is_removed = |reason: &Reason| {
        matches!(
            reason,
            Reason::Read(_) | Reason::Filter(_) | Reason::Duplicate(_)
        )
    };
    let removed = rows.reasons.iter().enumerate();
    let removed = removed
        .filter(|(_, (reason, _))| is_removed(reason))
        .map(|(place, _)| (place + 1).to_string());
    // The decisions about reading are always there, so the list is never empty.
    format!(
        "o.{GONE} NOT IN ({})",
        removed.collect::<Vec<_>>().join(", ")
    )
}
