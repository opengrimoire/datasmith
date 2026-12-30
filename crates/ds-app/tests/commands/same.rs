//! The same recipe and the same files give the same content of the database, on each system.

use crate::{accept_open, add_all, app, balances, call, named, saving, settled, start, write};
use ds_app::App;
use ds_lab::random::Random;
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use std::path::Path;

/// Rows of the largest file.
const SALES: usize = 3_000;
/// The content of the database on each system. It changes only when a step or the writer gives another result, or when
/// the files of this test change.
const CONTENT: u64 = 9_516_930_252_987_703_965;

/// Files with missing cells, spaces, repeated rows, decimals, dates and letters outside ASCII.
fn files(home: &Path) {
    let mut random = Random::new(1, "same");
    let mut sales = vec!["Order;Day;City;Units;Price;Person".to_owned()];
    let mut visits = vec!["Visit,Shop,Minutes".to_owned()];
    for row in 0..SALES {
        let order = if random.chance(3) { row / 2 } else { row };
        let city = random.pick(&["Lyon", "Orléans", "ORLÉANS", " Nîmes", "Brest", ""]);
        let person = random.pick(&["Zoé Ruiz", "Leo Díaz", "Mia  Sol", "Åsa Berg", ""]);
        let price = random.between(100, 99_999);
        let (day, month) = (random.between(1, 28), random.between(1, 12));
        let units = random.between(1, 40);
        sales.push(format!(
            "V-{order:05};{day:02}/{month:02}/2026;{city};{units};{}.{:02};{person}",
            price / 100,
            price % 100
        ));
        let shop = random.pick(&["North", "South", "Île", "Est"]);
        visits.push(format!("{},{shop},{}", row + 1, random.between(1, 90)));
    }
    write(home, "sales.csv", &(sales.join("\n") + "\n"));
    write(home, "visits.csv", &(visits.join("\n") + "\n"));
    let regions = "City,Region,January,February\nLyon,East,10.5,11.25\nOrléans,Centre,7,\n\
        Nîmes,South,3.75,4\nBrest,West,,9.5\n";
    write(home, "regions.csv", regions);
}

/// The id of a column.
fn id(project: &Value, table: &str, column: &str) -> Value {
    let columns = &named(&project["tables"], table)["columns"];
    named(columns, column)["id"].clone()
}

/// Adds a step at the end of a table.
fn add(app: &App, table: &str, to: impl Fn(&Value) -> Value) {
    let project = settled(app);
    let input = json!({
        "revision": project["status"]["revision"], "table": named(&project["tables"], table)["id"],
        "step": null, "to": to(&project),
    });
    call(app, "try_step", input);
    let trial = settled(app)["trial"].clone();
    assert_eq!(trial["problem"], Value::Null, "{trial}");
    call(app, "accept_trial", json!({ "number": trial["number"] }));
    accept_open(app, &settled(app));
}

/// Steps of each kind that can depend on the order of the rows, on threads or on the rules for text of a system.
fn steps(app: &App) {
    let sales = |project: &Value, column: &str| id(project, "sales", column);
    add(
        app,
        "sales",
        |project| json!({ "type": "fill", "columns": [sales(project, "Person")] }),
    );
    add(app, "sales", |project| {
        let columns = [sales(project, "City"), sales(project, "Person")];
        json!({ "type": "clean", "columns": columns, "spaces": true, "accents": false, "case": "words" })
    });
    add(app, "sales", |project| {
        let keep = json!({ "type": "largest", "column": sales(project, "Price") });
        let columns = [sales(project, "Order")];
        json!({ "type": "duplicates", "all": false, "columns": columns, "keep": keep })
    });
    add(
        app,
        "sales",
        |_| json!({ "type": "formula", "text": "round([Units] * [Price] / 3, 2)", "language": "en", "name": "Third" }),
    );
    add(app, "sales", |project| {
        json!({
            "type": "lookup", "table": named(&project["tables"], "regions")["id"],
            "pairs": [{ "own": sales(project, "City"), "other": id(project, "regions", "City") }],
            "take": [{ "column": id(project, "regions", "Region"), "name": "Region" }],
        })
    });
    add(app, "sales", |project| {
        json!({
            "type": "cut", "column": sales(project, "Person"), "at": "space", "from": "start",
            "names": ["First name", "Last name"],
        })
    });
    add(app, "sales", |project| {
        let rule = json!({ "type": "notEmpty", "column": sales(project, "City") });
        json!({ "type": "rule", "rule": rule, "otherwise": "setAside" })
    });
    add(app, "visits", |project| {
        let minutes = id(project, "visits", "Minutes");
        let figure = |what: &str| json!({ "what": what, "column": minutes, "name": what });
        let figures = ["average", "sum", "first", "last"].map(figure);
        json!({ "type": "group", "columns": [id(project, "visits", "Shop")], "figures": figures })
    });
}

/// FNV-1a, which is enough to compare content that nobody attacks.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The definitions of the tables and all their rows, in the order of the file.
pub(crate) fn content(place: &Path) -> String {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let options = SqliteConnectOptions::new().filename(place).read_only(true);
        let mut connection = options.connect().await.unwrap();
        let tables: Vec<(String, String)> = sqlx::query_as(
            "select name, sql from sqlite_schema where sql is not null order by name",
        )
        .fetch_all(&mut connection)
        .await
        .unwrap();
        let mut all = Vec::new();
        for (name, sql) in tables {
            all.push(sql);
            let columns: Vec<String> =
                sqlx::query_scalar("select name from pragma_table_info(?) order by cid")
                    .bind(&name)
                    .fetch_all(&mut connection)
                    .await
                    .unwrap();
            // An index has a definition and no rows.
            if columns.is_empty() {
                continue;
            }
            // The text of each value with its type, so that 1 and '1' are different.
            let values: Vec<String> = columns
                .iter()
                .map(|name| format!("quote(\"{name}\")"))
                .collect();
            let rows = format!("select {} from \"{name}\"", values.join(" || '|' || "));
            let rows: Vec<String> = sqlx::query_scalar(AssertSqlSafe(rows))
                .fetch_all(&mut connection)
                .await
                .unwrap();
            all.extend(rows);
        }
        connection.close().await.unwrap();
        all.join("\n")
    })
}

/// A project with steps of every kind, before its first save.
pub(crate) fn sales(home: &Path) -> App {
    let app = app(home);
    files(home);
    call(&app, "create_project", json!({ "name": "Sales" }));
    let paths = ["sales.csv", "visits.csv", "regions.csv"].map(|name| home.join(name));
    call(&app, "read_files", json!({ "paths": paths }));
    accept_open(&app, &add_all(&app));
    steps(&app);
    app
}

#[test]
fn each_system_gives_the_same_database() {
    let home = tempfile::tempdir().unwrap();
    let app = sales(home.path());

    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_eq!(after["decision"], Value::Null, "{after}");
    let tables = after["runs"][0]["tables"].as_array().unwrap();
    assert_eq!(tables.len(), 3);
    for table in tables {
        balances(&table["count"]);
    }
    let content = content(&home.path().join("sales.sqlite"));
    let start: String = content.chars().take(1_500).collect();
    assert_eq!(hash(&content), CONTENT, "the database starts with\n{start}");
}
