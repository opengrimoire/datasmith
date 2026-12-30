//! Runs that keep the rows of a database whose table has no key of its own.

use super::{PLAIN, Saving, cells};
use crate::compare::Accepted;
use crate::save::{Decision, tidy};
use ds_project::runs::{Cause, Outcome};
use ds_recipe::ids::ColumnId;
use ds_recipe::recipe::{Action, Case, Clean, Kept, Key, NewColumn, Way};
use std::fs;

/// The file of the next month, with only new rows.
const LATER: &str = "Folio;Cliente;Importe\nA-5;Luz;5,00\nA-6;Leo;6,00\n";

/// A file with two rows of the last one, and two new rows.
const MIXED: &str =
    "Folio;Cliente;Importe\nA-3;Eva;3,25\nA-4;Ana;4,00\nA-5;Luz;5,00\nA-6;Leo;6,00\n";

impl Saving {
    /// A database whose rows have a number, and stay from now on.
    pub(super) fn numbered(way: Way) -> Self {
        let mut saving = Self::new("ventas.csv", PLAIN);
        let recipe = &mut saving.test.recipe;
        let id = ColumnId(recipe.take_id());
        let column = NewColumn {
            id,
            name: "Número".to_owned(),
        };
        let key = Some(Key::Generated { column });
        recipe.set_key(recipe.tables[0].id, key).unwrap();
        saving.saves();
        saving.test.recipe.set_way(way).expect("a database");
        saving
    }

    fn numbers(&self) -> Vec<String> {
        let sql = "SELECT numero || ' ' || folio FROM ventas_csv ORDER BY numero";
        let rows = self.rows(sql).into_iter().flatten().flatten();
        rows.collect()
    }

    /// The rows of the file, how many are there, and if it was loaded before, as the run asks about them.
    fn asks(&self) -> (Decision, [u64; 2], bool) {
        let decision = self.waits();
        let Decision::RowsThere {
            rows,
            there,
            was_loaded,
            ..
        } = decision
        else {
            panic!("{decision:?}")
        };
        (decision, [rows, there], was_loaded)
    }

    fn inserted_and_there(&self) -> [u64; 2] {
        let changed = self.last().tables[0].changed.unwrap();
        [changed.inserted, changed.there]
    }
}

#[test]
fn new_rows_get_the_next_numbers() {
    for way in [Way::Add, Way::Update] {
        let saving = Saving::numbered(way);
        saving.has_all();
        saving.change_by_hand("INSERT INTO ventas_csv VALUES (50, 'Z-1', 'Zoe', 9.5)");
        saving.write("ventas.csv", LATER);
        saving.saves();
        assert_eq!(saving.inserted_and_there(), [2, 0]);
        let expected = [
            "1 A-1", "2 A-2", "3 A-3", "4 A-4", "50 Z-1", "51 A-5", "52 A-6",
        ];
        assert_eq!(saving.numbers(), expected);
        // The same files a second time, and an older file again.
        saving.has_all();
        saving.write("ventas.csv", PLAIN);
        saving.has_all();
        // A number that the app gave never names another row.
        saving.change_by_hand("DELETE FROM ventas_csv WHERE numero > 4");
        let last = "Folio;Cliente;Importe\nA-7;Sol;7,00\nA-8;Eva;8,00\n";
        saving.write("ventas.csv", last);
        saving.saves();
        assert_eq!(saving.numbers()[4..], ["53 A-7", "54 A-8"]);
    }
}

#[test]
fn rows_that_can_be_there_need_an_answer() {
    let mut saving = Saving::numbered(Way::Add);
    saving.write("ventas.csv", MIXED);
    let (decision, counts, was_loaded) = saving.asks();
    assert_eq!((counts, was_loaded), ([4, 2], false));

    // Only the ones that are not there.
    assert!(saving.accepted.leave_out(&decision));
    saving.saves();
    assert_eq!(saving.inserted_and_there(), [2, 2]);
    let expected = ["1 A-1", "2 A-2", "3 A-3", "4 A-4", "5 A-5", "6 A-6"];
    assert_eq!(saving.numbers(), expected);
    saving.accepted = Accepted::default();
    saving.has_all();

    // All of them, because they are other sales with the same values.
    let mut saving = Saving::numbered(Way::Add);
    saving.write("ventas.csv", MIXED);
    let (decision, ..) = saving.asks();
    assert!(saving.accepted.leave_out(&decision));
    assert!(saving.accepted.accept(&decision));
    saving.saves();
    assert_eq!(saving.inserted_and_there(), [4, 0]);
    assert_eq!(saving.numbers()[4..], ["5 A-3", "6 A-4", "7 A-5", "8 A-6"]);
    saving.has_all();
}

#[test]
fn equal_rows_of_a_file_are_counted() {
    let mut saving = Saving::numbered(Way::Add);
    let twice = "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-1;Ana;1,50\nA-1;Ana;1,50\n";
    saving.write("ventas.csv", twice);
    let (decision, counts, _) = saving.asks();
    assert_eq!(counts, [3, 1]);
    assert!(saving.accepted.leave_out(&decision));
    saving.saves();
    assert_eq!(saving.numbers()[4..], ["5 A-1", "6 A-1"]);
}

#[test]
fn a_file_whose_rows_were_all_left_out_counts_as_loaded() {
    let mut saving = Saving::numbered(Way::Add);
    let part = "Folio;Cliente;Importe\nA-2;Luis;2,00\nA-4;Ana;4,00\n";
    saving.write("ventas.csv", part);
    let (decision, counts, _) = saving.asks();
    assert_eq!(counts, [2, 2]);
    assert!(saving.accepted.leave_out(&decision));
    saving.has_all();
    saving.accepted = Accepted::default();
    saving.has_all();
    saving.write("ventas.csv", LATER);
    saving.saves();
    saving.write("ventas.csv", part);
    saving.has_all();
}

#[test]
fn a_loaded_file_that_gives_other_rows_needs_an_answer() {
    let mut saving = Saving::numbered(Way::Add);
    let recipe = &mut saving.test.recipe;
    let table = recipe.tables[0].id;
    let columns = Vec::new();
    let keep = Kept::First {};
    // The file has no equal rows, so the step changes nothing.
    recipe
        .add_step(table, Action::Duplicates { columns, keep })
        .unwrap();
    saving.has_all();
    // Without equal rows, a new file only gives what is not there, and nobody is asked.
    saving.write("ventas.csv", MIXED);
    saving.saves();
    assert_eq!(saving.inserted_and_there(), [2, 2]);
    // The steps now give other values, and the database would keep both.
    let client = saving.columns()[1];
    let recipe = &mut saving.test.recipe;
    let how = Clean {
        spaces: false,
        accents: false,
        case: Some(Case::Upper),
    };
    let columns = vec![client];
    recipe
        .add_step(table, Action::Clean { columns, how })
        .unwrap();
    let (decision, counts, was_loaded) = saving.asks();
    assert_eq!((counts, was_loaded), ([4, 0], true));
    assert!(saving.accepted.leave_out(&decision));
    saving.saves();
    assert_eq!(saving.inserted_and_there(), [4, 0]);
}

#[test]
fn an_older_copy_of_the_database_gets_the_rows_that_it_does_not_have() {
    let saving = Saving::numbered(Way::Add);
    let copy = fs::read(&saving.place).unwrap();
    saving.write("ventas.csv", LATER);
    saving.saves();
    let all = saving.numbers();
    fs::write(&saving.place, copy).unwrap();
    saving.saves();
    assert_eq!(saving.numbers(), all);
    saving.has_all();
}

#[test]
fn a_crash_does_not_change_which_files_are_loaded() {
    // The run ended just after the rows were there, or just before.
    for has_rows in [true, false] {
        let saving = Saving::numbered(Way::Add);
        let old = fs::read(&saving.place).unwrap();
        saving.write("ventas.csv", LATER);
        saving.saves();
        let all = saving.numbers();
        let (id, mut record) = saving.runs.last(1).unwrap().remove(0);
        record.outcome = Outcome::Started;
        (record.mark, record.ended) = (None, None);
        saving.runs.write(&id, &record).unwrap();
        if !has_rows {
            fs::write(&saving.place, old).unwrap();
        }
        tidy(&saving.runs).unwrap();
        if has_rows {
            assert_eq!(saving.last().outcome, Outcome::Saved);
            saving.has_all();
        } else {
            assert_eq!(saving.last().cause, Some(Cause::Program));
            saving.saves();
        }
        assert_eq!(saving.numbers(), all);
    }
}

#[test]
fn a_copy_of_the_position_of_a_row_is_no_key() {
    let mut saving = Saving::numbered(Way::Add);
    let recipe = &mut saving.test.recipe;
    let table = recipe.tables[0].id;
    let area = &mut recipe.sources[0].areas[0];
    area.positions = vec![area.columns[0].id];
    let first = saving.columns()[0];
    let recipe = &mut saving.test.recipe;
    let id = ColumnId(recipe.take_id());
    let to = NewColumn {
        id,
        name: "Copia".to_owned(),
    };
    recipe
        .add_step(table, Action::Copy { column: first, to })
        .unwrap();
    let key = Some(Key::Columns { columns: vec![id] });
    recipe.set_key(table, key).unwrap();
    assert_eq!(saving.waits(), Decision::NeedsKey { table });
}

#[test]
fn a_table_that_joins_rows_of_files_needs_a_key() {
    let mut saving = Saving::numbered(Way::Add);
    let client = saving.columns()[1];
    let recipe = &mut saving.test.recipe;
    let table = recipe.tables[0].id;
    let (columns, keep) = (vec![client], Kept::First {});
    recipe
        .add_step(table, Action::Duplicates { columns, keep })
        .unwrap();
    assert_eq!(saving.waits(), Decision::NeedsKey { table });
    // A database that is made again has no old rows.
    saving
        .test
        .recipe
        .set_way(Way::Replace)
        .expect("a database");
    saving.saves();
    assert_eq!(saving.numbers(), ["1 A-1", "2 A-2", "3 A-3"]);
}

#[test]
fn a_database_that_no_run_knows_is_only_made_again() {
    let mut saving = Saving::numbered(Way::Add);
    saving.write("ventas.csv", LATER);
    saving.change_by_hand("PRAGMA user_version = 7");
    let Decision::Destination { mark, changed, .. } = saving.waits() else {
        panic!("another decision")
    };
    assert!(changed);
    saving.accepted.database = Some(mark);
    saving.saves();
    assert!(saving.last().tables[0].new_numbers);
    assert_eq!(saving.numbers(), ["1 A-5", "2 A-6"]);
    saving.write("ventas.csv", PLAIN);
    saving.saves();
    assert_eq!(saving.numbers()[2..], ["3 A-1", "4 A-2", "5 A-3", "6 A-4"]);
}

#[test]
fn a_table_without_any_key_gets_new_rows_too() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    saving.test.recipe.set_way(Way::Add).expect("a database");
    saving.has_all();
    saving.write("ventas.csv", LATER);
    saving.saves();
    saving.has_all();
    let count = saving.rows("SELECT CAST(count(*) AS TEXT) FROM ventas_csv");
    assert_eq!(count, [cells(["6"])]);
}

#[test]
fn a_row_that_did_not_change_keeps_its_number_in_a_new_database() {
    let saving = Saving::numbered(Way::Replace);
    assert_eq!(saving.numbers(), ["1 A-1", "2 A-2", "3 A-3", "4 A-4"]);
    // A new row comes first, one is gone and another one has a new value.
    let changed = PLAIN.replace("Importe\n", "Importe\nA-0;Leo;6,00\n");
    let changed = changed.replace("A-4;Ana;", "A-4;Eva;");
    let lines = changed.lines().filter(|line| !line.starts_with("A-2"));
    saving.write("ventas.csv", lines.collect::<Vec<_>>().join("\n"));
    saving.saves();
    assert_eq!(saving.numbers(), ["1 A-1", "3 A-3", "5 A-0", "6 A-4"]);
    assert!(!saving.last().tables[0].new_numbers);
    // Numbers of rows that are gone are never used again.
    saving.write("ventas.csv", PLAIN);
    saving.saves();
    assert_eq!(saving.numbers(), ["1 A-1", "3 A-3", "7 A-2", "8 A-4"]);
    assert_eq!(saving.last().loaded[0].highest, 8);
}

#[test]
fn another_name_of_a_column_changes_no_number() {
    let mut saving = Saving::numbered(Way::Replace);
    let column = saving.columns()[2];
    let recipe = &mut saving.test.recipe;
    let (table, name) = (recipe.tables[0].id, "Total".to_owned());
    recipe
        .add_step(table, Action::Rename { column, name })
        .unwrap();
    saving.write("ventas.csv", PLAIN.replace("A-1;", "A-9;"));
    saving.saves();
    assert_eq!(saving.numbers(), ["2 A-2", "3 A-3", "4 A-4", "5 A-9"]);
    assert!(!saving.last().tables[0].new_numbers);
}

#[test]
fn other_columns_give_all_rows_a_new_number() {
    let mut saving = Saving::numbered(Way::Replace);
    let column = saving.columns()[1];
    let recipe = &mut saving.test.recipe;
    let table = recipe.tables[0].id;
    let columns = vec![column];
    recipe.add_step(table, Action::Remove { columns }).unwrap();
    saving.saves();
    assert_eq!(saving.numbers(), ["5 A-1", "6 A-2", "7 A-3", "8 A-4"]);
    assert!(saving.last().tables[0].new_numbers);
    // The next run knows these numbers.
    saving.write("ventas.csv", LATER.replace("A-5;Luz;5,00", "A-1;Ana;1,50"));
    saving.test.recipe.set_way(Way::Update).expect("a database");
    saving
        .test
        .recipe
        .set_way(Way::Replace)
        .expect("a database");
    saving.saves();
    let numbers = saving.numbers();
    assert_eq!(numbers.last().map(String::as_str), Some("9 A-6"));
    assert!(!saving.last().tables[0].new_numbers);
}

#[test]
fn a_database_that_somebody_changed_gives_no_number_two_times() {
    let changes = [
        ("INSERT INTO ventas_csv VALUES (50, 'Z-1', 'Zoe', 9.5)", 50),
        ("ALTER TABLE ventas_csv DROP COLUMN cliente", 4),
        ("ALTER TABLE ventas_csv RENAME COLUMN numero TO other", 4),
        ("DROP TABLE ventas_csv", 4),
    ];
    for (sql, highest) in changes {
        let mut saving = Saving::numbered(Way::Replace);
        saving.change_by_hand(sql);
        saving.write("ventas.csv", PLAIN.replace("A-1;", "A-9;"));
        let Decision::Destination { mark, changed, .. } = saving.waits() else {
            panic!("another decision")
        };
        assert!(changed);
        saving.accepted.database = Some(mark);
        saving.saves();
        let has_known = highest == 50;
        let expected = if has_known {
            ["2 A-2", "3 A-3", "4 A-4", "51 A-9"]
        } else {
            ["5 A-9", "6 A-2", "7 A-3", "8 A-4"]
        };
        assert_eq!(saving.numbers(), expected, "{sql}");
        assert_eq!(saving.last().tables[0].new_numbers, !has_known, "{sql}");
    }
}

#[test]
fn numbers_stay_after_a_run_that_added_rows() {
    let mut saving = Saving::numbered(Way::Add);
    saving.write("ventas.csv", LATER);
    saving.saves();
    // Now only the rows of the last file are wanted.
    saving
        .test
        .recipe
        .set_way(Way::Replace)
        .expect("a database");
    saving.write("ventas.csv", format!("{LATER}A-7;Eva;7,00\n"));
    saving.saves();
    assert_eq!(saving.numbers(), ["5 A-5", "6 A-6", "7 A-7"]);
}

#[test]
fn rows_that_a_step_joined_keep_their_number_too() {
    let mut saving = Saving::numbered(Way::Replace);
    let client = saving.columns()[1];
    let recipe = &mut saving.test.recipe;
    let table = recipe.tables[0].id;
    let (columns, keep) = (vec![client], Kept::First {});
    recipe
        .add_step(table, Action::Duplicates { columns, keep })
        .unwrap();
    saving.saves();
    assert_eq!(saving.numbers(), ["1 A-1", "2 A-2", "3 A-3"]);
    saving.write(
        "ventas.csv",
        PLAIN.replace("Importe\n", "Importe\nA-0;Leo;6,00\n"),
    );
    saving.saves();
    assert_eq!(saving.numbers(), ["1 A-1", "2 A-2", "3 A-3", "5 A-0"]);
}
