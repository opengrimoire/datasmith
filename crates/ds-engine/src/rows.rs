//! What happens to each row of a table: it stays, or one step or decision takes it.

use crate::borders::MADE;
use crate::duplicates::{Compare, conditions, duplicates};
use crate::facts::filled;
use crate::filter::{Sql, condition, sql_type};
use crate::kept::KEPT;
use crate::pages::{POSITION, column, count};
use crate::prints::PRINTS;
use crate::source::{HIDDEN, KIND};
use crate::splits::{self, Moved};
use crate::table::{Maker, Plan, prepare};
use crate::work::{Work, unfinished};
use crate::{EngineError, cache, quote};
use ds_recipe::cells::State;
use ds_recipe::check::{ColumnType, made_by};
use ds_recipe::ids::{ColumnId, RelationId, StepId};
use ds_recipe::recipe::{Action, Condition, Misfits, NoValue, RowChoice, RowChoices, Rule};
use ds_recipe::rows::RowKind;
use duckdb::{params, params_from_iter};
use std::ops::Range;

/// The column that says what took a row: 0 when it stays, or the place of the reason from 1.
pub(crate) const GONE: &str = "gone";
/// The place of the source table in the plan.
pub(crate) const PART: &str = "part";
/// The position of the row in its source table, or in all of them for a final table.
pub const ORIGIN: &str = "origin";
/// The places of the columns whose cell is empty although the file does not say that there is no value: it does not
/// have the column, or its value did not fit. The list can have empty places, and rows without such cells have no list.
pub const UNSAID: &str = "unsaid";
/// Final tables have names that start with it.
pub(crate) const FINISHED: &str = "t";

/// Why a table cannot be prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    /// The engine failed, or somebody stopped the work.
    #[error(transparent)]
    Engine(#[from] EngineError),
    /// The values of a step are not in the private part.
    #[error("a step needs its values")]
    NeedsValues(StepId),
    /// A limit or a list of a step has a value that is not of the type of the column.
    #[error("a value of a step does not fit the type of its column")]
    Value(StepId),
    /// A cell needs the values above it, and nobody calculated them yet.
    #[error("the values of a step were not calculated yet")]
    Waits,
    /// A step looks in another table that has these rows with the same key as another one, so nobody knows which is right.
    #[error("the other table of a step has {1} rows with a repeated key")]
    NotUnique(StepId, u64),
    /// A step has this number of rows with a value for the same new cell as another one, and no rule for them.
    #[error("{1} rows have a value for the same cell")]
    Several(StepId, u64),
    /// A step would make more than the program can keep.
    #[error("the result of a step is too large")]
    TooLarge(StepId),
}

/// Who took a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A decision about how to read the file: removed, or set aside.
    Read(RowChoice),
    /// A filter removed it.
    Filter(StepId),
    /// It says the same as another row that stays.
    Duplicate(StepId),
    /// It says the same as other rows, and nobody can know which one is right.
    Tie(StepId),
    /// A value does not fit the type that this step gives. With [`Misfits::Stop`] the run must stop.
    Misfit(StepId, Misfits),
    /// The rule of this step does not hold. With [`Misfits::Stop`] the run must stop.
    Rule(StepId, Misfits),
    /// All its cells that would become rows are empty, and the step leaves these out.
    NoValue(StepId),
    /// The step makes no column for what it says.
    NoColumn(StepId),
    /// It says something else about its key than the table that the step makes.
    Conflict(StepId),
    /// It has values that the step moves to another table, but no key to find them there.
    NoKey(StepId),
    /// A column that needs a value has none.
    Required(ColumnId),
    /// It refers to a row of another table that is not there.
    NoPartner(RelationId),
}

impl Reason {
    /// The step that took the row.
    #[must_use]
    pub const fn step(self) -> Option<StepId> {
        match self {
            Self::Filter(step)
            | Self::Duplicate(step)
            | Self::Tie(step)
            | Self::NoValue(step)
            | Self::NoColumn(step)
            | Self::Conflict(step)
            | Self::NoKey(step)
            | Self::Misfit(step, _)
            | Self::Rule(step, _) => Some(step),
            Self::Read(_) | Self::Required(_) | Self::NoPartner(_) => None,
        }
    }

    /// True when the row waits for a person, and false when it is removed.
    #[must_use]
    pub const fn waits(self) -> bool {
        !matches!(
            self,
            Self::Filter(_)
                | Self::Duplicate(_)
                | Self::NoValue(_)
                | Self::Read(RowChoice::Remove | RowChoice::Keep)
        )
    }
}

/// The rows of a table after all decisions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rows {
    /// For each source table, the working table with the fate of its rows, and its number of rows.
    pub parts: Vec<(String, u64)>,
    /// What took rows, in order, with the number of rows.
    pub reasons: Vec<(Reason, u64)>,
    /// Rows that stay.
    pub kept: u64,
}

impl Rows {
    /// All rows of the source tables.
    #[must_use]
    pub fn all(&self) -> u64 {
        self.parts.iter().map(|(_, rows)| rows).sum()
    }
}

/// Finds out what happens to each row in the first steps, and counts it. All steps also need the required columns.
///
/// Without steps, only the decisions about reading count. This is fast, so a person sees the rows of a new file before
/// their values were converted.
///
/// # Errors
///
/// When a step has no values, the work was stopped, the engine fails, or the count does not balance.
pub fn rows(work: &Work, plan: &Plan<'_>, steps: usize) -> Result<Rows, Problem> {
    // A step that compares rows needs to know which ones are still there, so each one is a pass of its own.
    let mut compared = Vec::new();
    for (place, step) in plan.table.steps.iter().enumerate().take(steps) {
        if step.off {
            continue;
        }
        if let Some(compare) = Compare::of(&step.action) {
            let alive = pass(work, plan, place, &compared)?;
            compared.push(duplicates(work, plan, place, compare, &alive)?);
        } else if let Some(moved) = Moved::of(&step.action) {
            let alive = pass(work, plan, place, &compared)?;
            compared.push(splits::fates(work, plan, place, moved, &alive)?);
        }
    }
    pass(work, plan, steps, &compared)
}

/// Finds out what happens to each row. `compared` has the tables of each step that compares rows, in order.
fn pass(
    work: &Work,
    plan: &Plan<'_>,
    steps: usize,
    compared: &[Vec<String>],
) -> Result<Rows, Problem> {
    let mut queries = Vec::with_capacity(plan.parts.len());
    let mut makers = Vec::with_capacity(plan.parts.len());
    for (place, part) in plan.parts.iter().enumerate() {
        let mut maker = Maker::new(work, plan, part);
        let own = compared.iter().filter_map(|tables| tables.get(place));
        queries.push(fates(plan, steps, &mut maker, own)?);
        makers.push(maker);
    }
    prepare(work, &makers)?;
    let mut parts = Vec::with_capacity(plan.parts.len());
    let mut reasons: Vec<(Reason, u64)> = Vec::new();
    let mut kept = 0;
    for (part, (sql, found)) in plan.parts.iter().zip(queries) {
        let all = count(work.connection(), &part.source)?;
        let table = write(work, "o", &sql, all)?;
        if reasons.is_empty() {
            reasons = found.into_iter().map(|reason| (reason, 0)).collect();
        }
        let mut total = 0;
        for (gone, rows) in counts(work, &table)? {
            total += rows;
            match gone.checked_sub(1) {
                None => kept += rows,
                Some(place) => {
                    let reason = reasons.get_mut(place).ok_or(EngineError::Query)?;
                    reason.1 += rows;
                }
            }
        }
        if total != all {
            return Err(EngineError::Query.into());
        }
        parts.push((table, all));
    }
    Ok(Rows {
        parts,
        reasons,
        kept,
    })
}

pub(crate) fn counts(work: &Work, table: &str) -> Result<Vec<(usize, u64)>, EngineError> {
    let sql = format!(
        "SELECT CAST({GONE} AS UBIGINT), CAST(count(*) AS UBIGINT) FROM {} GROUP BY 1 ORDER BY 1",
        quote::name(table)
    );
    let mut read = work.connection().prepare(&sql)?;
    let rows = read.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The query with the first reason that takes each row of a part. The list of reasons is the same for every part.
fn fates<'t>(
    plan: &Plan<'_>,
    steps: usize,
    maker: &mut Maker<'_, '_>,
    mut compared: impl Iterator<Item = &'t String>,
) -> Result<(Sql, Vec<Reason>), Problem> {
    let mut reasons = Vec::new();
    let mut cases = Sql::default();
    let mut add = |reason: Reason, when: &Sql| {
        reasons.push(reason);
        cases.push(" WHEN ");
        cases.add(when);
        cases.push(&format!(" THEN {}", reasons.len()));
    };
    for choice in [RowChoice::Remove, RowChoice::SetAside] {
        add(
            Reason::Read(choice),
            &read(maker.area().rows, choice).into(),
        );
    }
    for (place, step) in plan.table.steps.iter().enumerate().take(steps) {
        if step.off {
            continue;
        }
        match &step.action {
            Action::Copy { .. } | Action::Join { .. } | Action::Cut { .. } => {
                if let Some(when) = too_long(plan, steps, maker, &step.action)? {
                    add(Reason::Misfit(step.id, Misfits::SetAside), &when.into());
                }
            }
            // Its state counts right after the step, also when a later one takes the column away.
            Action::Formula { to, .. } => {
                maker.steps = place + 1;
                let state = maker.cell(to.id)?.state;
                let when = format!("({state} = {})", State::Misfit.number());
                add(Reason::Misfit(step.id, Misfits::SetAside), &when.into());
            }
            Action::Fill { columns } => {
                maker.steps = place + 1;
                for column in columns {
                    maker.fill(*column)?;
                }
            }
            Action::Lookup { take, .. } => {
                maker.steps = place + 1;
                for taken in take {
                    maker.fill(taken.to.id)?;
                }
            }
            Action::SetType {
                column, misfits, ..
            } if *misfits != Misfits::Empty => {
                maker.steps = place + 1;
                let state = maker.cell(*column)?.state;
                let when = format!("({state} = {})", State::Misfit.number());
                add(Reason::Misfit(step.id, *misfits), &when.into());
            }
            Action::Filter {
                keep,
                condition: when,
            } => {
                maker.steps = place;
                let mut sql = Sql::from(if *keep { "(NOT " } else { "(" }.to_owned());
                sql.add(&condition(when, step.id, maker)?);
                sql.push(")");
                add(Reason::Filter(step.id), &sql);
            }
            Action::Duplicates { .. } => {
                let table = compared.next().ok_or(EngineError::Query)?;
                let [removed, tied] = conditions(&maker.beside(table));
                add(Reason::Duplicate(step.id), &removed.into());
                add(Reason::Tie(step.id), &tied.into());
            }
            Action::Rule {
                rule: Rule::Unique { .. },
                otherwise,
            } => {
                let table = compared.next().ok_or(EngineError::Query)?;
                let [_, tied] = conditions(&maker.beside(table));
                add(Reason::Rule(step.id, *otherwise), &tied.into());
            }
            Action::Rule {
                rule: Rule::NotEmpty { column },
                otherwise,
            } => {
                maker.steps = place;
                let state = maker.cell(*column)?.state;
                let when = format!("({state} <> {})", State::Value.number());
                add(Reason::Rule(step.id, *otherwise), &when.into());
            }
            Action::Rule { rule, otherwise } if *otherwise != Misfits::Empty => {
                if let Some(column) = rule.value_column() {
                    maker.steps = place + 1;
                    let state = maker.cell(column)?.state;
                    let when = format!("({state} = {})", State::Misfit.number());
                    add(Reason::Rule(step.id, *otherwise), &when.into());
                }
            }
            Action::Unpivot {
                columns,
                missing: NoValue::LeaveOut,
                ..
            } => {
                maker.steps = place;
                let mut empty = Vec::with_capacity(columns.len());
                for column in columns {
                    let state = maker.cell(*column)?.state;
                    empty.push(format!("{state} <> {}", State::Value.number()));
                }
                let when = format!("({})", empty.join(" AND "));
                add(Reason::NoValue(step.id), &when.into());
            }
            Action::Pivot { label, labels, .. } => {
                maker.steps = place;
                let unknown = Condition::NotOneOf {
                    column: *label,
                    values: *labels,
                };
                add(
                    Reason::NoColumn(step.id),
                    &condition(&unknown, step.id, maker)?,
                );
            }
            Action::Split { conflicts, .. } => {
                let table = compared.next().ok_or(EngineError::Query)?;
                let [other, no_key] = splits::conditions(&maker.beside(table));
                if splits::sets_aside(*conflicts) {
                    add(Reason::Conflict(step.id), &other.into());
                }
                add(Reason::NoKey(step.id), &no_key.into());
            }
            Action::Group { .. }
            | Action::Unpivot { .. }
            | Action::SetType { .. }
            | Action::Rename { .. }
            | Action::Remove { .. }
            | Action::Clean { .. }
            | Action::Missing { .. }
            | Action::Replace { .. }
            | Action::Rule { .. } => {}
        }
    }
    maker.steps = plan.table.steps.len();
    let required = if steps < maker.steps {
        &[][..]
    } else {
        &plan.table.required
    };
    for column in required {
        // The number that the app gives always has a value.
        if plan
            .columns(maker.steps)
            .iter()
            .any(|known| known.id == *column)
        {
            let state = maker.cell(*column)?.state;
            let when = format!("({state} <> {})", State::Value.number());
            add(Reason::Required(*column), &when.into());
        }
    }
    let mut sql = Sql::from(format!("SELECT s.{POSITION}, CAST(CASE"));
    sql.add(&cases);
    sql.push(&format!(
        " ELSE 0 END AS UINTEGER) AS {GONE} FROM {}",
        maker.from()
    ));
    Ok((sql, reasons))
}

/// A condition for the rows where a step puts more text in a new column than a cell can have.
///
/// When the column gets a type later, the decision of that step counts. Without one, nothing else would notice it.
fn too_long(
    plan: &Plan<'_>,
    steps: usize,
    maker: &mut Maker<'_, '_>,
    action: &Action,
) -> Result<Option<String>, Problem> {
    maker.steps = steps;
    let mut when = Vec::new();
    for new in made_by(action) {
        let columns = plan.columns(steps);
        let known = columns.iter().find(|known| known.id == new.id);
        if known.is_some_and(|known| known.kind == ColumnType::Raw)
            && plan.program(new.id, steps)?.can_fail()
        {
            let state = maker.cell(new.id)?.state;
            when.push(format!("{state} = {}", State::Misfit.number()));
        }
    }
    Ok((!when.is_empty()).then(|| format!("({})", when.join(" OR "))))
}

/// A condition for the rows of a source table, named `s`, that a decision about reading takes.
pub(crate) fn read(choices: RowChoices, choice: RowChoice) -> String {
    let mut when = Vec::new();
    for kind in RowKind::STORED {
        for hidden in [false, true] {
            if let Some(number) = kind.number()
                && choices.choice(kind, hidden) == choice
            {
                when.push(format!("(s.{KIND} = {number} AND s.{HIDDEN} = {hidden})"));
            }
        }
    }
    if when.is_empty() {
        "false".to_owned()
    } else {
        format!("({})", when.join(" OR "))
    }
}

/// Writes the result of a query as a table whose name says its content.
pub(crate) fn write(
    work: &Work,
    prefix: &str,
    sql: &Sql,
    rows: u64,
) -> Result<String, EngineError> {
    create(work, prefix, sql, Some(rows))
}

/// Writes the result of a query as a table. Without a number of rows, nobody can know it before the query ran.
pub(crate) fn create(
    work: &Work,
    prefix: &str,
    sql: &Sql,
    rows: Option<u64>,
) -> Result<String, EngineError> {
    let name = cache::name(prefix, &sql.parts());
    if work.has(&name)? {
        return Ok(name);
    }
    work.check()?;
    let new = quote::name(&unfinished(&name));
    work.remove(&unfinished(&name))?;
    work.connection().execute(
        &format!("CREATE TABLE {new} AS {}", sql.text),
        params_from_iter(&sql.values),
    )?;
    let rows = match rows {
        Some(rows) => rows,
        None => count(work.connection(), &unfinished(&name))?,
    };
    work.keep(&name, rows)?;
    Ok(name)
}

/// Writes the order of the rows that are there after some steps, for pages. Without steps, only the decisions about
/// reading count.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn order(work: &Work, plan: &Plan<'_>, rows: &Rows, steps: usize) -> Result<Order, Problem> {
    let gone = gone_after(plan, rows, steps);
    let taken: u64 = rows.reasons.iter().take(gone).map(|(_, rows)| rows).sum();
    listed(
        work,
        rows,
        &format!("{GONE} = 0 OR {GONE} > {gone}"),
        rows.all() - taken,
    )
}

/// Writes the order of the rows that nothing took: neither a step, nor a required column, nor a relation.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn staying(work: &Work, rows: &Rows) -> Result<Order, Problem> {
    listed(work, rows, &format!("{GONE} = 0"), rows.kept)
}

/// Writes the order of the rows that have the same values in some columns as another row. Equal rows stand together.
/// Rows without one of the values are not in it.
///
/// `finished` is the table that [`finish`] wrote from the same rows, and the columns are places in it.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn alike(
    work: &Work,
    rows: &Rows,
    finished: &str,
    columns: &[usize],
) -> Result<Order, Problem> {
    if columns.is_empty() {
        return Err(EngineError::Query.into());
    }
    let all = staying(work, rows)?;
    let (names, same): (Vec<_>, Vec<_>) = columns
        .iter()
        .map(|place| {
            let name = column(*place);
            (name.clone(), format!("t.{name} = g.{name}"))
        })
        .unzip();
    let names = names.join(", ");
    let groups = format!(
        "SELECT {names}, min({POSITION}) AS first, count(*) AS alike FROM {} WHERE {}
         GROUP BY {names} HAVING count(*) > 1",
        quote::name(finished),
        filled(columns),
    );
    let expected: u64 = work
        .connection()
        .query_row(
            &format!("SELECT CAST(coalesce(sum(alike), 0) AS UBIGINT) FROM ({groups})"),
            [],
            |row| row.get(0),
        )
        .map_err(EngineError::from)?;
    let sql = format!(
        "SELECT CAST(row_number() OVER (ORDER BY g.first, t.{POSITION}) - 1 AS UBIGINT) AS {POSITION},
                i.{PART}, i.{ORIGIN}
         FROM ({groups}) AS g JOIN {} AS t ON {} JOIN {} AS i ON i.{POSITION} = t.{POSITION}
         ORDER BY 1",
        quote::name(finished),
        same.join(" AND "),
        quote::name(&all.table),
    );
    let table = write(work, "i", &sql.into(), expected)?;
    Ok(Order {
        table,
        rows: expected,
    })
}

/// The largest number of a reason that already took rows after some steps.
pub(crate) fn gone_after(plan: &Plan<'_>, rows: &Rows, steps: usize) -> usize {
    let last = rows.reasons.iter().rposition(|(reason, _)| match reason {
        Reason::Read(_) => true,
        Reason::Filter(step)
        | Reason::Duplicate(step)
        | Reason::Tie(step)
        | Reason::NoValue(step)
        | Reason::NoColumn(step)
        | Reason::Conflict(step)
        | Reason::NoKey(step)
        | Reason::Rule(step, _)
        | Reason::Misfit(step, _) => plan.steps_until(*step).is_some_and(|place| place <= steps),
        Reason::Required(_) | Reason::NoPartner(_) => false,
    });
    last.map_or(0, |place| place + 1)
}

/// Writes the order of the rows that one reason took, so a person can look at them.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn taken(work: &Work, rows: &Rows, reason: Reason) -> Result<Order, Problem> {
    let known = |(known, _): &(Reason, u64)| *known == reason;
    let place = rows
        .reasons
        .iter()
        .position(known)
        .ok_or(EngineError::Query)?;
    let expected = rows.reasons.get(place).map_or(0, |(_, rows)| *rows);
    listed(work, rows, &format!("{GONE} = {}", place + 1), expected)
}

/// What takes each row of a range of an order, at any step. A row that stays has nothing.
///
/// # Errors
///
/// When the engine fails.
pub fn reasons(
    work: &Work,
    rows: &Rows,
    order: &Order,
    range: Range<u64>,
) -> Result<Vec<Option<Reason>>, EngineError> {
    let mut found = Vec::new();
    for (place, (fates, _)) in rows.parts.iter().enumerate() {
        let sql = format!(
            "SELECT CAST(o.{GONE} AS UBIGINT) FROM {} AS i JOIN {} AS o ON o.{POSITION} = i.{ORIGIN}
             WHERE i.{POSITION} >= ? AND i.{POSITION} < ? AND i.{PART} = ? ORDER BY i.{POSITION}",
            quote::name(&order.table),
            quote::name(fates),
        );
        let mut read = work.connection().prepare(&sql)?;
        let gone = read.query_map(params![range.start, range.end, place as u64], |row| {
            row.get::<_, usize>(0)
        })?;
        for gone in gone {
            found.push(match gone?.checked_sub(1) {
                None => None,
                Some(place) => Some(rows.reasons.get(place).ok_or(EngineError::Query)?.0),
            });
        }
    }
    Ok(found)
}

/// Writes the order of the rows that a step took for any reason.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn taken_by(work: &Work, rows: &Rows, step: StepId) -> Result<Order, Problem> {
    let own = rows.reasons.iter().enumerate();
    let own = own.filter(|(_, (reason, _))| reason.step() == Some(step));
    let (mut when, mut expected) = (vec!["false".to_owned()], 0);
    for (place, (_, rows)) in own {
        when.push(format!("{GONE} = {}", place + 1));
        expected += rows;
    }
    listed(work, rows, &when.join(" OR "), expected)
}

fn listed(work: &Work, rows: &Rows, when: &str, expected: u64) -> Result<Order, Problem> {
    let parts: Vec<String> = rows
        .parts
        .iter()
        .enumerate()
        .map(|(part, (table, _))| {
            format!(
                "SELECT CAST({part} AS UINTEGER) AS {PART}, {POSITION} AS {ORIGIN} FROM {} WHERE {when}",
                quote::name(table)
            )
        })
        .collect();
    list(work, &parts.join(" UNION ALL ").into(), expected)
}

/// Numbers rows by the order of the files. The query gives the source table and the position of each one.
pub(crate) fn list(work: &Work, found: &Sql, expected: u64) -> Result<Order, Problem> {
    let mut sql = Sql::from(format!(
        "SELECT CAST(row_number() OVER (ORDER BY {PART}, {ORIGIN}) - 1 AS UBIGINT) AS {POSITION}, {PART}, {ORIGIN} FROM ("
    ));
    sql.add(found);
    sql.push(&format!(") ORDER BY {POSITION}"));
    let table = write(work, "i", &sql, expected)?;
    Ok(Order {
        table,
        rows: expected,
    })
}

/// Rows in the order that a person sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub(crate) table: String,
    /// The number of rows.
    pub rows: u64,
}

/// Writes the final rows with their types, in the order of the files. Column `c0` is the first one of the result.
///
/// # Errors
///
/// When the engine fails, the work was stopped, or a value is not what its state says.
pub fn finish(work: &Work, plan: &Plan<'_>, rows: &Rows) -> Result<String, Problem> {
    let (sql, makers) = final_rows(work, plan, rows)?;
    prepare(work, &makers)?;
    let table = write(work, FINISHED, &sql, rows.kept)?;
    let wrong = format!(
        "SELECT count(*) FROM (SELECT {ORIGIN} > lag({ORIGIN}) OVER (ORDER BY {POSITION}) AS later FROM {}) WHERE NOT later",
        quote::name(&table)
    );
    let wrong: u64 = work
        .connection()
        .query_row(&wrong, [], |row| row.get(0))
        .map_err(EngineError::from)?;
    if wrong > 0 {
        work.remove(&table)?;
        return Err(EngineError::Query.into());
    }
    Ok(table)
}

/// The name that [`finish`] gives, without any work on the rows. The same name always has the same content.
///
/// # Errors
///
/// When the plan does not have its columns.
pub fn finished_name(work: &Work, plan: &Plan<'_>, rows: &Rows) -> Result<String, Problem> {
    let (sql, _) = final_rows(work, plan, rows)?;
    Ok(cache::name(FINISHED, &sql.parts()))
}

/// The query for the final rows, and what makes its cells.
fn final_rows<'a, 'p>(
    work: &'a Work,
    plan: &'a Plan<'p>,
    rows: &Rows,
) -> Result<(Sql, Vec<Maker<'a, 'p>>), Problem> {
    let steps = plan.table.steps.len();
    let mut all = Sql::default();
    let mut before = 0;
    let mut makers = Vec::with_capacity(plan.parts.len());
    for (place, (part, (fates, count))) in plan.parts.iter().zip(&rows.parts).enumerate() {
        let mut maker = Maker::new(work, plan, part);
        maker.steps = steps;
        if place > 0 {
            all.push(" UNION ALL ");
        }
        let mut cells = Sql::default();
        let mut unsaid = Vec::new();
        for (index, known) in plan.columns(steps).iter().enumerate() {
            unsaid.extend(maker.unsaid(known.id)?.map(|when| (index, when)));
            let cell = maker.cell(known.id)?;
            cells.push(", CAST(");
            cells.add(&cell.value);
            // A text that its type cannot hold is a mistake of the program here, so the error of the cast is right.
            cells.push(&format!(
                " AS {}) AS {}",
                sql_type(known.kind),
                column(index)
            ));
        }
        all.push(&format!("SELECT s.{POSITION} + {before} AS {ORIGIN}"));
        all.add(&cells);
        all.push(", ");
        all.add(&places(&unsaid));
        all.push(&format!(
            " AS {UNSAID} FROM {} POSITIONAL JOIN {} AS o WHERE o.{GONE} = 0",
            maker.from(),
            quote::name(fates)
        ));
        before += count;
        makers.push(maker);
    }
    let mut sql = Sql::from(format!(
        "SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS {POSITION}, * FROM ("
    ));
    sql.add(&all);
    sql.push(")");
    Ok((sql, makers))
}

/// The list of the places whose condition is true. Most rows have none, so they get no list.
fn places(when: &[(usize, Sql)]) -> Sql {
    if when.is_empty() {
        return Sql::from("CAST(NULL AS UINTEGER[])".to_owned());
    }
    let mut sql = Sql::from("CASE WHEN ".to_owned());
    for (place, (_, when)) in when.iter().enumerate() {
        sql.push(if place > 0 { " OR " } else { "" });
        sql.add(when);
    }
    sql.push(" THEN CAST([");
    for (place, (index, when)) in when.iter().enumerate() {
        sql.push(if place > 0 {
            ", CASE WHEN "
        } else {
            "CASE WHEN "
        });
        sql.add(when);
        sql.push(&format!(" THEN {index} END"));
    }
    sql.push("] AS UINTEGER[]) END");
    sql
}

/// Removes the finished tables, the ones that a step made, the keys of databases, and the prints of a run, that are not
/// in the list. Each one is a complete copy, and it can be made again.
///
/// # Errors
///
/// When the engine fails.
pub fn keep_finished(work: &Work, tables: &[String]) -> Result<(), EngineError> {
    let prefixes = [FINISHED, MADE, KEPT, PRINTS].map(|prefix| format!("{prefix}_"));
    for table in work.tables()? {
        let is_copy = prefixes.iter().any(|prefix| table.starts_with(prefix));
        if is_copy && !tables.contains(&table) {
            work.remove(&table)?;
        }
    }
    Ok(())
}
