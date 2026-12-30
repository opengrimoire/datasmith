//! The way to a language model that a person chose, and the request that goes there.
//!
//! The way is a decision for this computer, and not for a project: a recipe never says where a text goes. Without
//! a decision the way is off, and then no part of the app can send anything.

use crate::helper::{
    HelperAnswerInput, HelperAnswerView, HelperTextInput, HelperTextView, read, text_of,
};
use crate::{App, Problem};
use ds_ask::{Agent, Form, Program, Refusal, Service, target};
use ds_project::files::{Readers, private_folder, read as read_file, replace};
use ds_project::secrets::Secrets;
use ds_recipe::ids::TableId;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::PathBuf;

/// The file with the way, in the folder of the app.
const FILE: &str = "helper.json";
/// The largest file with a way.
const LARGEST: usize = 4_096;
/// Where the service of each form is, when a person writes no other address.
const ANTHROPIC: &str = "https://api.anthropic.com";
/// See [`ANTHROPIC`].
const OPEN_AI: &str = "https://api.openai.com/v1";
/// Where a well-known server on the same computer listens.
const LOCAL: &str = "http://localhost:11434/v1";

/// The form of the request that a service understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum HelperForm {
    /// The messages form of Anthropic.
    Anthropic,
    /// The chat completions form of OpenAI.
    OpenAi,
}

impl From<HelperForm> for Form {
    fn from(form: HelperForm) -> Self {
        match form {
            HelperForm::Anthropic => Self::Anthropic,
            HelperForm::OpenAi => Self::OpenAi,
        }
    }
}

/// A program of the person that talks to a language model with the account of the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum HelperAgent {
    /// Claude Code, of Anthropic.
    Claude,
    /// Codex, of `OpenAI`.
    Codex,
    /// Antigravity, of Google.
    Antigravity,
    /// Another program that speaks the Agent Client Protocol.
    Other,
}

impl HelperAgent {
    /// The programs that the app knows how to start.
    const KNOWN: [Self; 3] = [Self::Claude, Self::Codex, Self::Antigravity];
}

impl From<HelperAgent> for Agent {
    fn from(agent: HelperAgent) -> Self {
        match agent {
            HelperAgent::Claude => Self::Claude,
            HelperAgent::Codex => Self::Codex,
            HelperAgent::Antigravity => Self::Antigravity,
            HelperAgent::Other => Self::Other,
        }
    }
}

/// How the app reaches a language model.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum HelperWay {
    /// Not at all. Nothing shows the help.
    #[default]
    Off,
    /// The person copies the text to a program of their choice and pastes its answer. The app sends nothing.
    Paste,
    /// A service with a key.
    Service {
        /// The form of the request.
        form: HelperForm,
        /// The address of the service.
        address: String,
        /// The name of the model.
        model: String,
    },
    /// A server on this computer, without a key.
    Local {
        /// The address of the server.
        address: String,
        /// The name of the model.
        model: String,
    },
    /// A program on this computer, with the account that the person has there. The app has no key.
    Program {
        /// The program.
        agent: HelperAgent,
        /// The name or the complete path of the program. Empty for the usual name of a known program.
        command: String,
        /// What starts another program as an agent. The known programs need none.
        arguments: Vec<String>,
        /// The name of the model, or empty for the one that the program chooses.
        model: String,
    },
}

/// The way, as the settings show it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HelperWayView {
    /// The way.
    pub way: HelperWay,
    /// True when this computer keeps a key for the address of the way.
    pub has_key: bool,
    /// The address of the service of Anthropic.
    pub anthropic: &'static str,
    /// The address of the service of OpenAI.
    pub open_ai: &'static str,
    /// The address where a server on this computer usually listens.
    pub local: &'static str,
    /// The known programs that this computer has.
    pub programs: Vec<HelperAgent>,
    /// Why the program of the way cannot start, when the way is a program.
    pub missing: Option<HelperProblem>,
}

/// A key for the service of the way.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct HelperKeyInput {
    /// The key, or nothing to forget the one that this computer keeps.
    pub key: Option<String>,
}

/// A request to the model of the way.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct HelperAskInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// What the person asked.
    pub words: String,
    /// False to send no name of a column.
    pub names: bool,
    /// The text that the person saw. Only this text is sent, and only when it is still the text of the table.
    pub shown: String,
}

/// Why a model gave no answer. It never has a text of the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum HelperProblem {
    /// No way that sends a request is chosen.
    Off,
    /// The address cannot be used.
    Address,
    /// The address is not on this computer.
    NotLocal,
    /// The name of the model is missing or too long.
    Model,
    /// The service wants a key and this computer has none, or the key cannot be sent.
    NoKey,
    /// Nothing answers at the address.
    Unreachable,
    /// The answer did not come in time.
    Slow,
    /// The service refuses the key.
    Key,
    /// The service does not know the model or the address.
    NotFound,
    /// The account reached a limit.
    Limit,
    /// The service has a problem of its own.
    Busy,
    /// The service refused the request for another reason.
    Refused,
    /// The answer cannot be read.
    Answer,
    /// The model declined.
    Declined,
    /// The answer was not complete.
    CutShort,
    /// The command or its arguments cannot be used.
    Command,
    /// This computer has no such program.
    NoProgram,
    /// The program is a script of the system, which the app does not start.
    Script,
    /// The program has no account that is signed in.
    SignedOut,
    /// The program ended without an answer.
    Failed,
    /// The program started to use a tool, and the app stopped it.
    Tools,
}

impl From<Refusal> for Problem {
    fn from(refusal: Refusal) -> Self {
        let why = match refusal {
            Refusal::Address => HelperProblem::Address,
            Refusal::NotLocal => HelperProblem::NotLocal,
            Refusal::Model => HelperProblem::Model,
            Refusal::BadKey => HelperProblem::NoKey,
            Refusal::Unreachable => HelperProblem::Unreachable,
            Refusal::Slow => HelperProblem::Slow,
            Refusal::Key => HelperProblem::Key,
            Refusal::NotFound => HelperProblem::NotFound,
            Refusal::Limit => HelperProblem::Limit,
            Refusal::Busy => HelperProblem::Busy,
            Refusal::Status(_) => HelperProblem::Refused,
            Refusal::Answer => HelperProblem::Answer,
            Refusal::Declined => HelperProblem::Declined,
            Refusal::CutShort => HelperProblem::CutShort,
            Refusal::Command => HelperProblem::Command,
            Refusal::NoProgram => HelperProblem::NoProgram,
            Refusal::Script => HelperProblem::Script,
            Refusal::SignedOut => HelperProblem::SignedOut,
            Refusal::Failed => HelperProblem::Failed,
            Refusal::Tools => HelperProblem::Tools,
        };
        Self::Helper { why }
    }
}

/// How many requests to a language model this program tried to send since it started.
#[must_use]
pub fn requests_to_a_model() -> u64 {
    ds_ask::attempts()
}

/// Where a way sends a text.
enum Receiver<'a> {
    /// A server: the form, the address, the model and whether the server must be on this computer.
    Server(Form, &'a str, &'a str, bool),
    /// A program of this computer.
    Program(Program<'a>),
}

impl HelperWay {
    /// The server of a way that sends there.
    fn sends(&self) -> Option<(Form, &str, &str, bool)> {
        match self.receiver()? {
            Receiver::Server(form, address, model, local) => Some((form, address, model, local)),
            Receiver::Program(_) => None,
        }
    }

    /// Where the way sends a text. Nothing when the app sends nothing.
    fn receiver(&self) -> Option<Receiver<'_>> {
        match self {
            Self::Off | Self::Paste => None,
            Self::Service {
                form,
                address,
                model,
            } => Some(Receiver::Server((*form).into(), address, model, false)),
            Self::Local { address, model } => {
                Some(Receiver::Server(Form::OpenAi, address, model, true))
            }
            Self::Program {
                agent,
                command,
                arguments,
                model,
            } => Some(Receiver::Program(Program {
                agent: (*agent).into(),
                command,
                arguments,
                model,
            })),
        }
    }

    /// The name under which this computer keeps the key of the way. It is the complete address of the request, so
    /// that a key never goes to another address.
    fn key_name(&self) -> Result<Option<String>, Problem> {
        match self.sends() {
            Some((form, address, _, false)) => Ok(Some(target(form, address, false)?.into())),
            _ => Ok(None),
        }
    }

    /// The way without spaces around its texts, when its address and its model can be used.
    fn checked(self) -> Result<Self, Problem> {
        let tidy = |text: String| text.trim().to_owned();
        let way = match self {
            Self::Service {
                form,
                address,
                model,
            } => Self::Service {
                form,
                address: tidy(address),
                model: tidy(model),
            },
            Self::Local { address, model } => Self::Local {
                address: tidy(address),
                model: tidy(model),
            },
            Self::Program {
                agent,
                command,
                arguments,
                model,
            } => Self::Program {
                agent,
                command: tidy(command),
                // Only another agent has arguments of the person.
                arguments: match agent {
                    HelperAgent::Other => arguments,
                    _ => Vec::new(),
                },
                model: tidy(model),
            },
            other => other,
        };
        match way.receiver() {
            Some(Receiver::Server(form, address, model, local)) => {
                target(form, address, local)?;
                let service = Service {
                    form,
                    address,
                    model,
                    key: None,
                    local,
                };
                ds_ask::check(&service)?;
            }
            Some(Receiver::Program(program)) => ds_ask::check_program(&program)?,
            None => {}
        }
        Ok(way)
    }
}

impl App {
    /// The file with the way.
    fn way_file(&self) -> PathBuf {
        self.folders.data.join(FILE)
    }

    /// The way of this computer. A file that cannot be understood is the same as no file: the way is off.
    fn way(&self) -> Result<HelperWay, Problem> {
        match read_file(&self.way_file(), LARGEST) {
            Ok(content) => Ok(serde_json::from_slice(&content).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(HelperWay::Off),
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::InvalidData | ErrorKind::FileTooLarge
                ) =>
            {
                Ok(HelperWay::Off)
            }
            Err(_) => Err(Problem::Folder),
        }
    }

    /// The way with what the settings show beside it.
    fn way_view(&self, way: HelperWay) -> Result<HelperWayView, Problem> {
        let secrets = Secrets::new(&self.folders.data);
        let has_key = match way.key_name() {
            Ok(Some(name)) => secrets.read_key(&name)?.is_some(),
            _ => false,
        };
        let known = |agent: &HelperAgent| {
            let program = Program {
                agent: (*agent).into(),
                command: "",
                arguments: &[],
                model: "",
            };
            ds_ask::find(&program).is_ok()
        };
        let programs = HelperAgent::KNOWN.into_iter().filter(known).collect();
        let missing = match way.receiver() {
            Some(Receiver::Program(program)) => match ds_ask::find(&program) {
                Ok(_) => None,
                Err(Refusal::Script) => Some(HelperProblem::Script),
                Err(Refusal::NoProgram) => Some(HelperProblem::NoProgram),
                Err(_) => Some(HelperProblem::Command),
            },
            _ => None,
        };
        Ok(HelperWayView {
            way,
            has_key,
            anthropic: ANTHROPIC,
            open_ai: OPEN_AI,
            local: LOCAL,
            programs,
            missing,
        })
    }

    pub(crate) fn helper_way(&self, _: crate::projects::Nothing) -> Result<HelperWayView, Problem> {
        self.way_view(self.way()?)
    }

    pub(crate) fn set_helper_way(&self, way: HelperWay) -> Result<HelperWayView, Problem> {
        let way = way.checked()?;
        let content = serde_json::to_vec_pretty(&way).map_err(|_| Problem::Internal)?;
        private_folder(&self.folders.data).map_err(|_| Problem::Folder)?;
        replace(&self.way_file(), &content, Readers::Owner).map_err(|_| Problem::Folder)?;
        self.way_view(way)
    }

    pub(crate) fn set_helper_key(&self, input: HelperKeyInput) -> Result<HelperWayView, Problem> {
        let way = self.way()?;
        let off = Problem::Helper {
            why: HelperProblem::Off,
        };
        let name = way.key_name()?.ok_or(off)?;
        let secrets = Secrets::new(&self.folders.data);
        match input.key.as_deref().map(str::trim) {
            None | Some("") => secrets.forget_key(&name)?,
            Some(key) => {
                let (form, address, model, local) = way.sends().ok_or(off)?;
                ds_ask::check(&Service {
                    form,
                    address,
                    model,
                    key: Some(key),
                    local,
                })?;
                secrets.save_key(&name, key)?;
            }
        }
        self.way_view(way)
    }

    /// Sends the text that the person saw to the model of the way, and reads the answer as proposed steps.
    pub(crate) fn ask_helper(&self, input: HelperAskInput) -> Result<HelperAnswerView, Problem> {
        let way = self.way()?;
        let off = Problem::Helper {
            why: HelperProblem::Off,
        };
        let receiver = way.receiver().ok_or(off)?;
        let key = match way.key_name()? {
            Some(name) => Secrets::new(&self.folders.data).read_key(&name)?,
            None => None,
        };
        let text = self.with(|session| {
            let mut state = session.state();
            state.is_current(input.revision)?;
            let asked = HelperTextInput {
                table: input.table,
                words: input.words.clone(),
                names: input.names,
            };
            let found = text_of(&mut state, &asked)?;
            let HelperTextView { text, .. } = found.ok_or(Problem::Stale)?;
            // The table changed after the person read the text, so they have to read it again.
            if text != input.shown {
                return Err(Problem::Stale);
            }
            Ok(text)
        })?;
        // A model can take minutes, so nothing of the project waits for it here.
        let answer = match receiver {
            Receiver::Server(form, address, model, local) => {
                let service = Service {
                    form,
                    address,
                    model,
                    key: key.as_deref(),
                    local,
                };
                ds_ask::ask(&service, &text)?
            }
            Receiver::Program(program) => ds_ask::ask_program(&program, &text)?,
        };
        self.with(|session| {
            let answer = HelperAnswerInput {
                revision: input.revision,
                table: input.table,
                words: input.words,
                answer,
            };
            read(&session.state(), &answer)
        })
    }
}
