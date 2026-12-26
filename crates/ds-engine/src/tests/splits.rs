//! Columns that move to a table of their own.

use super::*;
use crate::quote;
use crate::splits::{Exceptions, split};
use ds_recipe::recipe::{Conflicts, NewColumn, Separator, Side};
use std::collections::BTreeSet;

const CUSTOMER: ColumnId = ColumnId(402);
const CITY: ColumnId = ColumnId(400);
const PHONE: ColumnId = ColumnId(401);

/// Orders with the name, the city and the phone of the customer.
const ORDERS: Cells<'static> = &[
    (DATA, false, "", "Ana,Lima,01", Stored::Text),
    (DATA, false, "", "Luis,Cusco,02", Stored::Text),
    (DATA, false, "", "Ana,Tacna,09", Stored::Text),
    (DATA, false, "", "Ana,Lima,01", Stored::Text),
    (DATA, false, "", "Luis,Cusco,", Stored::Text),
    (DATA, false, "", ",Puno,05", Stored::Text),
    (DATA, false, "", "", Stored::Text),
    (DATA, false, "", "Eva,,", Stored::Text),
    (DATA, true, "", "Eva,Piura,07", Stored::Text),
];

/// The table with its city and phone in a table for each name.
fn customers(files: &[Cells<'_>], conflicts: Option<Conflicts>) -> (Test, StepId) {
    let new = |id, name: &str| NewColumn {
        id,
        name: name.to_owned(),
    };
    let cut = Action::Cut {
        column: AMOUNT,
        at: Separator::Comma,
        from: Side::Start,
        to: vec![
            new(CUSTOMER, "Customer"),
            new(CITY, "City"),
            new(PHONE, "Phone"),
        ],
    };
    let mut test = Test::new(files, vec![cut], Vec::new());
    let moved = [CITY, PHONE];
    let recipe = &mut test.recipe;
    recipe
        .split(
            TABLE,
            "Customers".to_owned(),
            vec![CUSTOMER],
            moved.to_vec(),
        )
        .unwrap();
    let step = recipe.tables[0].steps.last().unwrap().id;
    if let Some(choice) = conflicts {
        recipe.set_conflicts(TABLE, step, choice).unwrap();
    }
    test.checked = check(&test.recipe).unwrap();
    (test, step)
}

/// The rows of the new table, the exceptions, and the rows of the old one that wait.
fn parts(files: &[Cells<'_>], conflicts: Option<Conflicts>) -> (Vec<String>, Exceptions, [u64; 2]) {
    let (test, step) = customers(files, conflicts);
    let work = test.data.get();
    let (made, exceptions) = split(work, &test.plan(), step).unwrap();
    let sql = format!(
        "SELECT concat_ws('|', coalesce(c0, '-'), coalesce(c1, '-'), coalesce(c2, '-')) FROM {} ORDER BY position",
        quote::name(&made.base)
    );
    let mut read = work.connection().prepare(&sql).unwrap();
    let rows = read.query_map([], |row| row.get(0)).unwrap();
    let rows = rows.collect::<Result<_, _>>().unwrap();
    let taken = test.rows();
    let of = |wanted: Reason| {
        let mut reasons = taken.reasons.iter();
        reasons
            .find(|(reason, _)| *reason == wanted)
            .map_or(0, |(_, rows)| *rows)
    };
    (
        rows,
        exceptions,
        [of(Reason::Conflict(step)), of(Reason::NoKey(step))],
    )
}

const FOUND: Exceptions = Exceptions {
    conflicts: 1,
    without_key: 1,
    filled: 1,
};

#[test]
fn each_key_has_one_row_with_its_most_common_values() {
    let rows = ["Ana|Lima|01", "Luis|Cusco|02", "Eva|-|-"].map(str::to_owned);
    // Without a decision nothing goes away without a word, so the other values wait.
    for conflicts in [None, Some(Conflicts::SetAside)] {
        assert_eq!(parts(&[ORDERS], conflicts), (rows.to_vec(), FOUND, [1, 1]));
    }
    let common = Some(Conflicts::MostCommon);
    assert_eq!(parts(&[ORDERS], common), (rows.to_vec(), FOUND, [0, 1]));
}

#[test]
fn values_that_differ_come_from_one_row() {
    // The most common city is Lima and the most common phone is 09, but no row says both.
    let orders: Cells<'_> = &[
        (DATA, false, "", "Ana,Lima,01", Stored::Text),
        (DATA, false, "", "Ana,Tacna,09", Stored::Text),
        (DATA, false, "", "Ana,Lima,02", Stored::Text),
        (DATA, false, "", "Ana,Cusco,09", Stored::Text),
        (DATA, false, "", "Ana,Tacna,09", Stored::Text),
        (DATA, false, "", "Ana,Lima,03", Stored::Text),
    ];
    let rows = |conflicts| parts(&[orders], Some(conflicts)).0;
    assert_eq!(rows(Conflicts::MostCommon), ["Ana|Tacna|09"]);
    assert_eq!(rows(Conflicts::Last), ["Ana|Lima|03"]);
}

#[test]
fn the_first_values_win_a_tie_and_the_last_ones_can_be_in_another_file() {
    let more: Cells<'_> = &[
        (DATA, false, "", "Ana,Piura,08", Stored::Text),
        (DATA, false, "", "Ana,,", Stored::Text),
    ];
    let first: Cells<'_> = &[(DATA, false, "", "Ana,Tacna,01", Stored::Text)];
    let rows = |conflicts| parts(&[first, more], Some(conflicts)).0;
    assert_eq!(rows(Conflicts::MostCommon), ["Ana|Tacna|01"]);
    // An empty cell says nothing, so it is not the last value.
    assert_eq!(rows(Conflicts::Last), ["Ana|Piura|08"]);
}

#[test]
fn each_row_of_the_new_table_knows_its_old_rows() {
    let (test, step) = customers(&[ORDERS, ORDERS], None);
    let work = test.data.get();
    let (made, _) = split(work, &test.plan(), step).unwrap();
    let sql = format!(
        "SELECT CAST(part AS UBIGINT), CAST(origin AS UBIGINT), CAST({} AS UBIGINT) FROM {} ORDER BY position",
        made.made,
        quote::name(&made.lineage)
    );
    let mut read = work.connection().prepare(&sql).unwrap();
    let rows = read
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap();
    let rows: BTreeSet<(u64, u64, u64)> = rows.collect::<Result<_, _>>().unwrap();
    let one = [(0, 0), (1, 1), (2, 0), (3, 0), (4, 1), (7, 2)];
    let both = (0..2).flat_map(|part| one.map(|(row, made)| (part, row, made)));
    assert_eq!(rows, both.collect());
}

#[test]
fn a_file_without_rows_gives_an_empty_table() {
    let (rows, exceptions, taken) = parts(&[&[]], None);
    assert_eq!((rows, taken), (Vec::new(), [0, 0]));
    assert!(exceptions.is_empty());
}
