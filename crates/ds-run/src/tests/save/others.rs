//! Runs that make the tables again in a database that also has things of other people.

use super::{PLAIN, Saving, cells};
use crate::save::Decision;
use ds_output::compared::Kind;
use ds_project::runs::{Cause, Outcome};
use ds_recipe::recipe::{Action, Key, NewColumn, Way};
use sqlx::ConnectOptions;
use sqlx::sqlite::SqliteConnectOptions;

const NEXT: &str = "Folio;Cliente;Importe\nA-3;Eva;3,25\nA-4;Ana;4,00\nA-5;Luz;5,00\n";

const VIEW: &str = "CREATE VIEW clientes AS SELECT cliente FROM ventas_csv";

impl Saving {
    /// A database that a run made and that somebody changed after it.
    fn with_others(others: &[&str]) -> Self {
        let mut saving = Self::new("ventas.csv", PLAIN);
        saving.saves();
        for sql in others {
            saving.change_by_hand(sql);
        }
        saving.accepts_the_change();
        saving
    }

    /// Accepts that somebody changed the database.
    fn accepts_the_change(&mut self) {
        let decision = self.waits();
        let Decision::Destination { others_stay, .. } = &decision else {
            panic!("{decision:?}")
        };
        assert!(others_stay);
        assert!(self.accepted.accept(&decision));
    }

    fn names(&self) -> Vec<String> {
        let sql = "SELECT name FROM sqlite_schema WHERE sql NOT NULL ORDER BY name";
        let rows = self.rows(sql).into_iter().flatten();
        rows.flatten().collect()
    }

    fn renames(&mut self, column: usize, name: &str) {
        let (table, column) = (self.test.recipe.tables[0].id, self.columns()[column]);
        let name = name.to_owned();
        let action = Action::Rename { column, name };
        self.test.recipe.add_step(table, action).unwrap();
    }
}

#[test]
fn everything_of_others_stays_when_the_tables_are_made_again() {
    let mut saving = Saving::with_others(&[
        VIEW,
        "CREATE TABLE notas (folio TEXT, nota TEXT)",
        "INSERT INTO notas VALUES ('A-1', 'mine')",
        "CREATE INDEX por_cliente ON ventas_csv (cliente)",
        "CREATE TRIGGER anota AFTER DELETE ON ventas_csv BEGIN DELETE FROM notas; END",
        // This one goes away, as the question said.
        "UPDATE ventas_csv SET cliente = 'Zoe'",
    ]);
    let before = saving.names();
    saving.write("ventas.csv", NEXT);
    saving.learns();
    assert_eq!(saving.names(), before);
    let clients = saving.rows("SELECT cliente FROM clientes ORDER BY 1");
    assert_eq!(clients, [cells(["Ana"]), cells(["Eva"]), cells(["Luz"])]);
    assert_eq!(saving.rows("SELECT nota FROM notas"), [cells(["mine"])]);
    // The database is the result of the last run now.
    saving.has_all();
    saving.write("ventas.csv", PLAIN);
    saving.saves();
    assert_eq!(saving.names(), before);
}

#[test]
fn a_program_with_the_database_open_sees_the_new_rows() {
    let saving = Saving::with_others(&[VIEW]);
    let options = SqliteConnectOptions::new().filename(&saving.place);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut open = runtime.block_on(options.connect()).unwrap();
    let count = "SELECT count(*) FROM clientes";
    let mut seen = || -> i64 {
        let query = sqlx::query_scalar(count);
        runtime.block_on(query.fetch_one(&mut open)).unwrap()
    };
    assert_eq!(seen(), 4);
    saving.write("ventas.csv", NEXT);
    saving.saves();
    assert_eq!(seen(), 3);
}

#[test]
fn a_view_that_would_break_is_a_question() {
    let mut saving = Saving::with_others(&[
        VIEW,
        "CREATE VIEW citado AS SELECT \"cliente\" FROM ventas_csv",
        "CREATE INDEX por_cliente ON ventas_csv (cliente)",
    ]);
    saving.renames(1, "Persona");
    let decision = saving.waits();
    let Decision::Others { things, .. } = &decision else {
        panic!("{decision:?}")
    };
    let things: Vec<_> = things
        .iter()
        .map(|one| (one.kind, one.name.as_str(), one.is_lost))
        .collect();
    let expected = [
        (Kind::View, "clientes", false),
        (Kind::View, "citado", false),
        (Kind::Index, "por_cliente", true),
    ];
    assert_eq!(things, expected);
    assert_eq!(saving.last().cause, Some(Cause::Destination));
    // The names belong to other people, and a record can be read by everybody who gets the project.
    assert!(!format!("{:?}", saving.last()).contains("citado"));
    assert!(saving.accepted.accept(&decision));
    saving.saves();
    assert_eq!(saving.names(), ["citado", "clientes", "ventas_csv"]);
    // The next run has no question about something that does not work already.
    saving.write("ventas.csv", NEXT);
    saving.saves();
    // The views work again when the column has its name again.
    saving.test.recipe.tables[0].steps.pop();
    saving.saves();
    assert_eq!(saving.rows("SELECT cliente FROM clientes").len(), 3);
}

#[test]
fn an_answer_is_only_good_for_the_things_that_a_person_saw() {
    let mut saving = Saving::with_others(&[VIEW]);
    saving.renames(1, "Persona");
    let first = saving.waits();
    assert!(saving.accepted.accept(&first));
    saving.change_by_hand("CREATE VIEW otra AS SELECT cliente FROM ventas_csv");
    saving.accepts_the_change();
    let second = saving.waits();
    let is_right = matches!(&second, Decision::Others { things, .. } if things.len() == 2);
    assert!(is_right, "{second:?}");
}

#[test]
fn a_table_of_others_is_never_replaced_by_a_new_one() {
    let mut saving = Saving::with_others(&["CREATE TABLE Pedidos (id INTEGER)"]);
    saving.test.recipe.tables[0].name = "pedidos".to_owned();
    let decision = saving.waits();
    let is_right = matches!(&decision, Decision::NameTaken { name } if name == "Pedidos");
    assert!(is_right, "{decision:?}");
    assert!(!saving.accepted.accept(&decision));
    assert!(!decision.can_be_accepted());
}

#[test]
fn a_new_structure_keeps_the_table_of_others_when_a_run_adds_rows() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    let (table, columns) = (saving.test.recipe.tables[0].id, vec![saving.columns()[0]]);
    let key = Some(Key::Columns { columns });
    saving.test.recipe.set_key(table, key).unwrap();
    saving.saves();
    saving.change_by_hand("CREATE TABLE notas (nota TEXT)");
    saving.test.recipe.set_way(Way::Add).expect("a database");
    saving.renames(2, "Total");
    let decision = saving.waits();
    assert!(
        matches!(decision, Decision::Structure { .. }),
        "{decision:?}"
    );
    assert!(saving.accepted.accept(&decision));
    saving.saves();
    assert_eq!(saving.names(), ["notas", "ventas_csv"]);
    assert_eq!(
        saving
            .rows("SELECT CAST(total AS TEXT) FROM ventas_csv")
            .len(),
        4
    );
}

#[test]
fn numbers_that_others_refer_to_stay() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    let table = saving.test.recipe.tables[0].id;
    let id = saving.test.recipe.take_id();
    let column = NewColumn {
        id: ds_recipe::ids::ColumnId(id),
        name: "id".to_owned(),
    };
    let key = Some(Key::Generated { column });
    saving.test.recipe.set_key(table, key).unwrap();
    saving.saves();
    saving.change_by_hand("CREATE TABLE notas (venta INTEGER REFERENCES ventas_csv (id))");
    saving.change_by_hand("INSERT INTO notas SELECT id FROM ventas_csv WHERE folio = 'A-4'");
    saving.accepts_the_change();
    // The row is at another place in the file, and keeps its number.
    saving.write("ventas.csv", NEXT);
    saving.saves();
    let sql = "SELECT folio FROM ventas_csv JOIN notas ON venta = id";
    assert_eq!(saving.rows(sql), [cells(["A-4"])]);
    // Without it, the note refers to nothing.
    saving.write(
        "ventas.csv",
        "Folio;Cliente;Importe\nA-3;Eva;3,25\nA-5;Luz;5,00\n",
    );
    let decision = saving.waits();
    let is_right = matches!(&decision, Decision::Others { things, .. }
        if things[0].kind == Kind::Table && things[0].name == "notas" && !things[0].is_lost);
    assert!(is_right, "{decision:?}");
    assert_eq!(saving.last().outcome, Outcome::NeedsDecision);
}

#[cfg(unix)]
#[test]
fn without_things_of_others_a_run_writes_a_new_file() {
    use std::os::unix::fs::MetadataExt;
    let mut saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    saving.change_by_hand("DELETE FROM ventas_csv");
    let decision = saving.waits();
    let is_right = matches!(
        &decision,
        Decision::Destination {
            changed: true,
            others_stay: false,
            ..
        }
    );
    assert!(is_right, "{decision:?}");
    assert!(saving.accepted.accept(&decision));
    let file = |saving: &Saving| std::fs::metadata(&saving.place).unwrap().ino();
    let before = file(&saving);
    saving.saves();
    assert_ne!(file(&saving), before);
}

#[test]
fn a_database_with_another_journal_is_made_again_in_its_place() {
    let saving = Saving::with_others(&["PRAGMA journal_mode = WAL", VIEW]);
    saving.write("ventas.csv", NEXT);
    saving.saves();
    assert_eq!(saving.rows("SELECT cliente FROM clientes").len(), 3);
    saving.write("ventas.csv", PLAIN);
    saving.saves();
    assert_eq!(saving.rows("PRAGMA journal_mode"), [cells(["wal"])]);
}
