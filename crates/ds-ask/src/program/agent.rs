//! One question to an agent that speaks the Agent Client Protocol, version 1.
//!
//! The app says that it gives the agent no files and no terminal. An agent can still have tools of its own. The app
//! refuses each permission that the agent asks for, and it stops the agent at the first sign that it uses a tool.
//! It cannot prevent what an agent does before it says so.

use super::process::{Run, Talk};
use crate::Refusal;
use serde_json::{Value, json};

/// The version of the protocol that the app speaks.
const VERSION: u64 = 1;
/// The code of an agent that needs the person to sign in.
const SIGN_IN: i64 = -32000;
/// The code for a method that the app does not have.
const NO_METHOD: i64 = -32601;
/// The method with which an agent asks if it can use a tool.
const PERMISSION: &str = "session/request_permission";

/// A request to the agent, as a message.
fn request(id: u64, method: &str, params: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// What an agent wrote in one note about its work.
enum Note {
    /// A part of the answer.
    Text(String),
    /// It uses a tool.
    Tool,
    /// Something that the app does not need, such as its thoughts.
    Other,
}

/// Reads a note about the work of a session.
fn note(params: &Value) -> Note {
    let update = &params["update"];
    match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => match update["content"]["text"].as_str() {
            Some(text) if update["content"]["type"] == "text" => Note::Text(text.to_owned()),
            _ => Note::Other,
        },
        Some("tool_call" | "tool_call_update") => Note::Tool,
        _ => Note::Other,
    }
}

/// Sends a request and waits for its result. It answers what the agent asks in between, and gives each note
/// about the work to `on_note`.
fn call(
    talk: &mut Talk,
    id: u64,
    method: &str,
    params: &Value,
    on_note: &mut dyn FnMut(Note) -> Result<(), Refusal>,
) -> Result<Value, Refusal> {
    talk.say(&request(id, method, params))?;
    loop {
        let message = talk.hear()?;
        let asked = message["method"].as_str();
        match (asked, message.get("id")) {
            (Some(PERMISSION), Some(theirs)) => {
                let refused = json!({ "outcome": { "outcome": "cancelled" } });
                talk.say(&json!({ "jsonrpc": "2.0", "id": theirs, "result": refused }))?;
                return Err(Refusal::Tools);
            }
            (Some(_), Some(theirs)) => {
                let error = json!({ "code": NO_METHOD, "message": "Method not found" });
                talk.say(&json!({ "jsonrpc": "2.0", "id": theirs, "error": error }))?;
            }
            (Some("session/update"), None) => on_note(note(&message["params"]))?,
            (Some(_), None) => {}
            (None, Some(ours)) if ours.as_u64() == Some(id) => {
                return match message.get("error") {
                    Some(error) if error["code"].as_i64() == Some(SIGN_IN) => {
                        Err(Refusal::SignedOut)
                    }
                    Some(_) => Err(Refusal::Failed),
                    None => Ok(message["result"].clone()),
                };
            }
            (None, _) => {}
        }
    }
}

/// Asks the agent one question in a new session and joins the parts of its answer.
pub(super) fn ask(run: &Run, arguments: &[String], text: &str) -> Result<String, Refusal> {
    let mut talk = run.talk(arguments)?;
    let mut quiet = |_: Note| Ok(());
    let start = json!({
        "protocolVersion": VERSION,
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false,
        },
        "clientInfo": {
            "name": "datasmith",
            "title": "Datasmith",
            "version": env!("CARGO_PKG_VERSION"),
        },
    });
    let started = call(&mut talk, 1, "initialize", &start, &mut quiet)?;
    if started["protocolVersion"].as_u64() != Some(VERSION) {
        return Err(Refusal::Failed);
    }
    let place = json!({ "cwd": run.folder, "mcpServers": [] });
    let session = call(&mut talk, 2, "session/new", &place, &mut quiet)?;
    let session = session["sessionId"].as_str().ok_or(Refusal::Failed)?;

    let mut answer = String::new();
    let most = run.limits.answer;
    let mut join = |note: Note| match note {
        Note::Text(part) if answer.len().saturating_add(part.len()) > most => Err(Refusal::Answer),
        Note::Text(part) => {
            answer.push_str(&part);
            Ok(())
        }
        Note::Tool => Err(Refusal::Tools),
        Note::Other => Ok(()),
    };
    let prompt = json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] });
    let ended = call(&mut talk, 3, "session/prompt", &prompt, &mut join);
    if ended.is_err() {
        let cancel = json!({ "sessionId": session });
        // The agent is stopped after this in every case, so a failed message changes nothing.
        let _ =
            talk.say(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": cancel }));
    }
    match ended?["stopReason"].as_str() {
        Some("end_turn") if answer.trim().is_empty() => Err(Refusal::Answer),
        Some("end_turn") => Ok(answer),
        Some("max_tokens" | "max_turn_requests") => Err(Refusal::CutShort),
        Some("refusal") => Err(Refusal::Declined),
        _ => Err(Refusal::Failed),
    }
}
