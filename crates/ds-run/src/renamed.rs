//! A column that a file does not have anymore, and a new one with another name that can be the same.
//!
//! The app never decides that two columns are the same. It shows the pair and a few values, and the answer of a person
//! stays in the recipe as another header of the column.

use crate::files::FoundArea;
use crate::join::{own_column, type_of};
use crate::propose::{ColumnStudy, study};
use crate::save::Decision;
use crate::{RunError, prepare::Context};
use ds_engine::Work;
use ds_recipe::check::{columns_of, limits};
use ds_recipe::ids::ColumnId;
use ds_recipe::reading::Reading;
use ds_recipe::recipe::{Action, Area, AreaColumn, Input, Recipe, Table, TypeChoice};
use ds_recipe::words::{is_blank, plain};
use std::collections::BTreeSet;
use std::fmt::{self, Debug, Formatter};

/// Values that a question shows, so that a person recognizes the column.
const MOST_EXAMPLES: usize = 3;

/// A new column of a file that can be one that the project uses.
#[derive(Clone, PartialEq, Eq)]
pub struct Same {
    /// The column that the file does not have.
    pub column: ColumnId,
    /// The header of the new one.
    pub header: String,
    /// Its most common values.
    pub examples: Vec<String>,
    /// True when the project goes on without the column too, because other files do not have it either.
    pub can_miss: bool,
}

/// It never shows the values.
impl Debug for Same {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Same")
            .field("column", &self.column)
            .field("can_miss", &self.can_miss)
            .finish_non_exhaustive()
    }
}

/// The columns of the files that a table really uses. One that a step takes away, and that nothing else reads, can be
/// missing without a question.
pub(crate) fn needed(recipe: &Recipe) -> BTreeSet<ColumnId> {
    let mut needed = BTreeSet::new();
    for table in &recipe.tables {
        let Input::Areas { columns, .. } = &table.input else {
            continue;
        };
        let steps = || table.steps.iter().filter(|step| !step.off);
        let is_removed = |column: ColumnId| {
            let mut removed = steps();
            removed.any(|step| matches!(&step.action, Action::Remove { columns } if columns.contains(&column)))
        };
        let is_read = |column: ColumnId| {
            steps().any(|step| {
                !matches!(step.action, Action::Remove { .. })
                    && own_column(&step.action).is_none()
                    && columns_of(&step.action).contains(&column)
            })
        };
        let used = columns
            .iter()
            .filter(|column| !is_removed(column.id) || is_read(column.id));
        needed.extend(used.flat_map(|column| &column.from));
    }
    needed
}

/// Asks about the needed columns that a file does not have. `is_no_news` says for which ones a person saw already that
/// a file can be without them.
pub(crate) fn no_columns(
    work: &Work,
    recipe: &Recipe,
    context: Context,
    (area, found): (&Area, &FoundArea),
    needed: &BTreeSet<ColumnId>,
    is_no_news: impl Fn(&AreaColumn) -> bool,
) -> Result<Option<Decision>, RunError> {
    let columns = area.columns.iter().zip(&found.places);
    let missing = columns.filter(|(column, place)| place.is_none() && needed.contains(&column.id));
    let missing: Vec<&AreaColumn> = missing.map(|(column, _)| column).collect();
    if missing.is_empty() {
        return Ok(None);
    }
    let mut same = pair(work, recipe, context, (area, found), &missing)?;
    if let Some(same) = &mut same {
        let mut missing = missing.iter();
        same.can_miss = missing.any(|column| column.id == same.column && is_no_news(column));
    }
    let gone = missing.iter().filter(|column| !is_no_news(column));
    let gone: Vec<ColumnId> = gone.map(|column| column.id).collect();
    let asks = same.is_some() || !gone.is_empty();
    Ok(asks.then_some(Decision::NoColumns {
        area: area.id,
        columns: gone,
        same,
    }))
}

/// The one missing column and the one new column that can be the same: they have the same kind of values, and nothing
/// else fits, or only these two are at the same place between their neighbors.
fn pair(
    work: &Work,
    recipe: &Recipe,
    context: Context,
    (area, found): (&Area, &FoundArea),
    missing: &[&AreaColumn],
) -> Result<Option<Same>, RunError> {
    let headers = &found.loaded.columns;
    if area.header_rows == 0 || headers.is_empty() {
        return Ok(None);
    }
    let is_good = |place: usize| {
        let header = &headers[place];
        let written = plain(header);
        let mut others = headers.iter().enumerate();
        !is_blank(header)
            && header.chars().count() <= limits::NAME
            && !found.places.contains(&Some(place))
            && !area.ignores(header)
            && !others.any(|(other, header)| other != place && plain(header) == written)
    };
    let new: Vec<usize> = (0..headers.len()).filter(|&place| is_good(place)).collect();
    // The columns of an unpivot change their names on purpose: another month is not the same month.
    let missing: Vec<&AreaColumn> = missing
        .iter()
        .filter(|column| !becomes_rows(recipe, column.id))
        .copied()
        .collect();
    if new.is_empty() || missing.is_empty() {
        return Ok(None);
    }
    let studies = study(work, &found.loaded, area.rows, context.this_year)?;
    let mut fits = Vec::new();
    for column in &missing {
        for &place in &new {
            if studies
                .get(place)
                .is_some_and(|study| is_same_kind(recipe, column.id, study))
            {
                fits.push((column.id, place));
            }
        }
    }
    let only = |pairs: &[(ColumnId, usize)]| {
        let is_alone = |(column, place): &&(ColumnId, usize)| {
            let same = pairs.iter();
            same.filter(|(one, other)| one == column || other == place)
                .count()
                == 1
        };
        pairs.iter().find(is_alone).copied()
    };
    let beside: Vec<(ColumnId, usize)> = fits
        .iter()
        .filter(|(column, place)| is_same_place(area, found, *column, *place))
        .copied()
        .collect();
    let Some((column, place)) = only(&beside).or_else(|| only(&fits)) else {
        return Ok(None);
    };
    let common = studies[place].summary.common.iter();
    Ok(Some(Same {
        column,
        header: headers[place].clone(),
        examples: common
            .map(|(value, _)| value.clone())
            .take(MOST_EXAMPLES)
            .collect(),
        can_miss: false,
    }))
}

/// The columns of the tables that take a column of a file.
fn takers(recipe: &Recipe, column: ColumnId) -> impl Iterator<Item = (&Table, ColumnId)> {
    recipe.tables.iter().flat_map(move |table| {
        let columns = match &table.input {
            Input::Areas { columns, .. } => columns.as_slice(),
            Input::Split { .. } => &[],
        };
        let columns = columns
            .iter()
            .filter(move |taken| taken.from.contains(&column));
        columns.map(move |taken| (table, taken.id))
    })
}

/// True when a step turns the column into rows.
pub(crate) fn becomes_rows(recipe: &Recipe, column: ColumnId) -> bool {
    takers(recipe, column).any(|(table, taken)| {
        let mut steps = table.steps.iter().filter(|step| !step.off);
        steps.any(|step| matches!(&step.action, Action::Unpivot { columns, .. } if columns.contains(&taken)))
    })
}

/// True when the values of a new column are of the kind that the tables make of the missing one.
fn is_same_kind(recipe: &Recipe, column: ColumnId, study: &ColumnStudy) -> bool {
    if study.summary.is_empty() {
        return false;
    }
    let reads = |to: Option<&TypeChoice>| match to {
        None | Some(TypeChoice::Text {}) => matches!(study.guess.reading, Reading::Text),
        Some(TypeChoice::Integer { .. } | TypeChoice::Decimal { .. }) => {
            matches!(
                study.guess.reading,
                Reading::Integer { .. } | Reading::Decimal { .. }
            )
        }
        Some(TypeChoice::Date { .. } | TypeChoice::DateTime { .. }) => {
            matches!(
                study.guess.reading,
                Reading::Date { .. } | Reading::DateTime { .. }
            )
        }
        Some(TypeChoice::Time {}) => matches!(study.guess.reading, Reading::Time),
        Some(TypeChoice::Boolean { .. }) => matches!(study.guess.reading, Reading::Boolean { .. }),
    };
    takers(recipe, column).all(|(table, taken)| reads(type_of(table, taken)))
}

/// True when a new column has the same known neighbors as the missing one had.
fn is_same_place(area: &Area, found: &FoundArea, column: ColumnId, place: usize) -> bool {
    let Some(old) = area.columns.iter().position(|known| known.id == column) else {
        return false;
    };
    let places = &found.places[..area.columns.len().min(found.places.len())];
    let before = places[..old].iter().rev().find_map(|place| *place);
    let after = places[old + 1..].iter().find_map(|place| *place);
    let known: BTreeSet<usize> = places.iter().flatten().copied().collect();
    known.range(..place).next_back().copied() == before
        && known.range(place + 1..).next().copied() == after
}
