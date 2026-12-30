//! Columns that move to a table of their own, with one row for each value of their key.
//!
//! The rows of the first table stay the same rows, and the new table starts with one row for each key. A key can have
//! other values in another row. Then only one combination of them is right, so a new row never has values of two rows
//! that say something different.

use crate::borders::{Border, MADE, fixed, kept};
use crate::cache;
use crate::duplicates::FATE;
use crate::error::EngineError;
use crate::filter::Sql;
use crate::pages::{POSITION, column};
use crate::quote;
use crate::rows::{ORIGIN, PART, Problem, Rows, create, rows, write};
use crate::source::stored;
use crate::table::{Plan, stored_text};
use crate::work::Work;
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::recipe::{Action, Conflicts};

/// The column of the lineage with the row of the new table.
const ROW: &str = "made";
/// The rows of a step that need a look have tables with names that start with it.
const TAKEN: &str = "d";
/// The row says something else than the new table.
const CONFLICT: u8 = 1;
/// The row has values that would move, but no key to find them again.
const NO_KEY: u8 = 2;
/// The new table has a value where the row has none.
const FILLED: u8 = 3;

/// Rows that do not repeat the values of their key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exceptions {
    /// Rows that say something else than the new table.
    pub conflicts: u64,
    /// Rows with values that would move, but without a complete key. They always wait.
    pub without_key: u64,
    /// Rows without a value that the new table has, because another row of the key says it.
    pub filled: u64,
}

impl Exceptions {
    /// True when every row says the same as the new table.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.conflicts == 0 && self.without_key == 0 && self.filled == 0
    }
}

/// The columns that a step moves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moved<'a> {
    key: &'a [ColumnId],
    columns: &'a [ColumnId],
    conflicts: Option<Conflicts>,
}

impl<'a> Moved<'a> {
    /// What an action moves to another table. `None` for the other actions.
    pub(crate) fn of(action: &'a Action) -> Option<Self> {
        match action {
            Action::Split {
                key,
                columns,
                conflicts,
                ..
            } => Some(Self {
                key,
                columns,
                conflicts: *conflicts,
            }),
            _ => None,
        }
    }

    /// True when the rows that say something else wait for a person.
    pub(crate) const fn sets_aside(&self) -> bool {
        sets_aside(self.conflicts)
    }
}

/// True when the rows that say something else wait for a person. They also do so without a decision, because nothing
/// goes away without a word.
pub(crate) const fn sets_aside(conflicts: Option<Conflicts>) -> bool {
    matches!(conflicts, None | Some(Conflicts::SetAside))
}

/// Conditions for the rows that say something else and for the ones without a key. `beside` is the name of the table of
/// the step in the query.
pub(crate) fn conditions(beside: &str) -> [String; 2] {
    [CONFLICT, NO_KEY].map(|number| format!("({beside}.{FATE} = {number})"))
}

/// The new table of a step, and the rows that do not say the same as it.
///
/// # Errors
///
/// When the plan has no such step, a step before it cannot run, the work was stopped or the engine fails.
pub fn split(work: &Work, plan: &Plan<'_>, step: StepId) -> Result<(Border, Exceptions), Problem> {
    let place = plan.steps_until(step).ok_or(EngineError::Query)? - 1;
    let action = plan.table.steps.get(place).map(|step| &step.action);
    let moved = action.and_then(Moved::of).ok_or(EngineError::Query)?;
    let alive = rows(work, plan, place)?;
    let halves = halves(work, plan, place, moved, &alive)?;
    let sql = format!(
        "SELECT CAST(count(*) FILTER (WHERE {FATE} = {CONFLICT}) AS UBIGINT), \
         CAST(count(*) FILTER (WHERE {FATE} = {NO_KEY}) AS UBIGINT), \
         CAST(count(*) FILTER (WHERE {FATE} = {FILLED}) AS UBIGINT) FROM {}",
        quote::name(&halves.taken)
    );
    let read = |row: &duckdb::Row<'_>| {
        Ok(Exceptions {
            conflicts: row.get(0)?,
            without_key: row.get(1)?,
            filled: row.get(2)?,
        })
    };
    let exceptions = work.connection().query_row(&sql, [], read);
    Ok((halves.border, exceptions.map_err(EngineError::from)?))
}

/// Writes one table for each source table with what the step finds in each of its rows. `alive` says which rows are
/// still there before the step, and only these count.
pub(crate) fn fates(
    work: &Work,
    plan: &Plan<'_>,
    place: usize,
    moved: Moved<'_>,
    alive: &Rows,
) -> Result<Vec<String>, Problem> {
    let taken = halves(work, plan, place, moved, alive)?.taken;
    let mut tables = Vec::with_capacity(alive.parts.len());
    for (index, (part, (_, count))) in plan.parts.iter().zip(&alive.parts).enumerate() {
        let sql = format!(
            "SELECT s.{POSITION}, CAST(coalesce(l.{FATE}, 0) AS UTINYINT) AS {FATE} FROM {} AS s \
             LEFT JOIN {} AS l ON l.{PART} = {index} AND l.{ORIGIN} = s.{POSITION} ORDER BY s.{POSITION}",
            quote::name(&part.source),
            quote::name(&taken),
        );
        tables.push(write(work, TAKEN, &sql.into(), *count)?);
    }
    Ok(tables)
}

struct Halves {
    border: Border,
    /// The rows that do not say the same as the new table, with their fate.
    taken: String,
}

fn halves(
    work: &Work,
    plan: &Plan<'_>,
    place: usize,
    moved: Moved<'_>,
    alive: &Rows,
) -> Result<Halves, Problem> {
    let all: Vec<ColumnId> = moved.key.iter().chain(moved.columns).copied().collect();
    let mut known = plan.columns(place).into_owned();
    known.retain(|column| all.contains(&column.id));
    let queries = Queries {
        keys: moved.key.len(),
        columns: all.len(),
        with_stored: plan.needs_stored(&known),
    };
    let width = all.len() * if queries.with_stored { 2 } else { 1 };
    let rows = kept(work, plan, alive, (place, width), |maker, index, sql| {
        let is_text = index < all.len();
        let id = all.get(index % all.len()).ok_or(EngineError::Query)?;
        let cell = maker.cell(*id)?;
        if is_text {
            sql.add(&cell.value);
        } else {
            sql.push(&cell.stored);
        }
        Ok(())
    })?;
    let write_cells = queries.cells(&rows);
    let cells = cache::name(MADE, &write_cells.parts());
    let write_groups = queries.groups(&cells);
    let groups = cache::name(MADE, &write_groups.parts());
    let write_base = queries.base(&cells, &groups, moved.conflicts == Some(Conflicts::Last));
    let base = cache::name(MADE, &write_base.parts());
    let write_lineage = queries.lineage(&cells, &base);
    let lineage = cache::name(MADE, &write_lineage.parts());
    let write_taken = queries.taken(&cells, &base);
    let taken = cache::name(TAKEN, &write_taken.parts());
    if !(work.has(&base)? && work.has(&lineage)? && work.has(&taken)?) {
        write(work, MADE, &write_cells, alive.kept)?;
        create(work, MADE, &write_groups, None)?;
        create(work, MADE, &write_base, None)?;
        create(work, MADE, &write_lineage, None)?;
        create(work, TAKEN, &write_taken, None)?;
        work.remove(&groups)?;
        work.remove(&cells)?;
    }
    let border = Border {
        base,
        lineage,
        made: ROW,
        columns: all,
        with_stored: queries.with_stored,
    };
    Ok(Halves { border, taken })
}

/// The queries of a step. The first columns are the key, and the others are the ones that move.
#[derive(Clone, Copy)]
struct Queries {
    keys: usize,
    columns: usize,
    with_stored: bool,
}

/// The name of the column that says if the rows of a key have several values.
fn differs(index: usize) -> String {
    format!("x{index}")
}

impl Queries {
    fn moved(self) -> std::ops::Range<usize> {
        self.keys..self.columns
    }

    /// One text for each column of the key.
    fn each_key(self, write: impl Fn(&str) -> String, between: &str) -> String {
        let keys: Vec<String> = (0..self.keys).map(|index| write(&column(index))).collect();
        keys.join(between)
    }

    /// One text for each column that moves.
    fn each_moved(self, write: impl Fn(usize, &str) -> String, between: &str) -> String {
        let columns = self.moved().map(|index| write(index, &column(index)));
        columns.collect::<Vec<_>>().join(between)
    }

    /// The rows that are there, one after another.
    fn cells(self, rows: &Sql) -> Sql {
        let mut sql = Sql::from(format!(
            "SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS {POSITION}, {PART}, {ORIGIN}"
        ));
        for index in 0..self.columns {
            sql.push(&format!(", {}", column(index)));
        }
        if self.with_stored {
            for index in 0..self.columns {
                let from = column(self.columns + index);
                sql.push(&format!(", {from} AS {}", stored(index)));
            }
        }
        sql.push(" FROM (");
        sql.add(rows);
        sql.push(")");
        sql
    }

    /// One row for each complete key: a value of each column, and if there are several ones.
    fn groups(self, cells: &str) -> Sql {
        let mut sql = format!(
            "SELECT CAST(row_number() OVER (ORDER BY min({POSITION})) - 1 AS UBIGINT) AS {POSITION}, {}, {}, {}",
            self.each_key(str::to_owned, ", "),
            self.each_moved(|_, name| format!("min({name}) AS {name}"), ", "),
            self.each_moved(
                |index, name| format!(
                    "coalesce(min({name}) <> max({name}), false) AS {}",
                    differs(index)
                ),
                ", "
            ),
        );
        if self.with_stored {
            for index in 0..self.columns {
                let (name, kind) = (column(index), stored(index));
                sql.push_str(&format!(
                    ", arg_min({kind}, {POSITION}) FILTER (WHERE {name} IS NOT NULL) AS {kind}"
                ));
            }
        }
        sql.push_str(&format!(
            " FROM {} WHERE {} GROUP BY {} ORDER BY {POSITION}",
            quote::name(cells),
            self.each_key(|name| format!("{name} IS NOT NULL"), " AND "),
            self.each_key(str::to_owned, ", "),
        ));
        sql.into()
    }

    fn same(self, one: &str, other: &str) -> String {
        self.each_key(|name| format!("{one}.{name} = {other}.{name}"), " AND ")
    }

    /// The new table. The columns with several values take all of them from one row: one with the most common
    /// combination, or the last one.
    fn base(self, cells: &str, groups: &str, is_last: bool) -> Sql {
        let (cells, groups) = (quote::name(cells), quote::name(groups));
        let pick = if is_last {
            "max(final)"
        } else {
            "first(start ORDER BY rows DESC, start)"
        };
        let mut sql = Sql::from(format!(
            "WITH said AS (
                SELECT g.{POSITION} AS {ROW}, [{}] AS words, count(*) AS rows, min(c.{POSITION}) AS start, \
                max(c.{POSITION}) AS final
                FROM {cells} AS c JOIN {groups} AS g ON {} WHERE {} GROUP BY 1, 2
             ), picked AS (SELECT {ROW}, {pick} AS {POSITION} FROM said GROUP BY {ROW}) ",
            self.each_moved(
                |index, name| format!("CASE WHEN g.{} THEN c.{name} END", differs(index)),
                ", "
            ),
            self.same("c", "g"),
            self.each_moved(
                |index, name| format!("(g.{} AND c.{name} IS NOT NULL)", differs(index)),
                " OR "
            ),
        ));
        sql.add(&fixed(&format!("g.{POSITION}")));
        sql.push(&format!(
            ", {}, {}",
            self.each_key(|name| format!("g.{name} AS {name}"), ", "),
            self.each_moved(
                |index, name| {
                    format!(
                        "CASE WHEN g.{} THEN c.{name} ELSE g.{name} END AS {name}",
                        differs(index)
                    )
                },
                ", "
            )
        ));
        if self.with_stored {
            let text = stored_text();
            for index in 0..self.columns {
                let kind = stored(index);
                let from = if index < self.keys {
                    format!("g.{kind}")
                } else {
                    let (name, differs) = (column(index), differs(index));
                    format!(
                        "CASE WHEN g.{differs} THEN CASE WHEN c.{name} IS NOT NULL THEN c.{kind} END ELSE g.{kind} END"
                    )
                };
                sql.push(&format!(", coalesce({from}, {text}) AS {kind}"));
            }
        }
        sql.push(&format!(
            " FROM {groups} AS g LEFT JOIN picked AS p ON p.{ROW} = g.{POSITION} \
             LEFT JOIN {cells} AS c ON c.{POSITION} = p.{POSITION} ORDER BY g.{POSITION}"
        ));
        sql
    }

    /// The rows of each row of the new table.
    fn lineage(self, cells: &str, base: &str) -> Sql {
        let sql = format!(
            "SELECT CAST(row_number() OVER (ORDER BY c.{POSITION}) - 1 AS UBIGINT) AS {POSITION}, c.{PART}, \
             c.{ORIGIN}, b.{POSITION} AS {ROW} FROM {} AS c JOIN {} AS b ON {} ORDER BY 1",
            quote::name(cells),
            quote::name(base),
            self.same("c", "b"),
        );
        sql.into()
    }

    /// The rows that do not say the same as the new table.
    fn taken(self, cells: &str, base: &str) -> Sql {
        let sql = format!(
            "SELECT CAST(row_number() OVER (ORDER BY place) - 1 AS UBIGINT) AS {POSITION}, {PART}, {ORIGIN}, {FATE}
             FROM (
                SELECT c.{POSITION} AS place, c.{PART}, c.{ORIGIN}, CAST(CASE
                    WHEN b.{POSITION} IS NULL THEN CASE WHEN {} THEN {NO_KEY} ELSE 0 END
                    WHEN {} THEN {CONFLICT}
                    WHEN {} THEN {FILLED} ELSE 0 END AS UTINYINT) AS {FATE}
                FROM {} AS c LEFT JOIN {} AS b ON {}
             ) WHERE {FATE} > 0 ORDER BY 1",
            self.each_moved(|_, name| format!("c.{name} IS NOT NULL"), " OR "),
            self.each_moved(
                |_, name| {
                    format!("(c.{name} IS NOT NULL AND c.{name} IS DISTINCT FROM b.{name})")
                },
                " OR "
            ),
            self.each_moved(
                |_, name| format!("(c.{name} IS NULL AND b.{name} IS NOT NULL)"),
                " OR "
            ),
            quote::name(cells),
            quote::name(base),
            self.same("c", "b"),
        );
        sql.into()
    }
}
