//! A column that a file does not have anymore, and a new one with another name that can be the same.
//!
//! The app never decides that two columns are the same. It shows the pair and a few values, and the answer of a person
//! stays in the recipe as another header of the column.

use crate::compare::Accepted;
use crate::files::FoundArea;
use crate::join::{own_column, type_of};
use crate::looks;
use crate::propose::{ColumnStudy, study};
use crate::save::Decision;
use crate::{RunError, prepare::Context};
use ds_engine::Work;
use ds_recipe::check::{columns_of, limits};
use ds_recipe::ids::{AreaId, ColumnId};
use ds_recipe::private::{Looks, Shape};
use ds_recipe::reading::Reading;
use ds_recipe::recipe::{Action, Area, AreaColumn, FileFormat, Input, Recipe, Table, TypeChoice};
use ds_recipe::words::{is_blank, plain, words};
use std::collections::{BTreeMap, BTreeSet};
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

/// Which columns a file can be without.
pub(crate) struct Missing<'a> {
    /// The columns that the tables use.
    pub needed: &'a BTreeSet<ColumnId>,
    /// How the values of the table were written the last time.
    pub looks: Option<&'a Looks>,
    /// The hash of the file.
    pub hash: &'a str,
    /// What a person accepted.
    pub accepted: &'a Accepted,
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
/// a file can be without them. Without a column that becomes rows, a file only gives fewer rows, so a person can go on.
pub(crate) fn no_columns(
    work: &Work,
    recipe: &Recipe,
    context: Context,
    (area, found): (&Area, &FoundArea),
    Missing {
        needed,
        looks,
        hash,
        accepted,
    }: Missing<'_>,
    is_no_news: impl Fn(&AreaColumn) -> bool,
) -> Result<Option<Decision>, RunError> {
    let columns = area.columns.iter().zip(&found.places);
    let missing = columns.filter(|(column, place)| place.is_none() && needed.contains(&column.id));
    let missing: Vec<&AreaColumn> = missing.map(|(column, _)| column).collect();
    // An empty list says nothing about its columns.
    if missing.is_empty() || (found.data_rows() == 0 && leaves_out(recipe, area.id)) {
        return Ok(None);
    }
    let mut same = pair(work, recipe, context, (area, found), (&missing, looks))?;
    if let Some(same) = &mut same {
        let mut missing = missing.iter();
        same.can_miss = missing.any(|column| column.id == same.column && is_no_news(column));
    }
    let gone = missing.iter().filter(|column| !is_no_news(column));
    let gone: Vec<ColumnId> = gone.map(|column| column.id).collect();
    if same.is_none() && gone.is_empty() {
        return Ok(None);
    }
    Ok(accepted.open(Decision::NoColumns {
        area: area.id,
        can_miss: same.is_none()
            && gone
                .iter()
                .all(|column| can_be_absent(recipe, area.id, *column)),
        columns: gone,
        same,
        hash: hash.to_owned(),
    }))
}

/// The columns of a file that the recipe does not know, with a header that names only one of them.
pub(crate) fn new_places(area: &Area, found: &FoundArea) -> Vec<usize> {
    let mut new = named_once(area, &found.loaded.columns);
    new.retain(|place| !found.places.contains(&Some(*place)));
    new
}

/// The places of the headers that name one column of a file, without the ones that nobody wants.
fn named_once(area: &Area, headers: &[String]) -> Vec<usize> {
    if area.header_rows == 0 {
        return Vec::new();
    }
    let mut times: BTreeMap<String, usize> = BTreeMap::new();
    for header in headers {
        *times.entry(plain(header)).or_default() += 1;
    }
    let is_good = |header: &String| {
        !is_blank(header)
            && header.chars().count() <= limits::NAME
            && !area.ignores(header)
            && times.get(&plain(header)) == Some(&1)
    };
    let places = headers.iter().enumerate();
    let good = places.filter(|(_, header)| is_good(header));
    good.map(|(place, _)| place).collect()
}

/// The headers that the files of a table have now and that the recipe does not know. `shapes` are the ones that the
/// project remembers of its files.
pub fn new_headers<'a>(area: &Area, shapes: impl Iterator<Item = &'a Shape>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut new = Vec::new();
    for shape in shapes {
        let places = area.places(&shape.headers);
        for place in named_once(area, &shape.headers) {
            let header = &shape.headers[place];
            let is_known = places.contains(&Some(place))
                || area.columns.iter().any(|column| column.is(header));
            if !is_known && seen.insert(plain(header)) {
                new.push(header.clone());
            }
        }
    }
    new
}

/// A few values that show what a column is.
pub(crate) fn examples(study: &ColumnStudy) -> Vec<String> {
    let common = study.summary.common.iter();
    let values = common.map(|(value, _)| value.clone());
    values.take(MOST_EXAMPLES).collect()
}

/// The missing column and the new column that can be the same: they have the same kind of values, and nothing else fits
/// as well.
fn pair(
    work: &Work,
    recipe: &Recipe,
    context: Context,
    (area, found): (&Area, &FoundArea),
    (missing, looks): (&[&AreaColumn], Option<&Looks>),
) -> Result<Option<Same>, RunError> {
    let new = new_places(area, found);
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
            if !column.is_never(&found.loaded.columns[place])
                && studies
                    .get(place)
                    .is_some_and(|study| is_same_kind(recipe, column.id, study))
            {
                fits.push((column.id, place));
            }
        }
    }
    let Some((column, place)) = likeliest(work, recipe, (area, found), looks, &fits)? else {
        return Ok(None);
    };
    Ok(Some(Same {
        column,
        header: found.loaded.columns[place].clone(),
        examples: examples(&studies[place]),
        can_miss: false,
    }))
}

/// The pair that is more alike than every other one with its column or with its place.
fn likeliest(
    work: &Work,
    recipe: &Recipe,
    (area, found): (&Area, &FoundArea),
    looks: Option<&Looks>,
    pairs: &[(ColumnId, usize)],
) -> Result<Option<(ColumnId, usize)>, RunError> {
    if let [one] = pairs {
        return Ok(Some(*one));
    }
    let mut now = BTreeMap::new();
    for (_, place) in pairs {
        if !now.contains_key(place) {
            let look = looks::of_file(work, &found.loaded, area.rows, *place)?;
            now.insert(*place, look);
        }
    }
    let likeness = |column: ColumnId, place: usize| {
        let mut before = takers(recipe, column).filter_map(|(_, taken)| looks?.get(&taken));
        let (values, code) = match (before.next(), now.get(&place)) {
            (Some(before), Some(now)) => (
                looks::has_same_values(before, now),
                looks::is_same_code(before, now),
            ),
            _ => (false, false),
        };
        let mut columns = area.columns.iter();
        let headers = columns.find(|known| known.id == column);
        let header = headers.is_some_and(|known| {
            let mut headers = known.headers();
            headers.any(|header| has_same_words(header, &found.loaded.columns[place]))
        });
        // The values say most about a column, and its place says least.
        (
            values,
            header,
            code,
            is_same_place(area, found, column, place),
        )
    };
    let mut best: Vec<_> = pairs
        .iter()
        .map(|(column, place)| (likeness(*column, *place), *column, *place))
        .collect();
    best.sort_by_key(|one| std::cmp::Reverse(one.0));
    let is_best = |(own, column, place): &&(_, ColumnId, usize)| {
        let mut others = best.iter().filter(|(_, one, other)| {
            (one == column || other == place) && (one, other) != (column, place)
        });
        others.all(|(other, ..)| other < own)
    };
    let found = best.iter().find(is_best);
    Ok(found.map(|(_, column, place)| (*column, *place)))
}

/// True when one header has all words of the other, such as `City` and `City of the client`.
fn has_same_words(one: &str, other: &str) -> bool {
    let (one, other) = (words(one), words(other));
    let is_in = |some: &[String], all: &[String]| {
        !some.is_empty() && some.iter().all(|word| all.contains(word))
    };
    is_in(&one, &other) || is_in(&other, &one)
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

/// True when the file of a table leaves out what has no value, as JSON does.
fn leaves_out(recipe: &Recipe, area: AreaId) -> bool {
    let mut sources = recipe.sources.iter();
    let source = sources.find(|source| source.areas.iter().any(|known| known.id == area));
    source.is_some_and(|source| match source.format {
        FileFormat::Json { .. } => true,
        FileFormat::Text { .. } | FileFormat::Book {} | FileFormat::Database {} => false,
    })
}

/// True when a file without a column can still be a complete one, so a person can go on.
pub(crate) fn can_be_absent(recipe: &Recipe, area: AreaId, column: ColumnId) -> bool {
    becomes_rows(recipe, column) || leaves_out(recipe, area)
}

/// True when a step turns the column into rows.
pub(crate) fn becomes_rows(recipe: &Recipe, column: ColumnId) -> bool {
    takers(recipe, column).any(|(table, taken)| {
        let mut steps = table.steps.iter().filter(|step| !step.off);
        steps.any(|step| matches!(&step.action, Action::Unpivot { columns, .. } if columns.contains(&taken)))
    })
}

/// True when the values of a new column are of the kind that the tables make of the missing one.
pub(crate) fn is_same_kind(recipe: &Recipe, column: ColumnId, study: &ColumnStudy) -> bool {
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
