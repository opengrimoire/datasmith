//! Files that every step accepts and that are written in another way than before.

use crate::{add_all, app, call, named, number, saving, say, settled, start, step_of, write};
use ds_app::App;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// How a file writes its rows.
#[derive(Clone, Copy)]
struct Writing {
    code: fn(u32) -> String,
    day: fn(u32) -> String,
    price: fn(u32) -> String,
    city: fn(u32) -> String,
}

/// The first file, and each month that is written like it.
const NORMAL: Writing = Writing {
    code: |row| format!("{row:05}"),
    day: |row| format!("{:02}/01/2026", row % 28 + 1),
    price: |row| format!("{}.50", row % 90 + 1),
    city: |row| ["Lyon", "Paris", "Rouen"][row as usize % 3].to_owned(),
};

/// Thirty sales from a number on.
fn sales(first: u32, writing: Writing) -> String {
    let line = |row: u32| {
        let Writing {
            code,
            day,
            price,
            city,
        } = writing;
        format!("{};{};{};{}\n", code(row), day(row), price(row), city(row))
    };
    let lines: String = (first..first + 30).map(line).collect();
    format!("Code;Day;Price;City\n{lines}")
}

fn save(app: &App) -> Value {
    saving(app);
    start(app, false);
    saving(app)
}

fn is_saved(after: &Value) -> bool {
    after["decision"] == Value::Null && after["runs"][0]["outcome"] == "saved"
}

/// A project that saved the first file, and the place of its database.
fn project(home: &Path) -> (App, PathBuf) {
    project_of(home, NORMAL)
}

fn project_of(home: &Path, writing: Writing) -> (App, PathBuf) {
    let app = app(home);
    call(&app, "create_project", json!({ "name": "Sales" }));
    let file = write(home, "sales.csv", &sales(1, writing));
    call(&app, "read_files", json!({ "paths": [file] }));
    let project = add_all(&app);
    assert_eq!(project["questions"], 0, "{project}");
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    (app, home.join("sales.sqlite"))
}

#[test]
fn a_quiet_change_is_a_question_only_one_time() {
    let changes = [
        (
            Writing {
                code: |row| row.to_string(),
                ..NORMAL
            },
            "Code",
            "zeros",
        ),
        (
            Writing {
                code: |row| format!("{row:05}-A"),
                ..NORMAL
            },
            "Code",
            "written",
        ),
        (
            Writing {
                price: |row| (row * 100 + 50).to_string(),
                ..NORMAL
            },
            "Price",
            "noMark",
        ),
        (
            Writing {
                day: |row| format!("02/{:02}/2026", row % 12 + 1),
                ..NORMAL
            },
            "Day",
            "dates",
        ),
        (
            Writing {
                price: |row| format!("{}.50", (row % 90 + 1) * 1_000),
                ..NORMAL
            },
            "Price",
            "size",
        ),
        (
            Writing {
                city: |row| ["LYON", "PARIS", "ROUEN"][row as usize % 3].to_owned(),
                ..NORMAL
            },
            "City",
            "words",
        ),
        (
            Writing {
                price: |_| String::new(),
                ..NORMAL
            },
            "Price",
            "empty",
        ),
    ];
    for (writing, column, why) in changes {
        let decision = asks_once(NORMAL, writing);
        assert_eq!(decision["columns"], json!([column]));
        assert_eq!(decision["why"]["type"], why);
        assert_eq!(decision["canTurn"], why == "dates");
    }
}

/// Saves a file, and the next one that is written in another way. Gives the question, which comes only one time.
fn asks_once(before: Writing, now: Writing) -> Value {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project_of(home.path(), before);
    write(home.path(), "sales.csv", &sales(41, now));
    let after = save(&app);
    let decision = after["decision"].clone();
    assert_eq!(decision["type"], "otherLook", "{after}");
    let first = "select count(*) from sales where code = '00001'";
    assert_eq!(number(&database, first), 1, "nothing changed yet");

    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{decision}: {after}");
    write(home.path(), "sales.csv", &sales(81, now));
    let after = save(&app);
    assert!(is_saved(&after), "{decision} is known: {after}");
    decision
}

/// An hour of the day, spread over all of them.
fn hour(row: u32) -> u32 {
    row * 7 % 24
}

const NAMES: [&str; 3] = ["Raúl Gómez", "Sofía Núñez", "Ana Ruiz"];

fn name(row: u32) -> String {
    // Many different names, as in a list of customers.
    format!(
        "{} {}",
        NAMES[row as usize % 3],
        "de la O ".repeat(row as usize % 5)
    )
}

#[test]
fn what_many_values_had_and_none_has_now_is_a_question() {
    let changes = [
        (
            Writing {
                price: |row| format!("{}{}.50", if row % 4 == 0 { "-" } else { "" }, row % 90 + 1),
                ..NORMAL
            },
            NORMAL,
            "negative",
        ),
        (
            Writing {
                day: |row| format!("{:02}/01/2026 {:02}:15", row % 28 + 1, hour(row)),
                ..NORMAL
            },
            Writing {
                day: |row| format!("{:02}/01/2026 00:00", row % 28 + 1),
                ..NORMAL
            },
            "timed",
        ),
        (
            Writing {
                day: |row| format!("{:02}:15", hour(row)),
                ..NORMAL
            },
            Writing {
                day: |row| format!("{:02}:15", (hour(row) + 11) % 12 + 1),
                ..NORMAL
            },
            "afternoon",
        ),
        (
            Writing {
                city: name,
                ..NORMAL
            },
            Writing {
                city: |row| {
                    name(row)
                        .replace('ú', "u")
                        .replace('ó', "o")
                        .replace('í', "i")
                        .replace('ñ', "n")
                },
                ..NORMAL
            },
            "accented",
        ),
    ];
    for (before, now, feature) in changes {
        let why = &asks_once(before, now)["why"];
        assert_eq!(why["type"], "lost", "{feature}: {why}");
        assert_eq!(why["feature"], feature);
    }
}

#[test]
fn letters_that_a_program_saved_wrong_are_a_question() {
    let before = Writing {
        city: |row| ["Álamos", "García", "Peña"][row as usize % 3].to_owned(),
        ..NORMAL
    };
    let broken = Writing {
        // The hidden half of the second name goes away when the spaces are cleaned.
        city: |row| ["Ã\u{81}lamos", "GarcÃ\u{ad}a", "PeÃ±a"][row as usize % 3].to_owned(),
        ..NORMAL
    };
    let decision = asks_once(before, broken);
    assert_eq!(decision["why"]["type"], "broken", "{decision}");
    let only_hidden = Writing {
        city: |row| ["Lyon", "GarcÃ\u{ad}a", "Paris"][row as usize % 3].to_owned(),
        ..NORMAL
    };
    let decision = asks_once(before, only_hidden);
    assert_eq!(decision["why"]["type"], "broken", "{decision}");
}

#[test]
fn what_was_rare_can_be_missing_without_a_question() {
    let home = tempfile::tempdir().unwrap();
    let before = Writing {
        price: |row| {
            format!(
                "{}{}.50",
                if row % 15 == 0 { "-" } else { "" },
                row % 90 + 1
            )
        },
        city: |row| if row % 10 == 0 { "Orléans" } else { "Lyon" }.to_owned(),
        ..NORMAL
    };
    let (app, _) = project_of(home.path(), before);
    write(
        home.path(),
        "sales.csv",
        &sales(
            41,
            Writing {
                city: |_| "Lyon".to_owned(),
                ..NORMAL
            },
        ),
    );
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
}

#[test]
fn dates_in_the_other_order_are_read_right_after_the_answer() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path());
    let turned = Writing {
        day: |row| format!("02/{:02}/2026", row % 12 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, turned));
    let after = save(&app);
    assert_eq!(after["decision"]["why"]["now"], 12, "{after}");
    assert_eq!(after["decision"]["why"]["turned"], 1);
    let after = say(&app, &after, "yes");
    assert!(is_saved(&after), "{after}");
    let february = "select count(*) from sales where day like '2026-02-%'";
    assert_eq!(number(&database, february), 30);
}

#[test]
fn a_short_year_at_the_start_is_not_read_as_a_day_in_silence() {
    let home = tempfile::tempdir().unwrap();
    let short = Writing {
        day: |row| format!("{:02}/01/26", row % 28 + 1),
        ..NORMAL
    };
    let (app, _) = project_of(home.path(), short);
    let turned = Writing {
        day: |row| format!("26/02/{:02}", row % 28 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, turned));
    let after = save(&app);
    assert_eq!(after["decision"]["why"]["type"], "years", "{after}");
    assert_eq!(after["decision"]["why"]["before"], json!([2026, 2026]));
}

#[test]
fn a_day_before_the_month_after_a_long_year_is_a_question() {
    let home = tempfile::tempdir().unwrap();
    let long = Writing {
        day: |row| format!("2026-01-{:02}", row % 28 + 1),
        ..NORMAL
    };
    let (app, _) = project_of(home.path(), long);
    let february = Writing {
        day: |row| format!("2026-02-{:02}", row % 12 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, february));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
    let turned = Writing {
        day: |row| format!("2026-{:02}-03", row % 12 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(81, turned));
    let after = save(&app);
    assert_eq!(after["decision"]["why"]["type"], "dates", "{after}");
    assert_eq!(after["decision"]["canTurn"], false);
}

#[test]
fn months_that_are_written_the_same_ask_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    // The codes grow by one digit, and one price of the month is a whole number.
    let grown = Writing {
        price: |row| {
            let price = row % 90 + 1;
            if row % 30 == 0 {
                price.to_string()
            } else {
                format!("{price}.25")
            }
        },
        ..NORMAL
    };
    for (first, writing) in [(31, NORMAL), (99_985, NORMAL), (100_020, grown)] {
        write(home.path(), "sales.csv", &sales(first, writing));
        let after = save(&app);
        assert!(is_saved(&after), "{first}: {after}");
    }
}

#[test]
fn dates_with_the_year_first_are_read_too_after_the_answer() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path());
    let iso = Writing {
        day: |row| format!("2026-02-{:02}", row % 28 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, iso));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    assert_eq!(after["decision"]["more"]["value"], "2026-02-01");
    let after = say(&app, &after, "yes");
    assert!(is_saved(&after), "{after}");
    let february = "select count(*) from sales where day like '2026-02-%'";
    assert_eq!(number(&database, february), 30);

    // Both ways to write a date are read now, and each one keeps its meaning.
    for (first, writing, month) in [(81, NORMAL, "2026-01"), (121, iso, "2026-02")] {
        write(home.path(), "sales.csv", &sales(first, writing));
        let after = save(&app);
        assert!(is_saved(&after), "{first}: {after}");
        let days = format!("select count(*) from sales where day like '{month}-%'");
        assert_eq!(number(&database, &days), 30);
    }
}

#[test]
fn values_that_are_not_all_dates_can_only_stay_outside() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let mixed = Writing {
        day: |row| {
            if row % 5 == 0 {
                "soon".to_owned()
            } else {
                format!("2026-02-{:02}", row % 28 + 1)
            }
        },
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, mixed));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    assert_eq!(after["decision"]["more"], Value::Null);
    assert_ne!(
        after["asked"],
        Value::Null,
        "a person can save without them"
    );
}

#[test]
fn names_in_another_style_are_a_question() {
    let before = Writing {
        city: name,
        ..NORMAL
    };
    let now = Writing {
        city: |row| {
            let name = name(row).to_uppercase();
            let (first, rest) = name.split_once(' ').unwrap();
            format!("{rest}, {first}")
        },
        ..NORMAL
    };
    let decision = asks_once(before, now);
    assert_eq!(decision["why"]["type"], "rewritten", "{decision}");
    assert_eq!(decision["columns"], json!(["City"]));
}

#[test]
fn a_few_names_in_another_style_ask_nothing() {
    let home = tempfile::tempdir().unwrap();
    let before = Writing {
        city: name,
        ..NORMAL
    };
    let (app, _) = project_of(home.path(), before);
    let mixed = Writing {
        city: |row| match row % 5 {
            0 => name(row).to_uppercase(),
            1 => format!("{}, Jr.", name(row)),
            _ => name(row),
        },
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, mixed));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
}

/// Saves the next file, which has values that do not fit, and says yes to the offer. It gives the offer.
fn reads_more(app: &App, home: &Path, now: Writing) -> Value {
    write(home, "sales.csv", &sales(41, now));
    let after = save(app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let more = after["decision"]["more"].clone();
    assert_ne!(more, Value::Null, "{after}");
    let after = say(app, &after, "yes");
    assert!(is_saved(&after), "{after}");
    more
}

#[test]
fn years_with_two_digits_are_read_after_the_answer() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path());
    let short = Writing {
        day: |row| format!("{:02}/02/26", row % 28 + 1),
        ..NORMAL
    };
    let more = reads_more(&app, home.path(), short);
    let expected =
        json!({ "example": "01/02/26", "value": "2026-02-01", "kind": { "type": "date" } });
    assert_eq!(more, expected);
    let february = "select count(*) from sales where day like '2026-02-%'";
    assert_eq!(number(&database, february), 30);
}

#[test]
fn years_of_any_century_get_no_offer() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let births = Writing {
        day: |row| format!("{:02}/02/{:02}", row % 28 + 1, 50 + row % 20),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, births));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    assert_eq!(after["decision"]["more"], Value::Null);
}

#[test]
fn amounts_with_a_currency_are_read_after_the_answer() {
    let home = tempfile::tempdir().unwrap();
    let (app, database) = project(home.path());
    let dollars = Writing {
        price: |row| format!("${}.50", row % 90 + 1),
        ..NORMAL
    };
    let more = reads_more(&app, home.path(), dollars);
    assert_eq!(
        (&more["example"], &more["value"]),
        (&json!("$42.50"), &json!("42.5"))
    );
    let sum = "select cast(sum(price * 10) as integer) from sales";
    assert_eq!(
        number(&database, sum),
        (42..72).map(|price| price * 10 + 5).sum::<i64>()
    );
    // Amounts without it are read as before.
    write(home.path(), "sales.csv", &sales(81, NORMAL));
    let after = save(&app);
    assert!(is_saved(&after), "{after}");
}

#[test]
fn a_percent_sign_gets_no_offer() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let percent = Writing {
        price: |row| format!("{}.50%", row % 90 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, percent));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    assert_eq!(after["decision"]["more"], Value::Null);
}

#[test]
fn an_answer_about_the_type_does_not_hide_another_change() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let large = Writing {
        price: |row| format!("${}.50", (row % 90 + 1) * 1_000),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, large));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let after = say(&app, &after, "yes");
    assert_eq!(after["decision"]["type"], "otherLook", "{after}");
    assert_eq!(after["decision"]["why"]["type"], "size");
}

#[test]
fn values_that_stay_outside_do_not_hide_another_change() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let large = Writing {
        price: |row| match row % 6 {
            0 => "unknown".to_owned(),
            _ => format!("{}.50", (row % 90 + 1) * 1_000),
        },
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, large));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let after = say(&app, &after, "accept");
    assert_eq!(after["decision"]["why"]["type"], "size", "{after}");
}

#[test]
fn an_answer_about_short_years_does_not_hide_another_order() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let turned = Writing {
        day: |row| format!("02/{:02}/26", row % 12 + 1),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, turned));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let after = say(&app, &after, "yes");
    assert_eq!(after["decision"]["why"]["type"], "dates", "{after}");
}

#[test]
fn days_that_stay_outside_do_not_hide_another_order() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let turned = Writing {
        day: |row| match row % 6 {
            0 => "unknown".to_owned(),
            _ => format!("02/{:02}/2026", row % 12 + 1),
        },
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, turned));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let after = say(&app, &after, "accept");
    assert_eq!(after["decision"]["why"]["type"], "dates", "{after}");
}

#[test]
fn an_answer_does_not_hide_another_change_of_the_same_column() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let large = Writing {
        price: |row| ((row % 90 + 1) * 10_000).to_string(),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(41, large));
    let first = save(&app);
    assert_eq!(first["decision"]["type"], "otherLook", "{first}");
    let second = say(&app, &first, "accept");
    assert_eq!(second["decision"]["type"], "otherLook", "{second}");
    assert_eq!(second["decision"]["columns"], first["decision"]["columns"]);
    assert_ne!(
        second["decision"]["why"]["type"],
        first["decision"]["why"]["type"]
    );
    let after = say(&app, &second, "accept");
    assert!(is_saved(&after), "{after}");
}

#[test]
fn a_file_with_a_few_rows_does_not_teach_how_a_column_is_written() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let short: String = sales(41, NORMAL)
        .lines()
        .take(3)
        .fold(String::new(), |text, line| text + line + "\n");
    write(home.path(), "sales.csv", &short);
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "fewRows", "{after}");
    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{after}");

    let bare = Writing {
        code: |row| row.to_string(),
        ..NORMAL
    };
    write(home.path(), "sales.csv", &sales(81, bare));
    let after = save(&app);
    assert_eq!(after["decision"]["why"]["type"], "zeros", "{after}");
}

/// Six of thirty prices cannot be read.
const UNKNOWN: Writing = Writing {
    price: |row| match row % 5 {
        0 => "see note".to_owned(),
        _ => format!("{}.50", row % 90 + 1),
    },
    ..NORMAL
};

#[test]
fn a_file_that_replaces_the_old_one_is_still_compared() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    write(home.path(), "sales.csv", &sales(41, UNKNOWN));
    let project = settled(&app);
    let source = &project["sources"][0]["id"];
    let draft = call(&app, "read_again", json!({ "source": source }));
    settled(&app);
    let proposed = call(&app, "draft", json!({ "draft": draft }))["proposed"].clone();
    let input = json!({ "draft": draft, "tables": proposed, "column": null });
    call(&app, "add_draft", input);
    settled(&app);

    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let after = say(&app, &after, "accept");
    assert!(is_saved(&after), "{after}");
    write(home.path(), "sales.csv", &sales(81, UNKNOWN));
    let after = save(&app);
    assert!(is_saved(&after), "the save taught it: {after}");
}

#[test]
fn an_answer_about_a_step_is_not_for_the_step_after_a_change() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = project(home.path());
    let both = Writing {
        code: |row| row.to_string(),
        ..UNKNOWN
    };
    write(home.path(), "sales.csv", &sales(41, both));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
    let after = say(&app, &after, "accept");
    assert_eq!(after["decision"]["why"]["type"], "zeros", "{after}");

    // Another column does not matter.
    let project = settled(&app);
    let table = &project["tables"][0];
    let set = |name: &str, change_type: fn(&mut Value)| {
        let column = &named(&table["columns"], name)["id"];
        let mut to = step_of(table, column, "setType")["action"]["to"].clone();
        change_type(&mut to);
        let change = json!({
            "type": "setType", "table": table["id"], "column": column,
            "to": to, "misfits": "setAside", "settles": true,
        });
        crate::change(&app, &change);
    };
    set("Day", |to| *to = json!({ "type": "text" }));
    let after = save(&app);
    assert_eq!(after["decision"]["why"]["type"], "zeros", "{after}");

    set("Price", |to| to["scale"] = json!(4));
    let after = save(&app);
    assert_eq!(after["decision"]["type"], "noFit", "{after}");
}
