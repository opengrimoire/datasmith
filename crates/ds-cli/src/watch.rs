//! Waits for new files of the sources, and starts a run when each one is complete. It looks at the files only from
//! outside: their names, their lengths and their dates. It never moves, changes or deletes a file of the person.

use crate::job::{QUESTION, Stop};
use ds_project::pipeline::{Pipeline, PipelineError};
use ds_recipe::place::Place;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// The state file with what the files looked like when the last run of a watch started.
pub const WATCHED: &str = "watched";
/// The longest sleep before the next look at the sign to stop.
const NAP: Duration = Duration::from_millis(100);
/// The code of Windows for a file that another program holds for itself.
const HELD: i32 = 32;

/// What a file looks like from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Seen {
    /// Its length in bytes.
    length: u64,
    /// When it changed the last time, in nanoseconds of the clock of the system.
    changed: u64,
    /// True when another program holds the file, so that nobody can read it now.
    #[serde(skip)]
    is_held: bool,
}

impl Seen {
    fn of(path: &Path, about: &fs::Metadata) -> Self {
        let changed = about.modified().ok();
        let changed = changed.and_then(|moment| moment.duration_since(UNIX_EPOCH).ok());
        let changed = changed.and_then(|since| u64::try_from(since.as_nanos()).ok());
        Self {
            length: about.len(),
            changed: changed.unwrap_or_default(),
            is_held: is_held(path),
        }
    }
}

/// True when another program holds a file for itself. Only Windows lets a program do that, for example while it
/// writes the file.
fn is_held(path: &Path) -> bool {
    cfg!(windows)
        && matches!(fs::File::open(path), Err(error) if error.raw_os_error() == Some(HELD))
}

/// What a watch compares between two moments.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Look {
    /// The files that a run would read.
    files: BTreeMap<PathBuf, Seen>,
    /// True when a question waits for a person. Its answer is a reason for a new run.
    is_asked: bool,
}

impl Look {
    /// Looks at the files of the sources of a folder now.
    ///
    /// # Errors
    ///
    /// When the folder cannot be read, for example in the middle of a new export.
    pub fn take(folder: &Path) -> Result<Self, PipelineError> {
        let pipeline = Pipeline::open(folder)?;
        let recipe = pipeline.recipe()?;
        let private = pipeline.private(&recipe)?;
        let mut look = Self::default();
        for place in private.places.values() {
            if let Place::File(place) = place {
                look.add(place);
            }
        }
        // A question that cannot be read is still a question.
        look.is_asked = !matches!(pipeline.read_state::<IgnoredAny>(QUESTION), Ok(None));
        Ok(look)
    }

    /// True when no source is a file or a folder that is there now.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Adds a file, or the files of a folder that a run would read. The files that a spreadsheet program writes
    /// beside an open file, hidden files and files with another ending do not count.
    fn add(&mut self, place: &Path) {
        let Ok(about) = fs::metadata(place) else {
            return;
        };
        if about.is_file() {
            self.files.insert(place.to_owned(), Seen::of(place, &about));
            return;
        }
        let Ok(entries) = fs::read_dir(place) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name.to_str().is_some_and(ds_run::folder::is_read) {
                continue;
            }
            let path = entry.path();
            // A link to a file is as good as the file.
            if let Ok(about) = fs::metadata(&path)
                && about.is_file()
            {
                let seen = Seen::of(&path, &about);
                self.files.insert(path, seen);
            }
        }
    }
}

/// True when a source of a folder is a file or a folder, and not only tables of a server.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn has_places(pipeline: &Pipeline) -> Result<bool, PipelineError> {
    let private = pipeline.private(&pipeline.recipe()?)?;
    let mut places = private.places.values();
    Ok(places.any(|place| matches!(place, Place::File(_))))
}

/// What a watch knows. Only [`Watching::see`] and [`Watching::ran`] change it.
#[derive(Debug)]
pub struct Watching {
    /// What the files looked like when the last run started.
    done: Look,
    /// A look that is not the one of the last run, and when the files looked like this for the first time.
    changed: Option<(Look, Instant)>,
}

impl Watching {
    /// A watch that knows what the files looked like at the last run.
    #[must_use]
    pub const fn new(done: Look) -> Self {
        Self {
            done,
            changed: None,
        }
    }

    /// Takes a look. True when a run must start now: the files are not the ones of the last run, no program holds
    /// one of them, and nothing changed during the time of `quiet`.
    pub fn see(&mut self, look: &Look, now: Instant, quiet: Duration) -> bool {
        let is_held = look.files.values().any(|seen| seen.is_held);
        if is_held || *look == self.done {
            self.changed = None;
            return false;
        }
        match &self.changed {
            Some((last, since)) if last == look => now.saturating_duration_since(*since) >= quiet,
            _ => {
                self.changed = Some((look.clone(), now));
                false
            }
        }
    }

    /// A run ended. `before` is the look that started it. `after` is the look at its end, which says if the run
    /// left a question. A file that changed during the run starts the next run.
    pub fn ran(&mut self, before: Look, after: Option<&Look>) -> &Look {
        let is_asked = after.map_or(before.is_asked, |after| after.is_asked);
        self.done = Look { is_asked, ..before };
        self.changed = None;
        &self.done
    }
}

/// How one run of a watch went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// It ended, also when it waits for a person. The same files do not start a run again.
    Done,
    /// It could not start, because another command works on the folder now.
    Busy,
    /// It failed, for example because a server did not answer. The same files are tried again, each time later.
    Failed,
}

/// The longest time between two tries of a run that fails.
const LONGEST: Duration = Duration::from_secs(15 * 60);

/// How often a watch looks, and how long the files must stay the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// The time without a change after which a file counts as complete.
    pub quiet: Duration,
    /// The time between two looks.
    pub look: Duration,
}

impl Pace {
    /// The pace for a wait in seconds. Two looks fit in the wait.
    #[must_use]
    pub fn of_seconds(wait: u32) -> Self {
        let quiet = Duration::from_secs(wait.into());
        Self {
            quiet,
            look: quiet / 2,
        }
    }

    /// The time until the next look after this number of failed runs in a row. It grows to two times with each
    /// one, so that a server that is down for hours is not asked each few seconds.
    #[must_use]
    pub fn after(self, failures: u32) -> Duration {
        let times = 1_u32 << failures.min(16);
        self.look.saturating_mul(times).min(LONGEST.max(self.look))
    }
}

/// Sleeps, and wakes up early when somebody asks to stop.
fn sleep(time: Duration, stop: &Stop) {
    let end = Instant::now() + time;
    while !stop.is_asked() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(NAP));
    }
}

/// What the files looked like at the last run of a watch on this folder. Without it, the first complete look starts
/// a run, which also finds the files that came while nobody watched.
fn kept(folder: &Path) -> Look {
    let pipeline = Pipeline::open(folder).ok();
    let look = pipeline.and_then(|pipeline| pipeline.read_state(WATCHED).ok().flatten());
    look.unwrap_or_default()
}

/// Watches the files of a folder until somebody asks to stop. `run` does one run and says how it went. Only a run
/// that ended is remembered: a later look tries the other ones again.
pub fn watch(folder: &Path, pace: Pace, stop: &Stop, run: &mut dyn FnMut() -> Ran) {
    let mut watching = Watching::new(kept(folder));
    let mut failures = 0_u32;
    while !stop.is_asked() {
        let mut pause = pace.look;
        // A folder that cannot be read at this moment is looked at the next time.
        if let Ok(look) = Look::take(folder)
            && watching.see(&look, Instant::now(), pace.quiet)
        {
            match run() {
                Ran::Busy => {}
                Ran::Failed => {
                    failures = failures.saturating_add(1);
                    pause = pace.after(failures);
                }
                Ran::Done => {
                    // A run that was stopped is not done. The next watch does it.
                    if stop.is_asked() {
                        return;
                    }
                    failures = 0;
                    let after = Look::take(folder).ok();
                    let done = watching.ran(look, after.as_ref());
                    // Without this file, the next start of the watch does one run more, which finds nothing new.
                    if let Ok(pipeline) = Pipeline::open(folder) {
                        let _ = pipeline.write_state(WATCHED, done);
                    }
                }
            }
        }
        sleep(pause, stop);
    }
}

#[cfg(test)]
mod tests {
    use super::{Look, Pace, Watching};
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, Instant};

    const QUIET: Duration = Duration::from_secs(5);

    fn look(place: &Path) -> Look {
        let mut look = Look::default();
        look.add(place);
        look
    }

    #[test]
    fn a_file_that_still_grows_starts_no_run_and_a_complete_file_starts_one() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("sales.csv");
        let start = Instant::now();
        let mut watching = Watching::new(Look::default());
        fs::write(&file, "a;b\n1;2\n").unwrap();
        assert!(!watching.see(&look(&file), start, QUIET));
        // The file grows, so the wait starts again.
        fs::write(&file, "a;b\n1;2\n3;4\n").unwrap();
        assert!(!watching.see(&look(&file), start + QUIET, QUIET));
        assert!(!watching.see(&look(&file), start + QUIET + QUIET / 2, QUIET));
        assert!(watching.see(&look(&file), start + QUIET * 2, QUIET));
    }

    #[test]
    fn after_a_run_only_a_change_or_an_answer_starts_the_next_one() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("sales.csv");
        fs::write(&file, "a;b\n1;2\n").unwrap();
        let start = Instant::now();
        let mut watching = Watching::new(Look::default());
        let first = look(&file);
        assert!(!watching.see(&first, start, QUIET));
        assert!(watching.see(&first, start + QUIET, QUIET));
        // The run left a question.
        let mut asked = first.clone();
        asked.is_asked = true;
        watching.ran(first, Some(&asked));
        for wait in 2..6 {
            assert!(!watching.see(&asked, start + QUIET * wait, QUIET));
        }
        // The person answers, and the question is gone.
        let answered = look(&file);
        assert!(!watching.see(&answered, start + QUIET * 6, QUIET));
        assert!(watching.see(&answered, start + QUIET * 7, QUIET));
        watching.ran(answered.clone(), Some(&answered));
        assert!(!watching.see(&answered, start + QUIET * 9, QUIET));
        // A file that is gone is a change too. The run says what it means.
        fs::remove_file(&file).unwrap();
        assert!(!watching.see(&look(&file), start + QUIET * 10, QUIET));
        assert!(watching.see(&look(&file), start + QUIET * 11, QUIET));
    }

    #[test]
    fn the_files_that_a_spreadsheet_program_writes_beside_an_open_file_change_nothing() {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("January.xlsx"), "one").unwrap();
        let before = look(home.path());
        assert_eq!(before.files.len(), 1);
        for name in [
            "~$January.xlsx",
            ".~lock.January.ods#",
            "A1B2C3D4.tmp",
            "notes.docx",
        ] {
            fs::write(home.path().join(name), "x").unwrap();
        }
        fs::create_dir(home.path().join("old.csv")).unwrap();
        assert_eq!(look(home.path()), before);
        // A new file that a run would read is a change.
        fs::write(home.path().join("February.xlsx"), "two").unwrap();
        assert_ne!(look(home.path()), before);
    }

    #[test]
    fn a_run_that_fails_is_tried_again_each_time_later_and_not_more_than_a_limit() {
        let pace = Pace::of_seconds(10);
        assert_eq!(pace.after(1), Duration::from_secs(10));
        assert_eq!(pace.after(2), Duration::from_secs(20));
        assert_eq!(pace.after(5), Duration::from_secs(160));
        assert_eq!(pace.after(12), super::LONGEST);
        assert_eq!(pace.after(u32::MAX), super::LONGEST);
    }

    #[test]
    fn two_looks_fit_in_the_wait() {
        let pace = Pace::of_seconds(5);
        assert_eq!(pace.quiet, Duration::from_secs(5));
        assert_eq!(pace.look, Duration::from_millis(2_500));
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_holds_is_not_complete() {
        use std::os::windows::fs::OpenOptionsExt;
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("sales.csv");
        fs::write(&file, "a;b\n1;2\n").unwrap();
        let start = Instant::now();
        let mut watching = Watching::new(Look::default());
        let held = fs::OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(&file)
            .unwrap();
        assert!(!watching.see(&look(&file), start, QUIET));
        assert!(!watching.see(&look(&file), start + QUIET, QUIET));
        drop(held);
        assert!(!watching.see(&look(&file), start + QUIET * 2, QUIET));
        assert!(watching.see(&look(&file), start + QUIET * 3, QUIET));
    }
}
