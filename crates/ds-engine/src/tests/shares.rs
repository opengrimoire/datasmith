//! What the steps did with the rows of each file, when one table has files below each other.

use super::lookup::{CITIES, LOOKUP, cities, integer, text, with_other};
use super::*;
use crate::share::{Share, shares};
use ds_recipe::recipe::Kept;

const ROWS: Cells<'static> = &[
    (DATA, false, "Lima", "1", Stored::Text),
    (DATA, false, "Lima", "1", Stored::Text),
    (DATA, false, "Cusco", "doce", Stored::Text),
    (RowKind::Total, false, "Total", "9", Stored::Number),
    (DATA, false, "Quito", "x", Stored::Text),
    (DATA, false, "", "y", Stored::Text),
    (DATA, false, "Lima", "4", Stored::Text),
];

/// The table as three files with rows, and one without them: 4, 0, 2 and 1.
fn measured(test: &Test) -> Vec<Share> {
    let files = (0, [4, 0, 2, 1].as_slice());
    shares(
        test.data.get(),
        &test.plan(),
        &test.rows(),
        files,
        &[AMOUNT],
    )
    .unwrap()
}

/// Rows, rows that arrive, rows that count and cells that do not fit.
fn numbers(share: &Share) -> [u64; 4] {
    let misfits = share.misfits.iter().map(|(_, cells)| cells).sum();
    [share.rows, share.arrived, share.seen, misfits]
}

#[test]
fn each_file_has_its_own_share() {
    let test = Test::new(&[ROWS], vec![amounts(Misfits::Empty)], Vec::new());
    let found = measured(&test);
    // A total is not a row of data, and an empty cell instead of the text does not take the row.
    let expected = [[3, 3, 3, 1], [0; 4], [2, 2, 2, 2], [1, 1, 1, 0]];
    assert_eq!(found.iter().map(numbers).collect::<Vec<_>>(), expected);

    let test = Test::new(&[ROWS], vec![amounts(Misfits::SetAside)], Vec::new());
    let found = measured(&test);
    let expected = [[3, 2, 3, 1], [0; 4], [2, 0, 2, 2], [1, 1, 1, 0]];
    assert_eq!(found.iter().map(numbers).collect::<Vec<_>>(), expected);
    let reason = Reason::Misfit(StepId(300), Misfits::SetAside);
    assert!(found[2].taken.contains(&(reason, 2)));
}

#[test]
fn a_row_that_says_the_same_arrives_and_a_filtered_one_does_not() {
    let duplicates = Action::Duplicates {
        columns: vec![NAME, AMOUNT],
        keep: Kept::First {},
    };
    let there = filter(true, Condition::NotEmpty { column: NAME });
    let actions = vec![amounts(Misfits::Empty), there, duplicates];
    let found = measured(&Test::new(&[ROWS], actions, Vec::new()));
    let expected = [[3, 3, 2, 1], [0; 4], [2, 1, 1, 1], [1, 1, 1, 0]];
    assert_eq!(found.iter().map(numbers).collect::<Vec<_>>(), expected);
}

#[test]
fn rows_without_a_partner_are_counted_for_their_file() {
    let test = with_other(&[ROWS], &[text(), integer()], CITIES, vec![cities()]);
    let found = measured(&test);
    let alone: Vec<_> = found.iter().map(|share| share.alone.clone()).collect();
    assert_eq!(alone[1], []);
    assert_eq!(alone[2], [(LOOKUP, 2)]);
    assert_eq!(alone[3], []);
}

#[test]
fn files_that_are_not_the_whole_table_are_refused() {
    let test = Test::new(&[ROWS], vec![amounts(Misfits::Empty)], Vec::new());
    let files = (0, [4, 2].as_slice());
    assert!(
        shares(
            test.data.get(),
            &test.plan(),
            &test.rows(),
            files,
            &[AMOUNT]
        )
        .is_err()
    );
}
