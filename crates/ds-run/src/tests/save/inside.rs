//! Runs that keep the rows of the database: they add new ones, and change others by their key.

use super::{PLAIN, Saving, cells};
use crate::Difference;
use crate::save::{Decision, End, tidy};
use ds_project::runs::{Cause, Changed, Outcome};
use ds_recipe::recipe::{Action, Blanks, Key, Misfits, Others, Way};
use sqlx::ConnectOptions;
use sqlx::sqlite::SqliteConnectOptions;
use std::fs;

const ROWS: &str = "SELECT folio, cliente, printf('%.2f', importe) FROM ventas_csv ORDER BY folio";

/// The file of the next month: two rows of the last one, and two new rows.
const NEXT: &str =
    "Folio;Cliente;Importe\nA-3;Eva;3,25\nA-4;Ana;4,00\nA-5;Luz;5,00\nA-6;Leo;6,00\n";

impl Saving {
    /// A database that a run made, whose rows stay from now on. The first column names each row.
    pub(super) fn kept(way: Way) -> Self {
        let mut saving = Self::new("ventas.csv", PLAIN);
        let (table, columns) = (saving.test.recipe.tables[0].id, vec![saving.columns()[0]]);
        let key = Some(Key::Columns { columns });
        saving.test.recipe.set_key(table, key).unwrap();
        saving.saves();
        saving.test.recipe.set_way(way).expect("a database");
        saving
    }

    /// Saves, and the database had everything already.
    pub(super) fn has_all(&self) {
        let before = fs::read(&self.place).unwrap();
        let (_, result) = self.save();
        assert!(matches!(result, Ok(End::NothingNew(_))), "{result:?}");
        assert_eq!(fs::read(&self.place).unwrap(), before);
        assert_eq!(self.last().outcome, Outcome::NothingNew);
    }

    fn changed(&self) -> Changed {
        self.last().tables[0].changed.unwrap()
    }

    /// The client of a row, or nothing when the row is not there or has no client.
    fn client(&self, folio: &str) -> Option<String> {
        let sql = format!("SELECT cliente FROM ventas_csv WHERE folio = '{folio}'");
        self.rows(&sql).into_iter().flatten().next().flatten()
    }
}

#[test]
fn new_rows_join_the_ones_of_the_database() {
    let saving = Saving::kept(Way::Add);
    saving.has_all();
    // What other people write stays, also a table of their own.
    saving.change_by_hand("INSERT INTO ventas_csv VALUES ('Z-1', 'Zoe', 9.5)");
    saving.change_by_hand("CREATE TABLE mine (a TEXT)");
    saving.write("ventas.csv", NEXT);
    saving.saves();
    let expected = [
        cells(["A-1", "Ana", "1.50"]),
        cells(["A-2", "Luis", "2.00"]),
        cells(["A-3", "Eva", "3.25"]),
        cells(["A-4", "Ana", "4.00"]),
        cells(["A-5", "Luz", "5.00"]),
        cells(["A-6", "Leo", "6.00"]),
        cells(["Z-1", "Zoe", "9.50"]),
    ];
    assert_eq!(saving.rows(ROWS), expected);
    let expected = Changed {
        inserted: 2,
        there: 2,
        total: 7,
        ..Changed::default()
    };
    assert_eq!(saving.changed(), expected);
    let mine = "SELECT name FROM sqlite_schema WHERE name = 'mine'";
    assert_eq!(saving.rows(mine), [cells(["mine"])]);
    // The same files a second time, and an older file again.
    saving.has_all();
    saving.write("ventas.csv", PLAIN);
    saving.has_all();
}

#[test]
fn rows_with_other_values_wait_for_a_choice() {
    let mut saving = Saving::kept(Way::Add);
    let table = saving.test.recipe.tables[0].id;
    saving.write("ventas.csv", NEXT.replace("A-3;Eva", "A-3;Iris"));
    let columns = saving.columns();
    let example = Difference {
        key: vec![(columns[0], "A-3".to_owned())],
        column: columns[1],
        database: Some("Eva".to_owned()),
        files: Some("Iris".to_owned()),
    };
    let expected = Decision::OtherValues {
        table,
        rows: 1,
        examples: vec![example],
    };
    assert_eq!(saving.waits(), expected);
    let asked = saving.test.recipe.clone();
    saving.test.recipe.set_others(table, Others::Keep).unwrap();
    saving.saves();
    assert_eq!(saving.client("A-3").as_deref(), Some("Eva"));
    let changed = saving.changed();
    let counts = (changed.inserted, changed.updated, changed.kept);
    assert_eq!(counts, (2, 0, 1));
    saving.test.recipe = asked;
    saving
        .test
        .recipe
        .set_others(table, Others::Update)
        .unwrap();
    saving.saves();
    assert_eq!(saving.client("A-3").as_deref(), Some("Iris"));
    let changed = saving.changed();
    let counts = (changed.inserted, changed.updated, changed.kept);
    assert_eq!(counts, (0, 1, 0));
}

#[test]
fn an_empty_cell_erases_a_value_only_when_a_person_says_so() {
    let mut saving = Saving::kept(Way::Update);
    let table = saving.test.recipe.tables[0].id;
    let next = NEXT
        .replace("A-3;Eva", "A-3;")
        .replace("A-4;Ana;4,00", "A-4;Ana;4,50");
    saving.write("ventas.csv", next);
    let columns = saving.columns();
    let example = Difference {
        key: vec![(columns[0], "A-3".to_owned())],
        column: columns[1],
        database: Some("Eva".to_owned()),
        files: None,
    };
    let expected = Decision::BlankValues {
        table,
        rows: 1,
        examples: vec![example],
    };
    assert_eq!(saving.waits(), expected);
    let asked = saving.test.recipe.clone();
    saving.test.recipe.set_blanks(table, Blanks::Keep).unwrap();
    saving.saves();
    assert_eq!(saving.client("A-3").as_deref(), Some("Eva"));
    assert_eq!(saving.changed().updated, 1);
    saving.test.recipe = asked;
    saving.test.recipe.set_blanks(table, Blanks::Empty).unwrap();
    saving.saves();
    assert_eq!(saving.client("A-3"), None);
    let changed = saving.changed();
    assert_eq!((changed.updated, changed.there), (1, 3));
}

#[test]
fn a_value_that_does_not_fit_keeps_the_one_of_the_database() {
    let mut saving = Saving::kept(Way::Update);
    let steps = &mut saving.test.recipe.tables[0].steps;
    for step in steps {
        if let Action::SetType { misfits, .. } = &mut step.action {
            *misfits = Misfits::Empty;
        }
    }
    let next = NEXT.replace("3,25", "tres").replace("A-4;Ana", "A-4;Iris");
    saving.write("ventas.csv", next);
    saving.saves();
    let expected = [
        cells(["A-1", "Ana", "1.50"]),
        cells(["A-2", "Luis", "2.00"]),
        cells(["A-3", "Eva", "3.25"]),
        cells(["A-4", "Iris", "4.00"]),
        cells(["A-5", "Luz", "5.00"]),
        cells(["A-6", "Leo", "6.00"]),
    ];
    assert_eq!(saving.rows(ROWS), expected);
    let changed = saving.changed();
    assert_eq!((changed.updated, changed.unsaid), (1, 1));
}

#[test]
fn values_that_somebody_wrote_later_are_not_lost_without_a_question() {
    let mut saving = Saving::kept(Way::Update);
    let table = saving.test.recipe.tables[0].id;
    saving.change_by_hand("UPDATE ventas_csv SET cliente = 'Eva Luna' WHERE folio = 'A-3'");
    saving.write("ventas.csv", NEXT);
    let decision = saving.waits();
    let is_right =
        matches!(decision, Decision::Overwrites { table: found, rows: 1, .. } if found == table);
    assert!(is_right, "{decision:?}");
    // The answer is only good for the database that the person saw.
    assert!(saving.accepted.accept(&decision));
    saving.change_by_hand("UPDATE ventas_csv SET cliente = 'Ana Sol' WHERE folio = 'A-4'");
    let decision = saving.waits();
    let is_right = matches!(decision, Decision::Overwrites { rows: 2, .. });
    assert!(is_right, "{decision:?}");
    saving.accepts(&decision);
    assert_eq!(saving.client("A-3").as_deref(), Some("Eva"));
    // Rows that only the database has are nobody's question.
    saving.change_by_hand("INSERT INTO ventas_csv VALUES ('Z-1', 'Zoe', 9.5)");
    saving.write("ventas.csv", format!("{NEXT}A-7;Sol;7,00\n"));
    saving.saves();
    assert_eq!(saving.client("Z-1").as_deref(), Some("Zoe"));
}

#[test]
fn a_database_with_another_form_is_only_made_again_after_an_answer() {
    let mut saving = Saving::kept(Way::Add);
    let table = saving.test.recipe.tables[0].id;
    saving.change_by_hand("ALTER TABLE ventas_csv ADD COLUMN nota TEXT");
    saving.write("ventas.csv", NEXT);
    let decision = saving.waits();
    let is_right = matches!(
        decision,
        Decision::Structure { table: Some(found), longer: None, .. } if found == table
    );
    assert!(is_right, "{decision:?}");
    saving.accepts(&decision);
    assert_eq!(saving.client("A-1"), None);
    assert_eq!(saving.client("A-6").as_deref(), Some("Leo"));
    // A name of a table that changes in the recipe is another table for the ones who read the database.
    saving.test.recipe.tables[0].name = "Pagos".to_owned();
    let decision = saving.waits();
    let is_right = matches!(decision, Decision::Structure { .. });
    assert!(is_right, "{decision:?}");
}

#[test]
fn numbers_that_the_database_would_round_never_join_it() {
    let saving = Saving::kept(Way::Add);
    let column = saving.columns()[2];
    let next = format!("{NEXT}A-7;Sol;12345678901234567,25\n");
    saving.write("ventas.csv", next);
    let decision = saving.waits();
    let is_right = matches!(
        decision,
        Decision::Structure { longer: Some(found), .. } if found == column
    );
    assert!(is_right, "{decision:?}");
}

#[test]
fn a_crash_after_the_rows_are_there_is_a_saved_run() {
    let saving = Saving::kept(Way::Add);
    let mut before = saving.last();
    saving.write("ventas.csv", NEXT);
    saving.saves();
    // One run ended after the rows were there, and before it knew the mark of the new database.
    let mut record = saving.last();
    assert!(record.number.is_some());
    record.outcome = Outcome::Started;
    (record.mark, record.ended) = (None, None);
    saving.runs.start(&record).unwrap();
    // The other one ended before them, so the database has the number of a later run.
    before.outcome = Outcome::Started;
    (before.mark, before.ended) = (None, None);
    saving.runs.start(&before).unwrap();
    tidy(&saving.runs).unwrap();
    let last = saving.runs.last(2).unwrap();
    let ends: Vec<_> = last
        .iter()
        .map(|(_, run)| (run.outcome, run.cause))
        .collect();
    let failed = (Outcome::Failed, Some(Cause::Program));
    assert_eq!(ends, [failed, (Outcome::Saved, None)]);
    saving.write("ventas.csv", format!("{NEXT}A-7;Sol;7,00\n"));
    saving.saves();
    assert_eq!(saving.changed().inserted, 1);
}

#[test]
fn a_program_with_the_database_open_sees_the_new_rows() {
    let saving = Saving::kept(Way::Add);
    saving.change_by_hand("PRAGMA journal_mode = WAL");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let count = "SELECT count(*) FROM ventas_csv";
    let options = SqliteConnectOptions::new().filename(&saving.place);
    let mut reader = runtime.block_on(options.connect()).unwrap();
    let mut counted = || -> i64 {
        let query = sqlx::query_scalar(count);
        runtime.block_on(query.fetch_one(&mut reader)).unwrap()
    };
    assert_eq!(counted(), 4);
    saving.write("ventas.csv", NEXT);
    saving.saves();
    assert_eq!(counted(), 6);
}

#[test]
fn a_database_that_is_gone_is_made_again() {
    let saving = Saving::kept(Way::Update);
    fs::remove_file(&saving.place).unwrap();
    saving.write("ventas.csv", NEXT);
    saving.saves();
    assert_eq!(saving.rows(ROWS).len(), 4);
    assert_eq!(saving.last().tables[0].changed, None);
}
