//! A folder whose files are one table, through the commands.

use crate::{
    app, balances, call, change, files_with, has_nothing_new, named, number, page, saving, say,
    settled, start, step_of, write,
};
use ds_app::{App, Problem};
use ds_lab::write::sheet::{Cell, Sheet, Workbook};
use ds_lab::write::{text, xlsx};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const JANUARY: &str =
    "Order;Day;Amount\nA-1;15/01/2026;1,50\nA-2;16/01/2026;2,50\nA-3;31/01/2026;3,50\n";
/// The same columns in another order.
const FEBRUARY: &str =
    "Amount;Order;Day\n4,50;B-1;15/02/2026\n5,50;B-2;16/02/2026\n6,50;B-3;27/02/2026\n";
const MARCH: &str = "Order;Day;Amount\nC-1;15/03/2026;7,50\nC-2;30/03/2026;8,50\n";
/// The order of the date is another one.
const AMERICAN: &str = "Order;Day;Amount\nD-1;04/15/2026;1,50\nD-2;04/16/2026;2,50\n";

/// A folder with these files.
fn folder(home: &Path, files: &[(&str, &str)]) -> PathBuf {
    let folder = home.join("Sales 1.2");
    std::fs::create_dir_all(&folder).unwrap();
    for (name, text) in files {
        write(&folder, name, text);
    }
    folder
}

/// Reads the folder in a new project, and gives its draft.
fn read(app: &App, folder: &Path) -> Value {
    call(app, "create_project", json!({ "name": "Sales" }));
    call(app, "read_files", json!({ "paths": [folder] }));
    draft(app)
}

/// The only draft, after the app read it.
fn draft(app: &App) -> Value {
    let project = settled(app);
    let drafts = project["drafts"].as_array().unwrap();
    assert_eq!(drafts.len(), 1);
    let draft = call(app, "draft", json!({ "draft": drafts[0]["id"] }));
    assert_eq!(draft["problem"], Value::Null);
    draft
}

/// Puts the draft in the project, with a column for the name of the file.
fn add(app: &App, draft: &Value) -> Value {
    let tables = &draft["proposed"];
    let input = json!({ "draft": draft["id"], "tables": tables, "column": "File" });
    call(app, "add_draft", input);
    settled(app)
}

fn read_again(app: &App, project: &Value) -> Value {
    let source = &project["sources"][0]["id"];
    call(app, "read_again", json!({ "source": source }));
    draft(app)
}

/// Uses a file of the draft, or leaves it out.
fn uses(app: &App, before: &Value, name: &str, uses: bool) -> Value {
    let change = json!({ "type": "file", "name": name, "uses": uses });
    let input = json!({ "draft": before["id"], "change": change });
    call(app, "change_draft", input);
    draft(app)
}

fn file<'a>(draft: &'a Value, name: &str) -> &'a Value {
    named(&draft["folder"]["files"], name)
}

/// Saves the project, and gives what the app says after it.
fn save(app: &App) -> Value {
    saving(app);
    start(app, false);
    saving(app)
}

/// Goes on without the file that the last run asked about.
fn without(app: &App, asked: &Value) -> Value {
    say(app, asked, "without")
}

fn accept(app: &App) -> Value {
    start(app, true);
    saving(app)
}

fn is_saved(after: &Value) -> bool {
    after["decision"] == Value::Null && after["runs"][0]["outcome"] == "saved"
}

fn rows(app: &App, project: &Value) -> Vec<(String, u64)> {
    let page = page(
        app,
        project,
        &project["tables"][0],
        &json!({ "type": "all" }),
    );
    let rows = page["rows"].as_array().unwrap().iter();
    rows.map(|row| {
        let file = row["file"].as_str().unwrap().to_owned();
        (file, row["line"].as_u64().unwrap())
    })
    .collect()
}

#[test]
fn a_folder_is_one_table_that_knows_the_file_of_each_row() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let files = [
        ("2026-02.csv", FEBRUARY),
        ("2026-01.csv", JANUARY),
        (".hidden.csv", MARCH),
        ("~$2026-01.csv", MARCH),
        ("notes.pdf", "not a table"),
        ("2026-03.csv", MARCH),
    ];
    let folder = folder(home.path(), &files);

    let draft = read(&app, &folder);
    assert_eq!(draft["name"], "Sales 1.2");
    let view = &draft["folder"];
    let names: Vec<_> = view["files"].as_array().unwrap().iter().collect();
    let names: Vec<_> = names.iter().map(|file| &file["name"]).collect();
    assert_eq!(names, ["2026-01.csv", "2026-02.csv", "2026-03.csv"]);
    assert_eq!(view["others"], 1);
    assert_eq!(view["telling"], true);
    assert_eq!(draft["tables"][0]["count"], 8);
    assert_eq!(draft["tables"][0]["columns"].as_array().unwrap().len(), 3);

    let project = add(&app, &draft);
    assert_eq!(project["questions"], 0, "{project}");
    assert_eq!(project["sources"][0]["files"][1]["rows"], 3);
    let heads = project["tables"][0]["columns"].as_array().unwrap();
    let heads: Vec<_> = heads.iter().map(|column| &column["name"]).collect();
    assert_eq!(heads, ["Order", "Day", "Amount", "File"]);
    balances(&project["tables"][0]["count"]);
    let rows = rows(&app, &project);
    assert_eq!(rows.len(), 8);
    assert_eq!(rows[2], ("2026-01.csv".to_owned(), 4));
    assert_eq!(rows[3], ("2026-02.csv".to_owned(), 2));

    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let place = home.path().join("sales.sqlite");
    let february =
        "SELECT count(*) FROM sales_1_2 WHERE file = '2026-02.csv' AND order_ LIKE 'B-%'";
    assert_eq!(number(&place, february), 3);
    // The names can be personal: only the private part, the working data and the database have them.
    assert_eq!(
        files_with(&home.path().join("data"), "2026-02.csv"),
        ["private.json"]
    );
}

#[test]
fn a_new_file_enters_when_the_project_is_saved_and_not_before() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(
        home.path(),
        &[("2026-01.csv", JANUARY), ("2026-02.csv", FEBRUARY)],
    );
    let first = app(home.path());
    let draft = read(&first, &folder);
    let project = add(&first, &draft);
    let key = project["key"].clone();
    call(&first, "close_project", json!({}));

    // The working data is gone too, so every file is read again.
    write(&folder, "2026-03.csv", MARCH);
    std::fs::remove_dir_all(home.path().join("cache")).unwrap();
    let second = app(home.path());
    call(&second, "open_project", json!({ "key": key }));
    call(&second, "prepare", json!({}));
    let project = settled(&second);
    assert_eq!(project["tables"][0]["count"]["read"], 6, "{project}");
    assert_eq!(rows(&second, &project).len(), 6);

    let after = save(&second);
    assert!(is_saved(&after), "{after}");
    let project = settled(&second);
    assert_eq!(project["sources"][0]["files"].as_array().unwrap().len(), 3);
    assert_eq!(project["tables"][0]["count"]["read"], 8);
    assert_eq!(rows(&second, &project).len(), 8);
}

#[test]
fn a_project_with_a_folder_opens_without_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("a.csv", JANUARY), ("b.csv", FEBRUARY)]);
    let first = app(home.path());
    let draft = read(&first, &folder);
    assert_eq!(draft["folder"]["telling"], false);
    let key = add(&first, &draft)["key"].clone();
    call(&first, "close_project", json!({}));

    std::fs::remove_dir_all(&folder).unwrap();
    let second = app(home.path());
    call(&second, "open_project", json!({ "key": key }));
    call(&second, "prepare", json!({}));
    let project = settled(&second);
    assert_eq!(project["sources"][0]["areas"][0]["problem"], Value::Null);
    assert_eq!(rows(&second, &project).len(), 6);
}

#[test]
fn a_file_with_another_order_of_the_date_stays_outside() {
    let home = tempfile::tempdir().unwrap();
    let files = [("1.csv", JANUARY), ("2.csv", FEBRUARY), ("3.csv", AMERICAN)];
    let folder = folder(home.path(), &files);
    let app = app(home.path());

    let draft = read(&app, &folder);
    let american = &file(&draft, "3.csv")["state"];
    assert_eq!(*american, json!({ "type": "otherWay", "columns": ["Day"] }));
    assert_eq!(draft["tables"][0]["count"], 6);
    let project = add(&app, &draft);
    assert_eq!(project["questions"], 0, "{project}");
    // A person already left it out, so the run does not ask.
    let after = save(&app);
    assert!(is_saved(&after), "{after}");

    // The next one is new, so the run asks about it.
    let next = AMERICAN.replace("D-", "E-").replace("04/", "05/");
    write(&folder, "4.csv", &next);
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    assert_eq!(decision["name"], "4.csv");
    assert_eq!(decision["canLeaveOut"], true);
    assert_eq!(decision["why"]["type"], "otherWay");
    let after = without(&app, &asked);
    assert!(has_nothing_new(&after), "{after}");
    let project = settled(&app);
    assert_eq!(named(&project["sources"][0]["files"], "4.csv")["out"], true);
    assert_eq!(project["tables"][0]["count"]["read"], 6);
    assert!(has_nothing_new(&save(&app)));
}

#[test]
fn a_file_of_something_else_can_only_be_left_out() {
    let home = tempfile::tempdir().unwrap();
    let files = [("1.csv", JANUARY), ("2.csv", FEBRUARY)];
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));

    write(
        &folder,
        "phones.csv",
        "Phone;Owner\n555;Ana\n556;Luis\n557;Eva\n",
    );
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    assert_eq!(decision["canAccept"], false);
    assert_eq!(decision["canLeaveOut"], true);
    assert_eq!(decision["isNew"], true);
    let after = without(&app, &asked);
    assert!(has_nothing_new(&after), "{after}");
    assert_eq!(settled(&app)["tables"][0]["count"]["read"], 6);
    assert!(has_nothing_new(&save(&app)));
}

#[test]
fn files_that_are_gone_are_a_question() {
    let home = tempfile::tempdir().unwrap();
    let files = [("1.csv", JANUARY), ("2.csv", FEBRUARY), ("3.csv", MARCH)];
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));

    std::fs::remove_file(folder.join("3.csv")).unwrap();
    let asked = save(&app);
    assert_eq!(asked["decision"]["type"], "filesGone", "{asked}");
    assert_eq!(asked["decision"]["names"], json!(["3.csv"]));
    let after = accept(&app);
    assert!(is_saved(&after), "{after}");
    let project = settled(&app);
    assert_eq!(project["tables"][0]["count"]["read"], 6);
    assert_eq!(project["sources"][0]["files"].as_array().unwrap().len(), 2);
}

/// Five clients, whose codes start at a number.
fn some_clients(from: usize) -> String {
    let rows = (from..from + 5).map(|place| format!("K-{place},Client {place}\n"));
    format!("Code,Name\n{}", rows.collect::<String>())
}

/// Twenty orders of clients, half of them with codes from 10 and half with codes from 20.
fn some_orders(first: usize) -> String {
    let rows = (0..20).map(|place| {
        let client = if place % 2 == 0 { 10 } else { 20 } + place % 5;
        format!("A-{},K-{client}\n", first + place)
    });
    format!("Order,Client\n{}", rows.collect::<String>())
}

/// A folder of files and one file, whose orders refer to their clients. Saved one time.
fn related(home: &Path, files: &[(&str, &str)], (name, text): (&str, &str)) -> App {
    let app = app(home);
    add(&app, &read(&app, &folder(home, files)));
    let file = write(home, name, text);
    call(&app, "read_files", json!({ "paths": [file] }));
    crate::add_all(&app);
    let project = settled(&app);
    let find = |header: &str| {
        let tables = project["tables"].as_array().unwrap().iter();
        let mut columns = tables.flat_map(|table| {
            let columns = table["columns"].as_array().unwrap().iter();
            columns.map(|column| (table["id"].clone(), column))
        });
        let (table, column) = columns
            .find(|(_, column)| column["name"] == header)
            .unwrap();
        (table, column["id"].clone())
    };
    let ((clients, code), (orders, client)) = (find("Code"), find("Client"));
    let key = json!({ "type": "columns", "columns": [code] });
    crate::change(
        &app,
        &json!({ "type": "setKey", "table": clients, "key": key }),
    );
    let relate = json!({
        "type": "relate", "table": orders, "columns": [client], "to": clients, "key": [code],
    });
    crate::change(&app, &relate);
    let project = settled(&app);
    let mut tables = project["tables"].as_array().unwrap().iter();
    let relation = &tables.find(|table| table["id"] == orders).unwrap()["relations"][0]["id"];
    let choose = json!({ "type": "setWithoutPartner", "relation": relation, "choice": "setAside" });
    crate::change(&app, &choose);
    settled(&app);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    app
}

#[test]
fn rows_that_lose_their_partner_with_a_file_are_a_question() {
    let home = tempfile::tempdir().unwrap();
    let (north, south) = (some_clients(10), some_clients(20));
    let files = [("1.csv", north.as_str()), ("2.csv", south.as_str())];
    let app = related(home.path(), &files, ("orders.csv", &some_orders(100)));

    std::fs::remove_file(home.path().join("Sales 1.2/2.csv")).unwrap();
    let asked = save(&app);
    assert_eq!(asked["decision"]["type"], "filesGone", "{asked}");
    // The orders did not change, but half of their clients left with the file.
    let asked = accept(&app);
    assert_eq!(asked["decision"]["type"], "fewPartners", "{asked}");
    assert_eq!(asked["decision"]["now"]["rows"], 10, "{asked}");
    let after = accept(&app);
    assert!(is_saved(&after), "{after}");
}

#[test]
fn an_answer_about_a_new_file_does_not_speak_for_the_old_rows() {
    let home = tempfile::tempdir().unwrap();
    let clients = some_clients(10) + some_clients(20).trim_start_matches("Code,Name\n");
    let orders = some_orders(100);
    let app = related(
        home.path(),
        &[("1.csv", &orders)],
        ("clients.csv", &clients),
    );

    let next = some_orders(200).replace("K-1", "K-7");
    write(&home.path().join("Sales 1.2"), "2.csv", &next);
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    assert_eq!(decision["why"]["type"], "fewPartners", "{asked}");

    // Now the old orders miss clients too.
    write(home.path(), "clients.csv", &clients.replace("K-2", "K-8"));
    let asked = save(&app);
    assert_eq!(asked["decision"]["type"], "inFolder", "{asked}");
    let asked = accept(&app);
    assert_eq!(asked["decision"]["type"], "fewPartners", "{asked}");
    assert!(is_saved(&accept(&app)));
}

#[test]
fn a_file_with_the_content_of_another_one_is_gone() {
    let home = tempfile::tempdir().unwrap();
    let files = [("1.csv", JANUARY), ("2.csv", FEBRUARY), ("3.csv", MARCH)];
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    let draft = read(&app, &folder);
    add(&app, &uses(&app, &draft, "2.csv", false));
    assert!(is_saved(&save(&app)));

    // One that the project reads, and one that it leaves out.
    for copied in [JANUARY, FEBRUARY] {
        write(&folder, "3.csv", copied);
        let asked = save(&app);
        assert_eq!(asked["decision"]["type"], "filesGone", "{asked}");
        assert_eq!(asked["decision"]["names"], json!(["3.csv"]));
    }

    // The same new content in both files has the rows of only one of them.
    let next = MARCH.replace("C-", "F-");
    write(&folder, "1.csv", &next);
    write(&folder, "3.csv", &next);
    let asked = save(&app);
    assert_eq!(asked["decision"]["type"], "filesGone", "{asked}");
    assert_eq!(asked["decision"]["names"], json!(["3.csv"]));

    // A new content of its own is only a file that changed.
    write(&folder, "1.csv", JANUARY);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
}

#[test]
fn a_value_from_above_stays_in_its_file() {
    let home = tempfile::tempdir().unwrap();
    let text = |code: char, first: &str| {
        format!(
            "Order;Day;City\n{code}-1;01/02/2026;{first}\n{code}-2;13/02/2026;\n\
             {code}-3;14/02/2026;Puebla\n{code}-4;15/02/2026;\n"
        )
    };
    let files = [("1.csv", text('A', "Mérida")), ("2.csv", text('B', ""))];
    let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    let project = add(&app, &read(&app, &folder));
    crate::accept_open(&app, &project);
    let project = settled(&app);
    let table = &project["tables"][0];
    let column = &named(&table["columns"], "City")["id"];
    let to = json!({ "type": "fill", "columns": [column] });
    let input = json!({
        "revision": project["status"]["revision"], "table": table["id"], "step": null, "to": to,
    });
    let number = call(&app, "try_step", input)["trial"]["number"].clone();
    settled(&app);
    call(&app, "accept_trial", json!({ "number": number }));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let database = PathBuf::from(after["place"].as_str().unwrap());
    let count = |condition: &str| {
        let sql = format!("select count(*) from sales_1_2 where {condition}");
        crate::number(&database, &sql)
    };
    for (order, city) in [("A-2", "Mérida"), ("A-4", "Puebla"), ("B-4", "Puebla")] {
        let condition = format!("order_ = '{order}' and city = '{city}'");
        assert_eq!(count(&condition), 1, "{order}");
    }
    // Both are in the second file.
    assert_eq!(count("city is null"), 2);
}

/// Ten sales with an amount in another writing.
fn amounts(code: char, amount: impl Fn(u32) -> String) -> String {
    let line = |row: u32| format!("{code}-{row};{:02}/03/2026;{}\n", row + 12, amount(row));
    let lines: String = (1..=10).map(line).collect();
    format!("Order;Day;Amount\n{lines}")
}

#[test]
fn an_offer_never_changes_the_values_of_another_file() {
    for (known, has_offer) in [("see note", true), ("$7,50", false)] {
        let home = tempfile::tempdir().unwrap();
        let first = amounts('A', |row| match row {
            1 => known.to_owned(),
            _ => format!("{row},50"),
        });
        let folder = folder(home.path(), &[("1.csv", &first), ("2.csv", FEBRUARY)]);
        let app = app(home.path());
        let project = add(&app, &read(&app, &folder));
        crate::accept_open(&app, &project);
        // Without the unit, the amount that has it does not fit.
        let table = &settled(&app)["tables"][0];
        let column = &named(&table["columns"], "Amount")["id"];
        let mut to = step_of(table, column, "setType")["action"]["to"].clone();
        to["unit"] = Value::Null;
        let change = json!({
            "type": "setType", "table": table["id"], "column": column,
            "to": to, "misfits": "setAside", "settles": true,
        });
        crate::change(&app, &change);
        let after = save(&app);
        assert!(is_saved(&after), "{after}");

        write(&folder, "3.csv", &amounts('G', |row| format!("${row},25")));
        let asked = save(&app);
        assert_eq!(asked["decision"]["why"]["type"], "noFit", "{asked}");
        let more = &asked["decision"]["why"]["more"];
        assert_eq!(*more != Value::Null, has_offer, "{known}: {asked}");
    }
}

#[test]
fn a_file_that_became_much_shorter_is_a_question_about_that_file() {
    let home = tempfile::tempdir().unwrap();
    let long: String = (1..=60)
        .map(|row| format!("L-{row};15/01/2026;{row},5\n"))
        .collect();
    let long = format!("Order;Day;Amount\n{long}");
    let folder = folder(home.path(), &[("1.csv", &long), ("2.csv", FEBRUARY)]);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));

    write(&folder, "1.csv", JANUARY);
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    assert_eq!(decision["name"], "1.csv");
    assert_eq!(decision["isNew"], false);
    assert_eq!(decision["canAccept"], true);
    assert_eq!(decision["why"]["type"], "fewRows");
    assert_eq!(decision["why"]["before"], 60);
    let after = accept(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(settled(&app)["tables"][0]["count"]["read"], 6);
}

#[test]
fn the_same_content_enters_one_time() {
    let home = tempfile::tempdir().unwrap();
    let files = [
        ("2 (1).csv", JANUARY),
        ("2.csv", JANUARY),
        ("3.csv", FEBRUARY),
        ("4.csv", JANUARY),
    ];
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    let draft = read(&app, &folder);
    for copy in ["2 (1).csv", "4.csv"] {
        let state = &file(&draft, copy)["state"];
        assert_eq!(*state, json!({ "type": "repeats", "name": "2.csv" }));
    }
    add(&app, &draft);

    // A copy whose name comes first does not take the place of the file that the project knows.
    write(&folder, "1.csv", JANUARY);
    assert!(is_saved(&save(&app)));
    let project = settled(&app);
    assert_eq!(project["tables"][0]["count"]["read"], 6);
    let names: Vec<_> = rows(&app, &project)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(names.iter().all(|name| name == "2.csv" || name == "3.csv"));

    // The same content as a file for itself says where it is already.
    let single = write(home.path(), "copy.csv", FEBRUARY);
    call(&app, "read_files", json!({ "paths": [single] }));
    assert_eq!(self::draft(&app)["already"], "Sales 1.2");
}

#[test]
fn a_file_that_the_project_has_stays_out_of_its_folder_until_a_person_wants_it() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", FEBRUARY)]);
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Sales" }));
    call(
        &app,
        "read_files",
        json!({ "paths": [folder.join("1.csv")] }),
    );
    let first = draft(&app);
    let input = json!({ "draft": first["id"], "tables": first["proposed"] });
    call(&app, "add_draft", input);

    call(&app, "read_files", json!({ "paths": [folder] }));
    let draft = draft(&app);
    assert_eq!(
        file(&draft, "1.csv")["state"],
        json!({ "type": "already", "name": "1" })
    );
    assert_eq!(draft["tables"][0]["count"], 3);
    let draft = uses(&app, &draft, "1.csv", true);
    assert_eq!(file(&draft, "1.csv")["state"]["type"], "used");
    assert_eq!(draft["tables"][0]["count"], 6);
    let draft = uses(&app, &draft, "2.csv", false);
    assert_eq!(file(&draft, "2.csv")["state"]["type"], "out");
    assert_eq!(draft["tables"][0]["count"], 3);
}

#[test]
fn reading_the_folder_again_keeps_the_columns_their_steps_and_the_answers() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(
        home.path(),
        &[("2026-01.csv", JANUARY), ("2026-02.csv", FEBRUARY)],
    );
    let app = app(home.path());
    let project = add(&app, &read(&app, &folder));
    let before = &project["tables"][0];
    let column = &before["columns"][3]["id"];
    let rename = json!({
        "type": "renameColumn", "table": before["id"], "column": column, "name": "Month",
    });
    change(&app, &rename);

    write(&folder, "2026-03.csv", MARCH);
    let draft = read_again(&app, &settled(&app));
    assert_eq!(draft["folder"]["column"], "Month");
    assert_eq!(draft["tables"][0]["count"], 8);
    let input = json!({ "draft": draft["id"], "tables": draft["proposed"], "column": "Month" });
    call(&app, "add_draft", input);
    let project = settled(&app);
    let after = &project["tables"][0];
    assert_eq!(after["count"]["read"], 8);
    let ids = |table: &Value| -> Vec<Value> {
        let columns = table["columns"].as_array().unwrap().iter();
        columns.map(|column| column["id"].clone()).collect()
    };
    assert_eq!(ids(before), ids(after));
    assert_eq!(after["columns"][3]["name"], "Month");

    // Without the name of the file, only that column goes.
    let draft = read_again(&app, &project);
    let input = json!({ "draft": draft["id"], "tables": draft["proposed"], "column": null });
    call(&app, "add_draft", input);
    let project = settled(&app);
    assert_eq!(ids(&project["tables"][0]), ids(before)[..3]);

    // The folder itself, when a person adds it another time, is the same source.
    call(&app, "read_files", json!({ "paths": [folder] }));
    assert_eq!(self::draft(&app)["again"], project["sources"][0]["id"]);
}

#[test]
fn a_database_is_never_a_file_of_the_folder_that_it_comes_from() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", FEBRUARY)]);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    saving(&app);
    call(&app, "save_to", json!({ "path": folder.join("all.csv") }));
    saving(&app);
    start(&app, false);
    let after = saving(&app);
    assert_ne!(after["problem"], Value::Null, "{after}");
    assert!(!folder.join("all.csv").exists());
}

#[test]
fn a_folder_without_tables_says_so() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("notes.pdf", "no")]);
    let app = app(home.path());
    call(&app, "create_project", json!({ "name": "Sales" }));
    call(&app, "read_files", json!({ "paths": [folder] }));
    let project = settled(&app);
    let draft = json!({ "draft": project["drafts"][0]["id"] });
    let problem = call(&app, "draft", draft.clone())["problem"].clone();
    assert_eq!(problem, json!({ "code": "file", "why": "no_table" }));
    let change = json!({ "type": "file", "name": "notes.pdf", "uses": true });
    let input = json!({ "draft": draft["draft"], "change": change });
    assert_eq!(app.call("change_draft", input), Err(Problem::NotThere));
}

/// A sheet with text and numbers.
pub(crate) fn sheet(name: &str, rows: &[(&str, f64)]) -> Sheet {
    let head = vec![Cell::text("Client"), Cell::text(name_of_values(name))];
    let rows = rows
        .iter()
        .map(|(client, amount)| vec![Cell::text(*client), Cell::Number(*amount, "0.00")]);
    Sheet::new(name, std::iter::once(head).chain(rows).collect())
}

/// Each kind of sheet has its own columns, and the name of a month is not a kind.
fn name_of_values(sheet: &str) -> &str {
    if sheet == "Payments" {
        "Paid"
    } else {
        "Amount"
    }
}

pub(crate) fn book(folder: &Path, name: &str, sheets: Vec<Sheet>) {
    let mut book = Workbook::one(sheets[0].clone());
    book.sheets = sheets;
    std::fs::write(folder.join(name), xlsx::write(&book)).unwrap();
}

#[test]
fn a_workbook_for_each_month_has_another_name_for_its_sheet() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[]);
    let ana = [("Ana", 1.5), ("Luis", 2.25), ("Eva", 3.0)];
    book(&folder, "1.xlsx", vec![sheet("Enero", &ana)]);
    book(&folder, "2.xlsx", vec![sheet("Febrero", &ana[..2])]);
    let app = app(home.path());
    let draft = read(&app, &folder);
    assert_eq!(draft["tables"].as_array().unwrap().len(), 1, "{draft}");
    assert_eq!(draft["tables"][0]["count"], 5, "{}", draft["folder"]);
    add(&app, &draft);

    book(&folder, "3.xlsx", vec![sheet("Marzo", &ana[1..])]);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(settled(&app)["tables"][0]["count"]["read"], 7);
}

#[test]
fn two_sheets_in_each_workbook_are_two_tables() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[]);
    let rows = [("Ana", 1.5), ("Luis", 2.25), ("Eva", 3.0)];
    let sheets = |rows: &[(&str, f64)]| vec![sheet("Orders", rows), sheet("Payments", &rows[1..])];
    book(&folder, "1.xlsx", sheets(&rows));
    let mut other = sheets(&rows[..2]);
    other.reverse();
    book(&folder, "2.xlsx", other);
    let app = app(home.path());
    let draft = read(&app, &folder);
    let counts: Vec<_> = draft["tables"].as_array().unwrap().iter().collect();
    let counts: Vec<_> = counts.iter().map(|table| &table["count"]).collect();
    assert_eq!(counts, [5, 3], "{}", draft["folder"]);
    let project = add(&app, &draft);
    assert_eq!(project["tables"].as_array().unwrap().len(), 2);
    assert!(is_saved(&save(&app)));
}

#[test]
fn a_new_sheet_in_a_file_of_a_folder_is_a_question_and_a_month_in_its_name_is_not() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[]);
    let rows = [("Ana", 1.5), ("Luis", 2.25), ("Eva", 3.0)];
    let notes = |name: &str| Sheet::new(name, vec![vec![Cell::text("Closed")]]);
    let january = vec![sheet("Enero", &rows), notes("Notas enero")];
    book(&folder, "1.xlsx", january);
    let february = vec![sheet("Febrero", &rows[..2]), notes("Notas febrero")];
    book(&folder, "2.xlsx", february);
    let app = app(home.path());
    let draft = read(&app, &folder);
    assert_eq!(draft["tables"].as_array().unwrap().len(), 1, "{draft}");
    add(&app, &draft);
    let march = vec![sheet("Marzo", &rows[1..]), notes("Notas marzo")];
    book(&folder, "3.xlsx", march);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");

    let april = vec![
        sheet("Abril", &rows[..1]),
        notes("Notas abril"),
        notes("Devoluciones"),
    ];
    book(&folder, "4.xlsx", april);
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    assert_eq!(decision["name"], "4.xlsx");
    assert_eq!(decision["why"]["type"], "moreSheets");
    assert_eq!(decision["why"]["names"], json!(["Devoluciones"]));
    assert_eq!(decision["canLeaveOut"], true);
    accept(&app);
    let after = saving(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(settled(&app)["tables"][0]["count"]["read"], 8);
}

#[test]
fn a_file_with_accents_says_the_letters_of_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", MARCH)]);
    let accents =
        "Order;Day;Amount\nMuñoz;15/02/2026;4,50\nPeña;16/02/2026;5,50\nIbáñez;27/02/2026;6,50\n";
    let bytes = text::encode(accents, text::Encoding::Windows1252);
    std::fs::write(folder.join("3.csv"), bytes).unwrap();
    let app = app(home.path());
    let draft = read(&app, &folder);
    assert_eq!(
        file(&draft, "3.csv")["state"]["type"],
        "used",
        "{}",
        draft["folder"]
    );
    assert_eq!(draft["format"]["encoding"], "windows1252");
    let project = add(&app, &draft);
    let page = page(
        &app,
        &project,
        &project["tables"][0],
        &json!({ "type": "all" }),
    );
    assert_eq!(page["rows"][5]["cells"][0]["text"], "Muñoz");

    // The next file comes from another program. Its accents prove that it has the letters of today.
    let other = accents.replace("/02/", "/04/").replace("ñ", "nñ");
    write(&folder, "4.csv", &other.replace(';', "\t"));
    let after = save(&app);
    assert_eq!(after["decision"], json!(null));
}

#[test]
fn a_doubt_about_one_file_is_a_question_about_the_folder_and_its_answer_stays() {
    let home = tempfile::tempdir().unwrap();
    let total =
        "Order;Day;Amount\nC-1;15/03/2026;7,50\nC-2;30/03/2026;8,50\nTotal del mes;;17,00\n";
    let folder = folder(
        home.path(),
        &[("1.csv", JANUARY), ("2.csv", FEBRUARY), ("3.csv", total)],
    );
    let app = app(home.path());
    let draft = read(&app, &folder);
    assert_eq!(
        draft["tables"][0]["open"],
        json!(["doubtfulTotals"]),
        "{}",
        draft["tables"][0]
    );
    let change = json!({
        "type": "answer", "table": 0, "doubt": "doubtfulTotals", "choice": "remove",
    });
    call(
        &app,
        "change_draft",
        json!({ "draft": draft["id"], "change": change }),
    );
    assert_eq!(self::draft(&app)["tables"][0]["open"], json!([]));

    // Another choice about a file reads the folder again, and the answer stays.
    let draft = uses(&app, &draft, "2.csv", false);
    assert_eq!(draft["tables"][0]["open"], json!([]));
    assert_eq!(draft["tables"][0]["choices"]["doubtfulTotals"], "remove");
    let project = add(&app, &draft);
    assert_eq!(project["questions"], 0, "{project}");
    let count = &project["tables"][0]["count"];
    assert_eq!((&count["read"], &count["removed"]), (&json!(6), &json!(1)));
}

#[test]
fn a_renamed_column_of_a_new_file_asks_one_time() {
    let home = tempfile::tempdir().unwrap();
    let files = [("1.csv", JANUARY), ("2.csv", FEBRUARY)];
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));

    write(&folder, "3.csv", &MARCH.replace("Amount", "Total"));
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    let same = &decision["why"]["same"];
    assert_eq!(same["missing"], "Amount");
    assert_eq!(same["new"], "Total");
    assert_eq!(same["canMiss"], false);
    assert_ne!(asked["asked"], Value::Null);
    // The columns are needed, so "no" does not let the run go on.
    let revision = settled(&app)["status"]["revision"].clone();
    let no = json!({ "number": asked["asked"], "say": "no" });
    let input = json!({ "revision": revision, "answer": no, "number": "Number", "language": "en" });
    assert_eq!(app.call("save", input), Err(Problem::Stale));

    let after = say(&app, &asked, "yes");
    assert!(is_saved(&after), "{after}");
    let project = settled(&app);
    assert_eq!(project["canUndo"], true);
    assert_eq!(project["tables"][0]["count"]["read"], 8);
    // The next file with that name asks nothing, and also not after the folder was read again.
    let next = MARCH.replace("Amount", "Total").replace("C-", "F-");
    write(&folder, "4.csv", &next);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let draft = read_again(&app, &settled(&app));
    let project = add(&app, &draft);
    assert_eq!(project["tables"][0]["columns"].as_array().unwrap().len(), 4);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(settled(&app)["tables"][0]["count"]["read"], 10);
}

#[test]
fn a_column_that_other_files_miss_too_can_stay_missing() {
    let home = tempfile::tempdir().unwrap();
    let less = "Order;Day\nB-1;15/02/2026\nB-2;16/02/2026\nB-3;17/02/2026\n";
    let files = [("1.csv", JANUARY), ("2.csv", less)];
    let folder = folder(home.path(), &files);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));

    write(&folder, "3.csv", &MARCH.replace("Amount", "Tax"));
    let asked = save(&app);
    let same = &asked["decision"]["why"]["same"];
    assert_eq!(same["new"], "Tax", "{asked}");
    assert_eq!(same["canMiss"], true);
    let after = say(&app, &asked, "no");
    assert!(is_saved(&after), "{after}");
    // It is still a column that a person can want.
    let area = &settled(&app)["sources"][0]["areas"][0];
    assert_eq!(area["newColumns"], json!(["Tax"]));
    assert_eq!(area["ignored"], json!([]));
    // The answer is good for the next file too.
    let next = MARCH.replace("Amount", "Tax").replace("C-", "F-");
    write(&folder, "4.csv", &next);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
}

/// A month with one more column.
const APRIL: &str = "Order;Day;Amount;Notes\nD-1;13/04/2026;7,50;late\nD-2;14/04/2026;8,50;paid\nD-3;15/04/2026;9,50;late\n";

#[test]
fn a_new_column_of_one_file_enters_the_table_and_stays_there() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", FEBRUARY)]);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));
    write(&folder, "4.csv", APRIL);
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let project = settled(&app);
    let area = &project["sources"][0]["areas"][0];
    assert_eq!(area["newColumns"], json!(["Notes"]));

    let wanted = json!({ "area": area["id"], "headers": ["Notes"] });
    let source = project["sources"][0]["id"].clone();
    call(
        &app,
        "read_again",
        json!({ "source": source, "wanted": wanted }),
    );
    settled(&app);
    let draft = self::draft(&app);
    let names = |draft: &Value| -> Vec<String> {
        let columns = draft["tables"][0]["columns"].as_array().unwrap().iter();
        columns
            .map(|column| column["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&draft), ["Order", "Day", "Amount", "Notes"]);
    let project = add(&app, &draft);
    let count = |project: &Value| project["tables"][0]["columns"].as_array().unwrap().len();
    assert_eq!(count(&project), 5);
    assert_eq!(project["sources"][0]["areas"][0]["newColumns"], json!([]));

    // The first files do not have the column, and reading the folder again keeps it.
    let draft = read_again(&app, &project);
    assert_eq!(names(&draft), ["Order", "Day", "Amount", "Notes"]);
    let project = add(&app, &draft);
    assert_eq!(count(&project), 5);
    assert_eq!(project["tables"][0]["count"]["read"], 9);
    let after = save(&app);
    assert!(
        is_saved(&after) || crate::has_nothing_new(&after),
        "{after}"
    );
}

#[test]
fn a_column_with_two_names_keeps_its_values_when_the_folder_is_read_again() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", FEBRUARY)]);
    let app = app(home.path());
    add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));
    let renamed = APRIL.replace("Amount;Notes", "Total;Notes");
    write(&folder, "4.csv", &renamed);
    let asked = save(&app);
    assert_eq!(asked["decision"]["type"], "inFolder", "{asked}");
    let after = crate::say(&app, &asked, "yes");
    assert!(is_saved(&after), "{after}");

    let draft = read_again(&app, &settled(&app));
    assert_eq!(file(&draft, "4.csv")["state"]["type"], "used", "{draft}");
    let project = add(&app, &draft);
    let columns = project["tables"][0]["columns"].as_array().unwrap();
    let amount = columns.iter().find(|column| column["name"] == "Amount");
    assert_eq!(amount.unwrap()["strip"]["fits"], 9, "{project}");
}

#[test]
fn a_file_with_headers_of_another_program_is_part_of_the_same_table() {
    let home = tempfile::tempdir().unwrap();
    let one = "Order ID;Order day;Unit price\nA-1;13/01/2026;1,50\nA-2;14/01/2026;2,50\nA-3;15/01/2026;3,50\n";
    let other = "unit_price;order_id;order_day\n4,50;B-1;16/02/2026\n5,50;B-2;17/02/2026\n6,50;B-3;18/02/2026\n";
    let folder = folder(home.path(), &[("a.csv", one)]);
    let app = app(home.path());
    let project = add(&app, &read(&app, &folder));
    assert!(is_saved(&save(&app)));

    std::fs::write(folder.join("b.csv"), other).unwrap();
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let count = &after["runs"][0]["tables"][0]["count"];
    assert_eq!(count["saved"], 6);

    // Read again, both are still the same three columns.
    let names = |project: &Value| -> Vec<Value> {
        let columns = project["tables"][0]["columns"].as_array().unwrap().iter();
        columns.map(|column| column["name"].clone()).collect()
    };
    let project_now = settled(&app);
    let again = read_again(&app, &project_now);
    let after = add(&app, &again);
    assert_eq!(names(&after), names(&project));
}

#[test]
fn a_new_file_with_the_year_first_enters_after_the_answer() {
    let home = tempfile::tempdir().unwrap();
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", FEBRUARY)]);
    let app = app(home.path());
    let draft = read(&app, &folder);
    add(&app, &draft);
    assert!(is_saved(&save(&app)));

    let next = "Order;Day;Amount\nF-1;2026-04-01;1,50\nF-2;2026-04-02;2,50\nF-3;2026-04-03;3,50\n";
    write(&folder, "4.csv", next);
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(decision["type"], "inFolder", "{asked}");
    assert_eq!(decision["why"]["type"], "noFit");
    assert_eq!(decision["why"]["more"]["value"], "2026-04-01");
    let after = say(&app, &asked, "yes");
    assert!(is_saved(&after), "{after}");
    let count = &after["runs"][0]["tables"][0]["count"];
    assert_eq!(
        count["set_aside"].as_u64().or(count["setAside"].as_u64()),
        Some(0),
        "{after}"
    );
}

/// A project whose rows only have a number, and whose database keeps its rows from now on.
fn numbered(app: &App, home: &Path, folder: &Path) {
    let project = add(app, &read(app, folder));
    let table = &project["tables"][0]["id"];
    let key = json!({ "type": "generated", "name": "Number" });
    change(
        app,
        &json!({ "type": "setKey", "table": table, "key": key }),
    );
    settled(app);
    let place = home.join("sales.sqlite");
    call(app, "save_to", json!({ "path": place }));
    assert!(is_saved(&save(app)));
    change(app, &json!({ "type": "setWay", "way": "add" }));
    settled(app);
}

#[test]
fn a_corrected_file_only_adds_what_a_person_wants() {
    let home = tempfile::tempdir().unwrap();
    let app = app(home.path());
    let folder = folder(home.path(), &[("1.csv", JANUARY), ("2.csv", FEBRUARY)]);
    numbered(&app, home.path(), &folder);
    let place = home.path().join("sales.sqlite");
    let count = || number(&place, "SELECT count(*) FROM sales_1_2");
    assert_eq!(count(), 6);
    assert!(has_nothing_new(&save(&app)));

    // The name of the file is a column, and does not make other rows of the same sales.
    let corrected = JANUARY.replace("2,50", "2,75") + "A-4;31/01/2026;4,00\n";
    write(&folder, "1 corrected.csv", &corrected);
    let asked = save(&app);
    let expected = json!({
        "type": "rowsThere",
        "table": asked["decision"]["table"],
        "source": asked["decision"]["source"],
        "name": "1 corrected.csv",
        "rows": 4,
        "there": 2,
        "wasLoaded": false,
        "canRepeat": true,
    });
    assert_eq!(asked["decision"], expected, "{asked}");
    assert_eq!(count(), 6);
    let after = without(&app, &asked);
    assert!(is_saved(&after), "{after}");
    let changed = &after["runs"][0]["tables"][0]["changed"];
    assert_eq!(
        (&changed["inserted"], &changed["total"]),
        (&json!(2), &json!(8))
    );

    // The next month has only new rows, also when somebody gives a loaded file another name.
    write(&folder, "3.csv", MARCH);
    std::fs::rename(folder.join("2.csv"), folder.join("february.csv")).unwrap();
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(count(), 10);

    // A file can also change in its own place.
    write(&folder, "3.csv", &MARCH.replace("8,50", "8,75"));
    let asked = save(&app);
    let decision = &asked["decision"];
    assert_eq!(
        (&decision["rows"], &decision["there"]),
        (&json!(2), &json!(1))
    );
    let after = accept(&app);
    assert!(is_saved(&after), "{after}");
    assert_eq!(count(), 12);
    assert!(has_nothing_new(&save(&app)));
}
