//! The schedule of a project, through the commands. The scheduler of these tests only remembers, so nothing
//! reaches the system of the computer.

use crate::call;
use crate::pipeline::{app_with_program, datasmith, export, folder, saved};
use ds_app::{App, Problem};
use ds_project::schedule::{CRON, FOLDER, Memory, Scheduler, TASK};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An app with the program `datasmith` and a scheduler that the test can look into.
fn scheduled_app(home: &Path, scheduler: Memory) -> (App, Arc<Memory>) {
    let scheduler = Arc::new(scheduler);
    let app = app_with_program(home).with_scheduler(scheduler.clone());
    (app, scheduler)
}

fn shown(app: &App) -> Value {
    call(app, "schedule", json!({ "language": "en" }))
}

fn set(app: &App, days: Value, hour: u8, minute: u8) -> Value {
    let when = json!({ "days": days, "hour": hour, "minute": minute });
    call(
        app,
        "set_schedule",
        json!({ "start": { "type": "moment", "when": when }, "language": "en" }),
    )
}

fn monday() -> Value {
    json!({ "type": "week", "day": "monday" })
}

/// The text of a file of the schedule in the folder.
fn ready(folder: &Path, ends: &str) -> String {
    let files = fs::read_dir(folder.join(FOLDER)).unwrap();
    let mut files = files.map(|file| file.unwrap().path());
    let file = files.find(|file| file.to_str().unwrap().ends_with(ends));
    let content = fs::read(file.unwrap()).unwrap();
    if ends == TASK {
        let (pairs, rest) = content.as_chunks::<2>();
        assert!(rest.is_empty());
        let units = pairs.iter().map(|pair| u16::from_le_bytes(*pair));
        return String::from_utf16(&units.collect::<Vec<_>>()).unwrap();
    }
    String::from_utf8(content).unwrap()
}

/// The moment as the file of this system says it.
fn says(folder: &Path, timer: &str, task: &str) -> bool {
    if cfg!(windows) {
        ready(folder, TASK).contains(task)
    } else {
        ready(folder, ".timer").contains(timer)
    }
}

#[test]
fn a_schedule_is_installed_shown_changed_and_removed_completely() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    export(&app, home.path(), None);
    let before = shown(&app);
    assert_eq!(
        before,
        json!({ "state": "off", "start": null, "next": null, "problem": null })
    );
    // A folder has the files for the hand from its first export, with the usual moment.
    assert!(says(
        &folder(home.path()),
        "OnCalendar=Mon *-*-* 08:00:00",
        "T08:00:00"
    ));
    assert!(cfg!(windows) || ready(&folder(home.path()), CRON).starts_with("0 8 * * 1 "));

    let on = set(&app, json!({ "type": "month", "day": 3 }), 6, 30);
    assert_eq!(on["state"], "on", "{on}");
    assert_eq!(
        on["start"]["when"],
        json!({ "days": { "type": "month", "day": 3 }, "hour": 6, "minute": 30 })
    );
    let next: jiff::Timestamp = on["next"].as_str().unwrap().parse().unwrap();
    assert!(next > jiff::Timestamp::now());
    let names = scheduler.names();
    assert_eq!(names.len(), 1);
    let plan = scheduler.plan(&names[0]).unwrap();
    assert_eq!(Path::new(plan.folder()), folder(home.path()));
    assert!(says(
        &folder(home.path()),
        "OnCalendar=*-*-03 06:30:00",
        "T06:30:00"
    ));

    // A new moment takes the place of the old one, under the same name.
    let changed = set(&app, json!({ "type": "every" }), 23, 5);
    assert_eq!(changed["state"], "on", "{changed}");
    assert_eq!(scheduler.names(), names);
    assert_ne!(scheduler.plan(&names[0]).unwrap(), plan);
    assert!(says(
        &folder(home.path()),
        "OnCalendar=*-*-* 23:05:00",
        "T23:05:00"
    ));

    // The project remembers it, also after it was closed.
    let key = call(&app, "project", json!({}))["key"].clone();
    call(&app, "close_project", json!({}));
    call(&app, "open_project", json!({ "key": key }));
    assert_eq!(shown(&app)["start"], changed["start"]);

    let off = call(&app, "remove_schedule", json!({ "language": "en" }));
    assert_eq!(off, before);
    assert!(scheduler.names().is_empty());
    call(&app, "close_project", json!({}));
    call(&app, "open_project", json!({ "key": key }));
    assert_eq!(shown(&app), before);
}

#[test]
fn a_schedule_for_new_files_is_a_watch_without_a_next_moment() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    export(&app, home.path(), None);
    let place = folder(home.path());
    set(&app, monday(), 8, 0);
    let names = scheduler.names();
    let timed = scheduler.plan(&names[0]).unwrap();

    let input = json!({ "start": { "type": "newFile" }, "language": "en" });
    let on = call(&app, "set_schedule", input);
    assert_eq!(
        on,
        json!({ "state": "on", "start": { "type": "newFile" }, "next": null, "problem": null })
    );
    // The same name: the watch takes the place of the moment.
    assert_eq!(scheduler.names(), names);
    let plan = scheduler.plan(&names[0]).unwrap();
    assert_ne!(plan, timed);
    assert_eq!(plan.command(), "watch");
    // The files for the hand are those of a watch. A timer of the old moment would start runs again.
    let files = fs::read_dir(place.join(FOLDER)).unwrap();
    let files: Vec<String> = files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(
        files.iter().all(|file| !file.ends_with(".timer")),
        "{files:?}"
    );
    if cfg!(windows) {
        assert!(ready(&place, TASK).contains("watch --notify"));
    } else {
        assert!(ready(&place, ".service").contains(" watch --folder "));
        assert!(ready(&place, CRON).starts_with("@reboot "));
    }

    // The page of the next export says how to install the watch.
    let made = export(&app, home.path(), None);
    let page = fs::read_to_string(place.join(made["page"].as_str().unwrap())).unwrap();
    let command = if cfg!(windows) {
        "schtasks /Run /TN datasmith-d"
    } else {
        ".service"
    };
    assert!(page.contains(command), "{page}");
    assert!(!page.contains(".timer"), "{page}");

    let key = call(&app, "project", json!({}))["key"].clone();
    call(&app, "close_project", json!({}));
    call(&app, "open_project", json!({ "key": key }));
    assert_eq!(shown(&app), on);
    let off = call(&app, "remove_schedule", json!({ "language": "en" }));
    assert_eq!(off["state"], "off");
    assert!(scheduler.names().is_empty());
}

#[test]
fn a_schedule_needs_a_folder_and_a_moment_that_exists() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    let when = json!({ "days": monday(), "hour": 8, "minute": 0 });
    let input = json!({ "start": { "type": "moment", "when": when }, "language": "en" });
    assert_eq!(
        app.call("set_schedule", input).unwrap_err(),
        Problem::NotThere
    );

    export(&app, home.path(), None);
    for (days, hour, minute) in [
        (json!({ "type": "month", "day": 29 }), 8, 0),
        (json!({ "type": "month", "day": 0 }), 8, 0),
        (monday(), 24, 0),
        (monday(), 8, 60),
    ] {
        let when = json!({ "days": days, "hour": hour, "minute": minute });
        let input = json!({ "start": { "type": "moment", "when": when }, "language": "en" });
        assert_eq!(
            app.call("set_schedule", input).unwrap_err(),
            Problem::Request
        );
    }
    assert!(scheduler.names().is_empty());
    assert_eq!(shown(&app)["state"], "off");
}

#[test]
fn a_schedule_that_somebody_removed_outside_of_the_app_shows_as_lost() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    export(&app, home.path(), None);
    let on = set(&app, monday(), 8, 0);
    scheduler.remove(&scheduler.names()[0]).unwrap();

    let lost = shown(&app);
    assert_eq!(lost["state"], "lost", "{lost}");
    assert_eq!(lost["start"], on["start"]);
    assert_eq!(lost["next"], Value::Null);

    assert_eq!(set(&app, monday(), 8, 0)["state"], "on");
    assert_eq!(scheduler.names().len(), 1);
}

#[test]
fn a_computer_without_a_scheduler_says_so_and_the_project_stays_as_it_was() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = scheduled_app(home.path(), Memory::silent());
    saved(&app, home.path());
    export(&app, home.path(), None);
    assert_eq!(shown(&app)["state"], "unavailable");

    let refused = set(&app, monday(), 8, 0);
    assert_eq!(refused["state"], "unavailable", "{refused}");
    assert_eq!(refused["start"], Value::Null);
    assert!(
        refused["problem"]
            .as_str()
            .unwrap()
            .contains("no scheduler"),
        "{refused}"
    );
    let removed = call(&app, "remove_schedule", json!({ "language": "es" }));
    assert!(
        removed["problem"].as_str().unwrap().contains("programador"),
        "{removed}"
    );
}

#[test]
fn an_export_to_another_folder_moves_the_schedule_there() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    export(&app, home.path(), None);
    set(&app, monday(), 8, 0);

    let other: PathBuf = home.path().join("another place");
    let input = json!({ "path": other, "language": "en", "keep": null });
    let moved = call(&app, "export_pipeline", input);
    assert_eq!(moved["problem"], Value::Null, "{moved}");
    let names = scheduler.names();
    assert_eq!(names.len(), 1);
    assert_eq!(
        Path::new(scheduler.plan(&names[0]).unwrap().folder()),
        other
    );
    assert!(says(&other, "OnCalendar=Mon *-*-* 08:00:00", "T08:00:00"));
    assert_eq!(shown(&app)["state"], "on");
}

/// A folder whose name has a quotation mark cannot be on Windows.
#[cfg(unix)]
#[test]
fn a_folder_that_a_file_of_the_system_cannot_name_gets_no_schedule() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    let odd = home.path().join("the \"best\" folder");
    let input = json!({ "path": odd, "language": "en", "keep": null });
    let made = call(&app, "export_pipeline", input);
    assert_eq!(made["problem"], Value::Null, "{made}");
    assert!(!odd.join(FOLDER).exists());
    let page = fs::read_to_string(odd.join(made["page"].as_str().unwrap())).unwrap();
    assert!(!page.contains("systemctl"));

    let refused = set(&app, monday(), 8, 0);
    assert_eq!(refused["state"], "off", "{refused}");
    assert!(
        refused["problem"]
            .as_str()
            .unwrap()
            .contains("quotation mark"),
        "{refused}"
    );
    assert!(scheduler.names().is_empty());
}

#[test]
fn a_deleted_project_leaves_no_schedule_and_a_copy_of_a_project_has_none() {
    let home = tempfile::tempdir().unwrap();
    let (app, scheduler) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    export(&app, home.path(), None);
    set(&app, monday(), 8, 0);
    let key = call(&app, "project", json!({}))["key"].clone();

    call(&app, "close_project", json!({}));
    call(
        &app,
        "copy_project",
        json!({ "key": key, "name": "Orders, again" }),
    );
    assert_eq!(shown(&app)["state"], "off");
    assert_eq!(
        call(&app, "pipeline", json!({ "language": "en" }))["folder"],
        Value::Null
    );
    assert_eq!(scheduler.names().len(), 1);

    call(&app, "close_project", json!({}));
    call(&app, "delete_project", json!({ "key": key }));
    assert!(scheduler.names().is_empty());
}

#[test]
fn the_page_of_the_folder_says_how_to_install_the_schedule_by_hand() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    let made = export(&app, home.path(), None);
    let page = folder(home.path()).join(made["page"].as_str().unwrap());
    let page = fs::read_to_string(page).unwrap();
    assert!(page.contains("At fixed moments, or when a new file arrives"));
    let command = if cfg!(windows) {
        "schtasks /Create /TN datasmith-d"
    } else {
        "enable --now datasmith-d"
    };
    assert!(page.contains(command), "{page}");
}

#[test]
fn the_folder_shows_the_runs_that_happened_without_the_app() {
    let home = tempfile::tempdir().unwrap();
    let (app, _) = scheduled_app(home.path(), Memory::default());
    saved(&app, home.path());
    let made = export(&app, home.path(), None);
    let before = made["runs"].as_array().unwrap().len();

    let (code, said) = datasmith(home.path(), &["run"]);
    assert_eq!(code, 0, "{said}");
    let after = call(&app, "pipeline", json!({ "language": "en" }));
    let runs = after["runs"].as_array().unwrap();
    assert_eq!(runs.len(), before + 1, "{after}");
    assert_eq!(runs[0]["copy"], Value::Null);
    assert!(runs[0]["run"]["ended"].is_string(), "{after}");
}
