//! The search for a copy where every group of people is large enough, and that loses the least for it.
//!
//! The search only changes the columns that describe a person with one value, because only they make the groups. For
//! each one it knows steps that say less and less: a date becomes its month, its year and more years, a number a wider
//! range, a code its first characters, and a text keeps only its common values. The last step is always the copy without
//! the column. It tries the steps on the values in memory, with the same functions that make the copy.

use crate::RunError;
use crate::prepare::Snapshot;
use crate::protect::Made;
use crate::protect::about::{Guessed, class_of};
use crate::protect::make::{Originals, other, scale};
use crate::protect::measure::Sides;
use ds_engine::Work;
use ds_engine::risk::{Said, descriptions};
use ds_protect::change::{period, range, start};
use ds_protect::improve::{Found, Ladder, Offer, search};
use ds_protect::number::Exact;
use ds_recipe::check::ColumnType;
use ds_recipe::copies::{Language, Method, Period, ProtectedCopy};
use ds_recipe::ids::{ColumnId, TableId};
use std::collections::{BTreeMap, BTreeSet};

/// The different descriptions of people that the search can hold in memory.
pub const DESCRIPTIONS: usize = 400_000;
/// The part of the people that an offer can leave out, in percent. This number is ours, not from a law.
pub const LEAVE: u64 = 2;
/// Above this part of what the columns said, a solution is not a good one. This number is ours too.
const HEAVY: f64 = 0.5;
/// The most groups that a first range can have, and the fewest.
const GROUPS: (i128, i128) = (100, 2);
/// The lengths of a code that can lose its last characters.
const CODE: std::ops::RangeInclusive<usize> = 2..=10;

/// One step of a column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The method.
    pub method: Method,
    /// The people in small groups when only this column goes to this step. `None` when the search did not try it.
    pub small: Option<u64>,
    /// The part of what the column says now that the step loses, in percent.
    pub lost: u8,
}

/// A column that describes people, with what can happen to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Its table.
    pub table: TableId,
    /// The column.
    pub column: ColumnId,
    /// Its steps. The first one is the method that the copy has now.
    pub steps: Vec<Step>,
}

/// A set of changes that the search offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    /// The step of each column, in the order of [`Improved::columns`]. Step 0 changes nothing.
    pub steps: Vec<usize>,
    /// The people that stay in small groups. The copy must leave them out.
    pub small: u64,
    /// The part of what all these columns say now that it loses, in percent.
    pub lost: u8,
    /// True when it loses so much that it is not a good solution.
    pub is_heavy: bool,
}

/// What the search found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Improved {
    /// All people of the copy.
    pub people: u64,
    /// The people in small groups now.
    pub small: u64,
    /// The columns that the search can change.
    pub columns: Vec<Choice>,
    /// The smallest loss with nobody in a small group. `None` when the copy has fewer people than one group.
    pub whole: Option<Way>,
    /// The smallest loss when a few people are left out, when that loses less.
    pub nearly: Option<Way>,
    /// False when the search ended before it tried everything, so a smaller loss can exist.
    pub is_complete: bool,
}

/// Looks for a better copy. `None` when the people have more different descriptions than [`DESCRIPTIONS`].
///
/// # Errors
///
/// When the snapshot is not whole, the engine fails or the work was stopped.
pub fn improve(
    work: &Work,
    snapshot: &Snapshot,
    copy: &ProtectedCopy,
    (made, originals): (&Made, &Originals<'_>),
    guesses: &BTreeMap<TableId, Guessed>,
) -> Result<Option<Improved>, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let class = |table: TableId, column: ColumnId| class_of(recipe, guesses, table, column);
    let sides = Sides::new(snapshot, (&made.plan, originals), &made.tables, class)?;
    let Some(told) = descriptions(work, &sides.pairs(), DESCRIPTIONS)? else {
        return Ok(None);
    };
    let tables = sides.tables();
    let group = u64::from(copy.group).max(2);
    let mut columns = Vec::new();
    let mut ladders = Vec::new();
    let mut numbers: Vec<BTreeMap<&Said, u32>> = Vec::new();
    for (place, (pair, column)) in told.columns.iter().enumerate() {
        let table = *tables.get(*pair).ok_or(RunError::Unknown)?;
        let planned = made.plan.table(table).ok_or(RunError::Unknown)?;
        let own = planned.columns.iter().find(|own| own.id == *column);
        let own = own.ok_or(RunError::Unknown)?;
        // Each different value of the column, with the people that have it.
        let mut people: BTreeMap<&Said, u64> = BTreeMap::new();
        for (values, count) in &told.rows {
            let value = values.get(place).ok_or(RunError::Unknown)?;
            *people.entry(value).or_default() += count;
        }
        let values = Values {
            people: people.iter().map(|(said, count)| (*said, *count)).collect(),
            from: own.from,
            group,
            language: copy.language,
        };
        let (ladder, methods) = values.ladder(&own.method);
        columns.push((table, *column, methods));
        ladders.push(ladder);
        numbers.push(
            (0..)
                .zip(&people)
                .map(|(number, (said, _))| (*said, number))
                .collect(),
        );
    }
    let mut rows = Vec::with_capacity(told.rows.len());
    for (values, count) in &told.rows {
        let own = values.iter().zip(&numbers);
        let own: Option<Vec<u32>> = own
            .map(|(said, numbers)| numbers.get(said).copied())
            .collect();
        rows.push((own.ok_or(RunError::Unknown)?, *count));
    }
    let people: u64 = rows.iter().map(|(_, count)| count).sum();
    let can_leave = (people.saturating_mul(LEAVE)).div_ceil(100);
    work.check()?;
    let found = search(&ladders, &rows, group, can_leave);
    Ok(Some(said(columns, &found)))
}

/// The result of the search in the words of the recipe.
fn said(columns: Vec<(TableId, ColumnId, Vec<Method>)>, found: &Found) -> Improved {
    let percent = |part: f64| {
        let part = (part * 100.0).round().clamp(0.0, 100.0);
        // The limits make it a whole number from 0 to 100.
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let part = part as u8;
        part
    };
    let count = columns.len().max(1);
    let way = |offer: &Offer| {
        #[expect(clippy::cast_precision_loss)]
        let part = offer.loss / count as f64;
        Way {
            steps: offer.steps.clone(),
            small: offer.small,
            lost: percent(part),
            is_heavy: part > HEAVY,
        }
    };
    let choices = columns.into_iter().enumerate();
    let choices = choices.map(|(place, (table, column, methods))| {
        let alone = found.alone.get(place);
        let losses = found.losses.get(place);
        let steps = methods.into_iter().enumerate().map(|(step, method)| Step {
            method,
            small: alone.and_then(|alone| alone.get(step).copied().flatten()),
            lost: percent(
                losses
                    .and_then(|losses| losses.get(step).copied())
                    .unwrap_or(1.0),
            ),
        });
        Choice {
            table,
            column,
            steps: steps.collect(),
        }
    });
    Improved {
        people: found.people,
        small: found.now,
        columns: choices.collect(),
        whole: found.whole.as_ref().map(way),
        nearly: found.nearly.as_ref().map(way),
        is_complete: found.is_complete,
    }
}

/// The different values of one column.
struct Values<'a> {
    /// Each value with its people.
    people: Vec<(&'a Said, u64)>,
    /// The type of the original.
    from: ColumnType,
    /// The smallest group.
    group: u64,
    /// The language of the copy.
    language: Language,
}

impl Values<'_> {
    /// The steps of the column, and the method of each one. The first step is the copy as it is.
    fn ladder(&self, now: &Method) -> (Ladder, Vec<Method>) {
        let first = self.people.iter().map(|((now, _), _)| now.as_deref());
        let mut ladder = Ladder::new(groups(first));
        let mut methods = vec![now.clone()];
        for method in self.candidates(now) {
            let Some(step) = self.step(&method) else {
                continue;
            };
            if ladder.add(step) {
                methods.push(method);
            }
        }
        (ladder, methods)
    }

    /// The groups of the values after a method. `None` when the method has no result for a value, so the copy would
    /// stop.
    fn step(&self, method: &Method) -> Option<Vec<u32>> {
        if *method == (Method::Remove {}) {
            return Some(vec![0; self.people.len()]);
        }
        let common: BTreeSet<&str> = match method {
            Method::Common {} => self.common(),
            _ => BTreeSet::new(),
        };
        let mut texts = Vec::with_capacity(self.people.len());
        for ((_, original), _) in &self.people {
            let Some(original) = original.as_deref() else {
                texts.push(None);
                continue;
            };
            let text = match method {
                Method::Period { to } => period(original, *to)?,
                Method::Range { size, least, most } => {
                    let limit = |limit: &Option<String>| limit.as_deref().and_then(Exact::read);
                    let size = Exact::read(size)?;
                    range(original, size, limit(least), limit(most), scale(self.from)?)?
                }
                Method::Start { letters } => start(original, *letters),
                Method::Common {} if common.contains(original) => original.to_owned(),
                Method::Common {} => other(self.language).to_owned(),
                _ => return None,
            };
            texts.push(Some(text));
        }
        Some(groups(texts.iter().map(Option::as_deref)))
    }

    /// The values that enough people have.
    fn common(&self) -> BTreeSet<&str> {
        let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
        for ((_, original), people) in &self.people {
            if let Some(original) = original.as_deref() {
                *counts.entry(original).or_default() += people;
            }
        }
        let common = counts
            .into_iter()
            .filter(|(_, people)| *people >= self.group);
        common.map(|(text, _)| text).collect()
    }

    /// The originals, when the copy shows what the column says.
    fn originals(&self) -> impl Iterator<Item = &str> {
        let all = self.people.iter();
        all.filter_map(|((_, original), _)| original.as_deref())
    }

    /// The methods that say less than the one of now, from the one that loses the least. The copy without the column
    /// is always the last one.
    fn candidates(&self, now: &Method) -> Vec<Method> {
        let is_date = matches!(self.from, ColumnType::Date | ColumnType::DateTime);
        let is_number = scale(self.from).is_some();
        let mut all = match now {
            Method::Keep {} if is_date => periods(None),
            Method::Period { to } if is_date => periods(Some(*to)),
            Method::Keep {} if is_number => self.ranges(None, (&None, &None)),
            Method::Range { size, least, most } if is_number => {
                self.ranges(Exact::read(size), (least, most))
            }
            Method::Keep {} => match self.code() {
                Some(letters) => starts(letters),
                None => vec![Method::Common {}],
            },
            Method::Start { letters } => starts(*letters),
            _ => Vec::new(),
        };
        all.push(Method::Remove {});
        all
    }

    /// The number of characters, when all values are digits with the same number of them, as postal codes are.
    fn code(&self) -> Option<u32> {
        let mut lengths = self.originals().map(|text| {
            let is_code = text.chars().all(|letter| letter.is_ascii_digit());
            is_code.then_some(text.len())
        });
        let first = lengths.next()??;
        let is_same = lengths.all(|length| length == Some(first));
        (is_same && CODE.contains(&first)).then(|| u32::try_from(first).ok())?
    }

    /// Wider and wider ranges: 1 and 5 times a power of ten, from a hundredth of the distance between the smallest and
    /// the largest number to the half of it.
    fn ranges(
        &self,
        now: Option<Exact>,
        (least, most): (&Option<String>, &Option<String>),
    ) -> Vec<Method> {
        let Some(scale) = scale(self.from) else {
            return Vec::new();
        };
        let units = |text: &str| Some(Exact::read(text)?.with_scale(scale)?.units);
        let numbers: Vec<i128> = self.originals().filter_map(units).collect();
        let (Some(low), Some(high)) = (numbers.iter().min(), numbers.iter().max()) else {
            return Vec::new();
        };
        let Some(span) = high.checked_sub(*low) else {
            return Vec::new();
        };
        let now = now
            .and_then(|now| now.with_scale(scale))
            .map_or(1, |now| now.units);
        let mut sizes = Vec::new();
        let mut power: i128 = 1;
        while power <= span / GROUPS.1 {
            for size in [power, power.saturating_mul(5)] {
                if size > now && size >= span / GROUPS.0 && size <= span / GROUPS.1 {
                    sizes.push(size);
                }
            }
            power = power.saturating_mul(10);
        }
        let method = |units: i128| Method::Range {
            size: Exact { units, scale }.text(),
            least: least.clone(),
            most: most.clone(),
        };
        sizes.into_iter().map(method).collect()
    }
}

/// The periods after one, or all of them.
fn periods(now: Option<Period>) -> Vec<Method> {
    let all = [
        Period::Month,
        Period::Quarter,
        Period::Year,
        Period::FiveYears,
        Period::TenYears,
    ];
    let later = all.into_iter().filter(|to| now.is_none_or(|now| *to > now));
    later.map(|to| Method::Period { to }).collect()
}

/// Fewer and fewer first characters of a code.
fn starts(letters: u32) -> Vec<Method> {
    let fewer = (1..letters).rev();
    fewer.map(|letters| Method::Start { letters }).collect()
}

/// A number for each different text. No text is a group of its own.
fn groups<'a>(texts: impl Iterator<Item = Option<&'a str>>) -> Vec<u32> {
    let mut known: BTreeMap<Option<&str>, u32> = BTreeMap::new();
    texts
        .map(|text| {
            let next = u32::try_from(known.len()).unwrap_or(u32::MAX);
            *known.entry(text).or_insert(next)
        })
        .collect()
}
