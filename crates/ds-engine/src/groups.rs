//! Rows that say the same become one row.
//!
//! First the rows that are there are written with only the cells that count. Then each one gets the number of its group,
//! in the order in which the groups start. That table is the lineage. The new rows are calculated from both.

use crate::EngineError;
use crate::borders::{Border, MADE, fixed, kept};
use crate::cache;
use crate::filter::{Sql, sql_type};
use crate::pages::{POSITION, column};
use crate::quote;
use crate::rows::{ORIGIN, PART, Problem, Rows, create, write};
use crate::table::Plan;
use crate::work::Work;
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::recipe::{Figure, Summary};

/// The column of the lineage with the number of the group.
const GROUP: &str = "made";
/// The digits of a decimal.
const DIGITS: u32 = 38;

/// Makes one row for each group.
///
/// `columns` are the ones of the new table: those that must say the same, and then one for each figure.
pub(crate) fn group(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    columns: &[Column],
    (step, keys, figures): (StepId, &[ColumnId], &[Figure]),
) -> Result<Border, Problem> {
    if columns.len() != keys.len() + figures.len() {
        return Err(EngineError::Query.into());
    }
    let before = plan.columns(plan.table.steps.len());
    let mut used: Vec<ColumnId> = columns.iter().take(keys.len()).map(|key| key.id).collect();
    for id in figures.iter().filter_map(|figure| figure.column) {
        if !used.contains(&id) {
            used.push(id);
        }
    }
    let grouped = Grouped::new(work, plan, rows, &used, keys.len())?;
    let mut sql = fixed(&format!("l.{GROUP}"));
    for index in 0..keys.len() {
        // All of them say the same.
        sql.push(&format!(", first(g.{0}) AS {0}", column(index)));
    }
    let mut sums = Vec::new();
    for (index, figure) in figures.iter().enumerate() {
        let from = match figure.column {
            None => None,
            Some(id) => {
                let place = used.iter().position(|known| *known == id);
                let known = before.iter().find(|known| known.id == id);
                let (place, known) = place.zip(known).ok_or(EngineError::Query)?;
                Some((format!("g.{}", column(place)), known.kind))
            }
        };
        if let (Summary::Sum | Summary::Average, Some((cell, kind))) = (figure.what, &from) {
            sums.push((figure.what, cell.clone(), *kind));
        }
        sql.push(", ");
        sql.push(&calculate(figure.what, from).ok_or(EngineError::Query)?);
        sql.push(&format!(" AS {}", column(keys.len() + index)));
    }
    sql.push(&format!(
        " FROM {} AS g POSITIONAL JOIN {} AS l GROUP BY l.{GROUP} ORDER BY l.{GROUP}",
        quote::name(&grouped.cells),
        quote::name(&grouped.lineage)
    ));

    let base = cache::name(MADE, &sql.parts());
    if !(work.has(&base)? && work.has(&grouped.lineage)?) {
        let made = grouped.make(work)?;
        if !fits(work, &grouped, made, &sums)? {
            work.remove(&grouped.cells)?;
            return Err(Problem::TooLarge(step));
        }
        create(work, MADE, &sql, Some(made.groups))?;
        work.remove(&grouped.cells)?;
    }
    Ok(Border {
        base,
        lineage: grouped.lineage,
        made: GROUP,
        columns: columns.iter().map(|column| column.id).collect(),
    })
}

/// The rows of a plan with only some cells, and the group of each one.
struct Grouped {
    /// The name of the table with the cells. It is there only while somebody needs it.
    cells: String,
    lineage: String,
    write_cells: Sql,
    write_lineage: Sql,
    rows: u64,
}

/// What is known about the groups.
#[derive(Clone, Copy)]
struct Made {
    groups: u64,
    /// The rows of the largest one.
    largest: u64,
}

impl Grouped {
    /// `columns` are the cells that count. The first ones, as many as `keys`, must say the same in a group.
    fn new(
        work: &Work,
        plan: &Plan<'_>,
        rows: &Rows,
        columns: &[ColumnId],
        keys: usize,
    ) -> Result<Self, Problem> {
        let all = kept(work, plan, rows, columns.len(), |maker, index, sql| {
            let id = columns.get(index).ok_or(EngineError::Query)?;
            sql.add(&maker.cell(*id)?.value);
            Ok(())
        })?;
        let mut write_cells = Sql::from(format!(
            "SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS {POSITION}, * FROM ("
        ));
        write_cells.add(&all);
        write_cells.push(")");
        let cells = cache::name(MADE, &write_cells.parts());
        let from = quote::name(&cells);
        let names: Vec<String> = (0..keys).map(column).collect();
        let same: Vec<String> = names
            .iter()
            .map(|name| format!("n.{name} IS NOT DISTINCT FROM g.{name}"))
            .collect();
        let (names, same) = (names.join(", "), same.join(" AND "));
        let write_lineage = Sql::from(format!(
            "SELECT g.{POSITION}, g.{PART}, g.{ORIGIN}, n.{GROUP}
             FROM {from} AS g JOIN (
                SELECT {names}, CAST(row_number() OVER (ORDER BY start) - 1 AS UBIGINT) AS {GROUP}
                FROM (SELECT {names}, min({POSITION}) AS start FROM {from} GROUP BY {names})
             ) AS n ON {same} ORDER BY g.{POSITION}"
        ));
        Ok(Self {
            lineage: cache::name(MADE, &write_lineage.parts()),
            cells,
            write_cells,
            write_lineage,
            rows: rows.kept,
        })
    }

    /// Writes both tables.
    fn make(&self, work: &Work) -> Result<Made, EngineError> {
        write(work, MADE, &self.write_cells, self.rows)?;
        // Each row has one group, or the table is not kept.
        write(work, MADE, &self.write_lineage, self.rows)?;
        let sql = format!(
            "SELECT CAST(count(*) AS UBIGINT), CAST(coalesce(max(rows), 0) AS UBIGINT)
             FROM (SELECT count(*) AS rows FROM {} GROUP BY {GROUP})",
            quote::name(&self.lineage)
        );
        let read = |row: &duckdb::Row<'_>| {
            Ok(Made {
                groups: row.get(0)?,
                largest: row.get(1)?,
            })
        };
        Ok(work.connection().query_row(&sql, [], read)?)
    }
}

/// The calculation of a figure over the rows of a group. `None` when it does not work with the type.
///
/// Cells are texts in one form for each value, so the result is one too.
fn calculate(what: Summary, from: Option<(String, ColumnType)>) -> Option<String> {
    let Some((cell, kind)) = from else {
        return (what == Summary::Count).then(|| "CAST(count(*) AS VARCHAR)".to_owned());
    };
    let value = format!("CAST({cell} AS {})", sql_type(kind));
    let found =
        |which: &str, by: &str| format!("{which}({cell}, {by}) FILTER (WHERE {cell} IS NOT NULL)");
    let position = format!("g.{POSITION}");
    Some(match what {
        Summary::Count => format!("CAST(count({cell}) AS VARCHAR)"),
        Summary::Sum => digits(&format!("sum({value})"), scale(kind)?),
        Summary::Average => average(&value, kind)?,
        Summary::Smallest => found("arg_min", &value),
        Summary::Largest => found("arg_max", &value),
        Summary::First => found("arg_min", &position),
        Summary::Last => found("arg_max", &position),
    })
}

/// The text of an exact number, without zeros at the end of its decimals.
fn digits(number: &str, scale: u8) -> String {
    let text = format!("CAST(CAST({number} AS DECIMAL({DIGITS}, {scale})) AS VARCHAR)");
    if scale == 0 {
        return text;
    }
    format!("rtrim(rtrim({text}, '0'), '.')")
}

/// The scale of a number.
const fn scale(kind: ColumnType) -> Option<u8> {
    match kind {
        ColumnType::Integer => Some(0),
        ColumnType::Decimal { scale } => Some(scale),
        _ => None,
    }
}

/// The scale of the average of numbers.
fn average_scale(kind: ColumnType) -> Option<u8> {
    match ds_recipe::check::summarized(Summary::Average, Some(kind))? {
        ColumnType::Decimal { scale } => Some(scale),
        _ => None,
    }
}

/// The exact average, rounded half away from zero as a formula does it. The engine divides decimals as binary numbers,
/// so this calculates with whole numbers and writes the digits.
fn average(value: &str, kind: ColumnType) -> Option<String> {
    let to = average_scale(kind)?;
    let more = 10_i128.pow(u32::from(to - scale(kind)?));
    let one = 10_i128.pow(u32::from(to));
    let sum = format!("CAST(replace(CAST(sum({value}) AS VARCHAR), '.', '') AS HUGEINT)");
    let count = format!("CAST(count({value}) AS HUGEINT)");
    let whole = format!("((abs({sum}) * {} + {count}) // (2 * {count}))", 2 * more);
    let text = format!(
        "CASE WHEN {sum} < 0 THEN '-' ELSE '' END || CAST({whole} // {one} AS VARCHAR) || '.'
         || lpad(CAST({whole} % {one} AS VARCHAR), {to}, '0')"
    );
    Some(format!(
        "CASE WHEN count({value}) > 0 THEN {} END",
        digits(&text, to)
    ))
}

/// True when no sum can be larger than its type. It looks at the largest value and the largest group, so it can refuse a
/// sum that would fit, but only with numbers that nobody adds.
fn fits(
    work: &Work,
    grouped: &Grouped,
    made: Made,
    sums: &[(Summary, String, ColumnType)],
) -> Result<bool, EngineError> {
    for (what, cell, kind) in sums {
        let sql = format!(
            "SELECT CAST(max(abs(CAST({cell} AS DECIMAL({DIGITS}, {})))) AS VARCHAR) FROM {} AS g",
            scale(*kind).ok_or(EngineError::Query)?,
            quote::name(&grouped.cells)
        );
        let largest: Option<String> = work.connection().query_row(&sql, [], |row| row.get(0))?;
        let Some(largest) = largest else {
            continue;
        };
        let largest: i128 = largest
            .replace('.', "")
            .parse()
            .map_err(|_| EngineError::Query)?;
        let sum = largest.checked_mul(i128::from(made.largest));
        let good = match (what, kind) {
            (Summary::Sum, ColumnType::Integer) => sum.is_some_and(|sum| sum <= i64::MAX.into()),
            (Summary::Sum, _) => sum.is_some_and(|sum| sum < 10_i128.pow(DIGITS)),
            _ => {
                let to = average_scale(*kind).ok_or(EngineError::Query)?;
                let more = to - scale(*kind).ok_or(EngineError::Query)?;
                // The numbers of `average`, and the sum before them.
                let sum = sum.filter(|sum| *sum < 10_i128.pow(DIGITS));
                sum.and_then(|sum| sum.checked_mul(2 * 10_i128.pow(more.into())))
                    .and_then(|sum| sum.checked_add(made.largest.into()))
                    .is_some()
            }
        };
        if !good {
            return Ok(false);
        }
    }
    Ok(true)
}
