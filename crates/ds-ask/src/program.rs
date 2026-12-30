//! One request to a language model through a program that the person installed and signed in to.
//!
//! The program is a command line agent, such as Claude Code or Codex. It uses the account of the person, so the app
//! needs no key. One process answers one request and then ends. It starts in an empty private folder, with a short
//! list of variables, and with every tool turned off that its options can turn off. What it writes for errors is
//! thrown away, because it can repeat what was sent.

mod agent;
mod found;
mod process;
#[cfg(test)]
#[cfg(unix)]
mod tests;

use crate::{LONGEST_MODEL, Limits, Refusal};
use process::{Ended, Run};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The longest command.
const LONGEST_COMMAND: usize = 400;
/// The most arguments that a person can give to their own agent.
const MOST_ARGUMENTS: usize = 24;
/// The longest argument.
const LONGEST_ARGUMENT: usize = 400;
/// The file in which Codex writes its last message.
const CODEX_ANSWER: &str = "answer.txt";
/// The name of the agent without tools that Antigravity gets.
const ANTIGRAVITY_AGENT: &str = "datasmith-helper";
/// The agent without tools, as Antigravity reads it from the folder where it works.
const ANTIGRAVITY_FILE: &str = "---
name: datasmith-helper
description: Answers one question about the steps of a table.
mainAgent: true
excludeDefaultComponents: true
tools: []
---
You answer one question with a text. You have no files, no terminal and no web access.
";

/// Which program answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    /// Claude Code, of Anthropic.
    Claude,
    /// Codex, of OpenAI.
    Codex,
    /// Antigravity, of Google.
    Antigravity,
    /// Any program that speaks the Agent Client Protocol on its standard input and output.
    Other,
}

impl Agent {
    /// The name of the program, when the agent has a known one.
    #[must_use]
    pub const fn command(self) -> Option<&'static str> {
        match self {
            Self::Claude => Some("claude"),
            Self::Codex => Some("codex"),
            Self::Antigravity => Some("agy"),
            Self::Other => None,
        }
    }
}

/// A program and how to start it.
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    /// Which program it is.
    pub agent: Agent,
    /// Its name or its complete path. Empty means the known name of the agent.
    pub command: &'a str,
    /// The arguments of an agent of the person. The known agents get their own.
    pub arguments: &'a [String],
    /// The name of the model. Empty means the model that the program chooses.
    pub model: &'a str,
}

impl Program<'_> {
    /// The command without spaces around it, or the known name of the agent.
    fn name(&self) -> Result<&str, Refusal> {
        match self.command.trim() {
            "" => self.agent.command().ok_or(Refusal::Command),
            command => Ok(command),
        }
    }
}

/// True when a text can be one argument of a process.
fn is_argument(text: &str, longest: usize) -> bool {
    text.len() <= longest && !text.chars().any(char::is_control)
}

/// Looks if a program can be written in the settings. It does not look for the program.
///
/// # Errors
///
/// When the command is missing, too long or a path that does not start at the root, when there are too many
/// arguments, or when the model looks like an option.
pub fn check_program(program: &Program) -> Result<(), Refusal> {
    let name = program.name()?;
    let path = Path::new(name);
    let is_name = path.components().count() == 1 && !name.contains(['/', '\\']);
    if !is_argument(name, LONGEST_COMMAND) || !(path.is_absolute() || is_name) {
        return Err(Refusal::Command);
    }
    let arguments = program.arguments;
    if arguments.len() > MOST_ARGUMENTS
        || !arguments
            .iter()
            .all(|argument| is_argument(argument, LONGEST_ARGUMENT))
    {
        return Err(Refusal::Command);
    }
    let model = program.model.trim();
    if !is_argument(model, LONGEST_MODEL) || model.starts_with('-') {
        return Err(Refusal::Model);
    }
    Ok(())
}

/// Where the program of an agent is on this computer.
///
/// # Errors
///
/// When the command cannot be used, when no such program exists, or when it is only a script of the system that
/// the app does not start.
pub fn find(program: &Program) -> Result<PathBuf, Refusal> {
    check_program(program)?;
    found::find(program.name()?)
}

/// Sends a text to the program and gives its answer.
///
/// # Errors
///
/// When the program cannot be used or is not found, and nothing is sent then. Or when it is not signed in, fails,
/// starts to use a tool, or does not answer with a complete text in time.
pub fn ask_program(program: &Program, text: &str) -> Result<String, Refusal> {
    ask_program_within(program, text, Limits::default())
}

/// As [`ask_program`], with other limits.
///
/// # Errors
///
/// As [`ask_program`].
pub fn ask_program_within(
    program: &Program,
    text: &str,
    limits: Limits,
) -> Result<String, Refusal> {
    let path = find(program)?;
    let folder = tempfile::Builder::new()
        .prefix("datasmith-ask-")
        .tempdir()
        .map_err(|_| Refusal::Failed)?;
    let run = Run {
        program: &path,
        folder: folder.path(),
        limits,
    };
    let model = program.model.trim();
    match program.agent {
        Agent::Claude => claude(&run, model, text),
        Agent::Codex => codex(&run, model, text),
        Agent::Antigravity => {
            let agents = folder.path().join(".agents").join("agents");
            std::fs::create_dir_all(&agents).map_err(|_| Refusal::Failed)?;
            let file = agents.join(format!("{ANTIGRAVITY_AGENT}.md"));
            std::fs::write(file, ANTIGRAVITY_FILE).map_err(|_| Refusal::Failed)?;
            let arguments = ["acp", "--agent", ANTIGRAVITY_AGENT].map(String::from);
            agent::ask(&run, &arguments, text)
        }
        Agent::Other => agent::ask(&run, program.arguments, text),
    }
}

/// The options that start Claude Code for one answer, without tools, settings or a saved session.
fn claude_arguments(model: &str) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "-p",
        "--output-format",
        "json",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--safe-mode",
        "--disable-slash-commands",
        "--no-session-persistence",
        "--permission-prompts",
        "none",
    ]
    .map(String::from)
    .into();
    if !model.is_empty() {
        arguments.extend(["--model".to_owned(), model.to_owned()]);
    }
    arguments
}

/// The answer in what Claude Code printed.
fn claude_answer(printed: &[u8]) -> Result<String, Refusal> {
    let value: Value = serde_json::from_slice(printed).map_err(|_| Refusal::Failed)?;
    let result = match &value {
        Value::Array(parts) => parts.iter().rev().find(|part| part["type"] == "result"),
        other => Some(other),
    };
    let result = result.ok_or(Refusal::Failed)?;
    match result["stop_reason"].as_str() {
        Some("refusal") => return Err(Refusal::Declined),
        Some("max_tokens") => return Err(Refusal::CutShort),
        _ => {}
    }
    if result["is_error"] == true || result["subtype"] != "success" {
        return Err(Refusal::Failed);
    }
    match result["result"].as_str() {
        Some(answer) if !answer.trim().is_empty() => Ok(answer.to_owned()),
        _ => Err(Refusal::Answer),
    }
}

/// One answer of Claude Code.
fn claude(run: &Run, model: &str, text: &str) -> Result<String, Refusal> {
    let answer = match run.once(&claude_arguments(model), Some(text))? {
        Ended::Printed(printed, _) => claude_answer(&printed),
        Ended::TooLarge => Err(Refusal::Answer),
    };
    match answer {
        Err(Refusal::Failed) if claude_is_signed_out(run) => Err(Refusal::SignedOut),
        other => other,
    }
}

/// True when Claude Code says that no account is signed in.
fn claude_is_signed_out(run: &Run) -> bool {
    let arguments = ["auth", "status", "--json"].map(String::from);
    let Ok(Ended::Printed(printed, _)) = run.probe(&arguments) else {
        return false;
    };
    serde_json::from_slice::<Value>(&printed).is_ok_and(|status| status["loggedIn"] == false)
}

/// The options that start Codex for one answer: nothing saved, no settings of the person, no command, no web
/// search, and a folder that it can only read.
fn codex_arguments(model: &str, folder: &Path) -> Vec<String> {
    let folder_text = folder.to_string_lossy().into_owned();
    let answer = folder.join(CODEX_ANSWER).to_string_lossy().into_owned();
    let mut arguments: Vec<String> = [
        "exec",
        "--ephemeral",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--ignore-rules",
        "--sandbox",
        "read-only",
        "--web-search",
        "disabled",
        "--no-subagents",
        "--disable",
        "shell_tool",
        "--disable",
        "unified_exec",
        "--color",
        "never",
    ]
    .map(String::from)
    .into();
    arguments.extend(["--cd".to_owned(), folder_text]);
    arguments.extend(["--output-last-message".to_owned(), answer]);
    if !model.is_empty() {
        arguments.extend(["--model".to_owned(), model.to_owned()]);
    }
    // The text comes on the standard input.
    arguments.push("-".to_owned());
    arguments
}

/// One answer of Codex. It prints its work, and writes only the last message in a file.
fn codex(run: &Run, model: &str, text: &str) -> Result<String, Refusal> {
    let file = run.folder.join(CODEX_ANSWER);
    run.once(&codex_arguments(model, run.folder), Some(text))?;
    let most = u64::try_from(run.limits.answer).unwrap_or(u64::MAX);
    let answer = match std::fs::metadata(&file) {
        Ok(found) if found.len() > most => return Err(Refusal::Answer),
        Ok(_) => std::fs::read_to_string(&file).ok(),
        Err(_) => None,
    };
    match answer {
        Some(answer) if !answer.trim().is_empty() => Ok(answer),
        Some(_) => Err(Refusal::Answer),
        None if codex_is_signed_out(run) => Err(Refusal::SignedOut),
        None => Err(Refusal::Failed),
    }
}

/// True when Codex says that no account is signed in.
fn codex_is_signed_out(run: &Run) -> bool {
    let arguments = ["login", "status"].map(String::from);
    matches!(run.probe(&arguments), Ok(Ended::Printed(_, Some(false))))
}
