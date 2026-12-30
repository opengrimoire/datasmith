use super::found::variables;
use super::*;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// A planted text that must reach a program only on its input.
const TEXT: &str = "Columns: zebra-column-7781";

/// A folder with a program of the shell that has the given lines.
fn script(lines: &str) -> (TempDir, String) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("agent");
    fs::write(&path, format!("#!/bin/sh\n{lines}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let command = path.to_str().unwrap().to_owned();
    (folder, command)
}

fn program(agent: Agent, command: &str) -> Program<'_> {
    Program {
        agent,
        command,
        arguments: &[],
        model: "",
    }
}

fn quick() -> Limits {
    Limits {
        connect: Duration::from_secs(5),
        total: Duration::from_secs(20),
        answer: 4_096,
    }
}

/// What a fake program kept beside itself.
fn kept(folder: &TempDir, name: &str) -> String {
    fs::read_to_string(folder.path().join(name)).unwrap_or_default()
}

/// The first lines of a fake agent: it answers the start and the new session, and keeps the question.
const AGENT_START: &str = r#"read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read -r line
printf '%s\n' "$line" > "$0.session"
printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"one"}}'
read -r line
printf '%s\n' "$line" > "$0.prompt""#;

#[test]
fn claude_gets_the_text_on_its_input_and_no_tools() {
    let (folder, command) = script(
        r#"printf '%s\n' "$@" > "$0.arguments"
cat > "$0.input"
pwd > "$0.folder"
printf '%s' '{"type":"result","subtype":"success","is_error":false,"result":"[1]"}'"#,
    );
    let before = crate::attempts();
    let asked = Program {
        model: "some-model",
        ..program(Agent::Claude, &command)
    };
    let answer = ask_program_within(&asked, TEXT, quick());
    assert_eq!(answer.as_deref(), Ok("[1]"));
    assert!(crate::attempts() > before);
    assert_eq!(kept(&folder, "agent.input"), TEXT);
    let arguments = kept(&folder, "agent.arguments");
    assert!(arguments.contains("--tools\n\n--strict-mcp-config\n"));
    assert!(arguments.contains("--permission-prompts\nnone\n"));
    assert!(arguments.ends_with("--model\nsome-model\n"));
    assert!(!arguments.contains("zebra"));
    // The program worked in a folder of its own, which is gone.
    let place = kept(&folder, "agent.folder");
    assert!(place.contains("datasmith-ask-"));
    assert!(!std::path::Path::new(place.trim()).exists());
}

#[test]
fn claude_that_fails_says_when_no_account_is_signed_in() {
    let (_folder, command) = script(
        r#"if [ "$1" = auth ]; then printf '%s' '{"loggedIn":false}'; exit 1; fi
cat > /dev/null
printf '%s' '{"type":"result","subtype":"success","is_error":true,"result":"zebra-column-7781"}'
exit 1"#,
    );
    let answer = ask_program_within(&program(Agent::Claude, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::SignedOut));
}

#[test]
fn claude_that_fails_with_an_account_only_failed() {
    let (_folder, command) = script(
        r#"if [ "$1" = auth ]; then printf '%s' '{"loggedIn":true}'; exit 0; fi
cat > /dev/null
exit 3"#,
    );
    let answer = ask_program_within(&program(Agent::Claude, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::Failed));
}

#[test]
fn codex_answers_in_the_file_of_its_last_message() {
    let (folder, command) = script(
        r#"printf '%s\n' "$@" > "$0.arguments"
cat > "$0.input"
while [ "$#" -gt 1 ]; do
  if [ "$1" = --output-last-message ]; then printf '%s' '[2]' > "$2"; fi
  shift
done
printf 'work that is not the answer\n'"#,
    );
    let answer = ask_program_within(&program(Agent::Codex, &command), TEXT, quick());
    assert_eq!(answer.as_deref(), Ok("[2]"));
    assert_eq!(kept(&folder, "agent.input"), TEXT);
    let arguments = kept(&folder, "agent.arguments");
    assert!(arguments.starts_with("exec\n--ephemeral\n"));
    assert!(arguments.contains("--sandbox\nread-only\n"));
    assert!(arguments.ends_with("\n-\n"));
}

#[test]
fn codex_without_an_answer_says_when_no_account_is_signed_in() {
    let (_folder, command) = script(
        r#"if [ "$1" = login ]; then exit 1; fi
cat > /dev/null
exit 1"#,
    );
    let answer = ask_program_within(&program(Agent::Codex, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::SignedOut));
}

#[test]
fn an_agent_answers_in_parts_and_gets_no_files_and_no_terminal() {
    let (folder, command) = script(
        r#"printf '%s\n' "$@" > "$0.arguments"
read -r line
printf '%s\n' "$line" > "$0.start"
printf 'a note that is not a message\n'
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"one"}}'
read -r line
printf '%s\n' "$line" > "$0.prompt"
printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"hidden"}}}}'
printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"[3"}}}}'
printf '%s\n' '{"jsonrpc":"2.0","id":9,"method":"fs/read_text_file","params":{}}'
read -r line
printf '%s\n' "$line" > "$0.refused"
printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"]"}}}}'
printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}'
sleep 30"#,
    );
    let arguments = ["acp".to_owned(), "--quiet".to_owned()];
    let asked = Program {
        arguments: &arguments,
        ..program(Agent::Other, &command)
    };
    let started = Instant::now();
    let answer = ask_program_within(&asked, TEXT, quick());
    assert_eq!(answer.as_deref(), Ok("[3]"));
    // The agent never ends alone, so the app stopped it.
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(kept(&folder, "agent.arguments"), "acp\n--quiet\n");
    let start = kept(&folder, "agent.start");
    assert!(start.contains(r#""readTextFile":false"#));
    assert!(start.contains(r#""terminal":false"#));
    assert!(kept(&folder, "agent.prompt").contains("zebra-column-7781"));
    assert!(kept(&folder, "agent.refused").contains("-32601"));
}

#[test]
fn an_agent_that_uses_a_tool_is_stopped_without_an_answer() {
    let (_folder, command) = script(&format!(
        r#"{AGENT_START}
printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"[4]"}}}}}}}}'
printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"tool_call","toolCallId":"t","title":"run"}}}}}}'
printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{"stopReason":"end_turn"}}}}'
sleep 30"#
    ));
    let answer = ask_program_within(&program(Agent::Other, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::Tools));
}

#[test]
fn an_agent_that_asks_for_a_permission_gets_none() {
    let (folder, command) = script(&format!(
        r#"{AGENT_START}
printf '%s\n' '{{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{{}}}}'
read -r line
printf '%s\n' "$line" > "$0.permission"
sleep 30"#
    ));
    let answer = ask_program_within(&program(Agent::Other, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::Tools));
    assert!(kept(&folder, "agent.permission").contains(r#""outcome":"cancelled""#));
}

#[test]
fn an_agent_that_needs_a_sign_in_says_so() {
    let (_folder, command) = script(
        r#"read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'
read -r line
printf '%s\n' '{"jsonrpc":"2.0","id":2,"error":{"code":-32000,"message":"zebra-column-7781"}}'
sleep 30"#,
    );
    let answer = ask_program_within(&program(Agent::Other, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::SignedOut));
}

#[test]
fn antigravity_starts_with_an_agent_that_has_no_tools() {
    let (folder, command) = script(&format!(
        r#"printf '%s\n' "$@" > "$0.arguments"
cat .agents/agents/datasmith-helper.md > "$0.agent"
{AGENT_START}
printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"[5]"}}}}}}}}'
printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{"stopReason":"end_turn"}}}}'"#
    ));
    let answer = ask_program_within(&program(Agent::Antigravity, &command), TEXT, quick());
    assert_eq!(answer.as_deref(), Ok("[5]"));
    assert_eq!(
        kept(&folder, "agent.arguments"),
        "acp\n--agent\ndatasmith-helper\n"
    );
    assert!(kept(&folder, "agent.agent").contains("\ntools: []\n"));
}

#[test]
fn a_program_that_does_not_answer_is_stopped_with_what_it_started() {
    let (folder, command) = script(
        r#"(sleep 30; printf late > "$0.late") &
printf '%s' "$!" > "$0.child"
sleep 30"#,
    );
    let limits = Limits {
        total: Duration::from_millis(400),
        ..quick()
    };
    let started = Instant::now();
    let answer = ask_program_within(&program(Agent::Claude, &command), TEXT, limits);
    assert_eq!(answer, Err(Refusal::Slow));
    assert!(started.elapsed() < Duration::from_secs(10));
    let child = kept(&folder, "agent.child");
    assert!(!child.is_empty());
    // The system needs a moment to take a stopped process away.
    let process = format!("/proc/{child}");
    let gone = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        !std::path::Path::new(&process).exists()
    });
    assert!(gone);
    assert_eq!(kept(&folder, "agent.late"), "");
}

#[test]
fn an_answer_that_is_too_large_is_refused() {
    let (_folder, command) = script(&format!(
        r#"{AGENT_START}
i=0
while [ "$i" -lt 200 ]; do
  printf '%s\n' '{{"jsonrpc":"2.0","method":"session/update","params":{{"update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"0123456789012345678901234567890123456789"}}}}}}}}'
  i=$((i + 1))
done
printf '%s\n' '{{"jsonrpc":"2.0","id":3,"result":{{"stopReason":"end_turn"}}}}'"#
    ));
    let answer = ask_program_within(&program(Agent::Other, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::Answer));
}

#[test]
fn a_program_that_everybody_can_change_is_not_started() {
    let (folder, command) = script("printf started > \"$0.started\"");
    let path = folder.path().join("agent");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o777)).unwrap();
    let answer = ask_program_within(&program(Agent::Claude, &command), TEXT, quick());
    assert_eq!(answer, Err(Refusal::NoProgram));
    assert_eq!(kept(&folder, "agent.started"), "");
}

#[test]
fn a_command_must_be_a_name_or_a_complete_path() {
    let check = |agent, command: &str, model: &str| {
        check_program(&Program {
            model,
            ..program(agent, command)
        })
    };
    assert_eq!(check(Agent::Claude, "", ""), Ok(()));
    assert_eq!(check(Agent::Other, "opencode", ""), Ok(()));
    assert_eq!(check(Agent::Other, "/opt/agent/bin/agent", ""), Ok(()));
    assert_eq!(check(Agent::Other, "", ""), Err(Refusal::Command));
    assert_eq!(check(Agent::Other, "bin/agent", ""), Err(Refusal::Command));
    assert_eq!(check(Agent::Other, "../agent", ""), Err(Refusal::Command));
    assert_eq!(check(Agent::Claude, "", "--tools"), Err(Refusal::Model));
    let many = vec![String::new(); 25];
    let asked = Program {
        arguments: &many,
        ..program(Agent::Other, "agent")
    };
    assert_eq!(check_program(&asked), Err(Refusal::Command));
    assert_eq!(
        find(&program(Agent::Other, "no-such-program-of-datasmith")),
        Err(Refusal::NoProgram)
    );
}

#[test]
fn a_program_gets_no_key_of_a_service() {
    let present = [
        ("HOME", "/home/person"),
        ("ANTHROPIC_API_KEY", "planted-key-1"),
        ("OPENAI_API_KEY", "planted-key-2"),
        ("PATH", "/planted/folder"),
        ("LANG", "es_MX.UTF-8"),
    ]
    .map(|(name, value)| (OsString::from(name), OsString::from(value)));
    let given = variables(
        std::path::Path::new("/opt/agent/bin/agent"),
        present.into_iter(),
    );
    let names: Vec<&str> = given.iter().filter_map(|(name, _)| name.to_str()).collect();
    assert_eq!(names, ["HOME", "LANG", "PATH"]);
    let path = given.last().unwrap().1.to_str().unwrap().to_owned();
    assert!(path.starts_with("/opt/agent/bin:"));
    assert!(!format!("{given:?}").contains("planted-key"));
}
