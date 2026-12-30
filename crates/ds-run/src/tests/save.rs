//! Complete runs, from the files to the database.

use super::{SALES, Test, context};
use crate::RunError;
use crate::compare::Accepted;
use crate::run::{Run, State};
use crate::save::{Decision, End, Target, last_saved_at, remember, save, tidy};
use ds_engine::Work;
use ds_import::ReadError;
use ds_output::sqlite::{Found, look, resolve};
use ds_postgres::Password;
use ds_project::runs::{Cause, Outcome, Record, Runs};
use ds_recipe::formula::Language;
use ds_recipe::ids::ColumnId;
use ds_recipe::place::{Place, Server};
use ds_recipe::recipe::{Key, NewColumn};
use jiff::Timestamp;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{AssertSqlSafe, ConnectOptions, Connection, Row};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod dictionary;
mod inside;
mod later;
mod loads;
mod lookup;
mod others;
mod relations;
mod renamed;
mod server;
mod shape;
mod source;
mod split;
mod trial;
mod written;

const PLAIN: &str =
    "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-2;Luis;2,00\nA-3;Eva;3,25\nA-4;Ana;4,00\n";

/// The recipe of each test has this identifier.
const PROJECT: &str = "d0000000000000001";

struct Saving {
    test: Test,
    runs: Runs,
    place: PathBuf,
    /// A server instead of the file.
    server: Option<Server>,
    password: Password,
    accepted: Accepted,
}

fn with<T>(place: &Path, act: impl AsyncFnOnce(&mut SqliteConnection) -> T) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = SqliteConnectOptions::new().filename(place);
        let mut connection = options.connect().await.unwrap();
        let result = act(&mut connection).await;
        connection.close().await.unwrap();
        result
    })
}

/// The rows of a database, with every value as a text.
pub(super) fn rows_of(place: &Path, sql: &str) -> Vec<Vec<Option<String>>> {
    let query = sqlx::query(AssertSqlSafe(sql.to_owned()));
    let rows: Vec<SqliteRow> = with(place, async |connection| {
        query.fetch_all(connection).await.unwrap()
    });
    rows.iter()
        .map(|row| (0..row.len()).map(|place| row.get(place)).collect())
        .collect()
}

impl Saving {
    /// A project with one file, and no open question.
    fn new(name: &str, text: impl AsRef<[u8]>) -> Self {
        let mut test = Test::new();
        test.add_file(name, text);
        Self::of(test)
    }

    /// The project of a test, with no open question.
    fn of(mut test: Test) -> Self {
        for area in test
            .recipe
            .sources
            .iter_mut()
            .flat_map(|one| &mut one.areas)
        {
            area.open.clear();
        }
        for step in test.recipe.tables.iter_mut().flat_map(|one| &mut one.steps) {
            step.open = false;
        }
        Self {
            runs: Runs::new(test.folder.path().join("runs")),
            place: test.folder.path().join("ventas.sqlite"),
            server: None,
            password: Password::default(),
            accepted: Accepted::default(),
            test,
        }
    }

    fn save(&self) -> (State, Result<End, RunError>) {
        let work = self.test.work.another().unwrap();
        let password = self.password.clone();
        let passwords = Arc::new(move |_: &Server| password.clone());
        let run = Run::new(&work).with_servers(PROJECT.to_owned(), passwords);
        let result = self.save_with(&work, &run);
        (run.state(), result)
    }

    fn save_with(&self, work: &Work, run: &Run) -> Result<End, RunError> {
        let server = self.server.clone().map(Place::from);
        let place = server.unwrap_or_else(|| self.place.clone().into());
        let target = Target {
            place: &place,
            password: &self.password,
            beside: &self.place,
            runs: &self.runs,
            accepted: &self.accepted,
            language: Language::English,
        };
        let snapshot = self.test.snapshot();
        run.work(|run| save(run, work, &snapshot, context(), target))
    }

    /// Saves, and gives the decision that the run waits for.
    fn waits(&self) -> Decision {
        let before = fs::read(&self.place).ok();
        let (state, Ok(End::Waits(decision))) = self.save() else {
            panic!("it does not wait")
        };
        assert_eq!(state, State::NeedsDecision);
        assert_eq!(fs::read(&self.place).ok(), before);
        assert_eq!(self.last().outcome, Outcome::NeedsDecision);
        self.is_clean();
        decision
    }

    fn saves(&self) {
        let (state, result) = self.save();
        assert!(matches!(result, Ok(End::Saved(_))), "{result:?}");
        assert_eq!(state, State::Finished);
        assert_eq!(self.last().outcome, Outcome::Saved);
        self.is_clean();
    }

    /// Saves, and keeps what the run learned about the files, as the app does.
    fn learns(&mut self) {
        let (_, result) = self.save();
        let Ok(End::Saved(saved)) = result else {
            panic!("{result:?}")
        };
        remember(&mut self.test.private, &self.test.recipe, saved.learned);
    }

    fn last(&self) -> Record {
        self.runs.last(1).unwrap().remove(0).1
    }

    /// No unfinished file stays.
    fn is_clean(&self) {
        let entries = fs::read_dir(self.test.folder.path()).unwrap();
        for entry in entries {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(!name.contains("unfinished"), "{name}");
        }
    }

    fn columns(&self) -> Vec<ColumnId> {
        let snapshot = self.test.snapshot();
        let states = snapshot.checked.tables.values().next().unwrap();
        states.last.iter().map(|column| column.id).collect()
    }

    fn with<T>(&self, act: impl AsyncFnOnce(&mut SqliteConnection) -> T) -> T {
        with(&self.place, act)
    }

    /// The rows of the database, with every value as a text.
    fn rows(&self, sql: &str) -> Vec<Vec<Option<String>>> {
        rows_of(&self.place, sql)
    }

    fn change_by_hand(&self, sql: &str) {
        let query = sqlx::query(AssertSqlSafe(sql.to_owned()));
        self.with(async |connection| query.execute(connection).await.unwrap());
    }

    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        self.test.write(name, text);
    }
}

fn cells<const N: usize>(cells: [&str; N]) -> Vec<Option<String>> {
    let cell = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    cells.into_iter().map(cell).collect()
}

#[test]
fn a_messy_file_becomes_a_database_and_the_record_has_the_count() {
    let saving = Saving::new("ventas.csv", SALES);
    saving.saves();
    let sql = "SELECT cliente, fecha, printf('%.2f', importe) FROM ventas_csv WHERE importe > 0";
    let expected = [
        cells(["Ana", "2026-01-31", "1234.50"]),
        cells(["Luis", "2026-02-15", "7.25"]),
    ];
    assert_eq!(saving.rows(sql), expected);
    let record = saving.last();
    let [table] = &record.tables[..] else {
        panic!("one table")
    };
    assert_eq!((table.read, table.saved, table.removed), (4, 3, 1));
    assert_eq!(record.temporary, None);
    assert!(record.ended.is_some());
    let written = serde_json::to_string(&record).unwrap();
    for value in ["Ana", "1234.5", "1.234,50", "sin dato"] {
        assert!(!written.contains(value), "{value}");
    }
}

#[test]
fn the_next_run_replaces_its_own_database_without_a_question() {
    let saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    saving.write("ventas.csv", format!("{PLAIN}A-5;Luz;9,00\n"));
    saving.saves();
    let found = saving.rows("SELECT CAST(count(*) AS TEXT) FROM ventas_csv");
    assert_eq!(found, [cells(["5"])]);
}

/// Another way to write the place of a file: through a link to its folder. On Windows the place stays, because
/// the real place of a file is never written there as a person writes it.
fn written_in_another_way(folder: &Path, place: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        let link = folder.join("link");
        std::os::unix::fs::symlink(folder, &link).unwrap();
        link.join(place.file_name().unwrap())
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        place.to_owned()
    }
}

#[test]
fn the_moment_of_the_last_save_is_found_when_the_place_is_written_in_another_way() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    let real = saving.place.clone();
    saving.place = written_in_another_way(saving.test.folder.path(), &real);
    assert_eq!(
        last_saved_at(&saving.runs, &saving.place.clone().into()),
        Ok(None)
    );
    saving.saves();
    let ended = saving.last().ended;
    assert!(ended.is_some());
    // The record names the real place. The place of the settings and the real place give the same moment.
    assert_eq!(saving.last().destination, resolve(&real).unwrap().into());
    for place in [saving.place.clone(), real] {
        assert_eq!(last_saved_at(&saving.runs, &place.into()), Ok(ended));
    }
    let other = saving.test.folder.path().join("other.sqlite");
    assert_eq!(last_saved_at(&saving.runs, &other.into()), Ok(None));
}

#[test]
fn a_database_of_somebody_else_needs_an_answer_for_exactly_this_database() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    saving.change_by_hand("CREATE TABLE mine (a TEXT)");
    let Decision::Destination { mark, changed, .. } = saving.waits() else {
        panic!("another decision")
    };
    assert!(changed);
    saving.accepted.database = Some(mark);
    saving.change_by_hand("CREATE TABLE more (a TEXT)");
    let Decision::Destination { mark, .. } = saving.waits() else {
        panic!("another decision")
    };
    saving.accepted.database = Some(mark);
    saving.saves();
    let found = saving.rows("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name");
    // Only the tables of the project are new.
    let names = [["mine"], ["more"], ["ventas_csv"]];
    assert_eq!(found, names.map(cells));
}

#[test]
fn a_record_has_the_tables_of_the_database() {
    let saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    let record = saving.last();
    let Ok(Found::Database(mark)) = look(&saving.place) else {
        panic!("no database")
    };
    assert_eq!(record.number, mark.number());
    let [table] = record.structure.as_slice() else {
        panic!("one table")
    };
    assert_eq!(table.name, "ventas_csv");
    let found = saving.rows("SELECT name, type FROM pragma_table_info('ventas_csv')");
    let known = table
        .columns
        .iter()
        .map(|column| cells([&column.name, &column.stored]));
    assert_eq!(found, known.collect::<Vec<_>>());
    let ids: Vec<ColumnId> = table.columns.iter().map(|column| column.column).collect();
    assert_eq!(ids, saving.columns());
}

#[test]
fn longer_numbers_do_not_change_the_type_of_a_column_without_an_answer() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    let kind = |saving: &Saving| {
        let sql = "SELECT type FROM pragma_table_info('ventas_csv') WHERE name = 'importe'";
        saving.rows(sql)
    };
    assert_eq!(kind(&saving), [cells(["DECIMAL(15, 2)"])]);
    let long = "A-5;Luz;12345678901234567,25\n";
    saving.write("ventas.csv", format!("{PLAIN}{long}"));
    let decision = saving.waits();
    let is_right = matches!(
        &decision,
        Decision::LongNumbers { column, more: 0, .. } if *column == saving.columns()[2]
    );
    assert!(is_right, "{decision:?}");
    assert!(saving.accepted.accept(&decision));
    saving.saves();
    assert_eq!(kind(&saving), [cells(["TEXT"])]);
    // The numbers are short again, and the programs that read the database still find a text.
    saving.write("ventas.csv", PLAIN);
    saving.saves();
    assert_eq!(kind(&saving), [cells(["TEXT"])]);
    // Without a database, nobody expects a text.
    fs::remove_file(&saving.place).unwrap();
    saving.saves();
    assert_eq!(kind(&saving), [cells(["DECIMAL(15, 2)"])]);
}

#[test]
fn a_run_reads_the_files_again_and_stops_when_they_are_others() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    let before = fs::read(&saving.place).unwrap();
    saving.write(
        "ventas.csv",
        "Folio;Cliente;Notas\nA-1;Ana;x\nA-2;Luis;y\nA-3;Eva;z\n",
    );
    let expected = saving.columns()[2];
    let decision = saving.waits();
    let is_right = matches!(&decision, Decision::NoColumns { columns, .. } if columns.len() == 1);
    assert!(is_right, "{decision:?} {expected:?}");
    saving.write("ventas.csv", "Folio;Cliente;Importe\nA-1;Ana;1,50\n");
    let decision = saving.waits();
    let few = decision.clone();
    let is_right = matches!(
        decision,
        Decision::FewRows {
            before: 4,
            now: 1,
            ..
        }
    );
    assert!(is_right, "{decision:?}");
    assert_eq!(saving.last().cause, Some(Cause::Shape));
    fs::remove_file(saving.test.folder.path().join("ventas.csv")).unwrap();
    let decision = saving.waits();
    let is_right = matches!(
        decision,
        Decision::File {
            error: ReadError::Gone,
            ..
        }
    );
    assert!(is_right, "{decision:?}");
    assert_eq!(fs::read(&saving.place).unwrap(), before);
    saving.write("ventas.csv", "Folio;Cliente;Importe\nA-1;Ana;1,50\n");
    assert!(saving.accepted.accept(&few));
    saving.saves();
}

#[test]
fn an_open_question_stops_before_anything_is_read() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.test.recipe.tables[0].steps[0].open = true;
    assert_eq!(saving.waits(), Decision::Questions(1));
}

#[test]
fn a_key_names_every_row_or_the_run_waits() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    let [folio, client, _] = saving.columns()[..] else {
        panic!("three columns")
    };
    let table = saving.test.recipe.tables[0].id;
    let key = |column| {
        Some(Key::Columns {
            columns: vec![column],
        })
    };
    saving.test.recipe.set_key(table, key(client)).unwrap();
    assert_eq!(saving.waits(), Decision::Key { table, rows: 1 });
    saving.test.recipe.set_key(table, key(folio)).unwrap();
    // A row without a name waits for a person, and the count says it.
    let (first, rest) = PLAIN.split_once("\nA-1").unwrap();
    let source = saving.test.folder.path().join("ventas.csv");
    fs::write(&source, format!("{first}\n{rest}")).unwrap();
    saving.saves();
    let count = saving.last().tables[0].clone();
    assert_eq!((count.read, count.saved, count.set_aside), (4, 3, 1));
    fs::write(&source, PLAIN).unwrap();
    saving.saves();
    let sql = "SELECT name FROM pragma_table_info('ventas_csv') WHERE pk = 1";
    assert_eq!(saving.rows(sql), [cells(["folio"])]);
    let id = ColumnId(saving.test.recipe.take_id());
    let column = NewColumn {
        id,
        name: "Número".to_owned(),
    };
    let key = Some(Key::Generated { column });
    saving.test.recipe.set_key(table, key).unwrap();
    saving.saves();
    let sql = "SELECT CAST(numero AS TEXT), folio FROM ventas_csv ORDER BY numero LIMIT 2";
    assert_eq!(saving.rows(sql), [cells(["1", "A-1"]), cells(["2", "A-2"])]);
}

#[test]
fn a_file_of_the_project_is_never_the_destination() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.place = saving.test.folder.path().join("ventas.csv");
    let (state, result) = saving.save();
    assert_eq!(
        (state, result.err()),
        (State::Failed, Some(RunError::IsSource))
    );
    assert_eq!(saving.last().cause, Some(Cause::Destination));
    assert_eq!(fs::read_to_string(&saving.place).unwrap(), PLAIN);
}

#[test]
fn a_run_that_a_person_stops_leaves_the_old_database() {
    let saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    let before = fs::read(&saving.place).unwrap();
    let work = saving.test.work.another().unwrap();
    let run = Run::new(&work);
    run.stop();
    let result = saving.save_with(&work, &run);
    assert!(result.is_err_and(RunError::is_stopped));
    assert_eq!(run.state(), State::Cancelled);
    assert_eq!(saving.last().outcome, Outcome::Cancelled);
    assert_eq!(fs::read(&saving.place).unwrap(), before);
}

#[test]
fn a_crash_leaves_a_record_that_the_next_start_completes() {
    let saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    let Ok(Found::Database(mark)) = look(&saving.place) else {
        panic!("no database")
    };
    // A run writes the real place, which can have another text than the one that a person gave.
    let place = resolve(&saving.place).unwrap();
    // One run ended before the new database had its place, and one just after it.
    let orphan = saving
        .place
        .with_file_name(".datasmith-00000000000000aa.unfinished");
    fs::write(&orphan, "half").unwrap();
    for (temporary, mark) in [(Some(orphan), None), (None, Some(mark.as_str().to_owned()))] {
        let mut record = Record::new(Timestamp::now(), place.clone().into());
        record.temporary = temporary;
        record.mark = mark;
        saving.runs.start(&record).unwrap();
    }
    // The third run changed the database, and then could not write that it did.
    let mut record = saving.last();
    record.outcome = Outcome::Failed;
    record.cause = Some(Cause::Program);
    saving.runs.start(&record).unwrap();
    // A run that failed before does not become a saved one.
    record.mark = Some("0".to_owned());
    saving.runs.start(&record).unwrap();
    tidy(&saving.runs).unwrap();
    let last = saving.runs.last(4).unwrap();
    assert!(last.iter().all(|(_, run)| run.temporary.is_none()));
    let ends: Vec<_> = last
        .iter()
        .map(|(_, run)| (run.outcome, run.cause))
        .collect();
    let failed = (Outcome::Failed, Some(Cause::Program));
    let saved = (Outcome::Saved, None);
    assert_eq!(ends, [failed, saved, saved, failed]);
    saving.is_clean();
    saving.saves();
}
