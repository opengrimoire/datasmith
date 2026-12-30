//! A protected copy of the company for somebody else, and the search for what it must not have.

use crate::person::{Person, items};
use crate::place::Place;
use crate::{Outcome, RELATIONS, check};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Orders that reach their client, their product and their seller.
pub const JOINED: &str = "SELECT CAST(count(*) AS TEXT) FROM @orders o \
    JOIN @client c ON c.client_code = o.client_code \
    JOIN @products p ON p.product_code = o.product_code \
    JOIN @sellers s ON s.seller_code = o.seller_code";
/// The tables of the company.
const TABLES: [&str; 6] = [
    "client", "orders", "payments", "products", "sellers", "stock",
];

/// The tables where no row belongs to a person.
const ABOUT_NOBODY: [&str; 2] = ["products", "stock"];

/// The screen of the copy, after the app looked at the rows with the present decisions.
fn looks(person: &Person) -> Outcome<Value> {
    let input = json!({ "copy": null });
    person.call("protection", input.clone())?;
    person.waits()?;
    let view = person.call("protection", input)?;
    if view["waits"] == false && view["problem"].is_null() {
        Ok(view)
    } else {
        Err(format!("the copy is not measured: {}", view["problem"]).into())
    }
}

/// Says who each table is about. The app asks when nothing shows a person, and these tables are about nobody.
fn names_people(person: &Person) -> Outcome<Value> {
    let view = looks(person)?;
    let mut people = Vec::new();
    let mut asked = Vec::new();
    for table in items(&view["tables"]) {
        let who = if table["guess"].is_null() {
            asked.push(table["name"].as_str().unwrap_or_default());
            json!({ "type": "nobody" })
        } else {
            table["guess"].clone()
        };
        people.push(json!({ "table": table["id"], "who": who }));
    }
    asked.sort_unstable();
    check(
        "the app asks who the products and the stock are about, and knows the others",
        asked == ABOUT_NOBODY,
        &asked,
    )?;
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"],
        "people": people, "columns": [], "links": [],
    });
    person.call("confirm", input)?;
    looks(person)
}

/// Accepts what the app says about the people and about each column.
fn confirms(person: &Person) -> Outcome<Value> {
    let view = names_people(person)?;
    let mut columns = Vec::new();
    let mut links = Vec::new();
    for table in items(&view["tables"]) {
        let guessed: Vec<&Value> = items(&table["guessedLinks"])
            .iter()
            .map(|guess| &guess["link"])
            .collect();
        links.push(json!({ "table": table["id"], "links": guessed }));
        for column in items(&table["columns"]) {
            let guess = &column["guess"];
            columns.push(json!({
                "table": table["id"], "column": column["id"],
                "class": guess["class"], "identifier": guess["identifier"],
            }));
        }
    }
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"],
        "people": [], "columns": columns, "links": links,
    });
    person.call("confirm", input)?;
    looks(person)
}

/// Takes the smallest change that puts everybody in a group of the chosen size.
fn improves(person: &Person) -> Outcome<Value> {
    let view = looks(person)?;
    let input = json!({ "revision": view["revision"], "copy": view["copy"]["id"] });
    person.call("search_better", input)?;
    let view = looks(person)?;
    let better = &view["remains"]["better"];
    check(
        "the app finds a change that puts everybody in a group",
        better["type"] == "found" && better["whole"].is_object(),
        better,
    )?;
    let input = json!({
        "revision": view["revision"], "copy": view["copy"]["id"], "nearly": false,
    });
    person.call("accept_better", input)?;
    looks(person)
}

/// Files of a folder that have one of the texts, without the ones that may have it.
fn with(folder: &Path, texts: &[String], may: &dyn Fn(&Path) -> bool) -> Outcome<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        // A file without content has no text. The file that holds the project for this program is one of them, and
        // Windows lets nobody else read it.
        if may(&path) || (path.is_file() && entry.metadata()?.len() == 0) {
            continue;
        }
        if path.is_dir() {
            found.extend(with(&path, texts, may)?);
        } else {
            let content = std::fs::read(&path)?;
            let content = String::from_utf8_lossy(&content);
            if texts.iter().any(|text| content.contains(text)) {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// The texts that are in a row of a database.
pub fn left<'a>(place: &Place, texts: &'a [String]) -> Outcome<Vec<&'a String>> {
    let mut rows = Vec::new();
    for table in TABLES {
        rows.extend(place.rows(table)?);
    }
    let there = |text: &&String| rows.iter().any(|row| row.contains(*text));
    Ok(texts.iter().filter(there).collect())
}

/// Makes a copy of `original` for another organization in `place`, and looks at it as its receiver does.
///
/// `own` is the home of the person, `files` has the originals, and `planted` are texts that only the originals have.
pub fn protects(
    person: &Person,
    (own, files): (&Path, &Path),
    (original, place): (&Place, &Place),
    planted: &[String],
    orders: usize,
) -> Outcome<()> {
    println!("  A protected copy");
    let view = looks(person)?;
    let input = json!({
        "revision": view["revision"], "name": "For the university",
        "receiver": "organization", "language": "en",
    });
    person.call("add_copy", input)?;
    let view = looks(person)?;
    let blocks = &view["remains"]["blocks"];
    check(
        "a column that nobody confirmed is not in the copy",
        blocks[0]["type"] == "noColumns",
        blocks,
    )?;
    let view = confirms(person)?;
    let blocks = &view["remains"]["blocks"];
    check("nothing blocks the copy", items(blocks).is_empty(), blocks)?;
    let few = &view["remains"]["few"];
    let view = if few == 0 {
        view.clone()
    } else {
        improves(person)?
    };
    let few = &view["remains"]["few"];
    check("nobody is in a small group", few == 0, few)?;

    let copy = view["copy"]["id"].clone();
    match place {
        Place::File(path) => {
            person.call("copy_to", json!({ "copy": copy, "path": path }))?;
        }
        Place::Server(_) => {
            let input = json!({
                "revision": view["revision"], "copy": copy,
                "change": { "type": "kind", "kind": "postgres" },
            });
            person.call("change_copy", input)?;
            let server = place.form().ok_or("no server")?;
            person.call("copy_to_server", json!({ "copy": copy, "server": server }))?;
        }
    }
    let view = looks(person)?;
    let input = json!({ "revision": view["revision"], "copy": copy, "language": "en" });
    person.call("save_copy", input)?;
    let view = looks(person)?;
    let end = &view["end"];
    check("the copy is written", end["type"] == "saved", end)?;

    let faults = place.faults()?;
    check("the copy has no broken rule", faults.is_empty(), &faults)?;
    let relations = place.relations()?;
    check(
        "the copy has the five relations",
        relations == RELATIONS,
        &relations,
    )?;
    let joined = place.texts(JOINED)?;
    check(
        "each order of the copy reaches its client, its product and its seller",
        joined == [orders.to_string()],
        &joined,
    )?;
    let there = left(original, planted)?;
    check(
        "the original has all names, mails, phones and codes of the clients",
        !planted.is_empty() && there.len() == planted.len(),
        &there.len(),
    )?;
    let there = left(place, planted)?;
    check("no row of the copy has one", there.is_empty(), &there)?;
    let names = [".csv".to_owned()];
    let there = (left(original, &names)?.len(), left(place, &names)?.len());
    check(
        "the original says the file of each order, and the copy does not",
        there == (1, 0),
        &there,
    )?;
    let products = |place: &Place| {
        place.rows("products").map(|mut rows| {
            rows.sort_unstable();
            rows
        })
    };
    let (before, after) = (products(original)?, products(place)?);
    check(
        "the products are the same, because they are about nobody",
        !before.is_empty() && before == after,
        &(before.len(), after.len()),
    )?;
    // The files of the person and the working data are the only places with originals.
    let may = |path: &Path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        path == files || name.starts_with("work.duckdb")
    };
    let mut found = with(own, planted, &may)?;
    if let Place::File(path) = place {
        let folder = path.parent().ok_or("no folder")?;
        found.extend(with(folder, planted, &|_| false)?);
    }
    check(
        "no file of the copy, its report, its dictionary or the records has one either",
        found.is_empty(),
        &found,
    )
}
