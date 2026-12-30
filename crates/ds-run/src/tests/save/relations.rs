//! Rows that refer to a row of another table.

use super::Saving;
use crate::prepare::{Ready, prepare};
use crate::run::Run;
use crate::save::{Decision, End};
use crate::tables::Areas;
use ds_recipe::check::check;
use ds_recipe::ids::{ColumnId, RelationId, TableId};
use ds_recipe::recipe::{Action, Key, Way, WithoutPartner};

const ORDERS: &str =
    "Folio;Cliente;Importe\nA-1;C-1;1,50\nA-2;C-2;2,00\nA-3;C-9;3,25\nA-4;C-1;4,00\nA-5;;5,75\n";
const CLIENTS: &str = "Clave;Nombre\nC-1;Ana\nC-2;Luis\nC-3;Eva\n";

/// Orders that refer to their client.
pub(super) struct Shop {
    pub(super) saving: Saving,
    orders: TableId,
    clients: TableId,
    relation: RelationId,
}

impl Shop {
    pub(super) fn with_orders() -> Self {
        Self::new(ORDERS, CLIENTS)
    }

    fn new(orders: &str, clients: &str) -> Self {
        let mut saving = Saving::new("orders.csv", orders);
        let test = &mut saving.test;
        let clients = test.add_file("clients.csv", clients)[0];
        let recipe = &mut test.recipe;
        for area in recipe.sources.iter_mut().flat_map(|one| &mut one.areas) {
            area.open.clear();
        }
        for step in recipe.tables.iter_mut().flat_map(|one| &mut one.steps) {
            step.open = false;
        }
        let orders = recipe.tables[0].id;
        let column = |table: TableId, place: usize| -> ColumnId {
            check(recipe).unwrap().tables[&table].last[place].id
        };
        let (client, key) = (column(orders, 1), column(clients, 0));
        recipe
            .set_key(clients, Some(Key::Columns { columns: vec![key] }))
            .unwrap();
        let relation = recipe.relate(orders, vec![client], clients).unwrap();
        Self {
            saving,
            orders,
            clients,
            relation,
        }
    }

    pub(super) fn decide(&mut self, choice: WithoutPartner) {
        let recipe = &mut self.saving.test.recipe;
        recipe.set_without_partner(self.relation, choice).unwrap();
    }

    fn rows(&self, sql: &str) -> Vec<String> {
        let text = |cell: Option<String>| cell.unwrap_or_else(|| "-".to_owned());
        let rows = self.saving.rows(sql).into_iter();
        rows.map(|row| row.into_iter().map(text).collect::<Vec<_>>().join("|"))
            .collect()
    }

    fn of_orders(&self) -> Vec<String> {
        self.rows("SELECT folio, cliente FROM orders_csv ORDER BY rowid")
    }

    fn of_clients(&self) -> Vec<String> {
        self.rows("SELECT * FROM clients_csv ORDER BY rowid")
    }

    /// Of a table: rows that it read, saved and set aside, rows of the database, and the ones that no file has.
    fn count(&self, table: TableId) -> [u64; 5] {
        let tables = self.saving.last().tables.into_iter();
        let mut tables = tables.filter(|known| known.table == table);
        let one = tables.next().unwrap();
        assert_eq!(
            one.read,
            one.saved + one.joined + one.set_aside + one.removed
        );
        [one.read, one.saved, one.set_aside, one.rows, one.added]
    }
}

/// Forty orders of four clients. The function can give another client to an order.
fn many(client: impl Fn(usize) -> Option<&'static str>) -> String {
    let lines = (0..40).map(|place| {
        let own = ["C-1", "C-2", "C-3", "C-1"][place % 4];
        let client = client(place).unwrap_or(own);
        format!("A-{};{client};{},50\n", place + 10, place + 1)
    });
    format!("Folio;Cliente;Importe\n{}", lines.collect::<String>())
}

#[test]
fn a_reference_to_nothing_needs_a_decision() {
    let shop = Shop::new(ORDERS, CLIENTS);
    let question = Decision::NoPartner {
        table: shop.orders,
        relation: shop.relation,
        rows: 1,
        examples: vec!["C-9".to_owned()],
    };
    assert!(!question.can_be_accepted());
    assert_eq!(shop.saving.waits(), question);

    // Nobody is asked when each value has its row. An empty reference is no reference.
    let shop = Shop::new(&ORDERS.replace("C-9", "C-3"), CLIENTS);
    shop.saving.saves();
    assert_eq!(shop.count(shop.orders), [5, 5, 0, 5, 0]);
}

#[test]
fn each_choice_leaves_no_reference_to_nothing() {
    let mut shop = Shop::new(ORDERS, CLIENTS);
    shop.decide(WithoutPartner::SetAside);
    shop.saving.saves();
    assert_eq!(shop.of_orders(), ["A-1|C-1", "A-2|C-2", "A-4|C-1", "A-5|-"]);
    assert_eq!(shop.of_clients(), ["C-1|Ana", "C-2|Luis", "C-3|Eva"]);
    assert_eq!(shop.count(shop.orders), [5, 4, 1, 4, 0]);

    shop.decide(WithoutPartner::Empty);
    shop.saving.saves();
    let orders = ["A-1|C-1", "A-2|C-2", "A-3|-", "A-4|C-1", "A-5|-"];
    assert_eq!(shop.of_orders(), orders);
    assert_eq!(shop.count(shop.orders), [5, 5, 0, 5, 0]);

    shop.decide(WithoutPartner::Add);
    shop.saving.saves();
    let orders = ["A-1|C-1", "A-2|C-2", "A-3|C-9", "A-4|C-1", "A-5|-"];
    assert_eq!(shop.of_orders(), orders);
    let clients = ["C-1|Ana", "C-2|Luis", "C-3|Eva", "C-9|-"];
    assert_eq!(shop.of_clients(), clients);
    assert_eq!(shop.count(shop.orders), [5, 5, 0, 5, 0]);
    assert_eq!(shop.count(shop.clients), [3, 3, 0, 4, 1]);
}

#[test]
fn a_new_file_asks_when_it_has_more_references_to_nothing() {
    for choice in [
        WithoutPartner::SetAside,
        WithoutPartner::Empty,
        WithoutPartner::Add,
    ] {
        let mut shop = Shop::new(&many(|_| None), CLIENTS);
        shop.decide(choice);
        shop.saving.learns();
        let next = many(|place| (place % 10 == 5).then_some("C-7"));
        shop.saving.write("orders.csv", next);
        let decision = shop.saving.waits();
        let Decision::FewPartners {
            area,
            relation,
            before,
            now,
            examples,
            ..
        } = &decision
        else {
            panic!("another question: {decision:?}")
        };
        assert!(area.is_some());
        assert_eq!(*relation, shop.relation);
        assert_eq!((before.rows, before.of), (0, 40));
        assert_eq!((now.rows, now.of), (4, 40));
        assert_eq!(*examples, ["C-7"]);
        shop.saving.accepts(&decision);
    }
}

#[test]
fn a_new_file_of_the_other_table_asks_too() {
    let mut shop = Shop::new(&many(|_| None), CLIENTS);
    shop.decide(WithoutPartner::SetAside);
    shop.saving.learns();
    let without = CLIENTS.replace("C-2;Luis", "C-8;Luis");
    shop.saving.write("clients.csv", without);
    let decision = shop.saving.waits();
    let is_right =
        matches!(&decision, Decision::FewPartners { area: None, now, .. } if now.rows == 10);
    assert!(is_right, "{decision:?}");
    shop.saving.accepts(&decision);
    assert_eq!(shop.count(shop.orders), [40, 30, 10, 30, 0]);
}

#[test]
fn a_decision_after_the_last_run_is_not_asked_again() {
    let mut shop = Shop::new(&many(|_| None), CLIENTS);
    shop.saving.learns();
    let next = many(|place| (place % 10 == 5).then_some("C-7"));
    shop.saving.write("orders.csv", next);
    let decision = shop.saving.waits();
    let is_right = matches!(decision, Decision::NoPartner { rows: 4, .. });
    assert!(is_right, "{decision:?}");
    shop.decide(WithoutPartner::SetAside);
    shop.saving.learns();
    assert_eq!(shop.count(shop.orders), [40, 36, 4, 36, 0]);
    assert!(matches!(shop.saving.save().1, Ok(End::NothingNew(_))));
}

#[test]
fn the_app_sees_the_same_rows_before_a_run() {
    let mut shop = Shop::new(ORDERS, CLIENTS);
    shop.decide(WithoutPartner::Add);
    let test = &shop.saving.test;
    let snapshot = test.snapshot();
    let run = Run::new(&test.work);
    let mut last: Vec<(TableId, u64, u64)> = Vec::new();
    let mut see = |ready| match ready {
        Ready::Counted(table, counted) => {
            last.retain(|(known, ..)| *known != table);
            last.push((table, counted.count.rows, counted.count.added));
        }
        Ready::Related(table, found) => {
            let [(relation, order)] = &found[..] else {
                panic!("one relation");
            };
            let related = (table, *relation, order.rows);
            assert_eq!(related, (shop.orders, shop.relation, 1));
        }
        _ => {}
    };
    prepare(
        &run,
        &test.work,
        &snapshot,
        Areas::default(),
        super::super::context(),
        &mut see,
    )
    .unwrap();
    last.sort_unstable();
    let mut wanted = vec![(shop.orders, 5, 0), (shop.clients, 4, 1)];
    wanted.sort_unstable();
    assert_eq!(last, wanted);
}

/// The database has the clients of `CLIENTS`. The next files only have one of them, and one that nobody knows.
fn later(way: Way, choice: WithoutPartner) -> Shop {
    let mut shop = Shop::new(&ORDERS.replace("C-9", "C-3"), CLIENTS);
    shop.decide(choice);
    let recipe = &mut shop.saving.test.recipe;
    let folio = check(recipe).unwrap().tables[&shop.orders].last[0].id;
    let key = Some(Key::Columns {
        columns: vec![folio],
    });
    recipe.set_key(shop.orders, key).unwrap();
    shop.saving.saves();
    shop.saving.test.recipe.set_way(way).expect("a database");
    let clients = "Clave;Nombre\nC-1;Ana\nC-4;Leo\n";
    shop.saving.write("clients.csv", clients);
    shop.saving.write("orders.csv", LATER);
    shop
}

const LATER: &str =
    "Folio;Cliente;Importe\nA-6;C-2;6,25\nA-7;C-4;7,50\nA-8;C-3;8,75\nA-9;C-1;9,00\n";

#[test]
fn a_reference_finds_a_row_that_only_the_database_has() {
    for way in [Way::Add, Way::Update] {
        let shop = later(way, WithoutPartner::SetAside);
        shop.saving.saves();
        assert_eq!(shop.count(shop.orders), [4, 4, 0, 4, 0]);
        assert_eq!(shop.count(shop.clients), [2, 2, 0, 2, 0]);
        let clients = ["C-1|Ana", "C-2|Luis", "C-3|Eva", "C-4|Leo"];
        assert_eq!(shop.of_clients(), clients);
        let orders = ["A-6|C-2", "A-7|C-4", "A-8|C-3", "A-9|C-1"];
        assert_eq!(shop.of_orders()[5..], orders);
        let wrong = "SELECT CAST(count(*) AS TEXT) FROM pragma_foreign_key_check";
        assert_eq!(shop.rows(wrong), ["0"]);
        shop.saving.has_all();
    }
}

#[test]
fn a_new_database_only_has_the_rows_of_the_files() {
    let shop = later(Way::Replace, WithoutPartner::Empty);
    shop.saving.saves();
    assert_eq!(shop.of_clients(), ["C-1|Ana", "C-4|Leo"]);
    let expected = ["A-6|-", "A-7|C-4", "A-8|-", "A-9|C-1"];
    assert_eq!(shop.of_orders(), expected);
}

#[test]
fn a_row_is_only_made_when_the_database_does_not_have_it() {
    let shop = later(Way::Add, WithoutPartner::Add);
    shop.saving.write("orders.csv", LATER.replace("C-1", "C-8"));
    shop.saving.saves();
    assert_eq!(shop.count(shop.clients), [2, 2, 0, 3, 1]);
    let expected = ["C-1|Ana", "C-2|Luis", "C-3|Eva", "C-4|Leo", "C-8|-"];
    assert_eq!(shop.of_clients(), expected);
    shop.saving.has_all();
}

#[test]
fn a_database_with_another_key_cannot_be_kept() {
    let mut shop = later(Way::Add, WithoutPartner::Empty);
    let checked = check(&shop.saving.test.recipe).unwrap();
    let name = checked.tables[&shop.clients].last[1].id;
    let recipe = &mut shop.saving.test.recipe;
    recipe.unrelate(shop.relation).unwrap();
    recipe
        .set_key(
            shop.clients,
            Some(Key::Columns {
                columns: vec![name],
            }),
        )
        .unwrap();
    let client = checked.tables[&shop.orders].last[1].id;
    recipe
        .relate(shop.orders, vec![client], shop.clients)
        .unwrap();

    let question = shop.saving.waits();
    let is_right = matches!(&question, Decision::Structure { table: Some(table), longer: None, .. }
        if *table == shop.clients);
    assert!(is_right, "{question:?}");
}

#[test]
fn a_database_made_again_has_no_partners_of_the_old_one() {
    let mut shop = later(Way::Add, WithoutPartner::SetAside);
    let recipe = &mut shop.saving.test.recipe;
    let amount = check(recipe).unwrap().tables[&shop.orders].last[2].id;
    let remove = Action::Remove {
        columns: vec![amount],
    };
    recipe.add_step(shop.orders, remove).unwrap();

    let question = shop.saving.waits();
    let is_right = matches!(&question, Decision::Structure { table: Some(table), longer: None, .. }
        if *table == shop.orders);
    assert!(is_right, "{question:?}");
    shop.saving.accepts(&question);
    assert_eq!(shop.saving.last().tables.len(), 2);
    assert_eq!(shop.count(shop.orders), [4, 2, 2, 2, 0]);
    assert_eq!(shop.of_orders(), ["A-7|C-4", "A-9|C-1"]);
    assert_eq!(shop.of_clients(), ["C-1|Ana", "C-4|Leo"]);
}

#[test]
fn a_partner_that_comes_later_brings_a_row_of_a_loaded_file() {
    let mut shop = Shop::new(ORDERS, CLIENTS);
    shop.decide(WithoutPartner::SetAside);
    shop.saving.saves();
    assert_eq!(shop.count(shop.orders), [5, 4, 1, 4, 0]);
    shop.saving
        .test
        .recipe
        .set_way(Way::Add)
        .expect("a database");
    shop.saving.has_all();
    shop.saving
        .write("clients.csv", "Clave;Nombre\nC-8;Leo\nC-9;Sol\n");
    let decision = shop.saving.waits();
    let is_right = matches!(
        decision,
        Decision::RowsThere {
            rows: 5,
            there: 4,
            was_loaded: true,
            can_repeat: true,
            ..
        }
    );
    assert!(is_right, "{decision:?}");
    assert!(shop.saving.accepted.leave_out(&decision));
    shop.saving.saves();
    let orders = ["A-1|C-1", "A-2|C-2", "A-4|C-1", "A-5|-", "A-3|C-9"];
    assert_eq!(shop.of_orders(), orders);
    shop.saving.has_all();
}
