//! A check before a run: it says what the run would do, and changes nothing.

use super::*;
use crate::save::{Trial, check};

impl Saving {
    fn check(&self) -> Trial {
        let work = self.test.work.another().unwrap();
        let run = Run::new(&work);
        let place: Place = self.place.clone().into();
        let target = Target {
            place: &place,
            password: &self.password,
            beside: &self.place,
            runs: &self.runs,
            accepted: &self.accepted,
            language: Language::English,
        };
        let snapshot = self.test.snapshot();
        let trial = run.work(|run| check(run, &work, &snapshot, context(), target));
        self.is_clean();
        trial.unwrap()
    }

    fn records(&self) -> usize {
        self.runs.last(usize::MAX).unwrap().len()
    }
}

#[test]
fn a_check_says_what_a_run_would_save_and_writes_nothing() {
    let saving = Saving::new("ventas.csv", PLAIN);
    let Trial::Ready(tables) = saving.check() else {
        panic!("it is not ready")
    };
    let [(_, count)] = &tables[..] else {
        panic!("one table")
    };
    assert_eq!(count.rows, 4);
    assert!(!saving.place.exists());
    assert_eq!(saving.records(), 0);
    // The run after the check is the same as without it.
    saving.saves();
    assert_eq!(saving.records(), 1);
}

#[test]
fn a_check_finds_the_question_of_a_run_and_leaves_the_database_and_the_records() {
    let saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    saving.change_by_hand("CREATE TABLE mine (a TEXT)");
    let before = fs::read(&saving.place).unwrap();
    let Trial::Waits(Decision::Destination { changed, .. }) = saving.check() else {
        panic!("another end")
    };
    assert!(changed);
    assert_eq!(fs::read(&saving.place).unwrap(), before);
    assert_eq!(saving.records(), 1);
    assert_eq!(saving.last().outcome, Outcome::Saved);
}

#[test]
fn a_check_of_a_file_with_fewer_columns_waits_as_the_run_does() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.learns();
    saving.write("ventas.csv", "Folio;Cliente\nA-1;Ana\nA-2;Luis\n");
    let before = fs::read(&saving.place).unwrap();
    let Trial::Waits(decision) = saving.check() else {
        panic!("it does not wait")
    };
    assert!(
        matches!(decision, Decision::NoColumns { .. }),
        "{decision:?}"
    );
    assert_eq!(fs::read(&saving.place).unwrap(), before);
    assert_eq!(saving.records(), 1);
}
