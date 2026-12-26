//! The different values of a column, so a person can say what each one becomes.

use crate::EngineError;
use crate::column::VALUE;
use crate::filter::{Sql, sql_type};
use crate::pages::POSITION;
use crate::quote;
use crate::rows::{GONE, ORIGIN, PART, Problem, Rows, gone_after};
use crate::table::{Maker, Plan, prepare};
use crate::work::Work;
use ds_recipe::ids::ColumnId;
use duckdb::params_from_iter;

/// The different values of a column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Values {
    /// The values, in the order of their type. Texts are in the order of the files.
    pub values: Vec<String>,
    /// True when there are more than the ones that were asked for.
    pub more: bool,
}

/// Reads the different values of a column in the rows that are there after some steps. Each one is the only form of its
/// value.
///
/// # Errors
///
/// When the column is not there, the engine fails or the work was stopped.
pub fn values(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    steps: usize,
    column: ColumnId,
    most: usize,
) -> Result<Values, Problem> {
    let columns = plan.columns(steps);
    let known = columns.iter().find(|known| known.id == column);
    let kind = known.ok_or(EngineError::Query)?.kind;
    let gone = gone_after(plan, rows, steps);
    let mut makers = Vec::with_capacity(plan.parts.len());
    let mut all = Sql::default();
    for (place, (part, (fates, _))) in plan.parts.iter().zip(&rows.parts).enumerate() {
        let mut maker = Maker::new(work, plan, part);
        maker.steps = steps;
        if place > 0 {
            all.push(" UNION ALL ");
        }
        all.push("SELECT ");
        all.add(&maker.cell(column)?.value);
        all.push(&format!(
            " AS {VALUE}, CAST({place} AS UINTEGER) AS {PART}, s.{POSITION} AS {ORIGIN}
             FROM {} POSITIONAL JOIN {} AS o WHERE o.{GONE} = 0 OR o.{GONE} > {gone}",
            maker.from(),
            quote::name(fates)
        ));
        makers.push(maker);
    }
    prepare(work, &makers)?;
    let order = if kind.has_order() {
        format!("CAST({VALUE} AS {})", sql_type(kind))
    } else {
        format!("min({{'part': {PART}, 'origin': {ORIGIN}}})")
    };
    let mut sql = Sql::from(format!("SELECT {VALUE} FROM ("));
    sql.add(&all);
    sql.push(&format!(
        ") WHERE {VALUE} IS NOT NULL GROUP BY {VALUE} ORDER BY {order} LIMIT {}",
        most.saturating_add(1)
    ));
    let mut query = work
        .connection()
        .prepare(&sql.text)
        .map_err(EngineError::from)?;
    let found = query
        .query_map(params_from_iter(&sql.values), |row| row.get(0))
        .map_err(EngineError::from)?;
    let mut values: Vec<String> = found.collect::<Result<_, _>>().map_err(EngineError::from)?;
    work.check()?;
    let more = values.len() > most;
    values.truncate(most);
    Ok(Values { values, more })
}
