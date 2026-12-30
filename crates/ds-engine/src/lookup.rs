//! Finds the row of another table for each row, and brings columns from there.

use crate::column::{STATE, STORED, VALUE};
use crate::filter::Sql;
use crate::pages::{POSITION, column};
use crate::rows::{GONE, ORIGIN, Order, PART, Problem, Rows, gone_after, list, write};
use crate::table::{Maker, Plan, prepare};
use crate::work::Work;
use crate::{EngineError, cache, quote};
use ds_recipe::cells::State;
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Action, Match};

/// The position of the row in the other table. It is empty when there is none.
pub(crate) const PARTNER: &str = "partner";
/// Says if the row has every value that the search needs.
const COMPLETE: &str = "complete";

/// Another table of the recipe after its last step.
#[derive(Clone, Debug)]
pub struct Finished {
    /// The table that [`crate::rows::finish`] wrote.
    pub table: String,
    /// Its columns, in the same order.
    pub columns: Vec<Column>,
}

impl Finished {
    /// A column as the text that the cells of a recipe have.
    ///
    /// The engine writes the zeros at the end of a number with decimals, and a space between a day and its time.
    pub(crate) fn text(&self, wanted: ColumnId) -> Result<String, EngineError> {
        let place = self.columns.iter().position(|known| known.id == wanted);
        let place = place.ok_or(EngineError::Query)?;
        let kind = self.columns.get(place).map(|known| known.kind);
        let text = format!("CAST(t.{} AS VARCHAR)", quote::name(&column(place)));
        Ok(match kind {
            Some(ColumnType::DateTime) => format!("replace({text}, ' ', 'T')"),
            Some(ColumnType::Decimal { scale }) if scale > 0 => {
                format!("rtrim(rtrim({text}, '0'), '.')")
            }
            _ => text,
        })
    }

    /// The name of a column in the table.
    pub(crate) fn name(&self, wanted: ColumnId) -> Result<String, EngineError> {
        let place = self.columns.iter().position(|known| known.id == wanted);
        Ok(quote::name(&column(place.ok_or(EngineError::Query)?)))
    }
}

/// A table with the partner of each row of a source table, which can be made.
#[derive(Clone, Debug)]
pub(crate) struct Partners {
    step: StepId,
    pub(crate) table: String,
    sql: Sql,
    /// Counts the rows of the other table that have the same key as another one there.
    repeated: String,
    source: String,
}

/// A column of the other table, or an answer about it, with one row for each row of a source table, which can be made.
#[derive(Clone, Debug)]
pub(crate) struct Taken {
    pub(crate) table: String,
    sql: Sql,
    source: String,
}

impl Partners {
    pub(crate) fn make(&self, work: &Work) -> Result<(), Problem> {
        let count = |sql: &str| -> Result<u64, EngineError> {
            Ok(work.connection().query_row(sql, [], |row| row.get(0))?)
        };
        work.check()?;
        let repeated = count(&self.repeated)?;
        if repeated > 0 {
            return Err(Problem::NotUnique(self.step, repeated));
        }
        made(work, "m", &self.sql, &self.source)
    }
}

impl Taken {
    pub(crate) fn make(&self, work: &Work) -> Result<(), Problem> {
        made(work, "v", &self.sql, &self.source)
    }
}

fn made(work: &Work, prefix: &str, sql: &Sql, source: &str) -> Result<(), Problem> {
    let rows = crate::pages::count(work.connection(), source)?;
    write(work, prefix, sql, rows)?;
    Ok(())
}

/// The table with the partners for a step. The maker must be new, and its next cells are those before the step.
pub(crate) fn partners(
    maker: &mut Maker<'_, '_>,
    step: StepId,
    pairs: &[Match],
    other: &Finished,
) -> Result<Partners, Problem> {
    let mut own = Sql::from(format!("SELECT s.{POSITION}"));
    let mut complete = Vec::with_capacity(pairs.len());
    let (mut same, mut there, mut names) = (Vec::new(), Vec::new(), Vec::new());
    for (place, pair) in pairs.iter().enumerate() {
        let cell = maker.cell(pair.own)?;
        let is_value = format!("{} = {}", cell.state, State::Value.number());
        own.push(&format!(", CASE WHEN {is_value} THEN "));
        own.add(&cell.value);
        own.push(&format!(" END AS k{place}"));
        complete.push(is_value);
        same.push(format!("{} = o.k{place}", other.text(pair.other)?));
        let name = other.name(pair.other)?;
        there.push(format!("{name} IS NOT NULL"));
        names.push(name);
    }
    own.push(&format!(
        ", ({}) AS {COMPLETE} FROM {}",
        complete.join(" AND "),
        maker.from()
    ));
    let table = quote::name(&other.table);
    let mut sql = Sql::from(format!(
        "SELECT o.{POSITION}, t.{POSITION} AS {PARTNER}, o.{COMPLETE} FROM ("
    ));
    sql.add(&own);
    sql.push(&format!(
        ") AS o LEFT JOIN {table} AS t ON {} ORDER BY o.{POSITION}",
        same.join(" AND ")
    ));
    let repeated = format!(
        "SELECT CAST(coalesce(sum(times), 0) AS UBIGINT) FROM (SELECT count(*) AS times FROM {table} \
         WHERE {} GROUP BY {} HAVING count(*) > 1)",
        there.join(" AND "),
        names.join(", ")
    );
    let source = maker.source().to_owned();
    Ok(Partners {
        step,
        table: cache::name("m", &sql.parts()),
        sql,
        repeated,
        source,
    })
}

/// A column of the other table for the rows of a source table. A row without a partner has an empty cell.
pub(crate) fn taken(
    partners: &Partners,
    other: &Finished,
    from: ColumnId,
) -> Result<Taken, Problem> {
    let text = other.text(from)?;
    let (value, empty) = (State::Value.number(), State::Emptied.number());
    let sql = Sql::from(format!(
        "SELECT m.{POSITION}, {text} AS {VALUE}, \
         CAST(CASE WHEN {text} IS NULL THEN {empty} ELSE {value} END AS UTINYINT) AS {STATE}, \
         CAST({} AS UTINYINT) AS {STORED} \
         FROM {} AS m LEFT JOIN {} AS t ON t.{POSITION} = m.{PARTNER} ORDER BY m.{POSITION}",
        Stored::Text.number(),
        quote::name(&partners.table),
        quote::name(&other.table),
    ));
    Ok(Taken {
        table: cache::name("v", &sql.parts()),
        sql,
        source: partners.source.clone(),
    })
}

/// Says for each row if the other table has the value of a column. The maker must be new, and its next cells are those
/// before the rule. A row without a value has no answer.
pub(crate) fn known(
    maker: &mut Maker<'_, '_>,
    own: ColumnId,
    other: &Finished,
    there: ColumnId,
) -> Result<Taken, Problem> {
    let cell = maker.cell(own)?;
    let is_value = format!("{} = {}", cell.state, State::Value.number());
    let (value, empty) = (State::Value.number(), State::Emptied.number());
    let mut sql = Sql::from(format!(
        "SELECT o.{POSITION}, CASE WHEN o.own IS NULL THEN NULL WHEN t.there IS NULL THEN 'false' ELSE 'true' END \
         AS {VALUE}, CAST(CASE WHEN o.own IS NULL THEN {empty} ELSE {value} END AS UTINYINT) AS {STATE}, \
         CAST({} AS UTINYINT) AS {STORED} FROM (SELECT s.{POSITION}, CASE WHEN {is_value} THEN ",
        Stored::Text.number()
    ));
    sql.add(&cell.value);
    // Each value of the other table counts one time, so a row never becomes two.
    sql.push(&format!(
        " END AS own FROM {}) AS o LEFT JOIN (SELECT DISTINCT {} AS there FROM {} AS t WHERE t.{} IS NOT NULL) AS t \
         ON t.there = o.own ORDER BY o.{POSITION}",
        maker.from(),
        other.text(there)?,
        quote::name(&other.table),
        other.name(there)?,
    ));
    Ok(Taken {
        table: cache::name("v", &sql.parts()),
        sql,
        source: maker.source().to_owned(),
    })
}

/// The rows that got nothing from the other table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alone {
    /// Rows without a value to look for.
    pub without_value: u64,
    /// Rows with a value that the other table does not have.
    pub without_partner: u64,
    /// All of them, in the order of the files.
    pub order: Order,
}

/// Finds the rows that got nothing in a step, among those that are there before it.
///
/// # Errors
///
/// When the step does not look in another table, the other table has two rows for one value, the engine fails or the
/// work was stopped.
pub fn alone(work: &Work, plan: &Plan<'_>, rows: &Rows, step: StepId) -> Result<Alone, Problem> {
    let place = plan.steps_until(step).ok_or(EngineError::Query)? - 1;
    let gone = gone_after(plan, rows, place);
    let mut makers = Vec::with_capacity(plan.parts.len());
    let mut tables = Vec::with_capacity(plan.parts.len());
    for part in &plan.parts {
        let mut maker = Maker::new(work, plan, part);
        tables.push(maker.partners(place)?);
        makers.push(maker);
    }
    prepare(work, &makers)?;
    let (mut without_value, mut without_partner) = (0, 0);
    let mut all = Sql::default();
    for (part, (table, (fates, _))) in tables.iter().zip(&rows.parts).enumerate() {
        let from = format!(
            "FROM {} AS m POSITIONAL JOIN {} AS o WHERE m.{PARTNER} IS NULL AND (o.{GONE} = 0 OR o.{GONE} > {gone})",
            quote::name(table),
            quote::name(fates)
        );
        let counts = format!(
            "SELECT count(*) FILTER (WHERE NOT m.{COMPLETE}), count(*) FILTER (WHERE m.{COMPLETE}) {from}"
        );
        let counts = work
            .connection()
            .query_row(&counts, [], |row| Ok((row.get(0)?, row.get(1)?)));
        let (value, partner): (u64, u64) = counts.map_err(EngineError::from)?;
        without_value += value;
        without_partner += partner;
        if part > 0 {
            all.push(" UNION ALL ");
        }
        all.push(&format!(
            "SELECT CAST({part} AS UINTEGER) AS {PART}, m.{POSITION} AS {ORIGIN} {from}"
        ));
    }
    let order = list(work, &all, without_value + without_partner)?;
    Ok(Alone {
        without_value,
        without_partner,
        order,
    })
}

/// The step that brings a column from another table: its place, its action and the column there.
pub(crate) fn step_of(plan: &Plan<'_>, wanted: ColumnId) -> Option<(usize, ColumnId)> {
    let steps = plan.table.steps.iter().enumerate();
    let mut found = steps.filter_map(|(place, step)| match &step.action {
        Action::Lookup { take, .. } if !step.off => {
            let taken = take.iter().find(|taken| taken.to.id == wanted)?;
            Some((place, taken.from))
        }
        _ => None,
    });
    found.next()
}
