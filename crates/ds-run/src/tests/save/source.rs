//! Runs that read the tables of a real Postgres server. Without one, these tests do nothing.

use super::{PROJECT, Saving, cells};
use crate::RunError;
use crate::copies::{forget_copy, tidy_copies};
use crate::files::{FileTables, Opened};
use crate::run::Run;
use crate::save::{Decision, End};
use crate::tests::Test;
use ds_import::Limits;
use ds_postgres::testing::Database;
use ds_postgres::{Password, PostgresError, Refusal};
use ds_project::runs::Cause;
use ds_recipe::check::ColumnType;
use ds_recipe::place::Server;
use ds_recipe::recipe::Way;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

const SHOP: &str = "
    CREATE TABLE clients (code text PRIMARY KEY, name text, credit numeric(38, 2));
    INSERT INTO clients VALUES
        ('C-1', 'Ana', 123456789012345678901234567890123456.78), ('C-2', 'Luis', 7.5), ('C-3', 'Total', NULL);";
const ROWS: &str = "SELECT code, name, credit FROM clients ORDER BY code";

fn make(database: &Database, sql: &str) {
    database.run(&format!("SET search_path = public; {sql}"));
}

impl Test {
    /// A new job, which can ask the servers with this password.
    fn job(&self, password: &Password) -> Run {
        let password = password.clone();
        let passwords = Arc::new(move |_: &Server| password.clone());
        Run::new(&self.work).with_servers(PROJECT.to_owned(), passwords)
    }

    fn reads(&self, run: &Run, server: &Server) -> Result<FileTables, RunError> {
        Opened::of_server(run, server, Limits::default())?.tables(&self.work)
    }

    /// The copies of servers in the folder of the project.
    fn copies(&self) -> Vec<PathBuf> {
        let files = fs::read_dir(self.folder.path()).unwrap();
        let paths = files.map(|file| file.unwrap().path());
        let is_copy = |path: &PathBuf| path.to_str().unwrap().contains("server-");
        paths.filter(is_copy).collect()
    }
}

/// A project whose source is the server.
fn project(database: &Database) -> Saving {
    let mut test = Test::new();
    let run = test.job(&database.password);
    let read = test.reads(&run, &database.server).unwrap();
    test.add_read("shop", database.server.clone().into(), &read);
    let mut saving = Saving::of(test);
    saving.password = database.password.clone();
    saving
}

#[test]
fn the_tables_of_a_server_are_saved_again_when_they_change() {
    let Some(database) = Database::new() else {
        return;
    };
    make(&database, SHOP);
    let saving = project(&database);
    let snapshot = saving.test.snapshot();
    let states = snapshot.checked.tables.values().next().unwrap();
    let credit = states.last.last().unwrap();
    assert_eq!(credit.kind, ColumnType::Decimal { scale: 2 });
    saving.saves();
    // Every digit arrives, and a person with the name "Total" is a row.
    let expected = [
        cells(["C-1", "Ana", "123456789012345678901234567890123456.78"]),
        cells(["C-2", "Luis", "7.50"]),
        cells(["C-3", "Total", ""]),
    ];
    let text = "SELECT code, name, CAST(credit AS TEXT) FROM clients ORDER BY code";
    assert_eq!(saving.rows(text), expected, "{ROWS}");

    let (_, result) = saving.save();
    assert!(matches!(result, Ok(End::NothingNew(_))), "{result:?}");
    make(&database, "INSERT INTO clients VALUES ('C-4', 'Eva', 1)");
    saving.saves();
    let names = saving.rows("SELECT name FROM clients ORDER BY code");
    assert_eq!(names.last().unwrap(), &cells(["Eva"]));
}

#[test]
fn a_job_uses_the_copy_of_an_earlier_one_until_somebody_asks_for_new_rows() {
    let Some(database) = Database::new() else {
        return;
    };
    make(&database, SHOP);
    let test = Test::new();
    let (server, password) = (&database.server, &database.password);
    let first = test.reads(&test.job(password), server).unwrap();
    make(&database, "DELETE FROM clients WHERE code = 'C-3'");
    let same = test.reads(&test.job(password), server).unwrap();
    assert_eq!(same.hash, first.hash);

    let run = test.job(password);
    run.read_servers_again();
    let new = test.reads(&run, server).unwrap();
    assert_ne!(new.hash, first.hash);
    // All sources of one job see the same moment.
    make(&database, "DELETE FROM clients WHERE code = 'C-2'");
    assert_eq!(test.reads(&run, server).unwrap().hash, new.hash);

    // A damaged copy, and one that is gone, are made again.
    let [copy] = &test.copies()[..] else {
        panic!("one copy")
    };
    fs::write(copy, "no copy").unwrap();
    let after = test.reads(&test.job(password), server).unwrap();
    assert_ne!(after.hash, new.hash);
    forget_copy(test.folder.path(), server).unwrap();
    forget_copy(test.folder.path(), server).unwrap();
    assert!(test.copies().is_empty());
    let again = test.reads(&test.job(password), server).unwrap();
    assert_eq!(again.hash, after.hash);

    tidy_copies(test.folder.path(), [server]);
    assert_eq!(test.copies().len(), 1);
    tidy_copies(test.folder.path(), []);
    assert!(test.copies().is_empty());
}

#[test]
fn a_server_that_does_not_let_us_in_stops_the_run_and_the_result_stays() {
    let Some(database) = Database::new() else {
        return;
    };
    make(&database, SHOP);
    let mut saving = project(&database);
    saving.saves();
    saving.password = Password::new("another-word".to_owned());
    let Decision::Server { error, .. } = saving.waits() else {
        panic!("another decision")
    };
    assert_eq!(error, PostgresError::Refused(Refusal::Login));
    assert_eq!(saving.last().cause, Some(Cause::Server));
    let record = serde_json::to_string(&saving.last()).unwrap();
    assert!(!record.contains("another-word"));

    saving.password = database.password.clone();
    make(&database, "DROP TABLE clients");
    let decision = saving.waits();
    assert!(
        matches!(decision, Decision::File { .. } | Decision::NoTable { .. }),
        "{decision:?}"
    );
    assert_eq!(saving.rows("SELECT code FROM clients").len(), 3);
}

#[test]
fn a_column_that_left_the_server_is_a_question() {
    let Some(database) = Database::new() else {
        return;
    };
    make(&database, SHOP);
    let saving = project(&database);
    saving.saves();
    make(&database, "ALTER TABLE clients DROP COLUMN name");
    let decision = saving.waits();
    assert!(
        matches!(decision, Decision::NoColumns { .. }),
        "{decision:?}"
    );
}

#[test]
fn the_same_schema_can_give_and_take_and_the_result_never_comes_back_as_a_source() {
    let Some(database) = Database::new() else {
        return;
    };
    make(&database, SHOP);
    let mut saving = project(&database).on(&database, Way::Replace);
    let table = saving.test.recipe.tables[0].id;
    saving.test.recipe.tables[0].name = "Good clients".to_owned();
    assert_eq!(saving.test.recipe.tables[0].id, table);
    saving.saves();
    let count = "SELECT count(*)::text FROM public.good_clients";
    assert_eq!(database.texts(count), ["3"]);
    // Neither the result nor the table of records is new content.
    let (_, result) = saving.save();
    assert!(matches!(result, Ok(End::NothingNew(_))), "{result:?}");
}

#[test]
fn a_result_does_not_take_the_name_of_the_table_that_it_comes_from() {
    let Some(database) = Database::new() else {
        return;
    };
    make(&database, SHOP);
    let saving = project(&database).on(&database, Way::Replace);
    let decision = saving.waits();
    assert!(
        matches!(&decision, Decision::NameTaken { name } if name == "clients"),
        "{decision:?}"
    );
    assert_eq!(
        database.texts("SELECT count(*)::text FROM public.clients"),
        ["3"]
    );
}
