//! The tables on a Postgres server. Without a server for tests, these do nothing.

use crate::{add_all, app, call, change, files_with, has_nothing_new, saving, start, write};
use ds_app::App;
use ds_postgres::testing::Database;
use serde_json::{Value, json};
use std::path::Path;

const ORDERS: &str = "Order;Customer;Price\nP-1;Ana;1,50\nP-2;Luis;2,00\nP-3;Eva;3,25\n";
const ROWS: &str =
    "SELECT concat_ws('|', \"order_\", customer, price) FROM public.orders ORDER BY 1";

/// A project whose tables go to a server that nobody chose yet.
fn project(home: &Path) -> App {
    let app = app(home);
    let file = write(home, "orders.csv", ORDERS);
    call(&app, "create_project", json!({ "name": "Shop" }));
    call(&app, "read_files", json!({ "paths": [file] }));
    add_all(&app);
    change(
        &app,
        &json!({ "type": "setDestination", "kind": "postgres" }),
    );
    app
}

fn form(database: &Database, password: Option<&str>) -> Value {
    json!({
        "host": format!(" {} ", database.server.host),
        "port": database.server.port,
        "database": database.server.database,
        "schema": database.server.schema,
        "user": database.server.user,
        "protection": "off",
        "authority": null,
        "password": password,
    })
}

#[test]
fn the_tables_go_to_a_server_when_a_person_says_which() {
    let Some(database) = Database::new() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = project(home.path());
    // Nobody can guess a server.
    let before = saving(&app);
    assert_eq!(before["kind"], "postgres");
    assert_eq!(before["place"], "");
    assert_eq!([&before["chosen"], &before["ready"]], [false, false]);
    assert_eq!(before["server"], Value::Null);

    let password = database.password.reveal();
    let after = call(&app, "use_server", form(&database, Some(password)));
    assert_eq!([&after["chosen"], &after["ready"]], [true, true]);
    assert_eq!(after["server"]["host"], database.server.host);
    assert_eq!(after["server"]["hasPassword"], true);
    // The password is in its own file and nowhere else, and the window never gets it back.
    assert!(!after.to_string().contains(password));
    let secrets = files_with(&home.path().join("data/secrets"), password);
    assert_eq!(secrets.len(), 1, "{secrets:?}");
    assert_eq!(files_with(home.path(), password), secrets);

    start(&app, false);
    let after = saving(&app);
    let last = &after["runs"][0];
    assert_eq!(
        [&last["outcome"], &last["kind"]],
        ["saved", "postgres"],
        "{after}"
    );
    assert_eq!(last["dictionary"]["type"], "written");
    let folder = last["dictionary"]["folder"].as_str().unwrap();
    assert_eq!(
        Path::new(folder).canonicalize().unwrap(),
        home.path().canonicalize().unwrap()
    );
    assert_eq!(
        database.texts(ROWS),
        ["P-1|Ana|1.50", "P-2|Luis|2.00", "P-3|Eva|3.25"]
    );
    start(&app, false);
    assert!(has_nothing_new(&saving(&app)));
    // The address without a password uses the one that is there.
    let again = call(&app, "use_server", form(&database, None));
    assert_eq!(again["server"]["hasPassword"], true);
}

#[test]
fn a_server_that_does_not_work_is_not_chosen() {
    let Some(database) = Database::new() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = project(home.path());
    let problem = |input: Value| {
        let problem = app.call("use_server", input).unwrap_err();
        serde_json::to_value(problem).unwrap()
    };
    let refused = problem(form(&database, Some("another-word")));
    assert_eq!(refused, json!({ "code": "connection", "why": "login" }));
    let mut input = form(&database, Some(database.password.reveal()));
    input["database"] = json!("nothing_here");
    assert_eq!(problem(input)["why"], "noDatabase");
    let after = saving(&app);
    assert_eq!([&after["chosen"], &after["ready"]], [false, false]);
    assert!(files_with(home.path(), "another-word").is_empty());
}

#[test]
fn a_server_and_a_file_do_not_take_the_place_of_the_other() {
    let Some(database) = Database::new() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = project(home.path());
    let password = database.password.reveal();
    let mut input = form(&database, Some(password));
    input["schema"] = json!("new_one");
    call(&app, "use_server", input);
    // A schema that is not there yet is made with the tables.
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
    let count = "SELECT count(*)::text FROM new_one.orders";
    assert_eq!(database.texts(count), ["3"]);
    change(&app, &json!({ "type": "setDestination", "kind": "sqlite" }));
    let view = saving(&app);
    assert_eq!([&view["chosen"], &view["ready"]], [false, true]);
    assert!(view["place"].as_str().unwrap().ends_with("shop.sqlite"));
    let problem = app.call("use_server", form(&database, Some(password)));
    assert!(problem.is_err());
    // The next day, a server that was chosen is still the one.
    change(
        &app,
        &json!({ "type": "setDestination", "kind": "postgres" }),
    );
    assert_eq!(saving(&app)["server"]["host"], database.server.host);
}
