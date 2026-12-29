use super::*;
use jiff::civil::date;
use jiff::tz::TimeZone;

const MONDAY: When = When {
    days: Days::Week {
        day: ds_recipe::schedule::Weekday::Monday,
    },
    hour: 8,
    minute: 0,
};

/// A folder with a complete path on this system.
fn folder(name: &str) -> PathBuf {
    let root = if cfg!(windows) { "C:\\data" } else { "/data" };
    Path::new(root).join(name)
}

fn plan(when: When, name: &str) -> Plan {
    let schedule = Name::new("datasmith-test-texts").unwrap();
    Plan::new(schedule, when, &folder(name), "datasmith").unwrap()
}

fn at(days: Days, hour: u8, minute: u8) -> When {
    When { days, hour, minute }
}

#[test]
fn the_timer_says_when_and_starts_a_missed_run_later() {
    let timer = plan(MONDAY, "sales").timer();
    assert!(
        timer.contains("\nOnCalendar=Mon *-*-* 08:00:00\n"),
        "{timer}"
    );
    assert!(timer.contains("\nPersistent=true\n"), "{timer}");
    assert!(timer.contains("\nWantedBy=timers.target\n"), "{timer}");
    let each = plan(at(Days::Every, 23, 5), "sales").timer();
    assert!(each.contains("\nOnCalendar=*-*-* 23:05:00\n"), "{each}");
    let month = plan(at(Days::Month { day: 3 }, 6, 30), "sales").timer();
    assert!(month.contains("\nOnCalendar=*-*-03 06:30:00\n"), "{month}");
}

#[test]
fn the_service_starts_the_program_of_the_folder_and_a_question_is_no_failure() {
    let service = plan(MONDAY, "sales").service();
    if cfg!(unix) {
        let start = "\nExecStart=/usr/bin/env ./datasmith run --folder \"/data/sales\" --notify\n";
        assert!(service.contains(start), "{service}");
        assert!(
            service.contains("\nWorkingDirectory=/data/sales\n"),
            "{service}"
        );
        let service = plan(MONDAY, "100% $HOME").service();
        let start = "--folder \"/data/100%% $$HOME\" --notify\n";
        assert!(service.contains(start), "{service}");
        assert!(
            service.contains("\nWorkingDirectory=/data/100%% $HOME\n"),
            "{service}"
        );
    }
    assert!(service.contains("\nType=oneshot\n"), "{service}");
    assert!(service.contains("\nSuccessExitStatus=2 3\n"), "{service}");
}

#[test]
fn a_word_of_a_unit_keeps_the_signs_that_systemd_would_read() {
    assert_eq!(
        unit_word("/home/ana/My %h data/$HOME/a\\b"),
        "\"/home/ana/My %%h data/$$HOME/a\\\\b\""
    );
}

#[test]
fn the_task_of_windows_starts_a_missed_run_later_and_keeps_the_signs_of_a_path() {
    let first = date(2027, 1, 4);
    let task = plan(MONDAY, "Tom & Ana's <files>").task(first);
    assert!(
        task.contains("<StartBoundary>2027-01-04T08:00:00</StartBoundary>"),
        "{task}"
    );
    assert!(
        task.contains("<DaysOfWeek><Monday /></DaysOfWeek>"),
        "{task}"
    );
    assert!(
        task.contains("<StartWhenAvailable>true</StartWhenAvailable>"),
        "{task}"
    );
    assert!(
        task.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"),
        "{task}"
    );
    assert!(
        task.contains("Tom &amp; Ana&apos;s &lt;files&gt;"),
        "{task}"
    );
    assert!(!task.contains("Tom & Ana"), "{task}");
    assert!(task.contains("--notify</Arguments>"), "{task}");
    let month = plan(at(Days::Month { day: 28 }, 6, 30), "sales").task(first);
    assert!(
        month.contains("<DaysOfMonth><Day>28</Day></DaysOfMonth>"),
        "{month}"
    );
    assert!(month.contains("<January /><February />"), "{month}");
    let each = plan(at(Days::Every, 6, 30), "sales").task(first);
    assert!(each.contains("<DaysInterval>1</DaysInterval>"), "{each}");
}

#[test]
fn the_file_of_a_task_is_in_the_writing_that_windows_reads() {
    let plan = plan(MONDAY, "años");
    let first = date(2027, 1, 4);
    let file = plan.task_file(first);
    assert_eq!(file[..2], [0xFF, 0xFE]);
    let units: Vec<u16> = file[2..]
        .chunks(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    assert_eq!(String::from_utf16(&units).unwrap(), plan.task(first));
}

#[test]
fn a_folder_that_ends_with_the_sign_of_a_path_stays_one_word_for_windows() {
    assert_eq!(quoted("C:\\data\\sales"), "\"C:\\data\\sales\"");
    assert_eq!(quoted("D:\\"), "\"D:\\\\\"");
}

#[test]
fn the_line_of_cron_counts_the_week_from_sunday_and_keeps_the_signs_of_a_path() {
    let cron = plan(MONDAY, "sales").cron();
    assert!(cron.starts_with("0 8 * * 1 '"), "{cron}");
    assert!(cron.ends_with(" --notify\n"), "{cron}");
    let sunday = Days::Week {
        day: ds_recipe::schedule::Weekday::Sunday,
    };
    let cron = plan(at(sunday, 22, 15), "sales").cron();
    assert!(cron.starts_with("15 22 * * 0 '"), "{cron}");
    let cron = plan(at(Days::Month { day: 9 }, 7, 0), "sales").cron();
    assert!(cron.starts_with("0 7 9 * * '"), "{cron}");
    assert_eq!(shell_word("/a/it's 100%"), "'/a/it'\\''s 100\\%'");
}

#[test]
fn a_path_that_a_file_of_the_system_cannot_name_is_refused() {
    let name = || Name::new("datasmith-test-texts").unwrap();
    for wrong in ["sales", "", "./sales"] {
        let plan = Plan::new(name(), MONDAY, Path::new(wrong), "datasmith");
        assert_eq!(plan, Err(ScheduleError::Path), "{wrong}");
    }
    for wrong in ["a\nb", "a\"b", "a\u{7}b", "a "] {
        let plan = Plan::new(name(), MONDAY, &folder(wrong), "datasmith");
        assert_eq!(plan, Err(ScheduleError::Path), "{wrong:?}");
    }
    for wrong in ["", "-x", "a b", "a/b", "a=b", "a'b"] {
        let plan = Plan::new(name(), MONDAY, &folder("sales"), wrong);
        assert_eq!(plan, Err(ScheduleError::Path), "{wrong:?}");
    }
    let never = at(Days::Month { day: 31 }, 8, 0);
    let plan = Plan::new(name(), never, &folder("sales"), "datasmith");
    assert_eq!(plan, Err(ScheduleError::Moment));
}

#[test]
fn a_name_has_only_small_letters_digits_and_lines_after_its_start() {
    assert!(Name::new("datasmith-test-1").is_some());
    let project = Name::of(ProjectId(0x00ab_cdef_0123_4567));
    assert_eq!(Name::new(project.text()), Some(project));
    let long = format!("datasmith-{}", "a".repeat(80));
    for wrong in [
        "datasmith-",
        "other-test",
        "datasmith-Test",
        "datasmith-a/b",
        "datasmith-a b",
        "datasmith-a.timer",
        "datasmith-a;b",
        long.as_str(),
    ] {
        assert_eq!(Name::new(wrong), None, "{wrong}");
    }
}

#[test]
fn the_next_moment_is_the_first_one_after_now() {
    let zone = TimeZone::UTC;
    let now = |day: i8, hour: i8| {
        date(2027, 1, day)
            .at(hour, 0, 0, 0)
            .to_zoned_datetime(zone.clone())
            .unwrap()
    };
    let said = |when: When, now: &ZonedDateTime| next(when, now).unwrap().datetime().to_string();
    // The 4th of January of 2027 is a Monday.
    assert_eq!(said(MONDAY, &now(4, 7)), "2027-01-04T08:00:00");
    assert_eq!(said(MONDAY, &now(4, 8)), "2027-01-11T08:00:00");
    assert_eq!(said(MONDAY, &now(6, 12)), "2027-01-11T08:00:00");
    assert_eq!(
        said(at(Days::Every, 8, 0), &now(4, 9)),
        "2027-01-05T08:00:00"
    );
    let month = at(Days::Month { day: 28 }, 8, 0);
    assert_eq!(said(month, &now(29, 0)), "2027-02-28T08:00:00");
    assert_eq!(next(at(Days::Every, 24, 0), &now(4, 7)), None);
    assert_eq!(plan(MONDAY, "sales").first(&now(4, 9)), date(2027, 1, 11));
}

/// A name for the schedule of one test.
#[cfg(any(target_os = "linux", windows))]
fn test_name() -> Name {
    let number = getrandom::u32().unwrap();
    Name::new(&format!("datasmith-test-{number:08x}")).unwrap()
}

/// Removes the schedule of a test, also when the test fails.
#[cfg(any(target_os = "linux", windows))]
struct Guard(Name);

#[cfg(any(target_os = "linux", windows))]
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = System.remove(&self.0);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_system_installs_starts_and_removes_a_schedule_completely() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    let name = test_name();
    // A computer without the timers of a user, such as a container, cannot show this.
    if System.is_there(&name) == Err(ScheduleError::Unavailable) {
        return;
    }
    let systemctl = |words: &[&str]| {
        let output = Command::new("systemctl")
            .arg("--user")
            .args(words)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (output.status.success(), said)
    };
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("Ana's %h data $HOME ${USER} a\\b");
    std::fs::create_dir(&folder).unwrap();
    let program = folder.join("datasmith");
    let script = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/said\"\nexit 2\n";
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let plan = Plan::new(name.clone(), MONDAY, &folder, "datasmith").unwrap();
    let guard = Guard(name.clone());

    System.install(&plan).unwrap();
    assert_eq!(System.is_there(&name), Ok(true));
    let timer = format!("{}.timer", name.text());
    let service = format!("{}.service", name.text());
    let (_, persistent) = systemctl(&["show", &timer, "--property=Persistent", "--value"]);
    assert_eq!(persistent, "yes");
    let (_, next) = systemctl(&[
        "show",
        &timer,
        "--property=NextElapseUSecRealtime",
        "--value",
    ]);
    assert!(next.starts_with("Mon "), "{next}");

    // The run asks a question, with code 2. That is not a failure for the system.
    let (started, _) = systemctl(&["start", &service]);
    assert!(started);
    let said = std::fs::read_to_string(folder.join("said")).unwrap();
    let words: Vec<&str> = said.lines().collect();
    assert_eq!(
        words,
        ["run", "--folder", folder.to_str().unwrap(), "--notify"]
    );
    let (_, result) = systemctl(&["show", &service, "--property=Result", "--value"]);
    assert_eq!(result, "success");

    // The same name again takes the place of the first one.
    let other = at(Days::Every, 5, 30);
    let plan = Plan::new(name.clone(), other, &folder, "datasmith").unwrap();
    System.install(&plan).unwrap();
    let (_, calendar) = systemctl(&["show", &timer, "--property=TimersCalendar", "--value"]);
    assert!(calendar.contains("05:30:00"), "{calendar}");

    System.remove(&name).unwrap();
    assert_eq!(System.is_there(&name), Ok(false));
    let files = System::files(&name);
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|file| !file.exists()), "{files:?}");
    let pattern = format!("{}.*", name.text());
    let (_, left) = systemctl(&["list-unit-files", "--no-legend", &pattern]);
    assert_eq!(left, "");
    let (_, left) = systemctl(&["list-units", "--all", "--no-legend", &pattern]);
    assert_eq!(left, "");
    // To remove what is not there is not an error.
    System.remove(&name).unwrap();
    drop(guard);
}

#[cfg(windows)]
#[test]
fn the_system_installs_finds_and_removes_a_task() {
    let name = test_name();
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("Tom & Ana's files");
    std::fs::create_dir(&folder).unwrap();
    let plan = Plan::new(name.clone(), MONDAY, &folder, "datasmith.exe").unwrap();
    let guard = Guard(name.clone());

    assert_eq!(System.is_there(&name), Ok(false));
    System.install(&plan).unwrap();
    assert_eq!(System.is_there(&name), Ok(true));
    // The same name again takes the place of the first one.
    System.install(&plan).unwrap();
    System.remove(&name).unwrap();
    assert_eq!(System.is_there(&name), Ok(false));
    // To remove what is not there is not an error.
    System.remove(&name).unwrap();
    drop(guard);
}
