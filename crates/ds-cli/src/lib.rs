//! The `datasmith` command. It runs a pipeline folder without the app: it reads the files, asks when something
//! changed, and saves the tables and the protected copies. The work itself is the one of the app, from `ds-run`.

pub mod answer;
pub mod args;
pub mod guide;
pub mod job;
pub mod notice;
pub mod output;
pub mod serve;
pub mod signals;
pub mod text;
pub mod told;
pub mod watch;

#[cfg(test)]
mod tests;

use args::{Args, Command};
use ds_project::pipeline::{MANIFEST, Pipeline, PipelineError};
use ds_recipe::copies::Language;
use job::{Depth, Ended, Job, Stop};
use output::{Exit, PartEnd, Report};
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use text::Line;
use watch::{Pace, Ran};

/// The variables that say the language of a person on Linux, the first one that is set counts.
const LANGUAGE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// The language of the system, for what the program says before it knows the folder.
fn system_language() -> Language {
    let mut values = LANGUAGE_VARIABLES.iter().filter_map(std::env::var_os);
    let value = values.find(|value| !value.is_empty());
    let is_spanish = value.is_some_and(|value| value.to_string_lossy().starts_with("es"));
    if is_spanish {
        Language::Es
    } else {
        Language::En
    }
}

/// The pipeline folder: the one of the command, else this folder when it is one, else the folder of the program.
fn folder(args: &Args) -> PathBuf {
    if let Some(folder) = &args.folder {
        return folder.clone();
    }
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if here.join(MANIFEST).is_file() {
        return here;
    }
    let program = std::env::current_exe().ok();
    let beside = program.and_then(|program| Some(program.parent()?.to_path_buf()));
    beside
        .filter(|folder| folder.join(MANIFEST).is_file())
        .unwrap_or(here)
}

fn word(command: &Command) -> &'static str {
    match command {
        Command::Check => "check",
        Command::Run => "run",
        Command::Watch => "watch",
        Command::Answer(_) => "answer",
        Command::Serve => "serve",
        Command::Token(_) => "token",
        Command::Help => "help",
        Command::Version => "version",
    }
}

fn unusable(command: &'static str, error: &PipelineError, language: Language) -> Report {
    said(command, error, text::folder_problem(error, language))
}

fn said(command: &'static str, error: &PipelineError, message: String) -> Report {
    Report {
        command,
        exit: Exit::of_folder(error).code(),
        message: Some(message),
        parts: Vec::new(),
    }
}

/// Reads the files of the folder and does all its parts.
fn work(pipeline: &Pipeline, stop: &Stop, command: &'static str, depth: Depth) -> Report {
    let language = pipeline.language();
    let mut job = match Job::open(pipeline, stop) {
        Ok(job) => job,
        Err(error) => {
            let message = text::folder_problem_in(pipeline, &error, language);
            return said(command, &error, message);
        }
    };
    if let Some((part, error)) = job.unready() {
        let ended = Ended::Folder(error);
        return Report {
            command,
            exit: Exit::of(&ended).code(),
            message: Some(text::line(Line::NotStarted, language).to_owned()),
            parts: vec![PartEnd::of(pipeline, job.recipe(), part, &ended, language)],
        };
    }
    let ends = job.all(depth);
    let Some((_, last)) = ends.last() else {
        return Report {
            command,
            exit: Exit::Decide.code(),
            message: Some(text::line(Line::Nothing, language).to_owned()),
            parts: Vec::new(),
        };
    };
    let recipe = job.recipe();
    let parts = ends.iter();
    Report {
        command,
        exit: Exit::of(last).code(),
        message: None,
        parts: parts
            .map(|(part, ended)| PartEnd::of(pipeline, recipe, *part, ended, language))
            .collect(),
    }
}

/// Does a command on its folder. The language is the one of the folder, when it can be read.
fn on_folder(args: &Args, stop: &Stop) -> (Report, Language) {
    let command = word(&args.command);
    let system = system_language();
    let mut pipeline = match Pipeline::open(&folder(args)) {
        Ok(pipeline) => pipeline,
        Err(error) => return (unusable(command, &error, system), system),
    };
    let language = pipeline.language();
    if matches!(args.command, Command::Answer(None)) {
        let shown = answer::show(&pipeline, language);
        let report = shown.unwrap_or_else(|error| unusable(command, &error, language));
        return (report, language);
    }
    // Only one command works on a folder at the same time.
    let _lock = match pipeline.lock() {
        Ok(lock) => lock,
        Err(error) => return (unusable(command, &error, language), language),
    };
    let report = match &args.command {
        Command::Answer(Some(word)) => answer::take(
            &mut pipeline,
            stop,
            word,
            args.question.as_deref(),
            language,
        ),
        Command::Check => work(&pipeline, stop, command, Depth::Check),
        _ => work(&pipeline, stop, command, Depth::Run),
    };
    (report, language)
}

/// Tells the person about a run with `--notify` that needs them. The title is the name of the project and the
/// text is a fixed sentence, so no value of the data is in it.
fn tell(args: &Args, exit: u8, language: Language, notify: &dyn Fn(&str, &str)) {
    let line = if exit == Exit::Decide.code() {
        Line::NeedsPerson
    } else if exit == Exit::Rule.code() {
        Line::StoppedByRule
    } else {
        return;
    };
    say(args, line, language, notify);
}

/// How many runs of a watch fail in a row before the person hears about it.
const TOLD_AFTER: u32 = 3;

/// Shows a fixed sentence as a notification, when the words of the command ask for notifications.
fn say(args: &Args, line: Line, language: Language, notify: &dyn Fn(&str, &str)) {
    if !args.notify || !matches!(args.command, Command::Run | Command::Watch) {
        return;
    }
    let recipe = Pipeline::open(&folder(args)).and_then(|pipeline| pipeline.recipe());
    let name = recipe.map(|recipe| recipe.name).unwrap_or_default();
    notify(&notice::title(&name), text::line(line, language));
}

/// A report as the words of the command ask for it.
fn shown(args: &Args, report: &Report, language: Language) -> String {
    if args.json {
        format!("{}\n", report.json())
    } else {
        report.text(language)
    }
}

/// Waits for new files of a folder and runs each time that one is complete, until somebody asks to stop. Each run
/// writes its report. With `--json`, that is one line for each run.
fn watched(
    args: &Args,
    pace: Pace,
    stop: &Stop,
    out: &mut dyn Write,
    notify: &dyn Fn(&str, &str),
) -> u8 {
    let command = word(&args.command);
    let folder = folder(args);
    let opened = Pipeline::open(&folder);
    let known =
        opened.and_then(|pipeline| Ok((watch::has_places(&pipeline)?, pipeline.language())));
    let stopped = match known {
        Ok((true, language)) => {
            if !args.json {
                let _ = writeln!(out, "{}", text::line(Line::Watching, language));
                let _ = out.flush();
            }
            None
        }
        Ok((false, language)) => {
            let message = text::line(Line::NothingToWatch, language).to_owned();
            let report = Report {
                command,
                exit: Exit::Failed.code(),
                message: Some(message),
                parts: Vec::new(),
            };
            Some((report, language))
        }
        Err(error) => {
            let language = system_language();
            Some((unusable(command, &error, language), language))
        }
    };
    if let Some((report, language)) = stopped {
        let _ = out.write_all(shown(args, &report, language).as_bytes());
        return report.exit;
    }
    let mut failures = 0_u32;
    let mut run = || {
        let Ok(pipeline) = Pipeline::open(&folder) else {
            return Ran::Busy;
        };
        let language = pipeline.language();
        let report = match pipeline.lock() {
            // Another command works on the folder now.
            Err(PipelineError::InUse) => return Ran::Busy,
            Err(error) => unusable(command, &error, language),
            Ok(_lock) => work(&pipeline, stop, command, Depth::Run),
        };
        let is_failed = report.exit == Exit::Failed.code() && !stop.is_asked();
        failures = if is_failed {
            failures.saturating_add(1)
        } else {
            0
        };
        tell(args, report.exit, language, notify);
        // One failure can be a server that starts again. The person hears about it when it does not go away, and
        // only one time.
        if failures == TOLD_AFTER {
            say(args, Line::KeepsFailing, language, notify);
        }
        let text = shown(args, &report, language);
        // A closed pipe is not a problem of the run.
        let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
        if is_failed { Ran::Failed } else { Ran::Done }
    };
    watch::watch(&folder, pace, stop, &mut run);
    Exit::Done.code()
}

/// Does what the words of a command ask, writes the result to `out`, and gives the exit code.
pub fn start(words: impl IntoIterator<Item = OsString>, stop: &Stop, out: &mut dyn Write) -> u8 {
    start_with(words, stop, out, &notice::send)
}

/// Does the same as [`start`], and shows a notification with `notify`, which gets a title and a text.
pub fn start_with(
    words: impl IntoIterator<Item = OsString>,
    stop: &Stop,
    out: &mut dyn Write,
    notify: &dyn Fn(&str, &str),
) -> u8 {
    let args = match args::read(words) {
        Ok(args) => args,
        Err(wrong) => {
            let _ = writeln!(out, "{}", text::wrong(&wrong, system_language()));
            return Exit::Failed.code();
        }
    };
    let (code, text) = match args.command {
        Command::Help => (Exit::Done.code(), text::help(system_language()).to_owned()),
        Command::Version => {
            let version = format!("datasmith {}\n", env!("CARGO_PKG_VERSION"));
            (Exit::Done.code(), version)
        }
        Command::Watch => {
            let pace = Pace::of_seconds(args.wait.unwrap_or(args::USUAL_WAIT));
            return watched(&args, pace, stop, out, notify);
        }
        Command::Serve => return serve::serve(&folder(&args), None, stop, out, &|_| {}),
        Command::Token(ref word) => {
            return serve::token(&folder(&args), word.as_deref(), args.json, out);
        }
        Command::Check | Command::Run | Command::Answer(_) => {
            let (report, language) = on_folder(&args, stop);
            tell(&args, report.exit, language, notify);
            (report.exit, shown(&args, &report, language))
        }
    };
    // A closed pipe is not a problem of the run.
    let _ = out.write_all(text.as_bytes());
    code
}
