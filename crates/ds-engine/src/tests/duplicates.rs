//! Rows that say the same.

use super::*;
use ds_recipe::recipe::Kept;
use std::collections::BTreeSet;

const STEP: StepId = StepId(301);

fn duplicates(columns: &[ColumnId], keep: Kept) -> Action {
    Action::Duplicates {
        columns: columns.to_vec(),
        keep,
    }
}

const ORDERS: Cells<'static> = &[
    (DATA, false, "Ana", "1", Stored::Text),
    (DATA, false, "Luis", "5", Stored::Text),
    (DATA, false, "Ana", "3", Stored::Text),
    (DATA, false, "", "3", Stored::Text),
    (DATA, false, "", "3", Stored::Number),
    (DATA, false, "Luis", "", Stored::Text),
    (DATA, false, "Ana", "3,0", Stored::Text),
    (DATA, false, "Eva", "doce", Stored::Text),
    (DATA, false, "Eva", "4", Stored::Text),
    (DATA, true, "Eva", "4", Stored::Text),
];

/// The final rows, the removed ones and the ones that wait.
fn ends(test: &Test) -> (Vec<String>, u64, u64) {
    let rows = test.rows();
    let of = |wanted: Reason| {
        let mut reasons = rows.reasons.iter();
        reasons
            .find(|(reason, _)| *reason == wanted)
            .map_or(0, |(_, rows)| *rows)
    };
    (
        test.result(),
        of(Reason::Duplicate(STEP)),
        of(Reason::Tie(STEP)),
    )
}

fn try_with(columns: &[ColumnId], keep: Kept) -> (Vec<String>, u64, u64) {
    let steps = vec![amounts(Misfits::SetAside), duplicates(columns, keep)];
    ends(&Test::new(&[ORDERS], steps, Vec::new()))
}

fn texts_of(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|&row| row.to_owned()).collect()
}

#[test]
fn one_row_of_each_key_stays() {
    // A row without a key is never a duplicate, and a row that waits for its value does not stand in for another one.
    let first = ["Ana|1.00", "Luis|5.00", "-|3.00", "-|3.00", "Eva|4.00"];
    assert_eq!(try_with(&[NAME], Kept::First {}), (texts_of(&first), 3, 0));
    let last = ["-|3.00", "-|3.00", "Luis|-", "Ana|3.00", "Eva|4.00"];
    assert_eq!(try_with(&[NAME], Kept::Last {}), (texts_of(&last), 3, 0));
}

#[test]
fn a_value_decides_which_row_stays() {
    let column = AMOUNT;
    // Two rows of Ana have the largest value and say the same. The row of Luis without a value could be the largest.
    let largest = ["Luis|5.00", "Ana|3.00", "-|3.00", "-|3.00", "Eva|4.00"];
    assert_eq!(
        try_with(&[NAME], Kept::Largest { column }),
        (texts_of(&largest), 2, 1)
    );
    let smallest = ["Ana|1.00", "Luis|5.00", "-|3.00", "-|3.00", "Eva|4.00"];
    assert_eq!(
        try_with(&[NAME], Kept::Smallest { column }),
        (texts_of(&smallest), 2, 1)
    );
}

#[test]
fn rows_with_the_same_best_value_and_other_differences_wait() {
    let column = AMOUNT;
    let rows: Cells<'_> = &[
        (DATA, false, "Ana", "3", Stored::Text),
        (DATA, false, "Luis", "3", Stored::Text),
        (DATA, false, "Eva", "", Stored::Text),
        (DATA, false, "Juan", "", Stored::Text),
    ];
    let copy = Action::Copy {
        column: AMOUNT,
        to: ds_recipe::recipe::NewColumn {
            id: ColumnId(400),
            name: "same".to_owned(),
        },
    };
    let steps = vec![
        amounts(Misfits::SetAside),
        copy,
        duplicates(&[ColumnId(400)], Kept::Largest { column }),
    ];
    let test = Test::new(&[rows], steps, Vec::new());
    let tie = Reason::Tie(StepId(302));
    assert_eq!(test.rows().reasons.last(), Some(&(tie, 2)));
    assert_eq!(test.result(), ["Eva|-|-", "Juan|-|-"]);
    let aside = taken_by(test.data.get(), &test.rows(), StepId(302)).unwrap();
    assert_eq!(aside.rows, 2);
}

#[test]
fn equal_rows_are_one_row_also_when_something_is_missing() {
    // The numbers 3 and 3,0 are the same value, and the sixth row is the only one of Luis without an amount.
    let expected = [
        "Ana|1.00",
        "Luis|5.00",
        "Ana|3.00",
        "-|3.00",
        "Luis|-",
        "Eva|4.00",
    ];
    assert_eq!(try_with(&[], Kept::First {}), (texts_of(&expected), 2, 0));
}

#[test]
fn files_are_compared_together_and_other_steps_see_the_rows_that_stay() {
    let more: Cells<'_> = &[
        (DATA, false, "ignored", "5", Stored::Text),
        (DATA, false, "ignored", "9", Stored::Text),
        (DATA, false, "ignored", "9", Stored::Text),
    ];
    let steps = vec![
        amounts(Misfits::SetAside),
        filter(false, Condition::Empty { column: AMOUNT }),
        duplicates(&[AMOUNT], Kept::Last {}),
        filter(false, Condition::NotEmpty { column: NAME }),
        duplicates(&[AMOUNT], Kept::First {}),
    ];
    let mut test = Test::new(&[ORDERS, more, more], steps, Vec::new());
    assert_eq!(test.result(), ["-|5.00", "-|9.00"]);
    let work = test.data.get();
    let (plan, rows) = (test.plan(), test.rows());
    let left = [15, 14, 13, 5, 2, 2];
    for (steps, left) in left.into_iter().enumerate() {
        let order = order(work, &plan, &rows, steps).unwrap();
        assert_eq!(order.rows, left, "after {steps} steps");
    }
    // Without the first of them, the second one compares other rows.
    test.recipe.tables[0].steps[2].off = true;
    assert_eq!(test.result(), ["-|3.00", "-|5.00", "-|9.00"]);
}

#[test]
fn a_row_that_stays_and_has_no_required_value_waits() {
    let steps = vec![
        amounts(Misfits::SetAside),
        duplicates(&[NAME], Kept::Last {}),
    ];
    let mut test = Test::new(&[ORDERS], steps, Vec::new());
    test.recipe.tables[0].required = vec![AMOUNT];
    let rows = test.rows();
    assert_eq!(rows.reasons.last(), Some(&(Reason::Required(AMOUNT), 1)));
    assert_eq!(rows.kept, 4);
}

/// Small numbers that look random and are the same in each run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

/// The places of the rows that stay, by the rules in words and without the engine.
fn expected(rows: &[(String, Option<u64>)], by_name: bool, keep: Kept) -> BTreeSet<usize> {
    let mut stay = BTreeSet::new();
    for (place, row) in rows.iter().enumerate() {
        let same = |other: &(String, Option<u64>)| {
            if by_name {
                !row.0.is_empty() && other.0 == row.0
            } else {
                other == row
            }
        };
        let group = (0..rows.len()).filter(|other| same(&rows[*other]));
        let group: Vec<usize> = group.collect();
        let value = |place: &usize| rows[*place].1;
        let best = match keep {
            Kept::First {} | Kept::Last {} => None,
            Kept::Largest { .. } => group.iter().filter_map(value).max(),
            Kept::Smallest { .. } => group.iter().filter_map(value).min(),
        };
        // Rows of a name have only the value besides it, so a tie is always between equal rows.
        let winner = match keep {
            _ if group.is_empty() => Some(place),
            Kept::Last {} => group.last().copied(),
            Kept::First {} => group.first().copied(),
            _ => group.iter().copied().find(|place| value(place) == best),
        };
        if winner == Some(place) {
            stay.insert(place);
        }
    }
    stay
}

#[test]
fn the_engine_and_the_rules_in_words_agree() {
    let mut dice = Dice(7);
    let column = AMOUNT;
    let keeps = [
        Kept::First {},
        Kept::Last {},
        Kept::Largest { column },
        Kept::Smallest { column },
    ];
    for round in 0..12 {
        let mut some = |_| {
            let name = ["", "a", "b", "c"][usize::try_from(dice.roll(4)).unwrap()];
            let amount = dice.roll(5);
            (name.to_owned(), (amount > 0).then_some(amount))
        };
        let rows: Vec<(String, Option<u64>)> = (0..12).map(&mut some).collect();
        let by_name = round % 6 < 4;
        let keep = keeps[if by_name { round % 4 } else { round % 2 }];
        let amounts_of = rows
            .iter()
            .map(|row| row.1.map(|amount| amount.to_string()));
        let texts: Vec<String> = amounts_of.map(Option::unwrap_or_default).collect();
        let cells = rows.iter().zip(&texts);
        let cells: Vec<_> = cells
            .map(|(row, text)| (DATA, false, row.0.as_str(), text.as_str(), Stored::Text))
            .collect();
        let columns: &[ColumnId] = if by_name { &[NAME] } else { &[] };
        let steps = vec![amounts(Misfits::SetAside), duplicates(columns, keep)];
        let found = Test::new(&[&cells], steps, Vec::new()).result();
        let text = |place: usize| {
            let (name, amount) = &rows[place];
            let name = if name.is_empty() { "-" } else { name };
            amount.map_or(format!("{name}|-"), |amount| format!("{name}|{amount}.00"))
        };
        let expected: Vec<String> = expected(&rows, by_name, keep)
            .into_iter()
            .map(text)
            .collect();
        assert_eq!(found, expected, "round {round}, {keep:?}");
    }
}
