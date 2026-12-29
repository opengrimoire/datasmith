//! The complete path of a small company, through the same commands as the window: `pnpm run scenario`.
//!
//! It starts with an empty home, prints each check, and stops at the first one that is wrong. With the server of
//! `scripts/postgres.ts` it goes the path a second time, to Postgres.
//! `scenario <empty folder>` keeps the files and the databases there.

mod alone;
mod company;
mod person;
mod place;
mod protected;

use company::{Company, MONTHS};
use ds_postgres::testing::Database;
use person::{Person, balances, items};
use place::Place;
use protected::protects;
use serde_json::{Value, json};
use std::error::Error;
use std::path::PathBuf;

type Outcome<T> = Result<T, Box<dyn Error>>;

/// What each client bought, with the city from the table of clients and the price from the orders.
const SALES: &str = "SELECT c.client_code || '|' || c.client_city || '|' || \
    CAST(CAST(round(sum(o.units * o.unit_price) * 100) AS BIGINT) AS TEXT) \
    FROM @orders o JOIN @client c ON c.client_code = o.client_code \
    JOIN @products p ON p.product_code = o.product_code \
    JOIN @sellers s ON s.seller_code = o.seller_code \
    GROUP BY c.client_code, c.client_city ORDER BY 1";
const RECEIVED: &str = "SELECT CAST(count(*) AS TEXT) || '|' || \
    CAST(CAST(round(sum(p.amount) * 100) AS BIGINT) AS TEXT) \
    FROM @payments p JOIN @orders o ON o.order_ = p.order_";
const STOCK: &str = "SELECT CAST(count(*) AS TEXT) FROM @stock s \
    JOIN @products p ON p.product_code = s.product_code";
/// The relations that a developer expects.
const RELATIONS: [&str; 5] = [
    "orders to client",
    "orders to products",
    "orders to sellers",
    "payments to orders",
    "stock to products",
];

/// Prints a check that is right, or ends with the one that is wrong.
fn check(what: &str, is_right: bool, found: &dyn std::fmt::Debug) -> Outcome<()> {
    if is_right {
        println!("  ok  {what}");
        Ok(())
    } else {
        Err(format!("WRONG: {what}. Found: {found:?}").into())
    }
}

/// The result of the last run, with one place for each row.
fn is_saved(after: &Value) -> Outcome<u64> {
    let last = &after["runs"][0];
    if after["decision"] != Value::Null || last["outcome"] != "saved" {
        return Err(format!("not saved: {} {last}", after["decision"]).into());
    }
    let tables = items(&last["tables"]).iter();
    tables.map(|table| balances(&table["count"])).sum()
}

/// One path: a company, a person with the app, and the place of the result.
struct Journey<'a> {
    company: &'a Company,
    files: PathBuf,
    person: Person,
    place: Place,
    /// The home of the person, with everything that the app writes for itself.
    home: PathBuf,
    /// Where the protected copy goes.
    copy: Place,
}

impl Journey<'_> {
    /// The database has exactly what the files say until a month, and `stock` months of the stock.
    fn is_right(&self, last: usize, stock: usize) -> Outcome<()> {
        let faults = self.place.faults()?;
        check(
            "the database finds no broken rule",
            faults.is_empty(),
            &faults,
        )?;
        let relations = self.place.relations()?;
        check(
            "the five relations are there",
            relations == RELATIONS,
            &relations,
        )?;
        let sales = self.place.texts(SALES)?;
        let what = "the sales of each client are the ones of the files";
        check(what, sales == self.company.sales(last), &sales)?;
        let received = self.place.texts(RECEIVED)?;
        let what = "the payments are the ones of the files";
        check(what, received == [self.company.received(last)], &received)?;
        let found = self.place.texts(STOCK)?;
        check(
            "the stock has a row for each month",
            found == [(stock * 12).to_string()],
            &found,
        )
    }

    /// Everything that the checks read, to see that nothing changed.
    fn content(&self) -> Outcome<Vec<String>> {
        let mut content = self.place.texts(SALES)?;
        content.extend(self.place.texts(RECEIVED)?);
        content.extend(self.place.texts(STOCK)?);
        Ok(content)
    }

    fn imports(&self) -> Outcome<()> {
        let person = &self.person;
        let projects = person.call("projects", json!({}))?;
        check(
            "the home is empty",
            !projects.to_string().contains("\"key\""),
            &projects,
        )?;
        self.company.write(&self.files, 1)?;
        person.call("create_project", json!({ "name": "Northfield" }))?;
        for name in [
            "orders",
            "products.xlsx",
            "sellers.tsv",
            "payments.json",
            "stock.csv",
        ] {
            person.adds(&self.files.join(name))?;
        }
        let guesses = person.accepts_guesses()?;
        let project = person.waits()?;
        let tables = items(&project["tables"]);
        let read: u64 = tables
            .iter()
            .map(|table| balances(&table["count"]))
            .sum::<Outcome<_>>()?;
        let names: Vec<&Value> = tables.iter().map(|table| &table["name"]).collect();
        check(
            "five sources with title rows, totals and several formats are five tables",
            tables.len() == 5,
            &names,
        )?;
        println!(
            "      {read} rows, {guesses} guesses accepted, {} questions",
            project["questions"]
        );
        Ok(())
    }

    /// The sellers lose the spaces that nobody sees, the months of the stock become rows, and one wide table becomes
    /// several.
    fn relates(&self) -> Outcome<()> {
        let person = &self.person;
        let cleaned = person.accepts_spaces()?;
        check(
            "the spaces that nobody sees are offered for cleaning",
            cleaned == 1,
            &cleaned,
        )?;
        let project = person.waits()?;
        let stock = items(&project["tables"])
            .iter()
            .find(|table| table["name"] == "stock");
        let stock = stock.ok_or("no table for the stock")?;
        let months = items(&stock["columns"])[1..]
            .iter()
            .map(|column| &column["id"]);
        let step = json!({
            "type": "unpivot", "columns": months.collect::<Vec<_>>(), "label": "Month", "value": "Stock",
            "leaveOut": false,
        });
        person.keeps_step(&project, stock, &step)?;
        let proposals = person.accepts_proposals()?;
        let project = person.waits()?;
        let left = &project["proposals"];
        check("no proposal is left", items(left).is_empty(), left)?;
        println!("      {proposals} proposals accepted");
        Ok(())
    }

    /// Says where the tables go.
    fn chooses(&self) -> Outcome<()> {
        match &self.place {
            Place::File(path) => {
                self.person.call("save_to", json!({ "path": path }))?;
            }
            Place::Server(_) => {
                self.person
                    .changes(&json!({ "type": "setDestination", "kind": "postgres" }))?;
                let form = self.place.form().ok_or("no server")?;
                self.person.call("use_server", form)?;
            }
        }
        Ok(())
    }

    fn goes(&self) -> Outcome<()> {
        let way = self.person.call("helper_way", json!({}))?;
        check(
            "in an empty home no way to a language model is chosen",
            way["way"] == json!({ "type": "off" }) && way["hasKey"] == false,
            &way,
        )?;
        self.imports()?;
        self.relates()?;
        self.chooses()?;
        let person = &self.person;
        let read = is_saved(&person.saves(None)?)?;
        println!("  ok  the count balances: each of the {read} rows has one place");
        self.is_right(1, 2)?;
        let after = person.saves(None)?;
        check(
            "the same files again change nothing",
            after["runs"][0]["outcome"] == "nothingNew",
            &after["runs"][0],
        )?;

        println!("  The files of {}", MONTHS[2].0);
        self.company.write(&self.files, 2)?;
        let before = self.content()?;
        let after = person.saves(None)?;
        let asked = &after["decision"];
        check(
            "a new column stops the run with a question",
            asked["type"] == "newColumns",
            asked,
        )?;
        check(
            "the database did not change",
            self.content()? == before,
            &"another content",
        )?;
        is_saved(&person.saves(Some("yes"))?)?;
        self.is_right(2, 3)?;

        println!("  The files of {}, with another header", MONTHS[3].0);
        std::fs::write(
            self.files.join(Company::file(3)),
            self.company.orders(3, "Pieces"),
        )?;
        std::fs::write(self.files.join("payments.json"), self.company.payments(3))?;
        let before = self.content()?;
        let after = person.saves(None)?;
        let asked = &after["decision"];
        check(
            "a column that is not there stops the run with a question about that file",
            asked["name"] == "2026-12.csv" && asked["why"]["type"] == "noColumns",
            asked,
        )?;
        let again = person.saves(None)?;
        check(
            "without an answer it stops again",
            again["decision"]["why"]["type"] == "noColumns",
            &again["decision"],
        )?;
        check(
            "the database did not change",
            self.content()? == before,
            &"another content",
        )?;
        is_saved(&person.saves(Some("yes"))?)?;
        self.is_right(3, 3)?;
        let planted = self.company.planted();
        let orders = self.company.until(3);
        protects(
            person,
            (&self.home, &self.files),
            (&self.place, &self.copy),
            &planted,
            orders,
        )?;
        self.runs_alone()
    }
}

/// Says if the program can reach another computer. The script decides if that is an error.
fn looks_for_a_network() {
    // Two lines of titles, then one line for each connection of the computer.
    let list = std::fs::read_to_string("/proc/net/dev").unwrap_or_default();
    let names: Vec<&str> = list
        .lines()
        .skip(2)
        .filter_map(|line| Some(line.split_once(':')?.0.trim()))
        .collect();
    if names == ["lo"] {
        println!("  ok  there is no network");
    } else {
        println!("  --  this system did not take the network away");
    }
}

/// Goes both paths. The files and the databases stay in `kept`, when the caller names a folder.
fn run(kept: Option<PathBuf>) -> Outcome<()> {
    looks_for_a_network();
    let company = Company::new();
    let temporary = tempfile::tempdir()?;
    let home = kept.unwrap_or_else(|| temporary.path().to_owned());
    let copy = home.join("shared").join("university.sqlite");
    let mut places = vec![(
        "SQLite",
        Place::File(home.join("company.sqlite")),
        Place::File(copy),
    )];
    if let (Some(database), Some(copy)) = (Database::by_socket(), Database::by_socket()) {
        places.push((
            "Postgres",
            Place::Server(Box::new(database)),
            Place::Server(Box::new(copy)),
        ));
    } else {
        println!("  --  Postgres: skipped, no server");
    }
    std::fs::create_dir_all(home.join("shared"))?;
    for (name, place, copy) in places {
        println!("The path to {name}");
        let own = home.join(name);
        let journey = Journey {
            company: &company,
            files: own.join("files"),
            person: Person::new(&own),
            place,
            home: own,
            copy,
        };
        std::fs::create_dir_all(&journey.files)?;
        journey.goes()?;
    }
    let requests = ds_app::requests_to_a_model();
    check(
        "the complete path made no request to a language model",
        requests == 0,
        &requests,
    )?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run(std::env::args_os().nth(1).map(PathBuf::from)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
