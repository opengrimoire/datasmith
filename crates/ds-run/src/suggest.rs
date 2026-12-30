//! What a person can clean next. Each suggestion comes from evidence, and it is only a proposal for a step.

use crate::RunError;
use crate::evidence::{KeyFacts, repeated, versions};
use crate::prepare::Snapshot;
use crate::tables::{Areas, chain, finish_read, finished, plan_after};
use ds_engine::Work;
use ds_engine::facts::{copies, gaps};
use ds_engine::rows::Rows;
use ds_engine::values::common;
use ds_model::ColumnSummary;
use ds_model::suggestions::{
    Seen, groups_of_rows, has_names, has_nothing, has_spaces, names_with_spellings, periods,
};
use ds_recipe::check::{Column, ColumnType, check};
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::{Action, Recipe, Refused, Table};
use std::collections::HashMap;

/// The most values of a column that are compared with each other.
pub const MOST_COMPARED: usize = 20_000;

/// A step that a person can add. None of them has a value of the data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suggestion {
    /// Take away extra spaces and characters that nobody sees.
    Spaces {
        /// The columns, with the values that change.
        columns: Vec<(ColumnId, u64)>,
    },
    /// Remove columns without any value.
    Empty {
        /// The columns.
        columns: Vec<ColumnId>,
    },
    /// Turn months, quarters or years into rows.
    Periods {
        /// The columns, in the order of the table.
        columns: Vec<ColumnId>,
    },
    /// Give empty cells the value above them.
    Fill {
        /// The columns, with the cells that get a value.
        columns: Vec<(ColumnId, u64)>,
    },
    /// Join the spellings of the same name.
    Spellings {
        /// The column.
        column: ColumnId,
        /// Names with more than one spelling.
        names: usize,
    },
    /// Keep one of several equal rows.
    Copies {
        /// Rows that go away.
        rows: u64,
    },
    /// Keep one of several rows with the same key.
    Repeated {
        /// The key.
        columns: Vec<ColumnId>,
        /// Rows that go away.
        rows: u64,
        /// The only date of the table, which can say what row is the newest.
        date: Option<ColumnId>,
    },
}

impl Suggestion {
    /// What is left of it without the things that a person refused.
    #[must_use]
    pub fn without(&self, refused: &[Refused]) -> Option<Self> {
        let is = |what: Refused| refused.contains(&what);
        let counted = |columns: &[(ColumnId, u64)], what: fn(ColumnId) -> Refused| {
            let mut columns = columns.to_vec();
            columns.retain(|(column, _)| !is(what(*column)));
            (!columns.is_empty()).then_some(columns)
        };
        let whole = match self {
            Self::Spaces { columns } => {
                let columns = counted(columns, |column| Refused::Spaces { column })?;
                return Some(Self::Spaces { columns });
            }
            Self::Fill { columns } => {
                let columns = counted(columns, |column| Refused::Fill { column })?;
                return Some(Self::Fill { columns });
            }
            Self::Empty { columns } => {
                let mut columns = columns.clone();
                columns.retain(|column| !is(Refused::Empty { column: *column }));
                return (!columns.is_empty()).then_some(Self::Empty { columns });
            }
            // These columns only make sense together.
            Self::Periods { columns } => !columns
                .iter()
                .any(|column| is(Refused::Periods { column: *column })),
            Self::Repeated { columns, .. } => !columns
                .iter()
                .any(|column| is(Refused::Repeated { column: *column })),
            Self::Spellings { column, .. } => !is(Refused::Spellings { column: *column }),
            Self::Copies { .. } => !is(Refused::Copies {}),
        };
        whole.then(|| self.clone())
    }
}

/// What the files say about the columns of a table.
pub type Summaries<'a> = HashMap<ColumnId, &'a ColumnSummary>;

/// A table with the columns that its steps give.
struct Shown<'a> {
    table: &'a Table,
    columns: &'a [Column],
    seen: Vec<Seen<'a>>,
}

impl<'a> Shown<'a> {
    fn new(snapshot: &'a Snapshot, table: TableId, summaries: &Summaries<'a>) -> Option<Self> {
        let recipe = snapshot.checked.usable(&snapshot.recipe);
        let columns = &snapshot.checked.tables.get(&table)?.last;
        let seen = columns.iter().map(|column| Seen {
            name: &column.name,
            kind: column.kind,
            summary: summaries.get(&column.id).copied(),
        });
        Some(Self {
            table: recipe.tables.iter().find(|known| known.id == table)?,
            columns,
            seen: seen.collect(),
        })
    }

    /// The columns that a rule likes.
    fn good(&self, rule: fn(&Seen<'_>) -> bool) -> Vec<ColumnId> {
        let all = self.columns.iter().zip(&self.seen);
        let good = all.filter(|(_, seen)| rule(seen));
        good.map(|(column, _)| column.id).collect()
    }

    /// True when a person already decided this about the column, also when the step is off now.
    fn has_step(&self, does: impl Fn(&Action) -> bool) -> bool {
        self.table.steps.iter().any(|step| does(&step.action))
    }
}

/// Finds what the studies of the files already say. This is quick.
#[must_use]
pub fn quick(snapshot: &Snapshot, table: TableId, summaries: &Summaries<'_>) -> Vec<Suggestion> {
    let Some(shown) = Shown::new(snapshot, table, summaries) else {
        return Vec::new();
    };
    let spaces = spaces(&shown, summaries);
    let empty = empty(&snapshot.recipe, &shown);
    let found = [spaces, periods_of(&shown), empty];
    found.into_iter().flatten().collect()
}

fn spaces(shown: &Shown<'_>, summaries: &Summaries<'_>) -> Option<Suggestion> {
    let mut columns = shown.good(has_spaces);
    columns.retain(|column| {
        !shown.has_step(|action| {
            matches!(action, Action::Clean { columns, how } if how.spaces && columns.contains(column))
        })
    });
    let columns = columns.into_iter();
    let columns: Vec<(ColumnId, u64)> = columns
        .filter_map(|column| Some((column, summaries.get(&column)?.spaces)))
        .collect();
    (!columns.is_empty()).then_some(Suggestion::Spaces { columns })
}

/// A column that something else needs stays, because without it that other thing would be broken.
fn empty(recipe: &Recipe, shown: &Shown<'_>) -> Option<Suggestion> {
    let mut columns = shown.good(has_nothing);
    if columns.is_empty() {
        return None;
    }
    let faults = |columns: Vec<ColumnId>| {
        let mut recipe = recipe.clone();
        if !columns.is_empty() {
            recipe
                .add_step(shown.table.id, Action::Remove { columns })
                .ok()?;
        }
        Some(check(&recipe).ok()?.broken.len())
    };
    let before = faults(Vec::new())?;
    if faults(columns.clone()) != Some(before) {
        columns.retain(|column| faults(vec![*column]) == Some(before));
    }
    (!columns.is_empty()).then_some(Suggestion::Empty { columns })
}

fn periods_of(shown: &Shown<'_>) -> Option<Suggestion> {
    let columns = shown.columns.get(periods(&shown.seen)?)?;
    let columns: Vec<ColumnId> = columns.iter().map(|column| column.id).collect();
    Some(Suggestion::Periods { columns })
}

/// Finds what only the rows can say. A table whose steps cannot run gives nothing.
///
/// # Errors
///
/// When the work was stopped, or the engine fails.
pub fn slow(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    table: TableId,
    summaries: &Summaries<'_>,
    key: Option<&KeyFacts>,
) -> Result<Vec<Suggestion>, RunError> {
    let Some(shown) = Shown::new(snapshot, table, summaries) else {
        return Ok(Vec::new());
    };
    match look(work, snapshot, areas, &shown, key) {
        Err(error) if error.is_of_table() => Ok(Vec::new()),
        found => found,
    }
}

fn look(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    shown: &Shown<'_>,
    key: Option<&KeyFacts>,
) -> Result<Vec<Suggestion>, RunError> {
    let decisions = snapshot.decisions();
    let table = shown.table.id;
    let mut areas = areas.clone();
    finish_read(work, decisions, &mut areas, table)?;
    let (stages, count) = chain(work, decisions, &mut areas, table)?.whole()?;
    let name = finished(work, decisions, &areas, (table, &stages))?;
    let mut found = Vec::new();
    found.extend(fill(work, &name, shown)?);
    for column in shown.good(has_names) {
        let names = spellings(work, snapshot, &areas, &stages, (shown, column))?;
        if names > 0 {
            found.push(Suggestion::Spellings { column, names });
        }
    }
    found.extend(rows(work, (&name, count.rows), shown, key)?);
    Ok(found)
}

fn fill(work: &Work, name: &str, shown: &Shown<'_>) -> Result<Option<Suggestion>, RunError> {
    let mut columns = Vec::new();
    let mut before = Vec::new();
    for place in groups_of_rows(&shown.seen) {
        let column = shown.columns.get(place).ok_or(RunError::Unknown)?.id;
        // The studies are about the files, so they do not know that a step filled the column.
        if shown.has_step(
            |action| matches!(action, Action::Fill { columns } if columns.contains(&column)),
        ) {
            continue;
        }
        let Some(empty) = gaps(work, name, place, &before)? else {
            break;
        };
        before.push(place);
        columns.push((column, empty));
    }
    Ok((!columns.is_empty()).then_some(Suggestion::Fill { columns }))
}

/// Counts the names with several spellings where a step would replace them.
fn spellings(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    stages: &[Rows],
    (shown, column): (&Shown<'_>, ColumnId),
) -> Result<usize, RunError> {
    let table = shown.table.id;
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let steps = recipe.place_of_replace(table, column);
    let steps = steps.ok_or(RunError::Unknown)?;
    let states = snapshot.checked.tables.get(&table);
    let there = states.ok_or(RunError::Unknown)?.after(shown.table, steps);
    // Only the text of a file can have its values replaced.
    if !there
        .iter()
        .any(|known| known.id == column && known.kind.is_raw())
    {
        return Ok(0);
    }
    let stage = snapshot.checked.stage_after(table, steps).0;
    let (plan, before) = plan_after(snapshot.decisions(), areas, table, steps)?;
    let rows = stages.get(stage).ok_or(RunError::Unknown)?;
    let found = common(work, &plan, rows, steps - before, column, MOST_COMPARED)?;
    let values: Vec<(&str, u64)> = found
        .values
        .iter()
        .map(|(value, cells)| (value.as_str(), *cells))
        .collect();
    Ok(names_with_spellings(&values))
}

/// Equal rows, and other rows with the same key.
fn rows(
    work: &Work,
    (name, count): (&str, u64),
    shown: &Shown<'_>,
    key: Option<&KeyFacts>,
) -> Result<Vec<Suggestion>, RunError> {
    let mut found = Vec::new();
    let columns = shown.columns;
    if columns.is_empty() {
        return Ok(found);
    }
    // Rows with different keys are different.
    let equal = match key {
        Some(key) if key.repeated == 0 => 0,
        _ => copies(work, name, columns.len())?,
    };
    if equal > 0 {
        found.push(Suggestion::Copies { rows: equal });
    }
    let same = match key {
        Some(key) if key.repeated > 0 => Some((
            key.columns.clone(),
            repeated(work, name, columns, &key.columns)?,
            only_date(columns, &key.columns),
        )),
        // The table has one column that names its rows.
        Some(key) if key.columns.len() == 1 => None,
        _ => versions(work, name, count, columns)?.and_then(|versions| {
            let id = |place: usize| Some(columns.get(place)?.id);
            Some((
                vec![id(versions.key)?],
                versions.repeated,
                id(versions.date),
            ))
        }),
    };
    let Some((columns, same, date)) = same else {
        return Ok(found);
    };
    let rows = same.saturating_sub(equal);
    if rows > 0 {
        found.push(Suggestion::Repeated {
            columns,
            rows,
            date,
        });
    }
    Ok(found)
}

/// The only date of a table that is not in its key.
fn only_date(columns: &[Column], key: &[ColumnId]) -> Option<ColumnId> {
    let is_date = |column: &&Column| {
        matches!(column.kind, ColumnType::Date | ColumnType::DateTime) && !key.contains(&column.id)
    };
    let mut dates = columns.iter().filter(is_date);
    let date = dates.next()?;
    dates.next().is_none().then_some(date.id)
}
