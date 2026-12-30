//! Tables with other rows than their files.

use super::{Saving, cells, context};
use crate::evidence::keys;
use crate::prepare::{Ready, prepare};
use crate::run::Run;
use crate::save::Decision;
use crate::tables::Areas;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::reading::date::DateFormat;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{Action, Figure, Misfits, NewColumn, NoValue, Summary, TypeChoice};

const MONTHS: &str = "Producto;Enero;Febrero;Marzo\nSal;1,50;2,00;3,10\nPan;4,00;;5,25\nMiel;;;\nTe;7,00;8,00;9,00\n";

/// Sales with a column for each month, and a step that makes a row of each one.
struct Months {
    saving: Saving,
    table: TableId,
    label: ColumnId,
    value: ColumnId,
}

impl Months {
    fn new(text: &str, missing: NoValue, keep_types: bool) -> Self {
        let mut saving = Saving::new("ventas.csv", text);
        let columns = saving.columns();
        let recipe = &mut saving.test.recipe;
        let table = recipe.tables[0].id;
        if !keep_types {
            recipe.tables[0].steps.clear();
        }
        let label = ColumnId(recipe.take_id());
        let value = ColumnId(recipe.take_id());
        let action = Action::Unpivot {
            columns: columns[1..].to_vec(),
            label: new(label, "Mes"),
            value: new(value, "Ventas"),
            missing,
        };
        recipe.add_step(table, action).unwrap();
        Self {
            saving,
            table,
            label,
            value,
        }
    }

    fn rows(&self) -> Vec<Vec<Option<String>>> {
        let sql = "SELECT producto, mes, CAST(ventas AS TEXT) FROM ventas_csv ORDER BY rowid";
        self.saving.rows(sql)
    }

    /// The rows of the last run: read, saved, joined, set aside and removed, and the rows of the database.
    fn count(&self) -> [u64; 6] {
        let table = self.saving.last().tables.remove(0);
        [
            table.read,
            table.saved,
            table.joined,
            table.set_aside,
            table.removed,
            table.rows,
        ]
    }
}

fn new(id: ColumnId, name: &str) -> NewColumn {
    NewColumn {
        id,
        name: name.to_owned(),
    }
}

#[test]
fn a_database_has_a_row_for_each_month() {
    let months = Months::new(MONTHS, NoValue::Keep, true);
    months.saving.saves();
    let rows = months.rows();
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[0], cells(["Sal", "Enero", "1.5"]));
    assert_eq!(rows[2], cells(["Sal", "Marzo", "3.1"]));
    assert_eq!(rows[4], cells(["Pan", "Febrero", ""]));
    // The count is about the rows of the file.
    assert_eq!(months.count(), [4, 4, 0, 0, 0, 12]);
}

#[test]
fn months_without_a_value_can_stay_out() {
    let months = Months::new(MONTHS, NoValue::LeaveOut, true);
    months.saving.saves();
    assert_eq!(months.rows().len(), 8);
    // The product without any value has no row, and it is counted.
    assert_eq!(months.count(), [4, 3, 0, 0, 1, 8]);
}

#[test]
fn a_value_that_does_not_fit_after_the_step_can_stop_the_run() {
    let text = MONTHS.replace("8,00", "ocho");
    let mut months = Months::new(&text, NoValue::Keep, false);
    let decimal = TypeChoice::Decimal {
        mark: Mark::Comma,
        scale: 2,
        unit: None,
    };
    let (table, value) = (months.table, months.value);
    let recipe = &mut months.saving.test.recipe;
    let typed = recipe
        .set_type(table, value, decimal.clone(), Misfits::SetAside)
        .unwrap();
    months.saving.saves();
    // Two months of the product are in the database, so the row of the file is there.
    assert_eq!(months.count(), [4, 4, 0, 0, 0, 11]);
    let recipe = &mut months.saving.test.recipe;
    recipe
        .set_type(table, value, decimal, Misfits::Stop)
        .unwrap();
    let decision = months.saving.waits();
    let is_right = matches!(decision, Decision::Misfits { step, rows: 1, .. } if step == typed);
    assert!(is_right, "{decision:?}");
}

#[test]
fn a_file_with_the_other_order_of_dates_asks_also_after_the_step() {
    let text = "Folio;Entrada;Salida\nA-1;31/01/2026;01/02/2026\nA-2;03/02/2026;15/02/2026\n";
    let mut months = Months::new(text, NoValue::Keep, false);
    let date = TypeChoice::Date {
        formats: vec![DateFormat::DayFirst],
        short_years: None,
    };
    let (table, value) = (months.table, months.value);
    let recipe = &mut months.saving.test.recipe;
    let typed = recipe
        .set_type(table, value, date, Misfits::SetAside)
        .unwrap();
    months.saving.saves();
    let later = "Folio;Entrada;Salida\nA-3;03/04/2026;03/31/2026\nA-4;03/05/2026;03/06/2026\n";
    months.saving.write("ventas.csv", later);
    let decision = months.saving.waits();
    let is_right = matches!(decision, Decision::OtherWay { step, .. } if step == typed);
    assert!(is_right, "{decision:?}");
}

#[test]
fn the_key_is_looked_for_in_the_rows_that_the_step_gives() {
    let months = Months::new(MONTHS, NoValue::Keep, true);
    let test = &months.saving.test;
    let snapshot = test.snapshot();
    let mut areas = Areas::default();
    let mut see = |ready| match ready {
        Ready::Area(area, found, _) => {
            areas.files.insert(area, *found);
        }
        Ready::Counted(_, counted) => areas.borders.extend(counted.borders),
        _ => {}
    };
    let (work, none) = (&test.work, Areas::default());
    Run::new(work)
        .work(|run| prepare(run, work, &snapshot, none, context(), &mut see))
        .unwrap();
    let found = keys(work, &snapshot, &areas).unwrap();
    let key = found[&months.table].as_ref().unwrap().as_ref().unwrap();
    assert_eq!(key.columns, [months.saving.columns()[0], months.label]);
    assert_eq!(key.repeated, 0);
}

#[test]
fn the_rows_of_a_group_count_as_joined() {
    let text = "Zona;Importe\nNorte;1,50\nSur;2,00\nNorte;3,25\nSur;4,00\nNorte;tres\nEste;1,00\n";
    let mut saving = Saving::new("ventas.csv", text);
    let columns = saving.columns();
    let recipe = &mut saving.test.recipe;
    let table = recipe.tables[0].id;
    recipe.tables[0].steps.clear();
    let decimal = TypeChoice::Decimal {
        mark: Mark::Comma,
        scale: 2,
        unit: None,
    };
    recipe
        .set_type(table, columns[1], decimal, Misfits::SetAside)
        .unwrap();
    let sum = ColumnId(recipe.take_id());
    let group = Action::Group {
        columns: vec![columns[0]],
        figures: vec![Figure {
            what: Summary::Sum,
            column: Some(columns[1]),
            to: new(sum, "Total"),
        }],
    };
    let step = recipe.add_step(table, group).unwrap();
    let rows = "SELECT zona, CAST(total AS TEXT) FROM ventas_csv ORDER BY rowid";
    let count = |saving: &Saving| {
        let table = saving.last().tables.remove(0);
        let joined = (table.saved, table.joined);
        (
            table.read,
            joined,
            table.set_aside,
            table.removed,
            table.rows,
        )
    };
    saving.saves();
    let groups = [
        cells(["Norte", "4.75"]),
        cells(["Sur", "6"]),
        cells(["Este", "1"]),
    ];
    assert_eq!(saving.rows(rows), groups);
    assert_eq!(count(&saving), (6, (0, 5), 1, 0, 3));
    // The same files give the same rows in a new database.
    std::fs::remove_file(&saving.place).unwrap();
    saving.saves();
    assert_eq!(saving.rows(rows), groups);
    // A group that is off joins nothing.
    saving.test.recipe.set_off(table, step, true).unwrap();
    saving.saves();
    assert_eq!(count(&saving), (6, (5, 0), 1, 0, 5));
}
