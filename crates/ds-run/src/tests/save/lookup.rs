//! A table that brings columns from another table of the project.

use super::super::Test;
use super::{Saving, cells};
use crate::RunError;
use crate::evidence::keys;
use crate::join::{Studies, unions};
use crate::prepare::{Ready, prepare};
use crate::run::Run;
use crate::save::Decision;
use crate::tables::Areas;
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_recipe::recipe::{Action, Key, Match, NewColumn, Taken};

const ORDERS: &str =
    "Folio;Cliente;Importe\nA-1;C-1;1,50\nA-2;C-2;2,00\nA-3;C-9;3,25\nA-4;C-1;4,00\n";
const CLIENTS: &str = "Clave;Nombre;Ciudad\nC-1;Ana;Lima\nC-2;Luis;Cusco\nC-3;Eva;Lima\n";

/// Orders that bring the name of their client. The table of the clients comes later in the recipe.
struct Shop {
    saving: Saving,
    orders: TableId,
    clients: TableId,
    step: StepId,
}

impl Shop {
    fn new() -> Self {
        Self::with(CLIENTS)
    }

    fn with(clients: &str) -> Self {
        let mut saving = Saving::new("orders.csv", ORDERS);
        let test = &mut saving.test;
        let clients = test.add_file("clients.csv", clients)[0];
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
        let orders = test.recipe.tables[0].id;
        let (client, key) = (column(test, orders, 1), column(test, clients, 0));
        let action = Action::Lookup {
            table: clients,
            pairs: vec![Match {
                own: client,
                other: key,
            }],
            take: vec![Taken {
                from: column(test, clients, 1),
                to: NewColumn {
                    id: ColumnId(test.recipe.take_id()),
                    name: "Quien".to_owned(),
                },
            }],
        };
        let step = test.recipe.add_step(orders, action).unwrap();
        Self {
            saving,
            orders,
            clients,
            step,
        }
    }

    fn names(&self) -> Vec<Vec<Option<String>>> {
        self.saving
            .rows("SELECT folio, quien FROM orders_csv ORDER BY folio")
    }
}

/// The id of a column at the end of a table.
fn column(test: &Test, table: TableId, place: usize) -> ColumnId {
    test.snapshot().checked.tables[&table].last[place].id
}

#[test]
fn a_project_finishes_the_other_table_before_the_one_that_reads_it() {
    let shop = Shop::new();
    let test = &shop.saving.test;
    let (_, result, ready) = test.prepare(&test.work);
    result.unwrap();
    let place = |text: String| ready.iter().position(|one| *one == text).unwrap();
    let (orders, clients) = (shop.orders, shop.clients);
    let finished = place(format!("{clients} finished"));
    assert!(finished < place(format!("{orders} 4 of 4")), "{ready:?}");
    let alone = format!("{orders} alone {} 0+1", shop.step);
    assert!(ready.contains(&alone), "{ready:?}");
}

#[test]
fn the_database_has_the_values_of_the_other_table_as_they_are_now() {
    let shop = Shop::new();
    shop.saving.saves();
    let mut expected = [
        cells(["A-1", "Ana"]),
        cells(["A-2", "Luis"]),
        cells(["A-3", ""]),
        cells(["A-4", "Ana"]),
    ];
    assert_eq!(shop.names(), expected);
    let next = CLIENTS.replace("Ana", "Rosa") + "C-9;Olga;Puno\n";
    shop.saving.write("clients.csv", &next);
    shop.saving.saves();
    for (row, name) in expected.iter_mut().zip(["Rosa", "Luis", "Olga", "Rosa"]) {
        row[1] = Some(name.to_owned());
    }
    assert_eq!(shop.names(), expected);
}

#[test]
fn a_new_file_with_a_repeated_key_asks_and_changes_nothing() {
    let mut shop = Shop::new();
    shop.saving.saves();
    let next = format!("{CLIENTS}C-1;Ana Ruiz;Lima\n");
    shop.saving.write("clients.csv", &next);
    let decision = shop.saving.waits();
    let (table, step) = (shop.orders, shop.step);
    assert_eq!(
        decision,
        Decision::NotUnique {
            table,
            step,
            rows: 2
        }
    );
    assert!(
        !shop.saving.accepted.accept(&decision),
        "no answer is right"
    );
}

#[test]
fn a_project_with_a_repeated_key_shows_both_tables_and_the_problem_of_one() {
    let shop = Shop::with(&format!("{CLIENTS}C-1;Ana Ruiz;Lima\n"));
    let test = &shop.saving.test;
    let (_, result, ready) = test.prepare(&test.work);
    result.unwrap();
    let has = |start: String| ready.iter().any(|one| one.starts_with(&start));
    let (orders, clients) = (shop.orders, shop.clients);
    assert!(has(format!("{clients} 4 of 4")), "{ready:?}");
    assert!(has(format!("{orders} first 4")), "{ready:?}");
    let problem = RunError::NotUnique(shop.step, 2);
    assert!(has(format!("{orders}: {problem}")), "{ready:?}");
}

#[test]
fn a_column_that_came_can_be_a_key() {
    let mut shop = Shop::new();
    let test = &mut shop.saving.test;
    let new = column(test, shop.orders, 2);
    let key = Key::Columns { columns: vec![new] };
    test.recipe.tables[0].key = Some(key);
    let decision = shop.saving.waits();
    let is_right = matches!(decision, Decision::Key { table, .. } if table == shop.orders);
    assert!(is_right, "{decision:?}");
}

#[test]
fn keys_are_found_also_when_the_other_table_was_removed_from_the_working_data() {
    let shop = Shop::new();
    let test = &shop.saving.test;
    let snapshot = test.snapshot();
    let mut areas = Areas::default();
    let run = Run::new(&test.work);
    let mut see = |ready| {
        if let Ready::Area(area, found, _) = ready {
            areas.files.insert(area, *found);
        }
    };
    let (work, none) = (&test.work, Areas::default());
    run.work(|run| prepare(run, work, &snapshot, none, super::context(), &mut see))
        .unwrap();
    // The name is known, and another job already removed the table.
    areas.finished.insert(shop.clients, "t_gone".to_owned());
    for _ in 0..2 {
        let found = keys(work, &snapshot, &areas).unwrap();
        assert!(found[&shop.orders].is_ok() && found[&shop.clients].is_ok());
    }
}

#[test]
fn a_table_that_another_one_reads_cannot_go_away() {
    let mut shop = Shop::new();
    let test = &mut shop.saving.test;
    for (place, name) in [(0, "Cliente"), (2, "Folio")] {
        let column = column(test, shop.clients, place);
        let renamed = test.recipe.rename(shop.clients, column, name.to_owned());
        renamed.unwrap();
    }
    let mut studies = Studies::new();
    let mut see = |ready| {
        if let Ready::Studied(area, found) = ready {
            studies.insert(area, found);
        }
    };
    let (work, snapshot) = (&test.work, test.snapshot());
    let run = Run::new(work);
    run.work(|run| {
        prepare(
            run,
            work,
            &snapshot,
            Areas::default(),
            super::context(),
            &mut see,
        )
    })
    .unwrap();
    assert_eq!(unions(&test.recipe, shop.orders, &studies), []);
    test.recipe.remove_step(shop.orders, shop.step).unwrap();
    let found = unions(&test.recipe, shop.orders, &studies);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].table, shop.clients);
}
