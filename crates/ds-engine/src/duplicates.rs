//! Finds the rows that say the same, over all files of a table, and says which one stays.

use crate::filter::{Sql, sql_type};
use crate::pages::POSITION;
use crate::quote;
use crate::rows::{GONE, ORIGIN, Problem, Rows, create, write};
use crate::table::{Cell, Maker, Plan, prepare};
use crate::work::Work;
use ds_recipe::cells::State;
use ds_recipe::ids::ColumnId;
use ds_recipe::recipe::Kept;

/// The column that says what happens to a row: 0 when it stays, or one of the numbers here.
const FATE: &str = "fate";
/// Another row stays in its place.
const REMOVED: u8 = 1;
/// Nobody can know if it is the right one, so it waits.
const TIED: u8 = 2;

/// A condition for the rows that a step removes, and one for the rows that wait. `beside` is the name of its table in
/// the query.
pub(crate) fn conditions(beside: &str) -> [String; 2] {
    [REMOVED, TIED].map(|number| format!("({beside}.{FATE} = {number})"))
}

/// Writes one table for each source table with what happens to each of its rows. `alive` says which rows are still there
/// before the step, and only these count.
pub(crate) fn duplicates(
    work: &Work,
    plan: &Plan<'_>,
    place: usize,
    (columns, keep): (&[ColumnId], Kept),
    alive: &Rows,
) -> Result<Vec<String>, Problem> {
    let mut makers = Vec::with_capacity(plan.parts.len());
    let mut rows = Sql::default();
    let mut before = 0;
    for (part, (fates, count)) in plan.parts.iter().zip(&alive.parts) {
        let mut maker = Maker::new(work, plan, part);
        maker.steps = place;
        if !makers.is_empty() {
            rows.push(" UNION ALL ");
        }
        rows.push(&format!("SELECT s.{POSITION} + {before} AS {ORIGIN}, "));
        let when = describe(plan, place, (columns, keep), &mut maker, &mut rows)?;
        rows.push(&format!(
            " FROM {} POSITIONAL JOIN {} AS o WHERE o.{GONE} = 0{when}",
            maker.from(),
            quote::name(fates)
        ));
        before += count;
        makers.push(maker);
    }
    prepare(work, &makers)?;
    let taken = create(work, "d", &losers(&rows, keep), None)?;
    let mut tables = Vec::with_capacity(alive.parts.len());
    let mut before = 0;
    for (part, (_, count)) in plan.parts.iter().zip(&alive.parts) {
        let sql = format!(
            "SELECT s.{POSITION}, CAST(coalesce(l.{FATE}, 0) AS UTINYINT) AS {FATE} FROM {} AS s \
             LEFT JOIN {} AS l ON l.{ORIGIN} = s.{POSITION} + {before} ORDER BY s.{POSITION}",
            quote::name(&part.source),
            quote::name(&taken),
        );
        tables.push(write(work, "d", &sql.into(), *count)?);
        before += count;
    }
    Ok(tables)
}

/// Writes what must be the same (`same`), the value that decides (`value`) and what the complete row says (`content`).
/// Gives a condition for the rows that can be a duplicate.
fn describe(
    plan: &Plan<'_>,
    place: usize,
    (columns, keep): (&[ColumnId], Kept),
    maker: &mut Maker<'_, '_>,
    sql: &mut Sql,
) -> Result<String, Problem> {
    let present = |cell: &Cell| format!("{} = {}", cell.state, State::Value.number());
    let mut content = Vec::new();
    if columns.is_empty() || keep.column().is_some() {
        for known in plan.columns(place).iter() {
            content.push(maker.cell(known.id)?);
        }
    }
    let mut key = Vec::with_capacity(columns.len());
    for column in columns {
        key.push(maker.cell(*column)?);
    }
    let when = key.iter().map(|cell| format!(" AND {}", present(cell)));
    let when = when.collect();
    let same = if key.is_empty() { &content } else { &key };
    sql.add(&digest(same, present));
    sql.push(" AS same, ");
    match keep.column() {
        None => sql.push("0 AS value, '' AS content"),
        Some(column) => {
            let cell = maker.cell(column)?;
            sql.push("TRY_CAST(");
            sql.add(&cell.value);
            sql.push(&format!(" AS {}) AS value, ", sql_type(cell.kind)));
            sql.add(&digest(&content, present));
            sql.push(" AS content");
        }
    }
    Ok(when)
}

/// A short text that is the same only for the same cells. A cell without a value is the same as another one without.
fn digest(cells: &[Cell], present: impl Fn(&Cell) -> String) -> Sql {
    let mut sql = Sql::from("sha256(concat(''".to_owned());
    for cell in cells {
        // The length keeps ("ab", "c") and ("a", "bc") apart.
        sql.push(&format!(
            ", CASE WHEN {} THEN concat(strlen(",
            present(cell)
        ));
        sql.add(&cell.value);
        sql.push("), ':', ");
        sql.add(&cell.value);
        sql.push(") ELSE '-' END");
    }
    sql.push("))");
    sql
}

/// The rows that do not stay.
///
/// Among the rows with the best value, equal rows are one row, and rows with other differences wait. A row without the
/// value that decides waits too when another one has it, because it could be the best one.
fn losers(rows: &Sql, keep: Kept) -> Sql {
    let best = match keep {
        Kept::Smallest { .. } => "min",
        Kept::First {} | Kept::Last {} | Kept::Largest { .. } => "max",
    };
    let stays = match keep {
        Kept::Last {} => "max",
        Kept::First {} | Kept::Largest { .. } | Kept::Smallest { .. } => "min",
    };
    let mut sql = Sql::from("WITH alive AS MATERIALIZED (".to_owned());
    sql.add(rows);
    sql.push(&format!(
        "), repeated AS (SELECT same, {best}(value) AS best FROM alive GROUP BY same HAVING count(*) > 1), \
         chosen AS (SELECT a.same, r.best, {stays}(a.{ORIGIN}) AS stays, count(DISTINCT a.content) AS different \
         FROM alive AS a JOIN repeated AS r ON a.same = r.same AND a.value IS NOT DISTINCT FROM r.best \
         GROUP BY a.same, r.best), \
         fates AS (SELECT a.{ORIGIN}, CASE \
         WHEN a.value IS NULL AND c.best IS NOT NULL THEN {TIED} \
         WHEN a.value IS DISTINCT FROM c.best THEN {REMOVED} \
         WHEN c.different > 1 THEN {TIED} \
         WHEN a.{ORIGIN} = c.stays THEN 0 ELSE {REMOVED} END AS {FATE} \
         FROM alive AS a JOIN chosen AS c ON a.same = c.same) \
         SELECT CAST(row_number() OVER (ORDER BY {ORIGIN}) - 1 AS UBIGINT) AS {POSITION}, {ORIGIN}, {FATE} \
         FROM fates WHERE {FATE} > 0 ORDER BY {POSITION}"
    ));
    sql
}
