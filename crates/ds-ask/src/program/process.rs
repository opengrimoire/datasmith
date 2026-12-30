//! The process of a program: how it starts, what it gets, and how it ends with everything that it started.

use super::found::variables;
use crate::{Limits, Refusal};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a process that said everything has to end alone, before the app stops it.
const GRACE: Duration = Duration::from_secs(2);
/// How long an agent has to end after its input closed.
const SHORT_GRACE: Duration = Duration::from_millis(300);
/// The time between two looks at a process that ends.
const PAUSE: Duration = Duration::from_millis(20);
/// What a program can print around its answer, such as the count of its use, in bytes.
const AROUND: usize = 64 << 10;
/// The most that the answer to a question about the account can be, in bytes.
const PROBE_MOST: usize = 64 << 10;
/// The longest line of an agent beside its answer, in bytes.
const LINE_AROUND: usize = 256 << 10;
/// The option of Windows that starts a process without a window of its own.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// One use of a program.
pub(super) struct Run<'a> {
    /// The complete path of the program.
    pub program: &'a Path,
    /// The empty private folder where it works.
    pub folder: &'a Path,
    /// How long it can take and how much it can answer.
    pub limits: Limits,
}

/// How a process that answers one time ended.
pub(super) enum Ended {
    /// What it printed, and whether it ended well. Nothing when the app had to stop it.
    Printed(Vec<u8>, Option<bool>),
    /// It printed more than an answer can be.
    TooLarge,
}

/// A command that shows nothing and reads nothing.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(NO_WINDOW);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
}

/// Stops every process of the group that a program started. The system has a tool for it.
#[cfg(unix)]
fn stop_group(id: u32) {
    const TOOLS: [&str; 2] = ["/bin/kill", "/usr/bin/kill"];
    if let Some(tool) = TOOLS.iter().find(|tool| Path::new(tool).is_file()) {
        let group = format!("-{id}");
        let mut command = Command::new(tool);
        command.args(["-KILL", "--", &group]).env_clear();
        // When the tool fails, the program itself is still stopped after this.
        let _ = quiet(&mut command).status();
    }
}

/// Stops a program and every process that it started. The system has a tool for it.
#[cfg(windows)]
fn stop_group(id: u32) {
    let Some(root) = std::env::var_os("SystemRoot") else {
        return;
    };
    let tool = Path::new(&root).join("System32").join("taskkill.exe");
    let mut command = Command::new(tool);
    command.args(["/PID", &id.to_string(), "/T", "/F"]);
    // When the tool fails, the program itself is still stopped after this.
    let _ = quiet(&mut command).status();
}

/// Waits a short time for a process to end alone, and stops it with its group when it does not. Says whether it
/// ended well, or nothing when it was stopped.
///
/// The group is only stopped while the process was not collected, so its number cannot belong to another process.
fn end(child: &mut Child, grace: Duration) -> Option<bool> {
    let until = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if Instant::now() < until => thread::sleep(PAUSE),
            _ => break,
        }
    }
    stop_group(child.id());
    // Both fail only when the process already ended, which is the goal.
    let _ = child.kill();
    let _ = child.wait();
    None
}

impl Run<'_> {
    /// Starts the program in its folder, in a group of its own, with the variables of the list only. What it
    /// writes for errors is thrown away, because it can repeat what was sent.
    fn start(&self, arguments: &[String]) -> Result<Child, Refusal> {
        let mut command = Command::new(self.program);
        command
            .args(arguments)
            .current_dir(self.folder)
            .env_clear()
            .envs(variables(self.program, std::env::vars_os()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(NO_WINDOW);
        }
        command.spawn().map_err(|_| Refusal::NoProgram)
    }

    /// Gives a text to the program and reads everything that it prints until it ends.
    pub(super) fn once(&self, arguments: &[String], text: Option<&str>) -> Result<Ended, Refusal> {
        crate::count();
        let most = self.limits.answer.saturating_add(AROUND);
        self.collect(arguments, text, self.limits.total, most)
    }

    /// Asks the program something about itself. Nothing of the person is sent.
    pub(super) fn probe(&self, arguments: &[String]) -> Result<Ended, Refusal> {
        self.collect(arguments, None, self.limits.connect, PROBE_MOST)
    }

    /// Starts the program, gives it a text, and reads what it prints, within a time and a size.
    fn collect(
        &self,
        arguments: &[String],
        text: Option<&str>,
        wait: Duration,
        most: usize,
    ) -> Result<Ended, Refusal> {
        let mut child = self.start(arguments)?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            end(&mut child, Duration::ZERO);
            return Err(Refusal::Failed);
        };
        let text = text.unwrap_or_default().to_owned();
        // A program that does not read would hold a long text, so another thread writes. It ends when the program
        // read everything or ended, and then the input closes.
        thread::spawn(move || {
            let _ = input.write_all(text.as_bytes());
        });
        let (sender, receiver) = mpsc::channel();
        let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
        thread::spawn(move || {
            let mut printed = Vec::new();
            let read = output.take(limit).read_to_end(&mut printed);
            // Nobody listens after the time ended, and then the result is not needed.
            let _ = sender.send(read.map(|_| printed));
        });
        match receiver.recv_timeout(wait) {
            Ok(Ok(printed)) if printed.len() > most => {
                end(&mut child, Duration::ZERO);
                Ok(Ended::TooLarge)
            }
            Ok(Ok(printed)) => Ok(Ended::Printed(printed, end(&mut child, GRACE))),
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                end(&mut child, Duration::ZERO);
                Err(Refusal::Failed)
            }
            Err(RecvTimeoutError::Timeout) => {
                end(&mut child, Duration::ZERO);
                Err(Refusal::Slow)
            }
        }
    }

    /// Starts the program as an agent that reads and writes one message in each line.
    pub(super) fn talk(&self, arguments: &[String]) -> Result<Talk, Refusal> {
        crate::count();
        let mut child = self.start(arguments)?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            end(&mut child, Duration::ZERO);
            return Err(Refusal::Failed);
        };
        let most = self.limits.answer.saturating_add(LINE_AROUND);
        let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(output);
            loop {
                let mut line = Vec::new();
                let read = reader.by_ref().take(limit).read_until(b'\n', &mut line);
                let message = match read {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.len() > most => Line::TooLong,
                    Ok(_) => Line::Text(line),
                };
                let is_last = matches!(message, Line::TooLong);
                if sender.send(message).is_err() || is_last {
                    break;
                }
            }
        });
        Ok(Talk {
            child,
            input: Some(input),
            lines: receiver,
            until: Instant::now() + self.limits.total,
        })
    }
}

/// A line of an agent.
enum Line {
    /// The bytes of the line.
    Text(Vec<u8>),
    /// The line is longer than a message can be.
    TooLong,
}

/// A running agent. When it is dropped, its input closes and the agent is stopped with what it started.
pub(super) struct Talk {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<Line>,
    until: Instant,
}

impl Talk {
    /// Writes one message to the agent.
    pub(super) fn say(&mut self, message: &Value) -> Result<(), Refusal> {
        let mut line = serde_json::to_vec(message).map_err(|_| Refusal::Failed)?;
        line.push(b'\n');
        let input = self.input.as_mut().ok_or(Refusal::Failed)?;
        input
            .write_all(&line)
            .and_then(|()| input.flush())
            .map_err(|_| Refusal::Failed)
    }

    /// The next message of the agent. A line that is not a message is left out, because some agents print notes.
    pub(super) fn hear(&mut self) -> Result<Value, Refusal> {
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(Line::Text(line)) => {
                    if let Ok(message @ Value::Object(_)) = serde_json::from_slice(&line) {
                        return Ok(message);
                    }
                }
                Ok(Line::TooLong) => return Err(Refusal::Answer),
                Err(RecvTimeoutError::Timeout) => return Err(Refusal::Slow),
                Err(RecvTimeoutError::Disconnected) => return Err(Refusal::Failed),
            }
        }
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        self.input = None;
        end(&mut self.child, SHORT_GRACE);
    }
}
