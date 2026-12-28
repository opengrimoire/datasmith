//! Runs that save in a schema of a real Postgres server. Without one, these tests do nothing.

use super::relations::Shop;
use super::{PLAIN, SALES, Saving};
use crate::RunError;
use crate::save::{Decision, End, tidy};
use ds_output::compared::Kind;
use ds_postgres::testing::Database;
use ds_postgres::{Password, PostgresError, Refusal};
use ds_project::runs::{Cause, Changed, Dictionary, Outcome};
use ds_recipe::recipe::{Destination, Key, Way, WithoutPartner};

const ROWS: &str =
    "SELECT concat_ws('|', folio, cliente, importe) FROM public.ventas_csv ORDER BY folio";
/// The file of the next month: a row of the last one with another client, one that is equal, and a new row.
const NEXT: &str = "Folio;Cliente;Importe\nA-3;Eva Luna;3,25\nA-4;Ana;4,00\nA-5;Luz;5,00\n";

impl Saving {
    /// The same project, with the server as its destination.
    pub(super) fn on(mut self, database: &Database, way: Way) -> Self {
        self.server = Some(database.server.clone());
        self.password = database.password.clone();
        let recipe = &mut self.test.recipe;
        recipe.set_destination(Destination::Postgres { way });
        self
    }

    /// The first column names each row.
    fn with_key(mut self) -> Self {
        let (table, columns) = (self.test.recipe.tables[0].id, vec![self.columns()[0]]);
        let key = Some(Key::Columns { columns });
        self.test.recipe.set_key(table, key).unwrap();
        self
    }

    fn fails(&self) -> RunError {
        let (_, result) = self.save();
        let Err(error) = result else {
            panic!("{result:?}")
        };
        assert_eq!(self.last().outcome, Outcome::Failed);
        error
    }

    fn has_nothing_to_send(&self) {
        let (_, result) = self.save();
        assert!(matches!(result, Ok(End::NothingNew(_))), "{result:?}");
    }
}

#[test]
fn a_messy_file_becomes_a_table_of_the_server() {
    let Some(database) = Database::new() else {
        return;
    };
    let saving = Saving::new("ventas.csv", SALES).on(&database, Way::Replace);
    saving.saves();
    let sql = "SELECT concat_ws('|', cliente, fecha, importe) FROM public.ventas_csv \
               WHERE importe > 0 ORDER BY cliente";
    let rows = ["Ana|2026-01-31|1234.50", "Luis|2026-02-15|7.25"];
    assert_eq!(database.texts(sql), rows);
    // A server has no folder, so the dictionary goes to the one that a file would have.
    let last = saving.last();
    let expected = Dictionary::Written {
        name: "ventas.sqlite.dictionary.html".to_owned(),
        folder: Some(saving.test.folder.path().to_path_buf()),
    };
    assert_eq!(last.dictionary, Some(expected));
    assert!(saving.described("json").contains("numeric"));
    assert!(!saving.place.exists());
    // The record says where, and has no password and no value.
    let written = serde_json::to_string(&last).unwrap();
    for text in [database.password.reveal(), "Ana", "1234.5", "1.234,50"] {
        assert!(!written.contains(text), "{text}");
    }
    saving.has_nothing_to_send();
}

#[test]
fn a_replaced_table_loses_the_rows_that_no_file_has() {
    let Some(database) = Database::new() else {
        return;
    };
    let saving = Saving::new("ventas.csv", PLAIN)
        .on(&database, Way::Replace)
        .with_key();
    saving.saves();
    saving.write("ventas.csv", NEXT);
    saving.saves();
    let rows = ["A-3|Eva Luna|3.25", "A-4|Ana|4.00", "A-5|Luz|5.00"];
    assert_eq!(database.texts(ROWS), rows);
}

#[test]
fn a_change_of_other_people_needs_an_answer_for_exactly_this_state() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut saving = Saving::new("ventas.csv", PLAIN).on(&database, Way::Replace);
    saving.saves();
    let change = "UPDATE public.ventas_csv SET cliente = 'Mine' WHERE folio = 'A-1'";
    let mut marks = Vec::new();
    for _ in 0..2 {
        database.run(change);
        let Decision::Destination { mark, changed, .. } = saving.waits() else {
            panic!("another decision")
        };
        assert!(changed);
        saving.accepted.database = Some(mark.clone());
        marks.push(mark);
    }
    assert_ne!(marks[0], marks[1]);
    saving.saves();
    assert_eq!(database.texts(ROWS)[0], "A-1|Ana|1.50");
}

#[test]
fn a_table_of_other_people_is_never_touched() {
    let Some(database) = Database::new() else {
        return;
    };
    database.run(
        "CREATE TABLE public.ventas_csv (mine text); INSERT INTO public.ventas_csv VALUES ('x')",
    );
    let saving = Saving::new("ventas.csv", PLAIN).on(&database, Way::Replace);
    let Decision::NameTaken { name } = saving.waits() else {
        panic!("another decision")
    };
    assert_eq!(name, "ventas_csv");
    assert_eq!(saving.last().cause, Some(Cause::Destination));
    assert_eq!(database.texts("SELECT mine FROM public.ventas_csv"), ["x"]);
}

#[test]
fn a_view_of_other_people_stops_another_structure_and_not_other_rows() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut saving = Saving::new("ventas.csv", PLAIN).on(&database, Way::Replace);
    saving.saves();
    database
        .run("CREATE VIEW public.totals AS SELECT sum(importe) AS total FROM public.ventas_csv");
    saving.write("ventas.csv", NEXT);
    saving.saves();
    assert_eq!(
        database.texts("SELECT total::text FROM public.totals"),
        ["12.25"]
    );
    let rows = database.texts(ROWS);
    saving = saving.with_key();
    let Decision::InTheWay { things } = saving.waits() else {
        panic!("another decision")
    };
    assert_eq!((things.len(), things[0].kind), (1, Kind::View));
    assert_eq!(database.texts(ROWS), rows);
}

#[test]
fn a_row_that_a_table_of_other_people_needs_does_not_go() {
    let Some(database) = Database::new() else {
        return;
    };
    let saving = Saving::new("ventas.csv", PLAIN)
        .on(&database, Way::Replace)
        .with_key();
    saving.saves();
    database.run(
        "CREATE TABLE public.notes (folio text REFERENCES public.ventas_csv ON DELETE CASCADE); \
         INSERT INTO public.notes VALUES ('A-1')",
    );
    let rows = database.texts(ROWS);
    saving.write("ventas.csv", NEXT);
    let Decision::RowsInUse { name, rows: used } = saving.waits() else {
        panic!("another decision")
    };
    assert_eq!((&*name, used), ("public.notes", Some(1)));
    assert_eq!(database.texts(ROWS), rows);
    assert_eq!(database.texts("SELECT folio FROM public.notes"), ["A-1"]);
    database.run("DELETE FROM public.notes");
    saving.saves();
    assert_eq!(database.texts(ROWS).len(), 3);
}

#[test]
fn new_rows_join_the_ones_of_the_server() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut saving = Saving::new("ventas.csv", PLAIN)
        .on(&database, Way::Add)
        .with_key();
    saving.saves();
    saving.has_nothing_to_send();
    saving.write("ventas.csv", NEXT);
    let decision = saving.waits();
    assert!(
        matches!(decision, Decision::OtherValues { .. }),
        "{decision:?}"
    );
    assert_eq!(database.texts(ROWS).len(), 4);
    saving.test.recipe.set_way(Way::Update).unwrap();
    saving.saves();
    let rows = [
        "A-1|Ana|1.50",
        "A-2|Luis|2.00",
        "A-3|Eva Luna|3.25",
        "A-4|Ana|4.00",
        "A-5|Luz|5.00",
    ];
    assert_eq!(database.texts(ROWS), rows);
    let expected = Changed {
        inserted: 1,
        updated: 1,
        there: 1,
        total: 5,
        ..Changed::default()
    };
    assert_eq!(saving.last().tables[0].changed, Some(expected));
    saving.has_nothing_to_send();
}

#[test]
fn rows_with_a_generated_number_keep_it_on_the_server() {
    let Some(database) = Database::new() else {
        return;
    };
    for way in [Way::Replace, Way::Add] {
        database.run("DROP TABLE IF EXISTS public.ventas_csv, public.datasmith_tables");
        let mut saving = Saving::numbered(Way::Replace).on(&database, Way::Replace);
        saving.runs = ds_project::runs::Runs::new(saving.test.folder.path().join("others"));
        saving.saves();
        saving.test.recipe.set_way(way).unwrap();
        saving.write("ventas.csv", format!("{PLAIN}A-9;Zoe;9,00\n"));
        let (_, result) = saving.save();
        if let Ok(End::Waits(decision)) = result {
            assert!(
                matches!(decision, Decision::RowsThere { .. }),
                "{decision:?}"
            );
            assert!(saving.accepted.leave_out(&decision));
            saving.saves();
        }
        let sql = "SELECT numero || ' ' || folio FROM public.ventas_csv ORDER BY numero";
        let rows = ["1 A-1", "2 A-2", "3 A-3", "4 A-4", "5 A-9"];
        assert_eq!(database.texts(sql), rows, "{way:?}");
    }
}

#[test]
fn related_tables_are_on_the_server_with_their_relation() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut shop = Shop::with_orders();
    shop.decide(WithoutPartner::Add);
    let saving = shop.saving.on(&database, Way::Replace);
    saving.saves();
    let relation = "SELECT convalidated::text FROM pg_constraint WHERE contype = 'f'";
    assert_eq!(database.texts(relation), ["true"]);
    let sql = "SELECT concat_ws('|', o.folio, c.nombre) FROM public.orders_csv o \
               LEFT JOIN public.clients_csv c ON c.clave = o.cliente ORDER BY o.folio";
    assert_eq!(
        database.texts(sql),
        ["A-1|Ana", "A-2|Luis", "A-3", "A-4|Ana", "A-5"]
    );
}

#[test]
fn a_server_that_refuses_the_connection_is_a_failure_with_its_reason() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut saving = Saving::new("ventas.csv", PLAIN).on(&database, Way::Replace);
    saving.password = Password::new("another".to_owned());
    let error = saving.fails();
    let expected = PostgresError::Refused(Refusal::Login);
    assert!(
        matches!(error, RunError::Server(why) if why == expected),
        "{error:?}"
    );
    assert_eq!(saving.last().cause, Some(Cause::Server));
}

#[test]
fn a_crash_is_unknown_until_the_server_answers() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut saving = Saving::new("ventas.csv", PLAIN).on(&database, Way::Replace);
    saving.saves();
    // One run ended before the server had its rows, and one just after it.
    let saved = saving.last();
    let numbers = [saved.number, saved.number.map(|number| number ^ 1)];
    for number in numbers {
        let mut record = saved.clone();
        record.outcome = Outcome::Started;
        record.ended = None;
        record.number = number;
        saving.runs.start(&record).unwrap();
    }
    let ends = |saving: &Saving| -> Vec<_> {
        let last = saving.runs.last(usize::MAX).unwrap();
        let ends = last.iter().map(|(_, run)| (run.outcome, run.cause));
        ends.collect()
    };
    let unsure = (Outcome::Failed, Some(Cause::Unsure));
    let before = (Outcome::Saved, None);
    tidy(&saving.runs).unwrap();
    assert_eq!(ends(&saving), [unsure, unsure, before]);
    // A server that nobody can ask leaves it open.
    let password = std::mem::replace(&mut saving.password, Password::new("another".to_owned()));
    saving.fails();
    assert_eq!(ends(&saving)[1..], [unsure, unsure, before]);
    saving.password = password;
    saving.has_nothing_to_send();
    let failed = (Outcome::Failed, Some(Cause::Server));
    assert_eq!(ends(&saving)[2..], [failed, before, before]);
}

#[test]
fn a_row_of_a_table_without_a_key_does_not_go_when_others_need_it() {
    let Some(database) = Database::new() else {
        return;
    };
    let saving = Saving::new("ventas.csv", PLAIN).on(&database, Way::Replace);
    saving.saves();
    database.run(
        "ALTER TABLE public.ventas_csv ADD UNIQUE (folio); \
         CREATE TABLE public.notes (folio text REFERENCES public.ventas_csv (folio) ON DELETE CASCADE); \
         INSERT INTO public.notes VALUES ('A-3')",
    );
    saving.write("ventas.csv", NEXT);
    let rows = database.texts(ROWS);
    let decision = saving.waits();
    assert!(
        matches!(decision, Decision::RowsInUse { rows: Some(1), .. }),
        "{decision:?}"
    );
    assert_eq!(database.texts(ROWS), rows);
}

#[test]
fn a_character_that_a_server_cannot_have_stops_with_its_column() {
    let Some(database) = Database::new() else {
        return;
    };
    // Text files with this character are refused, but a list can write it.
    let text = r#"[{"folio": "A-1", "cliente": "Ana"}, {"folio": "A-2", "cliente": "Lu\u0000is"}]"#;
    let saving = Saving::new("ventas.json", text).on(&database, Way::Replace);
    let Decision::ZeroByte { column, .. } = saving.waits() else {
        panic!("another decision")
    };
    assert_eq!(column, saving.columns()[1]);
}
