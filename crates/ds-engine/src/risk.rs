//! What somebody can still find in a protected copy, counted by person and not by row.
//!
//! A copied table of [`crate::copied`] stands beside the final table that it comes from, with the same place for each
//! row. All questions are about people: one person with 1,000 rows counts one time.

mod attack;
mod events;
mod groups;
mod leftovers;
mod pattern;
mod still;
mod told;

pub use still::{Related, Still, Use, still};
pub use told::{Left, Said, Tie, Told, descriptions, leave_out};

use crate::copied::PERSON;
use crate::pages::column;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::about::Class;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::ColumnId;

/// The share of the people, of 100, that must have one value in a column that describes them. A column with more values
/// has events.
pub const FIXED: u64 = 99;

/// What happened to the values of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// They stayed, or everybody can calculate them from the original, such as the month of a day.
    Open,
    /// Only the key gives them, such as a token.
    Secret,
    /// Dates that moved by the days of their person.
    Moved,
    /// Amounts that changed by the factor of their person.
    Scaled,
    /// They went to another person.
    Exchanged,
}

/// A column of the original and what the copy has of it.
#[derive(Clone, Copy, Debug)]
pub struct Compared {
    /// The column.
    pub id: ColumnId,
    /// What it says about a person.
    pub class: Class,
    /// Its place in the final table, and its type there.
    pub before: (usize, ColumnType),
    /// Its place in the copy, its type there, and what happened to it. A removed column has none.
    pub after: Option<(usize, ColumnType, Change)>,
}

/// A final table and its copy.
#[derive(Clone, Copy, Debug)]
pub struct Pair<'a> {
    /// The final table.
    pub before: &'a str,
    /// The copied table.
    pub after: &'a str,
    /// Whether the rows are about people.
    pub has_people: bool,
    /// False for a table that stays at home. Its identifiers can still be inside the texts of the copy.
    pub is_copied: bool,
    /// All columns.
    pub columns: &'a [Compared],
}

/// A column, with the place of its table in the list of pairs.
pub type Site = (usize, ColumnId);

/// How many people somebody can find.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Risk {
    /// All people of the copy.
    pub people: u64,
    /// The columns that describe a person.
    pub descriptions: Vec<Site>,
    /// People whose descriptions nobody else has.
    pub alone: u64,
    /// People whose descriptions fewer people have than the chosen number. It includes the ones that are alone.
    pub few: u64,
    /// The columns with something sensitive.
    pub secrets: Vec<Site>,
    /// People in a group where all have the same sensitive value, so the group says it.
    pub same_secret: u64,
    /// The columns with events.
    pub events: Vec<Site>,
    /// People with events that were tried.
    pub tried: u64,
    /// The people among them that one, two or three known events point to.
    pub found: [u64; 3],
    /// People that somebody with the original finds in the copy.
    pub matched: u64,
    /// The people with a part of an identifier in a column.
    pub leftovers: Vec<(Site, u64)>,
    /// Columns where one offset or factor explains most rows of several people.
    pub patterns: Vec<Site>,
    /// Columns that stayed as they were and say when a moved date was, with that date.
    pub telling: Vec<(Site, ColumnId)>,
}

/// Counts everything. A group of fewer people than `group` is small.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn measure(work: &Work, pairs: &[Pair<'_>], group: u32) -> Result<Risk, EngineError> {
    let look = Look {
        work,
        pairs,
        group: u64::from(group),
    };
    look.remove()?;
    let risk = look.all();
    // The help tables have original values, so they go away also after an error.
    let removed = look.remove();
    let risk = risk?;
    removed?;
    Ok(risk)
}

/// Says which of these texts have an identifier of the original inside, such as the name of a column that came from a
/// value.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn say_an_identifier(
    work: &Work,
    pairs: &[Pair<'_>],
    texts: &[&str],
) -> Result<Vec<bool>, EngineError> {
    let look = Look {
        work,
        pairs,
        group: 0,
    };
    look.remove()?;
    let found = look.identifiers().and_then(|()| look.inside_texts(texts));
    let removed = look.remove();
    let found = found?;
    removed?;
    Ok(found)
}

/// The names of the help tables. They live only in the connection.
const HELP: [&str; 13] = [
    "r_people", "r_groups", "r_shared", "r_points", "r_known", "r_fits_0", "r_fits_1", "r_fits_2",
    "r_marks", "r_found", "r_ids", "r_texts", "r_hits",
];

struct Look<'a> {
    work: &'a Work,
    pairs: &'a [Pair<'a>],
    group: u64,
}

impl Look<'_> {
    fn all(&self) -> Result<Risk, EngineError> {
        let mut risk = Risk::default();
        if self.about_people().next().is_none() {
            self.identifiers()?;
            risk.leftovers = self.leftovers()?;
            return Ok(risk);
        }
        let (descriptions, events) = self.sort_descriptions()?;
        self.groups(&descriptions, &mut risk)?;
        self.same_secret(&mut risk)?;
        self.events(&events, &mut risk)?;
        self.attack(&descriptions, &mut risk)?;
        self.identifiers()?;
        risk.leftovers = self.leftovers()?;
        risk.patterns = self.patterns()?;
        risk.telling = self.telling()?;
        let site = |own: &Described| (own.pair, own.column.id);
        risk.descriptions = descriptions.iter().map(site).collect();
        risk.events = events.iter().map(site).collect();
        Ok(risk)
    }

    fn remove(&self) -> Result<(), EngineError> {
        let sql: String = HELP
            .iter()
            .map(|name| format!("DROP TABLE IF EXISTS temp.{name};"))
            .collect();
        Ok(self.work.connection().execute_batch(&sql)?)
    }

    /// Makes a help table.
    fn help(&self, name: &str, sql: &str) -> Result<(), EngineError> {
        self.work.check()?;
        let sql = format!("CREATE OR REPLACE TEMP TABLE {name} AS {sql}");
        Ok(self.work.connection().execute_batch(&sql)?)
    }

    /// The numbers of the only row of an answer.
    fn numbers<const N: usize>(&self, sql: &str) -> Result<[u64; N], EngineError> {
        self.work.check()?;
        Ok(self.work.connection().query_row(sql, [], |row| {
            let mut numbers = [0; N];
            for (place, number) in numbers.iter_mut().enumerate() {
                *number = row.get(place)?;
            }
            Ok(numbers)
        })?)
    }

    /// The copied tables about people, with their place.
    fn about_people(&self) -> impl Iterator<Item = (usize, &Pair<'_>)> {
        let pairs = self.pairs.iter().enumerate();
        pairs.filter(|(_, pair)| pair.has_people && pair.is_copied)
    }

    /// Sorts the columns that somebody can know about a person: the ones with one value for each person, and the ones
    /// with events. A column that is not about a person, such as the product of a purchase, is part of an event when
    /// its row is about a person, because who saw the purchase also saw the product.
    fn sort_descriptions(&self) -> Result<(Vec<Described>, Vec<Described>), EngineError> {
        let mut fixed = Vec::new();
        let mut events = Vec::new();
        for (pair, own) in self.about_people() {
            let described = own
                .columns
                .iter()
                .filter(|one| matches!(one.class, Class::Describes | Class::Other));
            let described: Vec<Described> = described
                .filter_map(|&column| {
                    let (place, _, change) = column.after?;
                    Some(Described {
                        pair,
                        column,
                        place,
                        change,
                    })
                })
                // Who knows the true value looks for it at the wrong person.
                .filter(|one| one.change != Change::Exchanged)
                .collect();
            let same = described.iter().map(|one| {
                let cell = quote::name(&column(one.place));
                format!(
                    ", coalesce(min({cell}) = max({cell}), true) AS s{}",
                    one.place
                )
            });
            let counts = described
                .iter()
                .map(|one| format!(", count(*) FILTER (WHERE s{})", one.place));
            let sql = format!(
                "SELECT count(*){} FROM (SELECT {PERSON}{} FROM {} GROUP BY {PERSON})",
                counts.collect::<String>(),
                same.collect::<String>(),
                quote::name(own.after)
            );
            self.work.check()?;
            let counts = self.work.connection().query_row(&sql, [], |row| {
                let all = (0..=described.len()).map(|place| row.get(place));
                all.collect::<Result<Vec<u64>, _>>()
            })?;
            let people = counts.first().copied().unwrap_or(0);
            for (one, same) in described.into_iter().zip(counts.into_iter().skip(1)) {
                // Nobody knows the true day of a date that moved, only the days between two of them.
                let is_open = matches!(one.change, Change::Open | Change::Secret);
                let is_fixed = same.saturating_mul(100) >= people.saturating_mul(FIXED);
                if one.column.class == Class::Other {
                    // Nobody knows a value that only the key gives.
                    if matches!(one.change, Change::Open | Change::Moved) {
                        events.push(one);
                    }
                } else if is_open && is_fixed {
                    fixed.push(one);
                } else if one.change != Change::Scaled {
                    events.push(one);
                }
            }
        }
        Ok((fixed, events))
    }
}

/// A column of a copy that describes people.
#[derive(Clone, Copy, Debug)]
struct Described {
    pair: usize,
    column: Compared,
    place: usize,
    change: Change,
}

/// The seconds of a date or a moment.
fn seconds(cell: &str) -> String {
    format!("CAST(epoch({cell}) AS BIGINT)")
}

#[cfg(test)]
mod tests;
