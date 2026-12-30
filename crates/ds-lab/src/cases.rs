//! The cases of development.

mod cleaning;
mod json;
mod one_table;
mod open_data;
mod opened;
mod people;
mod several_tables;

use crate::case::Case;
use crate::random::Random;

/// A function that makes one case.
pub type Make = fn(&mut Random) -> Case;

/// Makes every case of development.
#[must_use]
pub fn all(seed: u64) -> Vec<Case> {
    [
        one_table::CASES,
        open_data::CASES,
        cleaning::CASES,
        several_tables::CASES,
        people::CASES,
        opened::CASES,
        json::CASES,
    ]
    .into_iter()
    .flatten()
    .map(|&(name, make)| make(&mut Random::new(seed, name)))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::all;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;

    const SAME_BYTES: &str = "34f848947d8b5250c084654f725481b86d618ea919b6fef92d02a25f578cd9e7";

    #[test]
    fn every_case_is_correct_in_itself() {
        let cases = all(crate::SEED);
        let names: BTreeSet<&str> = cases.iter().map(|case| case.truth.id.as_str()).collect();
        assert_eq!(names.len(), cases.len(), "two cases have the same name");
        assert!(cases.len() >= 36);
        for case in &cases {
            assert_eq!(case.mistakes(), Vec::<String>::new(), "{}", case.truth.id);
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_bytes() {
        for (first, again) in all(5).iter().zip(&all(5)) {
            assert_eq!(first.files, again.files);
            assert_eq!(first.truth, again.truth);
        }
    }

    #[test]
    fn every_system_gives_the_same_bytes() {
        let mut hash = Sha256::new();
        for case in all(crate::SEED) {
            for (name, bytes) in &case.files {
                hash.update(name.as_bytes());
                hash.update(bytes);
            }
        }
        let hash: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        // It changes with the cases. A difference between two systems means that they do not measure the same files.
        assert_eq!(hash, SAME_BYTES);
    }

    #[test]
    fn other_seeds_give_correct_cases_too() {
        for seed in 1..5 {
            for case in all(seed) {
                assert_eq!(
                    case.mistakes(),
                    Vec::<String>::new(),
                    "{} with seed {seed}",
                    case.truth.id
                );
            }
        }
    }
}
