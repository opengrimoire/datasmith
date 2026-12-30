//! The tables on a Postgres server. Without a server for tests, these do nothing.

use crate::{
    add_all, app, call, change, files_with, has_nothing_new, saving, settled, start, write,
};
use ds_app::App;
use ds_postgres::testing::Database;
use serde_json::{Value, json};
use std::path::Path;

const ORDERS: &str = "Order;Customer;Price\nP-1;Ana;1,50\nP-2;Luis;2,00\nP-3;Eva;3,25\n";
pub(crate) const ROWS: &str =
    "SELECT concat_ws('|', \"order_\", customer, price) FROM public.orders ORDER BY 1";

/// A project whose tables go to a server that nobody chose yet.
pub(crate) fn project(home: &Path) -> App {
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

pub(crate) fn form(database: &Database, password: Option<&str>) -> Value {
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

const CLIENTS: &str = "
    SET search_path = public;
    CREATE TABLE clients (code text PRIMARY KEY, name text, credit numeric(12, 2));
    CREATE VIEW good AS SELECT code FROM clients;
    INSERT INTO clients VALUES ('C-1', 'Ana', 1234.5), ('C-2', 'Luis', 7), ('C-3', 'Eva', NULL);";

#[test]
fn a_server_gives_its_tables_and_is_read_again_when_somebody_asks() {
    let Some(database) = Database::new() else {
        return;
    };
    database.run(CLIENTS);
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Shop" }));
    let password = database.password.reveal();
    let draft = call(&app, "read_server", form(&database, Some(password)));
    settled(&app);
    let shown = call(&app, "draft", json!({ "draft": draft }));
    assert_eq!(shown["problem"], Value::Null);
    assert_eq!(shown["name"], database.server.database);
    assert_eq!(shown["tables"][0]["sheet"], "clients");
    assert_eq!(
        shown["leftOut"],
        json!([{ "table": "good", "column": null, "why": "view" }])
    );
    add_all(&app);
    let project = settled(&app);
    let source = &project["sources"][0];
    assert_eq!(source["place"], Value::Null);
    assert_eq!(source["server"]["host"], database.server.host);
    assert_eq!(source["server"]["hasPassword"], true);
    assert_eq!(project["tables"][0]["name"], "clients");
    assert_eq!(project["tables"][0]["count"]["read"], 3, "{project}");

    database.run("INSERT INTO public.clients VALUES ('C-4', 'Luz', 1)");
    let id = source["id"].clone();
    // The same server is not a second source.
    call(&app, "read_server", form(&database, None));
    let project = settled(&app);
    let again = &project["drafts"][0];
    let shown = call(&app, "draft", json!({ "draft": again["id"] }));
    assert_eq!(shown["again"], id);
    assert_eq!(shown["tables"][0]["count"], 4);
    call(&app, "drop_draft", json!({ "draft": again["id"] }));

    let input = json!({ "source": id, "server": form(&database, None) });
    call(&app, "place_server", input);
    let project = settled(&app);
    assert_eq!(project["tables"][0]["count"]["read"], 4);
    // The password is nowhere else.
    let secrets = files_with(&home.path().join("data/secrets"), password);
    assert_eq!(files_with(home.path(), password), secrets);

    call(
        &app,
        "save_to",
        json!({ "path": home.path().join("shop.sqlite") }),
    );
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["runs"][0]["outcome"], "saved", "{after}");
}

#[test]
fn a_run_says_when_the_server_of_a_source_does_not_let_us_in() {
    let Some(database) = Database::new() else {
        return;
    };
    database.run(CLIENTS);
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Shop" }));
    let password = database.password.reveal();
    call(&app, "read_server", form(&database, Some(password)));
    add_all(&app);
    call(
        &app,
        "save_to",
        json!({ "path": home.path().join("shop.sqlite") }),
    );
    saving(&app);
    for secret in std::fs::read_dir(home.path().join("data/secrets")).unwrap() {
        std::fs::remove_file(secret.unwrap().path()).unwrap();
    }
    start(&app, false);
    let after = saving(&app);
    let expected = json!({ "code": "connection", "why": "login" });
    assert_eq!(after["decision"]["type"], "server", "{after}");
    assert_eq!(after["decision"]["problem"], expected);
    let project = settled(&app);
    assert_eq!(project["sources"][0]["server"]["hasPassword"], false);
}

#[test]
fn a_file_of_text_cannot_become_a_server() {
    let Some(database) = Database::new() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = project(home.path());
    let source = settled(&app)["sources"][0]["id"].clone();
    let password = database.password.reveal();
    let input = json!({ "source": source, "server": form(&database, Some(password)) });
    let problem = app.call("place_server", input).unwrap_err();
    assert_eq!(problem, ds_app::Problem::Request);
}

#[test]
fn a_server_is_tried_before_there_is_a_project_for_it() {
    let Some(database) = Database::new() else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let password = database.password.reveal();
    call(&app, "try_server", form(&database, Some(password)));
    let refused = app.call("try_server", form(&database, Some("wrong")));
    assert!(refused.is_err());
    // Trying keeps nothing, also not the password that works.
    assert!(app.call("try_server", form(&database, None)).is_err());
    assert_eq!(call(&app, "projects", json!({})), json!([]));
}
