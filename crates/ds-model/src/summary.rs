//! The part of a profile that a person sees as evidence.

use crate::profile::{ColumnProfile, Dates, Numbers};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fmt::{self, Debug, Formatter};

/// The most common values that a summary has.
const MOST_COMMON: usize = 12;
/// Letters of such a value.
const LETTERS: usize = 100;

/// What the values of a column show, without all the values.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnSummary {
    /// Rows of the table.
    pub rows: u64,
    /// Rows without a visible value.
    pub blank: u64,
    /// Rows with a word that can mean a missing value.
    pub missing_words: u64,
    /// Rows with an error of a formula.
    pub errors: u64,
    /// The other rows.
    pub values: u64,
    /// Different values, or `None` when there are too many to remember.
    pub different: Option<usize>,
    /// Never less than the different values. With several files, it counts the same value in each one.
    pub different_at_most: Option<usize>,
    /// Values with extra spaces, or with characters that nobody sees.
    pub spaces: u64,
    /// Values with several lines.
    pub lines: u64,
    /// Letters of the longest value.
    pub longest: usize,
    /// The most common values with their rows. When there are many, the ones of only one row say nothing and are out.
    pub common: Vec<(String, u64)>,
    /// The numbers.
    pub numbers: Numbers,
    /// The dates.
    pub dates: Dates,
}

/// It says the counts, and never a value.
impl Debug for ColumnSummary {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ColumnSummary")
            .field("rows", &self.rows)
            .field("blank", &self.blank)
            .field("values", &self.values)
            .field("different", &self.different)
            .finish_non_exhaustive()
    }
}

impl ColumnSummary {
    /// True when no row has a value, or a word or an error in place of one.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.values == 0 && self.errors == 0 && self.missing_words == 0
    }

    /// The summary of a profile.
    #[must_use]
    pub fn of(profile: &ColumnProfile) -> Self {
        let mut common: Vec<(&String, u64)> = profile
            .distinct
            .iter()
            .filter(|(_, rows)| **rows > 1 || profile.distinct.len() <= MOST_COMMON)
            .map(|(value, rows)| (value, *rows))
            .collect();
        common.sort_unstable_by_key(|(value, rows)| (Reverse(*rows), *value));
        common.truncate(MOST_COMMON);
        Self {
            rows: profile.rows,
            blank: profile.blank,
            missing_words: profile.missing_words.values().sum(),
            errors: profile.all_errors,
            values: profile.values,
            different: profile.different(),
            different_at_most: profile.different(),
            spaces: profile.spaces,
            lines: profile.lines,
            longest: profile.longest,
            common: common
                .into_iter()
                .map(|(value, rows)| (value.chars().take(LETTERS).collect(), rows))
                .collect(),
            numbers: profile.numbers.clone(),
            dates: profile.dates.clone(),
        }
    }

    /// Adds the counts of the same column in another file.
    pub fn join(&mut self, other: &Self) {
        self.rows += other.rows;
        self.blank += other.blank;
        self.missing_words += other.missing_words;
        self.errors += other.errors;
        self.values += other.values;
        // The same value can be in both, and nobody compared them.
        self.different = None;
        let sum = self.different_at_most.zip(other.different_at_most);
        self.different_at_most = sum.map(|(one, two)| one.saturating_add(two));
        self.spaces += other.spaces;
        self.lines += other.lines;
        self.longest = self.longest.max(other.longest);
        for (value, rows) in &other.common {
            match self.common.iter_mut().find(|(known, _)| known == value) {
                Some((_, sum)) => *sum += rows,
                None => self.common.push((value.clone(), *rows)),
            }
        }
        self.common
            .sort_by(|one, two| (Reverse(one.1), &one.0).cmp(&(Reverse(two.1), &two.0)));
        self.common.truncate(MOST_COMMON);
        self.numbers.join(&other.numbers);
        self.dates.join(&other.dates);
    }
}

#[cfg(test)]
mod tests {
    use super::ColumnSummary;
    use crate::ColumnProfile;
    use ds_recipe::reading::Stored;

    #[test]
    fn the_most_common_values_come_first_and_every_row_has_one_count() {
        let mut profile = ColumnProfile::default();
        for (text, rows) in [("Norte", 2), ("Sur", 5), ("Este", 2), ("Una vez", 1)] {
            profile.add_many(text, Stored::Text, rows);
        }
        profile.add_many("", Stored::Text, 3);
        profile.add_many("n/a", Stored::Text, 4);
        profile.add_many("#REF!", Stored::Error, 1);
        let summary = ColumnSummary::of(&profile);
        let common: Vec<(&str, u64)> = summary
            .common
            .iter()
            .map(|(value, rows)| (value.as_str(), *rows))
            .collect();
        let expected = [("Sur", 5), ("Este", 2), ("Norte", 2), ("Una vez", 1)];
        assert_eq!(common, expected);
        let all = summary.blank + summary.missing_words + summary.errors + summary.values;
        assert_eq!((all, summary.rows, summary.different), (18, 18, Some(4)));
        assert!(!format!("{summary:?}").contains("Norte"));
    }
}
