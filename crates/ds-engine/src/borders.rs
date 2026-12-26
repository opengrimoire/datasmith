//! Steps that give a table other rows.
//!
//! Such a step writes a new table with the form of a source table. The steps after it work there in the same way as the
//! first ones work on a file. A second table, the lineage, says which rows each new row comes from. So every row of a
//! file has a place at the end.

use crate::EngineError;
use crate::filter::{Sql, texts};
use crate::groups::{Pivot, group, pivot};
use crate::pages::{POSITION, column, count};
use crate::quote;
use crate::rows::{GONE, ORIGIN, PART, Problem, Rows, create};
use crate::source::{EXTRA, HIDDEN, KIND, LINE, Shape, stored};
use crate::table::{Maker, Part, Plan, prepare, stored_text};
use crate::work::Work;
use ds_recipe::check::Column;
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::recipe::{Action, Area, NewColumn, NoValue};
use ds_recipe::rows::RowKind;

/// Tables that a step made have names that start with it.
pub(crate) const MADE: &str = "b";
/// The most rows that a step can make.
const MOST_ROWS: u64 = 50_000_000;

/// The table that a step made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Border {
    /// Its name. It has the form of a source table.
    pub base: String,
    /// The table with the rows that each new row comes from: `part` and `origin` are the old one.
    pub lineage: String,
    /// The column of the lineage with the new row. Several rows can become one.
    pub made: &'static str,
    /// Its columns, in their order.
    pub columns: Vec<ColumnId>,
    /// True when it keeps how the file stored the values that have no type yet.
    pub with_stored: bool,
}

impl Border {
    /// The table as the only one that the next steps read.
    #[must_use]
    pub fn part<'a>(&self, area: &'a Area) -> Part<'a> {
        Part {
            source: self.base.clone(),
            shape: Shape {
                columns: self.columns.len(),
                with_stored: self.with_stored,
            },
            area,
            places: self.columns.iter().copied().zip(0..).collect(),
        }
    }
}

/// Does the last step of a plan, which gives the table other rows.
///
/// `rows` are the rows of the plan after all its steps, and `columns` are the ones that the step makes.
///
/// # Errors
///
/// When the last step keeps the rows, the result would be too large, the work was stopped or the engine fails.
pub fn border(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    columns: &[Column],
) -> Result<Border, Problem> {
    some(work, plan, rows, columns, None)
}

/// Makes only the first rows that the last step of a plan gives, at most `most`. They are the same ones as in the
/// complete table. A step that needs all rows for its first one gives nothing here.
///
/// # Errors
///
/// When the work was stopped or the engine fails.
pub fn beginning(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    columns: &[Column],
    most: u64,
) -> Result<Option<Border>, Problem> {
    match plan.table.steps.last().map(|step| &step.action) {
        Some(Action::Unpivot { .. }) => some(work, plan, rows, columns, Some(most)).map(Some),
        _ => Ok(None),
    }
}

fn some(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    columns: &[Column],
    first: Option<u64>,
) -> Result<Border, Problem> {
    let step = plan.table.steps.last().ok_or(EngineError::Query)?;
    match &step.action {
        Action::Unpivot {
            columns: from,
            label,
            value,
            missing,
        } => {
            let most = rows.kept.saturating_mul(from.len() as u64);
            if first.is_none() && most > MOST_ROWS {
                return Err(Problem::TooLarge(step.id));
            }
            let new = Unpivot {
                from: Cells::new(plan, |column| from.contains(&column.id)),
                label,
                value,
                first,
            };
            new.write(work, plan, rows, columns, (step.id, *missing, most))
        }
        Action::Group {
            columns: keys,
            figures,
        } => group(work, plan, rows, columns, (step.id, keys, figures)),
        Action::Pivot {
            columns: keys,
            label,
            value,
            labels,
            several,
            ..
        } => {
            let new = Pivot {
                step: step.id,
                keys,
                label: *label,
                labels: &texts(plan.private, *labels, step.id)?,
                value: *value,
                several: *several,
            };
            pivot(work, plan, rows, columns, &new)
        }
        _ => Err(EngineError::Query.into()),
    }
}

/// A query with the rows that are there after the first steps of a plan, in their order: `part`, `origin` and one column
/// for each of `columns` cells. `rows` are the ones after the same steps. `write` adds a cell, with its place.
pub(crate) fn kept(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    (steps, columns): (usize, usize),
    mut write: impl FnMut(&mut Maker<'_, '_>, usize, &mut Sql) -> Result<(), Problem>,
) -> Result<Sql, Problem> {
    let mut all = Sql::default();
    let mut makers = Vec::with_capacity(plan.parts.len());
    for (place, (part, (fates, _))) in plan.parts.iter().zip(&rows.parts).enumerate() {
        let mut maker = Maker::new(work, plan, part);
        maker.steps = steps;
        if place > 0 {
            all.push(" UNION ALL ");
        }
        all.push(&format!(
            "SELECT CAST({place} AS UINTEGER) AS {PART}, s.{POSITION} AS {ORIGIN}"
        ));
        for index in 0..columns {
            all.push(", ");
            write(&mut maker, index, &mut all)?;
            all.push(&format!(" AS {}", column(index)));
        }
        all.push(&format!(
            " FROM {} POSITIONAL JOIN {} AS o WHERE o.{GONE} = 0",
            maker.from(),
            quote::name(fates)
        ));
        makers.push(maker);
    }
    prepare(work, &makers)?;
    Ok(all)
}

/// Some columns of a plan after all its steps.
struct Cells(Vec<Column>);

impl Cells {
    fn new(plan: &Plan<'_>, wanted: impl Fn(&Column) -> bool) -> Self {
        let columns = plan.columns(plan.table.steps.len());
        Self(
            columns
                .iter()
                .filter(|known| wanted(known))
                .cloned()
                .collect(),
        )
    }
}

struct Unpivot<'a> {
    from: Cells,
    label: &'a NewColumn,
    value: &'a NewColumn,
    /// Stop after this number of new rows.
    first: Option<u64>,
}

impl Unpivot<'_> {
    /// Each row becomes one for each column. The new rows are in the order of the old ones, and then of the columns.
    ///
    /// The table is its own lineage, because each new row comes from one old row. A column that a file does not have
    /// gives no rows for that file: nobody left a cell empty there. A file without all of them keeps its rows.
    fn write(
        &self,
        work: &Work,
        plan: &Plan<'_>,
        rows: &Rows,
        columns: &[Column],
        (step, missing, most): (StepId, NoValue, u64),
    ) -> Result<Border, Problem> {
        let mut has_all = true;
        let mut parts = plan.parts.iter();
        let is_folder = missing == NoValue::Keep && parts.any(|part| part.area.file.is_some());
        let with_stored = plan.needs_stored(columns);
        // The cells of all columns, then how the file stored them, and then what is there in a folder.
        let cells = columns.len() * if with_stored { 2 } else { 1 };
        let (there, nothing) = (cells, cells + 1);
        let width = cells + if is_folder { 2 } else { 0 };
        let steps = plan.table.steps.len();
        let all = kept(work, plan, rows, (steps, width), |maker, index, all| {
            if index == there {
                return each(&self.there(maker)?, all, |known, sql| {
                    let absence = maker.absence(known.id)?;
                    let absence = absence.unwrap_or_else(|| "FALSE".to_owned().into());
                    sql.push("NOT ");
                    sql.add(&absence);
                    Ok(())
                });
            }
            if index == nothing {
                return self.nothing(maker, all);
            }
            if let Some(index) = index.checked_sub(columns.len()) {
                let known = columns.get(index).ok_or(EngineError::Query)?;
                if known.id == self.label.id {
                    all.push(&stored_text());
                    return Ok(());
                }
                if known.id == self.value.id {
                    return each(&self.there(maker)?, all, |known, sql| {
                        sql.push(&maker.cell(known.id)?.stored);
                        Ok(())
                    });
                }
                all.push(&maker.cell(known.id)?.stored);
                return Ok(());
            }
            let known = columns.get(index).ok_or(EngineError::Query)?;
            if known.id == self.label.id {
                let there = self.there(maker)?;
                has_all &= there.len() == self.from.0.len();
                each(&there, all, |known, sql| {
                    sql.push("CAST(? AS VARCHAR)");
                    sql.values.push(known.name.clone());
                    Ok(())
                })
            } else if known.id == self.value.id {
                each(&self.there(maker)?, all, |known, sql| {
                    sql.add(&maker.cell(known.id)?.value);
                    Ok(())
                })
            } else {
                all.add(&maker.cell(known.id)?.value);
                Ok(())
            }
        })?;
        let value = columns.iter().position(|known| known.id == self.value.id);
        let value = column(value.ok_or(EngineError::Query)?);
        let mut sql = fixed("row_number() OVER () - 1");
        for index in 0..columns.len() {
            sql.push(&format!(", {}", column(index)));
        }
        for index in 0..cells - columns.len() {
            let from = column(columns.len() + index);
            sql.push(&format!(", {from} AS {}", stored(index)));
        }
        sql.push(&format!(", {PART}, {ORIGIN} FROM ("));
        sql.add(&all);
        sql.push(")");
        if missing == NoValue::LeaveOut {
            sql.push(&format!(" WHERE {value} IS NOT NULL"));
        } else if is_folder {
            sql.push(&format!(" WHERE {} OR {}", column(there), column(nothing)));
        }
        if let Some(first) = self.first {
            sql.push(&format!(" LIMIT {first}"));
        }
        let is_exact = missing == NoValue::Keep && has_all && !is_folder && self.first.is_none();
        let expected = is_exact.then_some(most);
        let base = create(work, MADE, &sql, expected)?;
        if count(work.connection(), &base)? > MOST_ROWS {
            return Err(Problem::TooLarge(step));
        }
        Ok(Border {
            lineage: base.clone(),
            made: POSITION,
            base,
            columns: columns.iter().map(|column| column.id).collect(),
            with_stored,
        })
    }

    /// A condition for the rows of a folder whose file has none of the columns.
    fn nothing(&self, maker: &mut Maker<'_, '_>, sql: &mut Sql) -> Result<(), Problem> {
        let mut all = Sql::from("(TRUE".to_owned());
        for known in self.there(maker)? {
            let Some(absence) = maker.absence(known.id)? else {
                sql.push("FALSE");
                return Ok(());
            };
            all.push(" AND ");
            all.add(&absence);
        }
        all.push(")");
        sql.add(&all);
        Ok(())
    }

    /// The columns that a file has, or all of them when it has none.
    fn there(&self, maker: &mut Maker<'_, '_>) -> Result<Vec<&Column>, Problem> {
        let mut there = Vec::with_capacity(self.from.0.len());
        for known in &self.from.0 {
            if !maker.is_absent(known.id)? {
                there.push(known);
            }
        }
        if there.is_empty() {
            there.extend(&self.from.0);
        }
        Ok(there)
    }
}

/// A row for each column that goes away.
fn each(
    columns: &[&Column],
    sql: &mut Sql,
    mut write: impl FnMut(&Column, &mut Sql) -> Result<(), Problem>,
) -> Result<(), Problem> {
    sql.push("unnest([");
    for (index, known) in columns.iter().enumerate() {
        if index > 0 {
            sql.push(", ");
        }
        write(known, sql)?;
    }
    sql.push("])");
    Ok(())
}

/// The start of a query that writes a table with the form of a source table. `position` calculates the place of a row,
/// and the columns come after it.
pub(crate) fn fixed(position: &str) -> Sql {
    let data = RowKind::Data.number().unwrap_or_default();
    let sql = format!(
        "SELECT CAST({position} AS UBIGINT) AS {POSITION}, CAST({position} + 1 AS UBIGINT) AS {LINE}, \
         CAST({data} AS UTINYINT) AS {KIND}, false AS {HIDDEN}, CAST(NULL AS VARCHAR) AS {EXTRA}"
    );
    sql.into()
}

/// Where the rows of the files ended, over all stages of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ends {
    /// Rows with at least one row in the result.
    pub there: u64,
    /// Rows that have none there, and wait for a person with at least one.
    pub waiting: u64,
    /// Rows that were removed completely.
    pub removed: u64,
}

/// Counts where the rows of the files ended. A row that became several ones counts one time, at its best place.
///
/// `stages` has the rows of each stage in order, and `borders` has the tables between them.
///
/// # Errors
///
/// When a row that stayed in one stage has no row in the next one, or the engine fails.
pub fn ends(work: &Work, stages: &[Rows], borders: &[&Border]) -> Result<Ends, EngineError> {
    let Some((last, before)) = stages.split_last() else {
        return Err(EngineError::Query);
    };
    if before.len() != borders.len() {
        return Err(EngineError::Query);
    }
    work.check()?;
    let mut sql = places(last);
    for (rows, border) in before.iter().zip(borders).rev() {
        sql = format!(
            "SELECT o.{PART}, o.{ORIGIN}, CASE WHEN o.place = 0 THEN n.place ELSE o.place END AS place
             FROM ({}) AS o LEFT JOIN (
                SELECT l.{PART}, l.{ORIGIN}, min(r.place) AS place
                FROM ({sql}) AS r JOIN {} AS l ON l.{} = r.{ORIGIN} GROUP BY 1, 2
             ) AS n ON n.{PART} = o.{PART} AND n.{ORIGIN} = o.{ORIGIN}",
            places(rows),
            quote::name(&border.lineage),
            border.made,
        );
    }
    let sql = format!(
        "SELECT CAST(place AS UTINYINT), CAST(count(*) AS UBIGINT) FROM ({sql}) GROUP BY 1 ORDER BY 1"
    );
    let mut read = work.connection().prepare(&sql)?;
    let found = read.query_map([], |row| Ok((row.get::<_, Option<u8>>(0)?, row.get(1)?)))?;
    let mut ends = Ends::default();
    for found in found {
        match found? {
            (Some(0), rows) => ends.there = rows,
            (Some(1), rows) => ends.waiting = rows,
            (Some(2), rows) => ends.removed = rows,
            // A step lost a row, and nobody would have noticed it.
            _ => return Err(EngineError::Query),
        }
    }
    Ok(ends)
}

/// The place of each row of a stage: 0 when it stays, 1 when it waits, 2 when it was removed.
fn places(rows: &Rows) -> String {
    let waits = rows.reasons.iter().enumerate();
    let waits = waits.filter(|(_, (reason, _))| reason.waits());
    let waits: Vec<String> = waits.map(|(place, _)| (place + 1).to_string()).collect();
    let waits = if waits.is_empty() {
        "false".to_owned()
    } else {
        format!("{GONE} IN ({})", waits.join(", "))
    };
    let parts = rows.parts.iter().enumerate().map(|(part, (table, _))| {
        format!(
            "SELECT CAST({part} AS UINTEGER) AS {PART}, {POSITION} AS {ORIGIN},
             CASE WHEN {GONE} = 0 THEN 0 WHEN {waits} THEN 1 ELSE 2 END AS place FROM {}",
            quote::name(table)
        )
    });
    parts.collect::<Vec<_>>().join(" UNION ALL ")
}
