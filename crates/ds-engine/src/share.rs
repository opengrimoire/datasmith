//! How many rows of each file arrive at the end of the steps, and what the steps could not use.

use crate::fit::{beside, counts_here};
use crate::lookup::PARTNER;
use crate::pages::POSITION;
use crate::rows::{GONE, Problem, Reason, Rows, gone_after, rows as before};
use crate::splits::{self, Moved};
use crate::table::{Maker, Plan, prepare};
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::cells::State;
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::recipe::Action;

/// Columns that one query counts.
const COLUMNS: usize = 32;

/// What the steps did with the rows of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Share {
    /// Rows, without the ones that a decision about reading took.
    pub rows: u64,
    /// Rows that stay after all steps, also inside of a row that says the same.
    pub arrived: u64,
    /// Rows that no filter and no duplicate took. The other counts are among these.
    pub seen: u64,
    /// Rows that each reason took.
    pub taken: Vec<(Reason, u64)>,
    /// Cells of a column that do not fit.
    pub misfits: Vec<(ColumnId, u64)>,
    /// Rows that found nothing in the other table of a step, or that say something else than the table that a step
    /// makes, when they stay.
    pub alone: Vec<(StepId, u64)>,
}

/// Measures the files of one source table. `files` has the number of rows of each one, in the order of the table, and
/// `columns` are the ones whose cells count.
///
/// # Errors
///
/// When a step has no values, the work was stopped, or the engine fails.
pub fn shares(
    work: &Work,
    plan: &Plan<'_>,
    rows: &Rows,
    (index, files): (usize, &[u64]),
    columns: &[ColumnId],
) -> Result<Vec<Share>, Problem> {
    let (fates, all) = rows.parts.get(index).ok_or(EngineError::Query)?;
    let part = plan.parts.get(index).ok_or(EngineError::Query)?;
    if files.iter().sum::<u64>() != *all {
        return Err(EngineError::Query.into());
    }
    let mut shares = vec![Share::default(); files.len()];
    let files = Files::new(files);
    let fate = quote::name(fates);

    let gone = format!("SELECT {POSITION} AS place, {GONE} AS gone FROM {fate}");
    files.count(
        work,
        &gone,
        "gone, count(*)",
        "GROUP BY file, gone",
        |file, row| {
            let (gone, count): (u64, u64) = (row.get(1)?, row.get(2)?);
            let reason = usize::try_from(gone)
                .ok()
                .and_then(|gone| gone.checked_sub(1));
            let reason = reason.and_then(|place| rows.reasons.get(place));
            if let Some(share) = shares.get_mut(file) {
                share.add(reason.map(|(reason, _)| *reason), count);
            }
            Ok(())
        },
    )?;

    let mut maker = Maker::new(work, plan, part);
    maker.steps = plan.table.steps.len();
    for column in columns {
        maker.cell(*column)?;
    }
    let steps = plan.table.steps.iter().enumerate();
    let lookups =
        steps.filter(|(_, step)| !step.off && matches!(step.action, Action::Lookup { .. }));
    let lookups: Vec<(usize, StepId)> = lookups.map(|(place, step)| (place, step.id)).collect();
    let mut partners = Vec::with_capacity(lookups.len());
    for (place, step) in lookups {
        partners.push((step, gone_after(plan, rows, place), maker.partners(place)?));
    }
    prepare(work, &[maker])?;

    for some in columns.chunks(COLUMNS) {
        work.check()?;
        let mut maker = Maker::new(work, plan, part);
        maker.steps = plan.table.steps.len();
        let mut states = Vec::with_capacity(some.len());
        for (place, column) in some.iter().enumerate() {
            states.push(format!("{} AS s{place}", maker.cell(*column)?.state));
        }
        let cells = format!(
            "SELECT o.{POSITION} AS place, {} FROM {} WHERE {}",
            states.join(", "),
            beside(&maker, fates),
            counts_here(rows)
        );
        let misfits = [State::Misfit, State::MisfitEmptied].map(|state| state.number().to_string());
        let counts = (0..some.len()).map(|place| {
            format!(
                "count(*) FILTER (WHERE s{place} IN ({}))",
                misfits.join(", ")
            )
        });
        let counts = counts.collect::<Vec<_>>().join(", ");
        files.count(work, &cells, &counts, "GROUP BY file", |file, row| {
            for (place, column) in some.iter().enumerate() {
                let count: u64 = row.get(place + 1)?;
                if let Some(share) = shares.get_mut(file).filter(|_| count > 0) {
                    share.misfits.push((*column, count));
                }
            }
            Ok(())
        })?;
    }
    for (step, gone, table) in partners {
        let rows = format!(
            "SELECT o.{POSITION} AS place FROM {} AS m POSITIONAL JOIN {fate} AS o
             WHERE m.{PARTNER} IS NULL AND (o.{GONE} = 0 OR o.{GONE} > {gone})",
            quote::name(&table)
        );
        files.count(work, &rows, "count(*)", "GROUP BY file", |file, row| {
            if let Some(share) = shares.get_mut(file) {
                share.alone.push((step, row.get(1)?));
            }
            Ok(())
        })?;
    }
    for (place, step) in plan.table.steps.iter().enumerate() {
        let moved = Moved::of(&step.action).filter(|moved| !step.off && !moved.sets_aside());
        let Some(moved) = moved else {
            continue;
        };
        let alive = before(work, plan, place)?;
        let tables = splits::fates(work, plan, place, moved, &alive)?;
        let table = tables.get(index).ok_or(EngineError::Query)?;
        let [other, _] = splits::conditions("m");
        let rows = format!(
            "SELECT m.{POSITION} AS place FROM {} AS m WHERE {other}",
            quote::name(table)
        );
        files.count(work, &rows, "count(*)", "GROUP BY file", |file, row| {
            if let Some(share) = shares.get_mut(file) {
                share.alone.push((step.id, row.get(1)?));
            }
            Ok(())
        })?;
    }
    Ok(shares)
}

impl Share {
    /// Counts rows with the same end. Rows without a reason stay.
    fn add(&mut self, reason: Option<Reason>, count: u64) {
        let is_read = matches!(reason, Some(Reason::Read(_)));
        let is_same = matches!(reason, Some(Reason::Duplicate(_)));
        if !is_read {
            self.rows += count;
        }
        if reason.is_none() || is_same {
            self.arrived += count;
        }
        if !is_read && !is_same && !matches!(reason, Some(Reason::Filter(_))) {
            self.seen += count;
        }
        if let Some(reason) = reason {
            self.taken.push((reason, count));
        }
    }
}

/// The first row of each file in a table that has them below each other.
pub(crate) struct Files {
    starts: Vec<String>,
}

impl Files {
    pub(crate) fn new(rows: &[u64]) -> Self {
        let mut before = 0;
        let mut starts = Vec::with_capacity(rows.len());
        for (file, count) in rows.iter().enumerate() {
            // A file without rows has no place, and would take the ones of the next file.
            if *count > 0 {
                starts.push(format!("({file}, {before})"));
            }
            before += count;
        }
        Self { starts }
    }

    /// Asks something about the rows of each file. `rows` gives them with their `place`, and the file is the first
    /// column of the answer.
    pub(crate) fn count(
        &self,
        work: &Work,
        rows: &str,
        what: &str,
        groups: &str,
        mut see: impl FnMut(usize, &duckdb::Row<'_>) -> duckdb::Result<()>,
    ) -> Result<(), EngineError> {
        if self.starts.is_empty() {
            return Ok(());
        }
        let sql = format!(
            "SELECT file, {what} FROM ({rows}) AS r
             ASOF JOIN (VALUES {}) AS f(file, start) ON r.place >= f.start {groups} ORDER BY ALL",
            self.starts.join(", ")
        );
        let mut read = work.connection().prepare(&sql)?;
        let mut found = read.query([])?;
        while let Some(row) = found.next()? {
            let file: u64 = row.get(0)?;
            see(usize::try_from(file).map_err(|_| EngineError::Query)?, row)?;
        }
        Ok(())
    }
}
