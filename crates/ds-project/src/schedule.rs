//! The schedule of a pipeline folder on this computer: the texts that a system needs, and the calls that install,
//! find and remove them for this user.
//!
//! A text of a person never becomes a part of a command line that a shell reads. The system programs get words
//! that this module made, and the paths of the folder go into files, escaped for the format of each file.

use ds_recipe::ids::ProjectId;
use ds_recipe::schedule::{Days, Start, When};
use jiff::civil::{Date, DateTime, Time};
use jiff::{ToSpan, ZonedDateTime};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use thiserror::Error;

/// The start of every name of a schedule that this program makes.
const START: &str = "datasmith-";

/// The longest name, so that the name of a file of the system stays short.
const LONGEST: usize = 80;

/// Why a schedule could not be made, found or removed.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScheduleError {
    /// This system has no scheduler that the program knows, or it does not answer.
    #[error("no scheduler answers on this system")]
    Unavailable,
    /// The moment does not exist.
    #[error("the moment of the schedule does not exist")]
    Moment,
    /// The folder has a path that a file of the system cannot name.
    #[error("the path of the folder cannot be written for the system")]
    Path,
    /// The system did not take the schedule.
    #[error("the system refused the schedule")]
    Refused,
    /// A file could not be written or removed.
    #[error("a file of the schedule could not be written")]
    Storage,
}

/// The name of a schedule in the system: small letters, digits and `-`, after `datasmith-`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name(String);

impl Name {
    /// The name of the schedule of a project.
    #[must_use]
    pub fn of(project: ProjectId) -> Self {
        Self(format!("{START}{project}"))
    }

    /// A name from a text, when it has only the letters of a name.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let rest = text.strip_prefix(START)?;
        let is_letter =
            |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-';
        let is_name = !rest.is_empty() && text.len() <= LONGEST && rest.chars().all(is_letter);
        is_name.then(|| Self(text.to_owned()))
    }

    /// The name as text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.0
    }
}

/// A schedule that can be written for a system: when, and which program on which folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    name: Name,
    start: Start,
    program: String,
    file: String,
    folder: String,
}

/// The program that starts another one in the folder where it stands.
const ENV: &str = "/usr/bin/env";

/// How often Windows looks whether the watch of a folder still works, and starts it when it does not.
const LOOK_AGAIN: &str = "PT5M";

/// The shell of Windows, which starts a watch without a window. Its complete path when the system says where it
/// is, so that no other program with this name starts.
fn shell() -> String {
    const NAME: &str = "powershell.exe";
    let root = std::env::var_os("SystemRoot").map(PathBuf::from);
    let path = root.map(|root| {
        let folder = root.join("System32").join("WindowsPowerShell").join("v1.0");
        folder.join(NAME)
    });
    let path = path.and_then(|path| path.to_str().map(str::to_owned));
    path.unwrap_or_else(|| NAME.to_owned())
}

impl Plan {
    /// A schedule for the program of a pipeline folder.
    ///
    /// # Errors
    ///
    /// [`ScheduleError::Moment`] for a moment that does not exist, and [`ScheduleError::Path`] when the folder or
    /// the program has no complete path, or a path with a letter that a file of the system cannot have. The
    /// program is the name of a file in the folder.
    pub fn new(
        name: Name,
        start: Start,
        folder: &Path,
        program: &str,
    ) -> Result<Self, ScheduleError> {
        if !start.is_valid() {
            return Err(ScheduleError::Moment);
        }
        let text = |path: &Path| {
            let text = path.to_str().filter(|_| path.is_absolute())?;
            let is_plain = !text.chars().any(char::is_control) && !text.contains('"');
            // A unit of systemd has the folder as the rest of a line.
            let is_line = text.trim() == text && (cfg!(windows) || !text.ends_with('\\'));
            (is_plain && is_line).then(|| text.to_owned())
        };
        let is_letter = |letter: char| letter.is_ascii_alphanumeric() || "._-".contains(letter);
        if program.is_empty() || program.starts_with('-') || !program.chars().all(is_letter) {
            return Err(ScheduleError::Path);
        }
        let file = program.to_owned();
        let program = text(&folder.join(program)).ok_or(ScheduleError::Path)?;
        let folder = text(folder).ok_or(ScheduleError::Path)?;
        Ok(Self {
            name,
            start,
            program,
            file,
            folder,
        })
    }

    /// The name in the system.
    #[must_use]
    pub const fn name(&self) -> &Name {
        &self.name
    }

    /// The command of the program that the schedule starts: one run at a moment, or a watch that stays.
    #[must_use]
    pub const fn command(&self) -> &'static str {
        match self.start {
            Start::Moment { .. } => "run",
            Start::NewFile => "watch",
        }
    }

    /// The service of systemd. For a moment it is one run, where a question or a rule is not a failure of the
    /// system. For new files it is a watch that starts when the user logs in, and again after a failure.
    ///
    /// systemd refuses a program whose path has a quote or `\`, and its versions do not read `$` in that path in
    /// the same way. So the service starts in the folder, and `env` starts the program by its name there.
    #[must_use]
    pub fn service(&self) -> String {
        let (kind, end) = match self.start {
            Start::Moment { .. } => ("Type=oneshot\n", "SuccessExitStatus=2 3\n"),
            Start::NewFile => (
                "",
                "Restart=on-failure\nRestartSec=60\n\n[Install]\nWantedBy=default.target\n",
            ),
        };
        format!(
            "[Unit]\nDescription=Datasmith {command} ({name})\n\n[Service]\n{kind}\
             WorkingDirectory={place}\nExecStart={ENV} ./{file} {command} --folder {folder} --notify\n{end}",
            command = self.command(),
            name = self.name.0,
            place = self.folder.replace('%', "%%"),
            file = self.file,
            folder = unit_word(&self.folder),
        )
    }

    /// The timer of systemd, for a moment. A run that the computer missed starts later, one time.
    #[must_use]
    pub fn timer(&self) -> Option<String> {
        let Start::Moment { when } = self.start else {
            return None;
        };
        Some(format!(
            "[Unit]\nDescription=Datasmith schedule ({name})\n\n[Timer]\nOnCalendar={calendar}\n\
             Persistent=true\n\n[Install]\nWantedBy=timers.target\n",
            name = self.name.0,
            calendar = calendar(when)
        ))
    }

    /// The first day of the schedule after this moment. A task of Windows starts to count there, so that no run
    /// of the past counts as missed. A watch counts from today.
    #[must_use]
    pub fn first(&self, now: &ZonedDateTime) -> Date {
        let next = match self.start {
            Start::Moment { when } => next(when, now),
            Start::NewFile => None,
        };
        next.map_or_else(|| now.date(), |moment| moment.date())
    }

    /// The file of a task, as the Task Scheduler reads it: UTF-16 with its mark.
    #[must_use]
    pub fn task_file(&self, first: Date) -> Vec<u8> {
        let task = self.task(first);
        let units = std::iter::once(0xFEFF).chain(task.encode_utf16());
        units.flat_map(u16::to_le_bytes).collect()
    }

    /// The task of the Windows Task Scheduler, which counts from a first day. It runs only while the user is
    /// logged on, so the system keeps no password, and a run that the computer missed starts later, one time.
    ///
    /// For new files, the task is a watch that has no end. Windows starts it again every few minutes, and a
    /// watch that still works ignores that. So it comes back after the user logs on, without the rights of an
    /// administrator that a task "at log on" needs. The shell starts it without a window that stays open.
    #[must_use]
    pub fn task(&self, first: Date) -> String {
        let Start::Moment { when } = self.start else {
            return self.watch_task(first);
        };
        let When { days, hour, minute } = when;
        let days = match days {
            Days::Every => {
                "<ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>".to_owned()
            }
            Days::Week { day } => format!(
                "<ScheduleByWeek><DaysOfWeek><{} /></DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek>",
                LONG[day.number()]
            ),
            Days::Month { day } => {
                let months: String = MONTHS.iter().fold(String::new(), |mut all, month| {
                    let _ = write!(all, "<{month} />");
                    all
                });
                format!(
                    "<ScheduleByMonth><DaysOfMonth><Day>{day}</Day></DaysOfMonth><Months>{months}</Months>\
                     </ScheduleByMonth>"
                )
            }
        };
        let folder = quoted(&self.folder);
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
             <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
             <RegistrationInfo><Description>Datasmith run ({name})</Description></RegistrationInfo>\n\
             <Triggers><CalendarTrigger><StartBoundary>{first}T{hour:02}:{minute:02}:00</StartBoundary>\
             <Enabled>true</Enabled>{days}</CalendarTrigger></Triggers>\n\
             <Principals><Principal id=\"Author\"><LogonType>InteractiveToken</LogonType>\
             <RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\n\
             <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\
             <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
             <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
             <StartWhenAvailable>true</StartWhenAvailable><Enabled>true</Enabled></Settings>\n\
             <Actions Context=\"Author\"><Exec><Command>{program}</Command>\
             <Arguments>run --folder {folder} --notify</Arguments></Exec></Actions>\n</Task>\n",
            name = self.name.0,
            program = xml(&self.program),
            folder = xml(&folder),
        )
    }

    /// The task of a watch.
    fn watch_task(&self, first: Date) -> String {
        let command = format!(
            "-NoProfile -NonInteractive -WindowStyle Hidden -Command \"& '.\\{file}' watch --notify; \
             exit $LASTEXITCODE\"",
            file = self.file.replace('\'', "''")
        );
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
             <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
             <RegistrationInfo><Description>Datasmith watch ({name})</Description></RegistrationInfo>\n\
             <Triggers><TimeTrigger><Repetition><Interval>{LOOK_AGAIN}</Interval>\
             <StopAtDurationEnd>false</StopAtDurationEnd></Repetition>\
             <StartBoundary>{first}T00:00:00</StartBoundary><Enabled>true</Enabled></TimeTrigger></Triggers>\n\
             <Principals><Principal id=\"Author\"><LogonType>InteractiveToken</LogonType>\
             <RunLevel>LeastPrivilege</RunLevel></Principal></Principals>\n\
             <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\
             <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
             <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
             <StartWhenAvailable>true</StartWhenAvailable><Enabled>true</Enabled>\
             <ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings>\n\
             <Actions Context=\"Author\"><Exec><Command>{shell}</Command>\
             <Arguments>{command}</Arguments><WorkingDirectory>{folder}</WorkingDirectory></Exec></Actions>\n\
             </Task>\n",
            name = self.name.0,
            shell = xml(&shell()),
            command = xml(&command),
            folder = xml(&self.folder),
        )
    }

    /// The line for cron. Cron does not start a run that the computer missed. A watch starts with the computer.
    #[must_use]
    pub fn cron(&self) -> String {
        let (program, folder) = (shell_word(&self.program), shell_word(&self.folder));
        let Start::Moment { when } = self.start else {
            return format!("@reboot {program} watch --folder {folder} --notify\n");
        };
        let When { days, hour, minute } = when;
        let (day, weekday) = match days {
            Days::Every => ("*".to_owned(), "*".to_owned()),
            // Cron counts from Sunday.
            Days::Week { day } => ("*".to_owned(), ((day.number() + 1) % 7).to_string()),
            Days::Month { day } => (day.to_string(), "*".to_owned()),
        };
        format!("{minute} {hour} {day} * {weekday} {program} run --folder {folder} --notify\n")
    }
}

/// A moment in the words of systemd.
fn calendar(when: When) -> String {
    let When { days, hour, minute } = when;
    match days {
        Days::Every => format!("*-*-* {hour:02}:{minute:02}:00"),
        Days::Week { day } => format!("{} *-*-* {hour:02}:{minute:02}:00", SHORT[day.number()]),
        Days::Month { day } => format!("*-*-{day:02} {hour:02}:{minute:02}:00"),
    }
}

/// The days as systemd writes them, from Monday.
const SHORT: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// The days as a task of Windows writes them, from Monday.
const LONG: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The months as a task of Windows writes them.
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// A word after the program in a unit of systemd. Inside the quotes, `\` starts an escape, `%` starts a name of
/// the unit and `$` starts a variable.
fn unit_word(text: &str) -> String {
    let mut word = String::from('"');
    for letter in text.chars() {
        match letter {
            '\\' => word.push_str("\\\\"),
            '%' => word.push_str("%%"),
            '$' => word.push_str("$$"),
            letter => word.push(letter),
        }
    }
    word.push('"');
    word
}

/// A word of the command line of a Windows program. The system reads `\"` as a quote, so the signs before the
/// last quote count twice. A path has no quote inside.
fn quoted(text: &str) -> String {
    let end = text.len() - text.trim_end_matches('\\').len();
    format!("\"{text}{}\"", "\\".repeat(end))
}

/// A text inside a file of XML.
fn xml(text: &str) -> String {
    let mut all = String::new();
    for letter in text.chars() {
        match letter {
            '&' => all.push_str("&amp;"),
            '<' => all.push_str("&lt;"),
            '>' => all.push_str("&gt;"),
            '"' => all.push_str("&quot;"),
            '\'' => all.push_str("&apos;"),
            letter => all.push(letter),
        }
    }
    all
}

/// A word of a line of cron: one word for the shell, and `%` is the end of a line for cron.
fn shell_word(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''").replace('%', "\\%"))
}

/// The next moment of a schedule after this one, in the same time zone.
#[must_use]
pub fn next(when: When, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    if !when.is_valid() {
        return None;
    }
    let time = Time::new(
        i8::try_from(when.hour).ok()?,
        i8::try_from(when.minute).ok()?,
        0,
        0,
    )
    .ok()?;
    let is_day = |date: Date| match when.days {
        Days::Every => true,
        Days::Week { day } => {
            usize::try_from(date.weekday().to_monday_zero_offset()).ok() == Some(day.number())
        }
        Days::Month { day } => i8::try_from(day).ok() == Some(date.day()),
    };
    // A day of a month comes back after at most 31 days.
    let days = (0..=31).filter_map(|days| now.date().checked_add(days.days()).ok());
    let moments = days.filter(|date| is_day(*date));
    let mut moments = moments.filter_map(|date| {
        DateTime::from_parts(date, time)
            .to_zoned_datetime(now.time_zone().clone())
            .ok()
    });
    moments.find(|moment| moment > now)
}

/// What installs, finds and removes a schedule for this user.
pub trait Scheduler: Send + Sync {
    /// Installs the schedule, in the place of one with the same name.
    ///
    /// # Errors
    ///
    /// [`ScheduleError::Unavailable`] when no scheduler answers, [`ScheduleError::Refused`] when it does not take
    /// the schedule, and [`ScheduleError::Storage`] when a file cannot be written. After an error nothing of the
    /// new schedule is left.
    fn install(&self, plan: &Plan) -> Result<(), ScheduleError>;

    /// Says whether the system has the schedule and will start it.
    ///
    /// # Errors
    ///
    /// [`ScheduleError::Unavailable`] when no scheduler answers.
    fn is_there(&self, name: &Name) -> Result<bool, ScheduleError>;

    /// Removes the schedule completely. A schedule that is not there is not an error. A run that works at this
    /// moment ends its work.
    ///
    /// # Errors
    ///
    /// [`ScheduleError::Unavailable`] when no scheduler answers, [`ScheduleError::Refused`] when the system keeps
    /// it, and [`ScheduleError::Storage`] when a file cannot be removed.
    fn remove(&self, name: &Name) -> Result<(), ScheduleError>;
}

/// The folder of a pipeline folder that has the files of a schedule, ready for a person who installs it by hand.
pub const FOLDER: &str = "schedule";

/// The name of the file with the line for cron.
pub const CRON: &str = "cron.txt";

/// The name of the file with the task for Windows.
pub const TASK: &str = "task.xml";

/// A file of a schedule that a person can give to the system by hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    /// Its name in the folder [`FOLDER`].
    pub name: String,
    /// What it has.
    pub content: Vec<u8>,
}

impl Plan {
    /// What starts a run.
    #[must_use]
    pub const fn start(&self) -> Start {
        self.start
    }

    /// Every name that a file of [`Self::ready`] can have, for each start and each system. A folder can still
    /// have a file of the schedule that was there before.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        let name = &self.name.0;
        vec![
            format!("{name}.service"),
            format!("{name}.timer"),
            CRON.to_owned(),
            TASK.to_owned(),
        ]
    }

    /// The folder that the schedule runs.
    #[must_use]
    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// The files of this schedule for the system of this computer, because the paths in them are of this
    /// computer: the task on Windows, and the units of systemd with the line for cron on the others.
    #[must_use]
    pub fn ready(&self, now: &ZonedDateTime) -> Vec<Ready> {
        if cfg!(windows) {
            return vec![Ready {
                name: TASK.to_owned(),
                content: self.task_file(self.first(now)),
            }];
        }
        let name = self.name.text();
        let file = |name: String, text: String| Ready {
            name,
            content: text.into_bytes(),
        };
        let timer = self.timer();
        let timer = timer.map(|timer| file(format!("{name}.timer"), timer));
        let service = file(format!("{name}.service"), self.service());
        let cron = file(CRON.to_owned(), self.cron());
        [Some(service), timer, Some(cron)]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// A scheduler that only remembers what it got. The tests and the tries of the interface use it, so that they
/// never change the system of the person.
#[derive(Debug)]
pub struct Memory {
    answers: bool,
    plans: Mutex<BTreeMap<String, Plan>>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            answers: true,
            plans: Mutex::default(),
        }
    }
}

impl Memory {
    /// A scheduler that does not answer, as on a system without one.
    #[must_use]
    pub fn silent() -> Self {
        Self {
            answers: false,
            plans: Mutex::default(),
        }
    }

    fn plans(&self) -> Result<MutexGuard<'_, BTreeMap<String, Plan>>, ScheduleError> {
        if !self.answers {
            return Err(ScheduleError::Unavailable);
        }
        Ok(self.plans.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The names of the schedules that are installed.
    #[must_use]
    pub fn names(&self) -> Vec<Name> {
        let plans = self.plans();
        let names = plans.iter().flat_map(|plans| plans.values());
        names.map(|plan| plan.name.clone()).collect()
    }

    /// The schedule with this name, when it is installed.
    #[must_use]
    pub fn plan(&self, name: &Name) -> Option<Plan> {
        self.plans().ok()?.get(name.text()).cloned()
    }
}

impl Scheduler for Memory {
    fn install(&self, plan: &Plan) -> Result<(), ScheduleError> {
        let mut plans = self.plans()?;
        plans.insert(plan.name.text().to_owned(), plan.clone());
        Ok(())
    }

    fn is_there(&self, name: &Name) -> Result<bool, ScheduleError> {
        Ok(self.plans()?.contains_key(name.text()))
    }

    fn remove(&self, name: &Name) -> Result<(), ScheduleError> {
        self.plans()?.remove(name.text());
        Ok(())
    }
}

/// The scheduler of this system: the timers of systemd for this user on Linux, and the Task Scheduler on Windows.
#[derive(Clone, Copy, Debug, Default)]
pub struct System;

impl System {
    /// The files that the system keeps for a schedule, for a caller that looks for what is left.
    #[must_use]
    pub fn files(name: &Name) -> Vec<PathBuf> {
        system::files(name)
    }
}

impl Scheduler for System {
    fn install(&self, plan: &Plan) -> Result<(), ScheduleError> {
        system::install(plan)
    }

    fn is_there(&self, name: &Name) -> Result<bool, ScheduleError> {
        system::is_there(name)
    }

    fn remove(&self, name: &Name) -> Result<(), ScheduleError> {
        system::remove(name)
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::{Name, Plan, ScheduleError};
    use crate::files::{self, Readers};
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::{env, fs, io};

    /// The folder of the units of this user.
    fn units() -> Option<PathBuf> {
        let from = |name: &str| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        let config = from("XDG_CONFIG_HOME").or_else(|| Some(from("HOME")?.join(".config")))?;
        Some(config.join("systemd").join("user"))
    }

    /// Asks the manager of the units of this user. `None` when the program is not there.
    fn systemctl(words: &[&str]) -> Option<(bool, String)> {
        let mut command = Command::new("systemctl");
        command
            .arg("--user")
            .args(words)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        let output = command.output().ok()?;
        Some((
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        ))
    }

    /// The manager answers.
    fn works() -> Result<(), ScheduleError> {
        match systemctl(&["show", "--property=Version", "--value"]) {
            Some((true, _)) => Ok(()),
            _ => Err(ScheduleError::Unavailable),
        }
    }

    fn timer(name: &Name) -> String {
        format!("{}.timer", name.text())
    }

    fn service(name: &Name) -> String {
        format!("{}.service", name.text())
    }

    pub(super) fn files(name: &Name) -> Vec<PathBuf> {
        let units = units().into_iter();
        units
            .flat_map(|units| [units.join(service(name)), units.join(timer(name))])
            .collect()
    }

    pub(super) fn install(plan: &Plan) -> Result<(), ScheduleError> {
        works()?;
        let units = units().ok_or(ScheduleError::Unavailable)?;
        fs::create_dir_all(&units).map_err(|_| ScheduleError::Storage)?;
        let name = plan.name();
        // The schedule that was there can be of the other kind, with a unit that the new one does not have.
        remove(name)?;
        let moment = plan.timer();
        // A timer starts the service of a moment. The service of a watch starts by itself.
        let starts = match moment {
            Some(_) => timer(name),
            None => service(name),
        };
        let texts = [(service(name), Some(plan.service())), (timer(name), moment)];
        let written = texts.iter().try_for_each(|(file, text)| match text {
            Some(text) => files::replace(&units.join(file), text.as_bytes(), Readers::Normal),
            None => Ok(()),
        });
        let is_on = written.is_ok()
            && matches!(systemctl(&["daemon-reload"]), Some((true, _)))
            && matches!(systemctl(&["enable", "--now", &starts]), Some((true, _)));
        if is_on {
            return Ok(());
        }
        // Nothing of a schedule that does not work stays.
        let _ = remove(name);
        Err(if written.is_ok() {
            ScheduleError::Refused
        } else {
            ScheduleError::Storage
        })
    }

    pub(super) fn is_there(name: &Name) -> Result<bool, ScheduleError> {
        works()?;
        let is = |word: &str, unit: &str, answer: &str| matches!(systemctl(&[word, unit]), Some((true, said)) if said == answer);
        let (timer, service) = (timer(name), service(name));
        // A moment has a timer that waits. A watch has a service that the system starts when the user logs in.
        let is_moment = is("is-enabled", &timer, "enabled") && is("is-active", &timer, "active");
        Ok(is_moment || is("is-enabled", &service, "enabled"))
    }

    pub(super) fn remove(name: &Name) -> Result<(), ScheduleError> {
        works()?;
        // The answers are not needed: a unit that is not there cannot be stopped. Nothing of the schedule works
        // after this, also not a run that started or a watch.
        let _ = systemctl(&["disable", "--now", &timer(name)]);
        let _ = systemctl(&["disable", "--now", &service(name)]);
        let _ = systemctl(&["stop", &service(name)]);
        let mut result = Ok(());
        for file in files(name) {
            match fs::remove_file(&file) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => result = Err(ScheduleError::Storage),
            }
        }
        let _ = systemctl(&["daemon-reload"]);
        // A run that failed stays in the list of the system until this.
        let _ = systemctl(&["reset-failed", &service(name)]);
        result
    }
}

#[cfg(windows)]
mod system {
    use super::{Name, Plan, ScheduleError, Start};
    use std::env;
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    /// The program of the system that keeps the tasks. Its complete path, so that no other program with this name
    /// starts.
    fn schtasks(words: &[&str]) -> Option<bool> {
        let root = env::var_os("SystemRoot").map(PathBuf::from)?;
        let mut command = Command::new(root.join("System32").join("schtasks.exe"));
        command
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Some(command.status().ok()?.success())
    }

    pub(super) fn files(_name: &Name) -> Vec<PathBuf> {
        Vec::new()
    }

    pub(super) fn install(plan: &Plan) -> Result<(), ScheduleError> {
        let mut file = tempfile::Builder::new()
            .prefix("datasmith-")
            .suffix(".xml")
            .tempfile()
            .map_err(|_| ScheduleError::Storage)?;
        let bytes = plan.task_file(plan.first(&jiff::ZonedDateTime::now()));
        file.write_all(&bytes)
            .and_then(|()| file.flush())
            .map_err(|_| ScheduleError::Storage)?;
        // The system does not read a file that a program still has open to write.
        let file = file.into_temp_path();
        let place = file.to_str().ok_or(ScheduleError::Storage)?;
        let name = plan.name().text();
        // A watch of the schedule that was there does not end when a new task takes its name.
        let _ = schtasks(&["/End", "/TN", name]);
        match schtasks(&["/Create", "/TN", name, "/XML", place, "/F"]) {
            Some(true) => {}
            Some(false) => return Err(ScheduleError::Refused),
            None => return Err(ScheduleError::Unavailable),
        }
        // A watch starts now, and not only when Windows looks the next time.
        if plan.start() == Start::NewFile {
            let _ = schtasks(&["/Run", "/TN", name]);
        }
        Ok(())
    }

    pub(super) fn is_there(name: &Name) -> Result<bool, ScheduleError> {
        schtasks(&["/Query", "/TN", name.text()]).ok_or(ScheduleError::Unavailable)
    }

    pub(super) fn remove(name: &Name) -> Result<(), ScheduleError> {
        if !is_there(name)? {
            return Ok(());
        }
        // Nothing of the schedule works after this, also not a run that started or a watch.
        let _ = schtasks(&["/End", "/TN", name.text()]);
        match schtasks(&["/Delete", "/TN", name.text(), "/F"]) {
            Some(true) => Ok(()),
            Some(false) => Err(ScheduleError::Refused),
            None => Err(ScheduleError::Unavailable),
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    use super::{Name, Plan, ScheduleError};
    use std::path::PathBuf;

    pub(super) fn files(_name: &Name) -> Vec<PathBuf> {
        Vec::new()
    }

    pub(super) fn install(_plan: &Plan) -> Result<(), ScheduleError> {
        Err(ScheduleError::Unavailable)
    }

    pub(super) fn is_there(_name: &Name) -> Result<bool, ScheduleError> {
        Err(ScheduleError::Unavailable)
    }

    pub(super) fn remove(_name: &Name) -> Result<(), ScheduleError> {
        Err(ScheduleError::Unavailable)
    }
}

#[cfg(test)]
mod tests;
