//! What a person wrote after `datasmith`. The command is small, so it reads its own words: a password or a key is
//! never one of them, because other users of the computer can see the words of a running program.

use std::ffi::OsString;
use std::path::PathBuf;

/// What to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Read and compare, and change nothing.
    Check,
    /// Read, compare and write.
    Run,
    /// Wait for new files, and run each time that one is complete.
    Watch,
    /// Answer programs on this computer that ask for the tables or start a run.
    Serve,
    /// Make a token of the local API with the right of this word, or remove all tokens.
    Token(Option<String>),
    /// Show the open question, or answer it with this word.
    Answer(Option<String>),
    /// Say how to use the command.
    Help,
    /// Say the version.
    Version,
}

/// The words of one call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// What to do.
    pub command: Command,
    /// The pipeline folder, when it is not the folder where the person is or the one of the program.
    pub folder: Option<PathBuf>,
    /// True when a program reads the result.
    pub json: bool,
    /// True when a run that needs a person shows a notification of the system.
    pub notify: bool,
    /// For how many seconds a watch waits until a file that stays the same counts as complete.
    pub wait: Option<u32>,
    /// The mark of the question that an answer is for.
    pub question: Option<String>,
}

/// Why the words cannot be used. A word of the person is not repeated with signs that change the terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// No command.
    Nothing,
    /// A word that is no command and no option.
    Unknown(String),
    /// An option that needs a value after it.
    NoValue(&'static str),
    /// An option with a value that it cannot take.
    BadValue(&'static str),
    /// More words than the command takes.
    TooMany,
}

const FOLDER: &str = "--folder";
const JSON: &str = "--json";
const NOTIFY: &str = "--notify";
const WAIT: &str = "--wait";
const QUESTION: &str = "--question";

/// For how many seconds a file must stay the same before a watch reads it, when the person says nothing.
pub const USUAL_WAIT: u32 = 5;
/// The longest wait that a person can ask for, in seconds.
pub const LONGEST_WAIT: u32 = 3_600;

/// The wait of a watch, from its word.
fn seconds(word: Option<&str>) -> Result<u32, Wrong> {
    let word = word.filter(|word| !word.is_empty());
    let seconds = word.ok_or(Wrong::NoValue(WAIT))?.parse::<u32>().ok();
    let seconds = seconds.filter(|seconds| (1..=LONGEST_WAIT).contains(seconds));
    seconds.ok_or(Wrong::BadValue(WAIT))
}

/// Reads the words after the name of the program.
///
/// # Errors
///
/// When the words are not a call of the command.
pub fn read(words: impl IntoIterator<Item = OsString>) -> Result<Args, Wrong> {
    let mut words = words.into_iter();
    let mut folder = None;
    let mut json = false;
    let mut notify = false;
    let mut wait = None;
    let mut question = None;
    let mut plain: Vec<String> = Vec::new();
    while let Some(word) = words.next() {
        let Some(text) = word.to_str() else {
            return Err(Wrong::Unknown(shown(&word.to_string_lossy())));
        };
        match text {
            JSON => json = true,
            NOTIFY => notify = true,
            FOLDER => folder = Some(PathBuf::from(words.next().ok_or(Wrong::NoValue(FOLDER))?)),
            WAIT => {
                let word = words.next().map(|word| word.to_string_lossy().into_owned());
                wait = Some(seconds(word.as_deref())?);
            }
            QUESTION => {
                let word = words.next().ok_or(Wrong::NoValue(QUESTION))?;
                question = Some(word.to_string_lossy().into_owned());
            }
            "-h" | "--help" => plain.insert(0, "help".to_owned()),
            "-V" | "--version" => plain.insert(0, "version".to_owned()),
            text => match (text.strip_prefix("--folder="), text.strip_prefix("--wait=")) {
                (Some(path), _) if !path.is_empty() => folder = Some(PathBuf::from(path)),
                (Some(_), _) => return Err(Wrong::NoValue(FOLDER)),
                (_, Some(word)) => wait = Some(seconds(Some(word))?),
                _ if text.starts_with('-') => return Err(Wrong::Unknown(shown(text))),
                _ => plain.push(text.to_owned()),
            },
        }
    }
    let mut plain = plain.into_iter();
    let command = match plain.next().as_deref() {
        None => return Err(Wrong::Nothing),
        Some("help") => Command::Help,
        Some("version") => Command::Version,
        Some("check") => Command::Check,
        Some("run") => Command::Run,
        Some("watch") => Command::Watch,
        Some("answer") => Command::Answer(plain.next()),
        Some("serve") => Command::Serve,
        Some("token") => Command::Token(plain.next()),
        Some(other) => return Err(Wrong::Unknown(shown(other))),
    };
    // Help and the version do not look at the other words.
    let is_strict = !matches!(command, Command::Help | Command::Version);
    if is_strict && plain.next().is_some() {
        return Err(Wrong::TooMany);
    }
    Ok(Args {
        command,
        folder,
        json,
        notify,
        wait,
        question,
    })
}

/// A word of the person for a message: short, and without signs that change the terminal.
fn shown(word: &str) -> String {
    const MOST: usize = 40;
    let clean = word.chars().filter(|sign| !sign.is_control());
    clean.take(MOST).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Result<Args, Wrong> {
        read(words.iter().map(OsString::from))
    }

    #[test]
    fn a_command_can_have_its_options_before_or_after_it() {
        let expected = Args {
            command: Command::Run,
            folder: Some(PathBuf::from("/data/pipeline")),
            json: true,
            notify: false,
            wait: None,
            question: None,
        };
        let ways: [&[&str]; 3] = [
            &["run", "--json", "--folder", "/data/pipeline"],
            &["--folder=/data/pipeline", "run", "--json"],
            &["--json", "--folder", "/data/pipeline", "run"],
        ];
        for way in ways {
            assert_eq!(args(way).as_ref(), Ok(&expected), "{way:?}");
        }
        let check = args(&["check"]).unwrap();
        assert_eq!(
            (check.command, check.folder, check.json),
            (Command::Check, None, false)
        );
    }

    #[test]
    fn a_run_tells_the_person_only_when_the_words_ask_for_it() {
        assert!(!args(&["run"]).unwrap().notify);
        assert!(args(&["run", "--notify"]).unwrap().notify);
        assert!(args(&["--notify", "run", "--json"]).unwrap().notify);
    }

    #[test]
    fn a_watch_takes_its_wait_in_seconds() {
        let watch = args(&["watch"]).unwrap();
        assert_eq!((watch.command, watch.wait), (Command::Watch, None));
        assert_eq!(args(&["watch", "--wait", "30"]).unwrap().wait, Some(30));
        assert_eq!(args(&["--wait=1", "watch"]).unwrap().wait, Some(1));
        assert_eq!(args(&["watch", "--wait"]), Err(Wrong::NoValue("--wait")));
        assert_eq!(args(&["watch", "--wait="]), Err(Wrong::NoValue("--wait")));
        for word in ["0", "3601", "-5", "2.5", "soon", "99999999999"] {
            let wrong = Err(Wrong::BadValue("--wait"));
            assert_eq!(args(&["watch", "--wait", word]), wrong, "{word}");
        }
    }

    #[test]
    fn the_api_has_a_command_to_serve_and_one_for_its_tokens() {
        assert_eq!(args(&["serve"]).unwrap().command, Command::Serve);
        assert_eq!(args(&["serve", "now"]), Err(Wrong::TooMany));
        assert_eq!(args(&["token"]).unwrap().command, Command::Token(None));
        let read = Command::Token(Some("read".to_owned()));
        assert_eq!(args(&["token", "read", "--json"]).unwrap().command, read);
        assert_eq!(args(&["token", "read", "more"]), Err(Wrong::TooMany));
    }

    #[test]
    fn an_answer_can_have_one_word() {
        assert_eq!(args(&["answer"]).unwrap().command, Command::Answer(None));
        let accept = Command::Answer(Some("accept".to_owned()));
        assert_eq!(args(&["answer", "accept"]).unwrap().command, accept);
        assert_eq!(args(&["answer", "accept", "more"]), Err(Wrong::TooMany));
        assert_eq!(args(&["run", "now"]), Err(Wrong::TooMany));
    }

    #[test]
    fn help_and_version_count_before_everything_else() {
        for way in [
            &["help"][..],
            &["--help"],
            &["run", "-h"],
            &["-h", "nothing", "x"],
        ] {
            assert_eq!(args(way).unwrap().command, Command::Help, "{way:?}");
        }
        for way in [&["version"][..], &["--version"], &["-V"]] {
            assert_eq!(args(way).unwrap().command, Command::Version, "{way:?}");
        }
    }

    #[test]
    fn words_that_are_no_call_say_why() {
        assert_eq!(args(&[]), Err(Wrong::Nothing));
        assert_eq!(args(&["--json"]), Err(Wrong::Nothing));
        assert_eq!(args(&["start"]), Err(Wrong::Unknown("start".to_owned())));
        assert_eq!(
            args(&["run", "--fast"]),
            Err(Wrong::Unknown("--fast".to_owned()))
        );
        assert_eq!(args(&["run", "--folder"]), Err(Wrong::NoValue("--folder")));
        assert_eq!(args(&["run", "--folder="]), Err(Wrong::NoValue("--folder")));
        // A password is never a word of the command.
        assert_eq!(
            args(&["run", "--password", "x"]),
            Err(Wrong::Unknown("--password".to_owned()))
        );
    }

    #[test]
    fn a_strange_word_does_not_change_the_terminal() {
        let word = format!("\u{1b}[31m{}", "x".repeat(100));
        let Err(Wrong::Unknown(shown)) = args(&[&word]) else {
            panic!()
        };
        assert_eq!(shown, format!("[31m{}", "x".repeat(36)));
    }
}
