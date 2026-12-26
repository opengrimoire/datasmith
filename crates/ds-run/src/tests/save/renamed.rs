//! A column with another name: the question, and the answer that stays.

use super::{Saving, cells};
use crate::Same;
use crate::save::Decision;
use crate::settle::settle;
use ds_recipe::ids::ColumnId;
use ds_recipe::recipe::{Action, NewColumn, NoValue};

const SALES: &str = "Folio;Ciudad;Importe\nA-1;Lima;1,50\nA-2;Cusco;2,00\nA-3;Lima;3,00\n";
const RENAMED: &str = "Folio;Plaza;Importe\nA-4;Lima;4,50\nA-5;Lima;5,00\nA-6;Cusco;6,00\n";

/// The pair of a question about columns.
fn pair(decision: &Decision) -> Option<&Same> {
    match decision {
        Decision::NoColumns { same, .. } => same.as_ref(),
        _ => panic!("{decision:?}"),
    }
}

impl Saving {
    fn settles(&mut self, decision: &Decision, yes: bool) {
        settle(&mut self.test.recipe, decision, yes).unwrap();
    }
}

fn new(saving: &mut Saving, name: &str) -> NewColumn {
    NewColumn {
        id: ColumnId(saving.test.recipe.take_id()),
        name: name.to_owned(),
    }
}

#[test]
fn a_column_with_another_name_asks_one_time() {
    let mut saving = Saving::new("ventas.csv", SALES);
    saving.saves();
    saving.write("ventas.csv", RENAMED);
    let decision = saving.waits();
    let same = pair(&decision).unwrap();
    assert_eq!(same.header, "Plaza");
    assert_eq!(same.examples, ["Lima", "Cusco"]);
    // The table needs the column, so "no" is not an answer that lets the run go on.
    assert!(!decision.can_be_settled(false));
    assert!(settle(&mut saving.test.recipe.clone(), &decision, false).is_err());
    // Values never appear in a log.
    assert!(!format!("{decision:?}").contains("Lima"));

    saving.settles(&decision, true);
    saving.saves();
    let rows = saving.rows("SELECT folio, ciudad FROM ventas_csv ORDER BY folio");
    assert_eq!(rows[0], cells(["A-4", "Lima"]));
    // Both names are good from now on.
    saving.write("ventas.csv", SALES);
    saving.saves();
    saving.write("ventas.csv", &RENAMED.replace("Plaza", " PLAZA "));
    saving.saves();
}

#[test]
fn a_new_column_with_other_values_is_not_the_missing_one() {
    let saving = Saving::new("ventas.csv", SALES);
    saving.write(
        "ventas.csv",
        "Folio;Cantidad;Importe\nA-4;4;4,50\nA-5;7;5,00\nA-6;9;6,00\n",
    );
    let decision = saving.waits();
    assert_eq!(pair(&decision), None);
    assert!(!decision.can_be_settled(true));
}

#[test]
fn two_new_columns_that_fit_need_the_same_place_or_nothing_is_offered() {
    let saving = Saving::new("ventas.csv", SALES);
    let two = |headers: &str| {
        saving.write(
            "ventas.csv",
            &format!("{headers}\nA-4;Lima;Ana;4,50\nA-5;Lima;Eva;5,00\nA-6;Cusco;Luis;6,00\n"),
        );
        pair(&saving.waits()).map(|same| same.header.clone())
    };
    assert_eq!(two("Folio;Plaza;Cliente;Importe"), None);
    saving.write(
        "ventas.csv",
        "Folio;Plaza;Importe;Cliente\nA-4;Lima;4,50;Ana\nA-5;Lima;5,00;Eva\nA-6;Cusco;6,00;Luis\n",
    );
    let decision = saving.waits();
    assert_eq!(pair(&decision).unwrap().header, "Plaza");
}

#[test]
fn a_column_that_a_step_removes_can_be_missing() {
    let mut saving = Saving::new("ventas.csv", SALES);
    let (table, city) = (saving.test.recipe.tables[0].id, saving.columns()[1]);
    let remove = Action::Remove {
        columns: vec![city],
    };
    saving.test.recipe.add_step(table, remove).unwrap();
    saving.write(
        "ventas.csv",
        "Folio;Importe\nA-4;4,50\nA-5;5,00\nA-6;6,00\n",
    );
    saving.saves();
}

#[test]
fn the_months_of_a_wide_table_are_never_the_same_column() {
    let mut saving = Saving::new(
        "ventas.csv",
        "Tienda;Enero;Febrero\nNorte;10;20\nSur;30;40\nEste;50;60\n",
    );
    let (table, columns) = (saving.test.recipe.tables[0].id, saving.columns());
    let label = new(&mut saving, "Mes");
    let value = new(&mut saving, "Ventas");
    let unpivot = Action::Unpivot {
        columns: columns[1..].to_vec(),
        label,
        value,
        missing: NoValue::Keep,
    };
    saving.test.recipe.add_step(table, unpivot).unwrap();
    saving.saves();
    saving.write(
        "ventas.csv",
        "Tienda;Febrero;Marzo\nNorte;20;30\nSur;40;50\nEste;60;70\n",
    );
    assert_eq!(pair(&saving.waits()), None);
}

#[test]
fn values_in_the_other_order_can_be_read_that_way_from_now_on() {
    let days =
        "Folio;Fecha;Importe\nA-1;25/01/2026;1,50\nA-2;26/01/2026;2,00\nA-3;02/01/2026;3,00\n";
    let mut saving = Saving::new("ventas.csv", days);
    saving.saves();
    saving.write(
        "ventas.csv",
        "Folio;Fecha;Importe\nA-4;02/25/2026;1,50\nA-5;02/26/2026;2,00\nA-6;02/03/2026;3,00\n",
    );
    let decision = saving.waits();
    assert!(
        matches!(decision, Decision::OtherWay { .. }),
        "{decision:?}"
    );
    saving.settles(&decision, true);
    saving.saves();
    let rows = saving.rows("SELECT fecha FROM ventas_csv ORDER BY folio");
    assert_eq!(rows[2], cells(["2026-02-03"]));
}

#[test]
fn the_other_mark_keeps_all_digits() {
    let mut saving = Saving::new(
        "ventas.csv",
        "Folio;Importe\nA-1;1.234,5\nA-2;2,25\nA-3;3,75\n",
    );
    saving.saves();
    saving.write(
        "ventas.csv",
        "Folio;Importe\nA-4;1,234.5\nA-5;2.125\nA-6;3.75\n",
    );
    let decision = saving.waits();
    saving.settles(&decision, true);
    saving.saves();
    let rows = saving.rows("SELECT CAST(importe AS TEXT) FROM ventas_csv ORDER BY folio");
    let found: Vec<_> = rows.into_iter().flatten().flatten().collect();
    assert_eq!(found, ["1234.5", "2.125", "3.75"]);
}
