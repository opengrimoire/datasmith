//! The cases that are kept apart. They are only used when a milestone closes, and only their totals are read, so that
//! nobody adjusts the app to them.

mod cleaning;
mod locked;
mod next_month;
mod one_table;
mod people;
mod several_tables;

use crate::case::Case;
use crate::random::Random;
use crate::words::{Day, FIRST_NAMES, LAST_NAMES};
use crate::write::sheet::Cell;

/// Makes every case that is kept apart.
#[must_use]
pub fn all(seed: u64) -> Vec<Case> {
    [
        one_table::CASES,
        cleaning::CASES,
        next_month::CASES,
        several_tables::CASES,
        people::CASES,
    ]
    .into_iter()
    .flatten()
    .map(|&(name, make)| make(&mut Random::new(seed, name)))
    .collect()
}

/// The end of line of Windows.
const DOS: &str = "\r\n";

/// A whole number as a spreadsheet stores it. The cases only use numbers of 32 bits here.
fn float(value: i64) -> f64 {
    f64::from(i32::try_from(value).unwrap_or(0))
}

/// A position as a number of the truth.
fn whole(position: usize) -> i64 {
    i64::try_from(position).unwrap_or(0)
}

/// A date cell of the 1900 system.
fn date(day: Day, format: &'static str) -> Cell {
    Cell::Number(float(day.serial_1900()), format)
}

/// Text cells. An empty text becomes an empty cell.
fn cells(texts: &[&str]) -> Vec<Cell> {
    texts
        .iter()
        .map(|&text| {
            if text.is_empty() {
                Cell::Empty
            } else {
                Cell::from(text)
            }
        })
        .collect()
}

/// An invented person with an English name.
fn name_en(random: &mut Random) -> String {
    format!("{} {}", random.pick(FIRST_NAMES), random.pick(LAST_NAMES))
}

// The messages of these tests never print the content of a case.
#[cfg(test)]
mod tests {
    use super::all;
    use crate::truth::{Gate, NextResult};
    use std::collections::BTreeSet;

    #[test]
    fn every_case_is_correct_for_several_seeds() {
        for seed in [crate::SEED, 1, 2, 3, 4] {
            for (position, case) in all(seed).iter().enumerate() {
                let mistakes = case.mistakes().len();
                assert!(
                    mistakes == 0,
                    "case {position} with seed {seed} has {mistakes} mistakes"
                );
            }
        }
    }

    #[test]
    fn every_count_of_a_next_month_balances() {
        for seed in [crate::SEED, 1, 2, 3, 4] {
            for (position, case) in all(seed).iter().enumerate() {
                for next in &case.truth.next {
                    if let NextResult::Continues { counts, .. } = &next.result {
                        let ended =
                            counts.saved + counts.joined + counts.removed + counts.set_aside;
                        assert!(
                            counts.read == ended,
                            "case {position} with seed {seed} does not balance"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn each_gate_has_its_number_of_cases() {
        let cases = all(crate::SEED);
        assert!(cases.len() == 50, "there are {} cases", cases.len());
        let of = |gate: Gate| cases.iter().filter(|case| case.truth.gate == gate).count();
        let sizes = [
            Gate::OneTable,
            Gate::Cleaning,
            Gate::SeveralTables,
            Gate::People,
        ]
        .map(of);
        assert!(sizes == [15, 17, 16, 2], "the gates have {sizes:?} cases");
    }

    #[test]
    fn no_name_repeats() {
        let (cases, known) = (all(crate::SEED), crate::cases::all(crate::SEED));
        let names: BTreeSet<&str> = cases
            .iter()
            .chain(&known)
            .map(|case| case.truth.id.as_str())
            .collect();
        assert!(
            names.len() == cases.len() + known.len(),
            "two cases have the same name"
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_bytes() {
        for (position, (first, again)) in all(5).iter().zip(&all(5)).enumerate() {
            assert!(
                first.files == again.files,
                "the files of case {position} changed"
            );
            assert!(
                first.truth == again.truth,
                "the truth of case {position} changed"
            );
        }
    }
}
