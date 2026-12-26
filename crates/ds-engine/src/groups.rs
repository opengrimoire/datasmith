//! Rows that say the same become one row, and the values of a column can become columns.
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
use crate::source::stored;
use crate::table::{Cell, Maker, Plan, stored_text};
use crate::work::Work;
use ds_recipe::check::{Column, ColumnType, one_of};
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
    let mut used: Vec<ColumnId> = columns.iter().take(keys.len()).map(|key| key.id).collect();
    for id in figures.iter().filter_map(|figure| figure.column) {
        if !used.contains(&id) {
            used.push(id);
        }
    }
    let grouped = Grouped::new(
        work,
        plan,
        rows,
        (used.len(), keys.len()),
        |maker, index| {
            let id = used.get(index).ok_or(EngineError::Query)?;
            Ok(written(maker.cell(*id)?))
        },
    )?;
    let mut new = Vec::with_capacity(figures.len());
    let mut kinds = Vec::new();
    let mut sums = Vec::new();
    for figure in figures {
        let from = match figure.column {
            None => None,
            Some(id) => {
                let place = used.iter().position(|known| *known == id);
                let place = place.ok_or(EngineError::Query)?;
                kinds.push(kept_kind(figure.what, &column(place), &stored(place)));
                Some((format!("g.{}", column(place)), kind_of(plan, id)?))
            }
        };
        kinds.resize_with(new.len() + 1, stored_text);
        if let Some((cell, kind)) = &from {
            sums.push((figure.what, cell.clone(), *kind));
        }
        new.push(calculate(figure.what, from).ok_or(EngineError::Query)?);
    }
    grouped.border(work, columns, (&new, &kinds), |made| {
        let good = fits(work, &grouped, made, &sums)?;
        Ok((!good).then_some(Problem::TooLarge(step)))
    })
}

/// What a step says that makes a column for each value of a column.
pub(crate) struct Pivot<'a> {
    pub(crate) step: StepId,
    /// The columns that must say the same in a new row.
    pub(crate) keys: &'a [ColumnId],
    pub(crate) label: ColumnId,
    /// The value of the label for each new column.
    pub(crate) labels: &'a [String],
    pub(crate) value: ColumnId,
    pub(crate) several: Option<Summary>,
}

/// Makes one row for each group, with a column for each label.
///
/// `columns` are the ones of the new table: those that must say the same, and then one for each label. All rows that
/// are still there have one of the labels.
pub(crate) fn pivot(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    columns: &[Column],
    pivot: &Pivot<'_>,
) -> Result<Border, Problem> {
    let (label, value) = (pivot.keys.len(), pivot.keys.len() + 1);
    let keys: Vec<ColumnId> = columns.iter().take(label).map(|key| key.id).collect();
    if columns.len() != label + pivot.labels.len() {
        return Err(EngineError::Query.into());
    }
    let grouped = Grouped::new(work, plan, rows, (value + 1, label), |maker, index| {
        if index == value {
            return Ok(written(maker.cell(pivot.value)?));
        }
        if index != label {
            let id = keys.get(index).ok_or(EngineError::Query)?;
            return Ok(written(maker.cell(*id)?));
        }
        // The number of the new column, from 1. Values are compared, as in the filter that takes out rows without a
        // column, because the recipe of another person can write `01` for the number 1.
        let cell = maker.cell(pivot.label)?;
        let kind = sql_type(cell.kind);
        let mut sql = Sql::from("CAST(list_position([".to_owned());
        for (place, label) in pivot.labels.iter().enumerate() {
            sql.push(if place > 0 { ", " } else { "" });
            sql.push(&format!("TRY_CAST(? AS {kind})"));
            sql.values.push(label.clone());
        }
        sql.push("], TRY_CAST(");
        sql.add(&cell.value);
        sql.push(&format!(" AS {kind})) AS VARCHAR)"));
        Ok((sql, stored_text()))
    })?;
    let what = one_of(pivot.several);
    let kind = kind_of(plan, pivot.value)?;
    let (label, value, stored) = (column(label), column(value), stored(value));
    let mut new = Vec::with_capacity(pivot.labels.len());
    let mut kinds = Vec::with_capacity(pivot.labels.len());
    for number in 1..=pivot.labels.len() {
        let cell = format!("CASE WHEN g.{label} = '{number}' THEN g.{value} END");
        let one = format!("count({cell}) <= 1");
        let of_label = format!("{value} IS NOT NULL AND g.{label} = '{number}'");
        kinds.push(kept_kind(what, &of_label, &stored));
        let found = calculate(what, Some((cell, kind))).ok_or(EngineError::Query)?;
        // Without a rule, no cell can say one of several values. The table also gets another name than the one with the
        // rule, so that a table which is there already never answers for it.
        new.push(if pivot.several.is_none() {
            format!("CASE WHEN {one} THEN {found} END")
        } else {
            found
        });
    }
    grouped.border(work, columns, (&new, &kinds), |made| {
        if pivot.several.is_none() {
            let rows = grouped.several(work, &label, &value)?;
            return Ok((rows > 0).then_some(Problem::Several(pivot.step, rows)));
        }
        let good = fits(work, &grouped, made, &[(what, format!("g.{value}"), kind)])?;
        Ok((!good).then_some(Problem::TooLarge(pivot.step)))
    })
}

/// What a query writes of a cell.
fn written(cell: Cell) -> (Sql, String) {
    (cell.value, cell.stored)
}
/// The type of a column after all steps of a plan.
fn kind_of(plan: &Plan<'_>, id: ColumnId) -> Result<ColumnType, EngineError> {
    let columns = plan.columns(plan.table.steps.len());
    let known = columns.iter().find(|known| known.id == id);
    known.map(|known| known.kind).ok_or(EngineError::Query)
}

/// The rows of a plan with only some cells, and the group of each one.
struct Grouped {
    /// The number of cells that must say the same. They are the first ones.
    keys: usize,
    /// The name of the table with the cells. It is there only while somebody needs it.
    cells: String,
    lineage: String,
    write_cells: Sql,
    write_lineage: Sql,
    rows: u64,
    /// True when the cells have how the file stored them.
    with_stored: bool,
}

/// What is known about the groups.
#[derive(Clone, Copy)]
struct Made {
    groups: u64,
    /// The rows of the largest one.
    largest: u64,
}

impl Grouped {
    /// `columns` is the number of cells that count, and `cell` gives each one with its place. The first ones, as many
    /// as `keys`, must say the same in a group. A cell is its text and how the file stored it.
    fn new(
        work: &Work,
        plan: &Plan<'_>,
        rows: &Rows,
        (columns, keys): (usize, usize),
        mut cell: impl FnMut(&mut Maker<'_, '_>, usize) -> Result<(Sql, String), Problem>,
    ) -> Result<Self, Problem> {
        let steps = plan.table.steps.len();
        let with_stored = plan.needs_stored(&plan.columns(steps));
        let width = columns * if with_stored { 2 } else { 1 };
        let all = kept(work, plan, rows, (steps, width), |maker, index, sql| {
            match index.checked_sub(columns) {
                Some(index) => sql.push(&cell(maker, index)?.1),
                None => sql.add(&cell(maker, index)?.0),
            }
            Ok(())
        })?;
        let mut write_cells = Sql::from(format!(
            "SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS {POSITION}, {PART}, {ORIGIN}"
        ));
        for index in 0..columns {
            write_cells.push(&format!(", {}", column(index)));
        }
        for index in 0..width - columns {
            let from = column(columns + index);
            write_cells.push(&format!(", {from} AS {}", stored(index)));
        }
        write_cells.push(" FROM (");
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
            keys,
            lineage: cache::name(MADE, &write_lineage.parts()),
            cells,
            write_cells,
            write_lineage,
            rows: rows.kept,
            with_stored,
        })
    }

    /// Writes the table with one row for each group. `new` has the calculations of the columns after the first ones, and
    /// `kinds` how the file stored them. `wrong` says why nobody can do them.
    fn border(
        &self,
        work: &Work,
        columns: &[Column],
        (new, kinds): (&[String], &[String]),
        wrong: impl FnOnce(Made) -> Result<Option<Problem>, EngineError>,
    ) -> Result<Border, Problem> {
        let mut sql = fixed(&format!("l.{GROUP}"));
        for index in 0..self.keys {
            // All of them say the same.
            sql.push(&format!(", first(g.{0}) AS {0}", column(index)));
        }
        for (index, calculation) in new.iter().enumerate() {
            sql.push(&format!(", {calculation} AS {}", column(self.keys + index)));
        }
        if self.with_stored {
            for index in 0..self.keys {
                sql.push(&format!(", first(g.{0}) AS {0}", stored(index)));
            }
            for (index, kind) in kinds.iter().enumerate() {
                sql.push(&format!(", {kind} AS {}", stored(self.keys + index)));
            }
        }
        sql.push(&format!(
            " FROM {} AS g POSITIONAL JOIN {} AS l GROUP BY l.{GROUP} ORDER BY l.{GROUP}",
            quote::name(&self.cells),
            quote::name(&self.lineage)
        ));
        let base = cache::name(MADE, &sql.parts());
        if !(work.has(&base)? && work.has(&self.lineage)?) {
            let made = self.make(work)?;
            if let Some(problem) = wrong(made)? {
                work.remove(&self.cells)?;
                return Err(problem);
            }
            create(work, MADE, &sql, Some(made.groups))?;
            work.remove(&self.cells)?;
        }
        Ok(Border {
            base,
            lineage: self.lineage.clone(),
            made: GROUP,
            columns: columns.iter().map(|column| column.id).collect(),
            with_stored: self.with_stored,
        })
    }

    /// The rows that have a value for the same new cell as another row.
    fn several(&self, work: &Work, label: &str, value: &str) -> Result<u64, EngineError> {
        let sql = format!(
            "SELECT CAST(coalesce(sum(rows), 0) AS UBIGINT) FROM (
                SELECT count(*) AS rows FROM {} AS g POSITIONAL JOIN {} AS l
                WHERE g.{value} IS NOT NULL GROUP BY l.{GROUP}, g.{label} HAVING count(*) > 1
             )",
            quote::name(&self.cells),
            quote::name(&self.lineage)
        );
        Ok(work.connection().query_row(&sql, [], |row| row.get(0))?)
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

/// How the file stored the value that [`calculate`] takes from the rows where a cell is there. A calculated value is text.
fn kept_kind(what: Summary, cell: &str, stored: &str) -> String {
    let by = match what {
        Summary::First => "arg_min",
        Summary::Last => "arg_max",
        _ => return stored_text(),
    };
    let text = stored_text();
    format!("coalesce({by}(g.{stored}, g.{POSITION}) FILTER (WHERE g.{cell} IS NOT NULL), {text})")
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
    let adds = |what: Summary| matches!(what, Summary::Sum | Summary::Average);
    for (what, cell, kind) in sums.iter().filter(|(what, ..)| adds(*what)) {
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
