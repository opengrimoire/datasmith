//! A file that is not the one that a person saw: what continues, and what asks first.

use super::{Saving, cells};
use crate::save::Decision;
use ds_recipe::ids::ColumnId;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::recipe::{Action, Misfits, NewColumn, Separator, Side, TypeChoice};
use std::fs;

const NAMES: &str = "Folio;Señor;Importe\nA-1;Muñoz;1,50\nA-2;Peña;2,00\n";

/// Bytes of the encoding of Windows for western languages.
fn windows(text: &str) -> Vec<u8> {
    let byte = |letter: char| u8::try_from(u32::from(letter)).unwrap();
    text.chars().map(byte).collect()
}

impl Saving {
    fn write_bytes(&self, bytes: &[u8]) {
        fs::write(self.test.folder.path().join("ventas.csv"), bytes).unwrap();
    }

    /// The person says yes, and the run saves.
    pub(super) fn accepts(&mut self, decision: &Decision) {
        assert!(self.accepted.accept(decision), "{decision:?}");
        self.saves();
    }
}

#[test]
fn other_letters_than_the_last_time_ask_before_a_name_is_wrong() {
    let mut saving = Saving::new("ventas.csv", NAMES);
    saving.saves();
    saving.write_bytes(&windows(&format!("{NAMES}A-3;Núñez;3,00\n")));
    let decision = saving.waits();
    let is_right = matches!(decision, Decision::Letters { damaged: false, .. });
    assert!(is_right, "{decision:?}");
    // Only plain letters mean the same in both.
    saving.write("ventas.csv", "Folio;Senor;Importe\nA-1;Ana;1,50\n");
    saving.saves();
    // An answer is only good for the file that the person saw.
    saving.write_bytes(&windows(NAMES));
    let decision = saving.waits();
    assert!(saving.accepted.accept(&decision), "{decision:?}");
    saving.write_bytes(&windows(&NAMES.replace("Peña", "Ibáñez")));
    let decision = saving.waits();
    let is_right = matches!(decision, Decision::Letters { .. });
    assert!(is_right, "{decision:?}");
}

/// The rows of the only table, in the order of the first column.
fn names(saving: &Saving) -> Vec<Vec<Option<String>>> {
    saving.rows("SELECT folio, senor, CAST(importe AS TEXT) FROM ventas_csv ORDER BY folio")
}

#[test]
fn a_file_that_is_surely_unicode_is_read_so_without_a_question() {
    let saving = Saving::new("ventas.csv", windows(NAMES));
    saving.saves();
    saving.write("ventas.csv", NAMES.replace("Peña", "Ibáñez"));
    saving.saves();
    assert_eq!(names(&saving)[1], cells(["A-2", "Ibáñez", "2"]));
    // The bytes at the start of UTF-16 say what it is.
    let wide = NAMES.replace("Peña", "Núñez");
    let wide = wide.encode_utf16().flat_map(u16::to_le_bytes);
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(wide).collect();
    saving.write("ventas.csv", wide);
    saving.saves();
    assert_eq!(names(&saving)[1], cells(["A-2", "Núñez", "2"]));
    // The next month can come from the first program again.
    saving.write("ventas.csv", windows(&NAMES.replace("Peña", "Cañas")));
    saving.saves();
    assert_eq!(names(&saving)[1], cells(["A-2", "Cañas", "2"]));
}

#[test]
fn a_file_with_another_separator_is_read_when_all_its_columns_are_there() {
    let text = "Folio;Señor;Importe\nA-1;Muñoz;1.50\nA-2;Peña;2.25\n";
    let saving = Saving::new("ventas.csv", windows(text));
    saving.saves();
    let other = "\u{feff}\"IMPORTE\",\"folio \",\"Señor\"\n\"3.50\",\"A-3\",\"Ruiz, Ana\"\n\"4.25\",\"A-4\",\"Peña\"\n";
    saving.write("ventas.csv", other);
    saving.saves();
    let new = [
        cells(["A-3", "Ruiz, Ana", "3.5"]),
        cells(["A-4", "Peña", "4.25"]),
    ];
    assert_eq!(names(&saving), new);
    // The recipe did not change, and it still reads the files of the first program.
    saving.write("ventas.csv", windows(&text.replace("A-1", "A-5")));
    saving.saves();
    assert_eq!(names(&saving)[1], cells(["A-5", "Muñoz", "1.5"]));
}

#[test]
fn a_file_with_another_separator_stops_when_its_rows_are_wider_than_the_header() {
    let waits = |text: &str, other: &str| {
        let saving = Saving::new("ventas.csv", text);
        saving.saves();
        saving.write("ventas.csv", other);
        let decision = saving.waits();
        assert!(matches!(decision, Decision::NoTable(_)), "{decision:?}");
    };
    waits(
        "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-2;Luis;2,00\n",
        "Folio,Cliente,Importe\nA-3,Eva,3,50\nA-4,Leo,4,25\nA-5,Ana,5,75\n",
    );
    // Without the last comma, the cents would be the note.
    waits(
        "Folio;Cliente;Importe;Nota\nA-1;Ana;1,50;pagado\nA-2;Luis;2,00;\n",
        "Folio,Cliente,Importe,Nota\nA-3,Eva,3,50,\nA-4,Leo,4,25,\nA-5,Ana,5,75,\n",
    );
    // A column that is not there stays a question.
    waits(
        "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-2;Luis;2,00\n",
        "Folio,Cliente\nA-3,Eva\nA-4,Leo\n",
    );
}

#[test]
fn a_file_with_plain_letters_does_not_ask_about_them() {
    let saving = Saving::new("ventas.csv", NAMES.replace("Señor", "Cliente"));
    saving.write(
        "ventas.csv",
        "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-2;Luis;2,00\n",
    );
    saving.saves();
}

#[test]
fn new_rows_below_the_table_are_not_lost_in_silence() {
    let text = "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-2;Luis;2,00\n";
    let mut saving = Saving::new("ventas.csv", text);
    saving.saves();
    saving.write("ventas.csv", format!("{text};;\nFuente: caja;;\n"));
    let decision = saving.waits();
    let is_right = matches!(
        decision,
        Decision::RowsOutside {
            before: 0,
            now: 1,
            ..
        }
    );
    assert!(is_right, "{decision:?}");
    saving.accepts(&decision);
}

#[test]
fn a_new_table_in_the_sheet_asks_and_a_double_one_needs_a_person() {
    let mut saving = Saving::new("ventas.csv", "Fecha,Importe\n2026-01-01,5\n2026-01-02,6\n");
    saving.saves();
    let other = "Fecha,Importe,,Zona,Meta\n2026-01-01,5,,Norte,7\n2026-01-02,6,,Sur,8\n,,,Este,8\n,,,Oeste,8\n,,,Centro,9\n";
    saving.write("ventas.csv", other);
    let decision = saving.waits();
    let is_right = matches!(
        decision,
        Decision::MoreTables {
            before: 1,
            now: 2,
            ..
        }
    );
    assert!(is_right, "{decision:?}");
    saving.accepts(&decision);
    let two = other.replace("Zona,Meta", "Fecha,Importe");
    let two = ["Norte", "Sur", "Este", "Oeste", "Centro"]
        .iter()
        .enumerate()
        .fold(two, |text, (day, name)| {
            text.replace(name, &format!("2026-02-0{}", day + 1))
        });
    saving.write("ventas.csv", &two);
    let decision = saving.waits();
    assert!(matches!(decision, Decision::Unclear(_)), "{decision:?}");
    assert!(!saving.accepted.accept(&decision));
}

#[test]
fn two_tables_of_a_project_never_read_the_same_rows() {
    let two = "Fecha,Importe,,Fecha,Importe\n2026-01-01,5,,2026-02-01,7\n2026-01-02,6,,2026-02-02,8\n,,,2026-02-03,8\n,,,2026-02-04,8\n,,,2026-02-05,9\n";
    let saving = Saving::new("ventas.csv", two);
    saving.saves();
    saving.write("ventas.csv", "Fecha,Importe\n2026-01-01,5\n2026-01-02,6\n");
    let decision = saving.waits();
    assert!(matches!(decision, Decision::Unclear(_)), "{decision:?}");
}

#[test]
fn a_file_with_the_other_order_of_dates_or_the_other_mark_asks() {
    let saving = Saving::new(
        "ventas.csv",
        "Folio;Fecha;Importe\nA-1;31/01/2026;1,50\nA-2;03/02/2026;2,25\nA-3;15/02/2026;3,10\n",
    );
    saving.saves();
    saving.write(
        "ventas.csv",
        "Folio;Fecha;Importe\nA-4;03/04/2026;1,50\nA-5;03/31/2026;2,25\nA-6;03/05/2026;3,10\n",
    );
    let decision = saving.waits();
    let Decision::OtherWay { step: first, .. } = decision else {
        panic!("{decision:?}")
    };
    saving.write(
        "ventas.csv",
        "Folio;Fecha;Importe\nA-4;03/04/2026;1.50\nA-5;04/04/2026;2,250.25\nA-6;05/04/2026;3.10\n",
    );
    let decision = saving.waits();
    let is_right = matches!(decision, Decision::OtherWay { step, .. } if step != first);
    assert!(is_right, "{decision:?}");
    // Values that fit no way are only misfits.
    saving.write(
        "ventas.csv",
        "Folio;Fecha;Importe\nA-4;03/04/2026;1,50\nA-5;pendiente;2,25\nA-6;05/04/2026;3,10\n",
    );
    saving.saves();
    let sql = "SELECT CAST(count(*) AS TEXT) FROM ventas_csv";
    assert_eq!(saving.rows(sql), [cells(["2"])]);
}

#[test]
fn dates_that_a_step_makes_ask_too_when_they_come_in_the_other_order() {
    let mut saving = Saving::new(
        "ventas.csv",
        "Folio;Datos\nA-1;31/01/2026 Ana\nA-2;03/02/2026 Luis\nA-3;15/02/2026 Eva\n",
    );
    let table = saving.test.recipe.tables[0].id;
    let column = saving.test.columns()[1].0;
    let recipe = &mut saving.test.recipe;
    recipe.next_id = 1000;
    let new = |id, name: &str| NewColumn {
        id: ColumnId(id),
        name: name.to_owned(),
    };
    let cut = Action::Cut {
        column,
        at: Separator::Space,
        from: Side::Start,
        to: vec![new(900, "Fecha"), new(901, "Nombre")],
    };
    recipe.add_step(table, cut).unwrap();
    let date = TypeChoice::Date {
        formats: vec![DateFormat::DayFirst],
        short_years: None,
    };
    let date = recipe.set_type(table, ColumnId(900), date, Misfits::SetAside);
    saving.saves();
    saving.write(
        "ventas.csv",
        "Folio;Datos\nA-4;03/04/2026 Ana\nA-5;03/31/2026 Luis\nA-6;03/05/2026 Eva\n",
    );
    let decision = saving.waits();
    let is_right = matches!(decision, Decision::OtherWay { step, .. } if Some(step) == date.ok());
    assert!(is_right, "{decision:?}");
}
