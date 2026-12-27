//! Columns that move to a table of their own.

use super::Saving;
use crate::save::Decision;
use ds_recipe::check::check;
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_recipe::recipe::{Action, Condition, Conflicts, Key, NewColumn, WithoutPartner};

const ORDERS: &str = "Folio;Cliente;Ciudad;Importe\n\
    A-1;Ana;Lima;1,50\nA-2;Luis;Cusco;2,00\nA-3;Ana;Lima;3,25\nA-4;Eva;Puno;4,00\nA-5;Luis;Cusco;5,75\n";

/// Orders with the city of the customer in a table of its own.
struct Orders {
    saving: Saving,
    orders: TableId,
    customers: TableId,
    step: StepId,
}

impl Orders {
    fn new(text: &str) -> Self {
        let mut saving = Saving::new("orders.csv", text);
        let columns = saving.columns();
        let recipe = &mut saving.test.recipe;
        let orders = recipe.tables[0].id;
        let name = "Customers".to_owned();
        let customers = recipe.split(orders, name, vec![columns[1]], vec![columns[2]]);
        let step = recipe.tables[0].steps.last().unwrap().id;
        Self {
            saving,
            orders,
            customers: customers.unwrap(),
            step,
        }
    }

    fn decide(&mut self, choice: Conflicts) {
        let recipe = &mut self.saving.test.recipe;
        recipe
            .set_conflicts(self.orders, self.step, choice)
            .unwrap();
    }

    fn rows(&self, table: &str) -> Vec<String> {
        let sql = format!("SELECT * FROM {table} ORDER BY rowid");
        let rows = self.saving.rows(&sql).into_iter();
        let text = |cell: Option<String>| cell.unwrap_or_else(|| "-".to_owned());
        rows.map(|row| row.into_iter().map(text).collect::<Vec<_>>().join("|"))
            .collect()
    }

    /// Of each table: rows that it read, saved, set aside and removed, and rows of the database.
    fn counts(&self) -> Vec<[u64; 5]> {
        let tables = self.saving.last().tables.into_iter();
        let count = tables.map(|table| {
            assert_eq!(
                table.read,
                table.saved + table.joined + table.set_aside + table.removed
            );
            [
                table.read,
                table.saved,
                table.set_aside,
                table.removed,
                table.rows,
            ]
        });
        count.collect()
    }
}

#[test]
fn both_tables_are_in_the_database_and_every_row_is_counted() {
    let shop = Orders::new(ORDERS);
    shop.saving.saves();
    let orders =
        "SELECT folio, cliente, CAST(importe AS TEXT) FROM orders_csv WHERE cliente = 'Luis'";
    let texts = |row: [&str; 3]| row.map(|text| Some(text.to_owned())).to_vec();
    let found = [["A-2", "Luis", "2"], ["A-5", "Luis", "5.75"]].map(texts);
    assert_eq!(shop.saving.rows(orders), found);
    assert_eq!(
        shop.rows("customers"),
        ["Ana|Lima", "Luis|Cusco", "Eva|Puno"]
    );
    assert_eq!(shop.counts(), [[5, 5, 0, 0, 5], [3, 3, 0, 0, 3]]);
    let columns = "SELECT name FROM pragma_table_info('orders_csv') ORDER BY cid";
    let names = ["folio", "cliente", "importe"].map(|name| vec![Some(name.to_owned())]);
    assert_eq!(shop.saving.rows(columns), names);
}

#[test]
fn rows_that_say_something_else_need_a_decision() {
    let other = ORDERS.replace("A-5;Luis;Cusco", "A-5;Luis;Tacna");
    let mut shop = Orders::new(&other);
    let (table, step) = (shop.orders, shop.step);
    let question = |rows, filled| Decision::Conflicts {
        table,
        step,
        rows,
        filled,
    };
    assert_eq!(shop.saving.waits(), question(1, 0));

    shop.decide(Conflicts::SetAside);
    shop.saving.saves();
    assert_eq!(
        shop.rows("customers"),
        ["Ana|Lima", "Luis|Cusco", "Eva|Puno"]
    );
    assert_eq!(shop.counts(), [[5, 4, 1, 0, 4], [3, 3, 0, 0, 3]]);

    shop.decide(Conflicts::Last);
    shop.saving.saves();
    assert_eq!(
        shop.rows("customers"),
        ["Ana|Lima", "Luis|Tacna", "Eva|Puno"]
    );
    assert_eq!(shop.counts(), [[5, 5, 0, 0, 5], [3, 3, 0, 0, 3]]);

    // A value that fills an empty cell also needs a word of the person.
    let empty = ORDERS.replace("A-5;Luis;Cusco", "A-5;Luis;");
    assert_eq!(Orders::new(&empty).saving.waits(), question(0, 1));
}

#[test]
fn a_row_without_a_key_waits_when_it_would_lose_a_value() {
    let text = ORDERS
        .replace("A-4;Eva;Puno", "A-4;;Puno")
        .replace("A-5;Luis;Cusco", "A-5;;");
    let shop = Orders::new(&text);
    shop.saving.saves();
    assert_eq!(shop.rows("customers"), ["Ana|Lima", "Luis|Cusco"]);
    assert_eq!(shop.counts(), [[5, 4, 1, 0, 4], [2, 2, 0, 0, 2]]);
}

#[test]
fn a_part_can_have_steps_and_lose_rows_of_its_own() {
    let text = format!("{ORDERS}A-6;Rosa;;1,25\n");
    let mut shop = Orders::new(&text);
    let recipe = &mut shop.saving.test.recipe;
    let table = |id: TableId| recipe.tables.iter().find(|table| table.id == id).unwrap();
    let Some(Key::Columns { columns: key }) = table(shop.customers).key.clone() else {
        panic!("the part has no key")
    };
    let city = check(recipe).unwrap().tables[&shop.customers].last[1].id;
    let to = NewColumn {
        id: ColumnId(recipe.take_id()),
        name: "Alias".to_owned(),
    };
    let copy = Action::Copy { column: key[0], to };
    recipe.add_step(shop.customers, copy).unwrap();
    let filter = Action::Filter {
        keep: true,
        condition: Condition::NotEmpty { column: city },
    };
    recipe.add_step(shop.customers, filter).unwrap();
    // The order of Rosa refers to a customer that the filter removed.
    let relation = recipe.relations[0].id;
    let decision = shop.saving.waits();
    let is_right = matches!(decision, Decision::NoPartner { rows: 1, .. });
    assert!(is_right, "{decision:?}");
    let recipe = &mut shop.saving.test.recipe;
    recipe
        .set_without_partner(relation, WithoutPartner::Empty)
        .unwrap();
    shop.saving.saves();
    let customers = ["Ana|Ana|Lima", "Luis|Luis|Cusco", "Eva|Eva|Puno"];
    assert_eq!(shop.rows("customers"), customers);
    assert_eq!(shop.counts(), [[6, 6, 0, 0, 6], [4, 3, 0, 1, 3]]);
}

#[test]
fn a_type_before_the_split_reads_the_values_of_the_part() {
    let text = "Folio;Cliente;Alta;Importe\nA-1;Ana;31/01/2026;1,50\nA-2;Luis;15/02/2026;2,00\n\
        A-3;Ana;31/01/2026;3,25\n";
    let shop = Orders::new(text);
    shop.saving.saves();
    assert_eq!(
        shop.rows("customers"),
        ["Ana|2026-01-31", "Luis|2026-02-15"]
    );
}

/// Forty orders of four customers.
fn many(city: impl Fn(usize, &'static str) -> String) -> String {
    let customers = [
        ("Ana", "Lima"),
        ("Luis", "Cusco"),
        ("Eva", "Puno"),
        ("Rosa", "Tacna"),
    ];
    let lines = customers.into_iter().cycle().take(40).enumerate();
    let lines = lines.map(|(place, (name, own))| {
        let city = city(place, own);
        format!("A-{};{name};{city};{},50\n", place + 10, place + 1)
    });
    format!(
        "Folio;Cliente;Ciudad;Importe\n{}",
        lines.collect::<String>()
    )
}

#[test]
fn the_next_file_asks_when_more_rows_disagree() {
    for choice in [Conflicts::SetAside, Conflicts::MostCommon, Conflicts::Last] {
        let mut shop = Orders::new(&many(|_, own| own.to_owned()));
        shop.decide(choice);
        shop.saving.learns();
        // The first four of the ten orders of one customer.
        let is_other = |place: usize| place < 16 && place.is_multiple_of(4);
        let next = many(|place, own| if is_other(place) { "Cusco" } else { own }.to_owned());
        shop.saving.write("orders.csv", next);
        let decision = shop.saving.waits();
        let Decision::NoFit {
            table, step, now, ..
        } = &decision
        else {
            panic!("another question: {decision:?}")
        };
        assert_eq!((*table, *step), (shop.orders, shop.step));
        assert_eq!((now.rows, now.of), (4, 40));
        shop.saving.accepts(&decision);
        let of_ana = shop.rows("customers").remove(0);
        assert_eq!(of_ana, "Ana|Lima");
    }
}

#[test]
fn a_moved_column_that_changes_its_writing_asks_like_any_other() {
    let shop = Orders::new(&many(|_, own| own.to_owned()));
    let mut shop = shop;
    shop.saving.learns();
    shop.saving
        .write("orders.csv", many(|_, own| own.to_uppercase()));
    let decision = shop.saving.waits();
    let Decision::OtherLook { table, columns, .. } = &decision else {
        panic!("another question: {decision:?}")
    };
    assert_eq!((*table, columns.len()), (shop.orders, 1));
}

#[test]
fn two_parts_of_one_table_do_not_count_a_row_twice() {
    let text = "Folio;Cliente;Ciudad;Clave;Producto\n\
        A-1;Ana;Lima;P1;Sal\nA-2;Ana;Lima;P2;Pan\nA-3;Ana;Puno;P1;Sal\nA-4;Luis;Cusco;P2;Miel\nA-5;Luis;Cusco;P2;Pan\n";
    let mut shop = Orders::new(text);
    let columns = check(&shop.saving.test.recipe).unwrap().tables[&shop.orders]
        .last
        .clone();
    let recipe = &mut shop.saving.test.recipe;
    let (code, product) = (columns[2].id, columns[3].id);
    recipe
        .split(
            shop.orders,
            "Products".to_owned(),
            vec![code],
            vec![product],
        )
        .unwrap();
    let step = recipe.tables[0].steps.last().unwrap().id;
    recipe
        .set_conflicts(shop.orders, step, Conflicts::SetAside)
        .unwrap();
    shop.decide(Conflicts::SetAside);
    shop.saving.saves();
    assert_eq!(shop.rows("customers"), ["Ana|Lima", "Luis|Cusco"]);
    assert_eq!(shop.rows("products"), ["P1|Sal", "P2|Pan"]);
    let counts = shop.counts();
    assert_eq!(counts[0], [5, 3, 2, 0, 3]);
}
