//! Files that every step accepts and that are written in another way than before.

use crate::{add_all, app, call, number, saving, say, start, write};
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
        let home = tempfile::tempdir().unwrap();
        let (app, database) = project(home.path());
        write(home.path(), "sales.csv", &sales(41, writing));
        let after = save(&app);
        let decision = &after["decision"];
        assert_eq!(decision["type"], "otherLook", "{why}: {after}");
        assert_eq!(decision["columns"], json!([column]));
        assert_eq!(decision["why"]["type"], why);
        assert_eq!(decision["canTurn"], why == "dates");
        let first = "select count(*) from sales where code = '00001'";
        assert_eq!(number(&database, first), 1, "nothing changed yet");

        let after = say(&app, &after, "accept");
        assert!(is_saved(&after), "{why}: {after}");
        write(home.path(), "sales.csv", &sales(81, writing));
        let after = save(&app);
        assert!(is_saved(&after), "{why} is known: {after}");
    }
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
    assert_eq!(after["decision"]["canAdd"], true);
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
    assert_eq!(after["decision"]["canAdd"], false);
    assert_ne!(
        after["asked"],
        Value::Null,
        "a person can save without them"
    );
}
