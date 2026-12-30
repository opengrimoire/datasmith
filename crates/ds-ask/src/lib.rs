//! One request to a language model, at an address that the person chose.
//!
//! The request has one text and comes back with one text. It goes to the chosen address only: no proxy is used and a
//! redirect is not followed. An address without encryption is accepted only on this computer. What a service answers
//! to a refused request can repeat what was sent, so an error keeps the kind of the problem and never a text.
//!
//! The same text can also go to a program of the person, such as a command of a service that is signed in on this
//! computer. See [`ask_program`].

mod program;

pub use program::{Agent, Program, ask_program, ask_program_within, check_program, find};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// The version of the Anthropic API that the request is written for.
const ANTHROPIC_VERSION: &str = "2026-10-21";
/// The most that a model can write in an answer, in tokens. The Anthropic form must say it.
const MOST_TOKENS: u32 = 16_000;
/// The longest address.
const LONGEST_ADDRESS: usize = 300;
/// The longest name of a model.
pub(crate) const LONGEST_MODEL: usize = 120;

/// How many requests this program tried to send.
static ATTEMPTS: AtomicU64 = AtomicU64::new(0);

/// How many requests this program tried to send since it started. A check uses it to prove that nothing was sent.
#[must_use]
pub fn attempts() -> u64 {
    ATTEMPTS.load(Ordering::SeqCst)
}

/// Counts one try to send a text.
pub(crate) fn count() {
    ATTEMPTS.fetch_add(1, Ordering::SeqCst);
}

/// The form of the request that a server understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The messages form of Anthropic.
    Anthropic,
    /// The chat completions form of OpenAI, which most local servers also speak.
    OpenAi,
}

/// Where a request goes.
#[derive(Clone, Copy, Debug)]
pub struct Service<'a> {
    /// The form of the request.
    pub form: Form,
    /// The address of the server, without the path of the request.
    pub address: &'a str,
    /// The name of the model.
    pub model: &'a str,
    /// The key, when the server wants one.
    pub key: Option<&'a str>,
    /// Whether the server must be on this computer.
    pub local: bool,
}

/// How long a request can take.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// To reach the server.
    pub connect: Duration,
    /// For the complete answer.
    pub total: Duration,
    /// The largest answer, in bytes.
    pub answer: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(15),
            total: Duration::from_secs(240),
            answer: 1 << 20,
        }
    }
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// The address cannot be used: it is not an address, has no encryption, or has more than a server and a path.
    #[error("the address cannot be used")]
    Address,
    /// The address is not on this computer, and it must be.
    #[error("the address is not on this computer")]
    NotLocal,
    /// The name of the model is empty or too long.
    #[error("the name of the model cannot be used")]
    Model,
    /// The key has a letter that cannot be sent.
    #[error("the key cannot be sent")]
    BadKey,
    /// Nothing answers at the address.
    #[error("nothing answers at the address")]
    Unreachable,
    /// The answer did not come in time.
    #[error("the answer did not come in time")]
    Slow,
    /// The server refuses the key.
    #[error("the server refuses the key")]
    Key,
    /// The server does not know the model or the path.
    #[error("the server does not know the model or the address")]
    NotFound,
    /// The account reached a limit.
    #[error("the account reached a limit")]
    Limit,
    /// The server has a problem of its own.
    #[error("the server has a problem")]
    Busy,
    /// The server refused for another reason.
    #[error("the server answered with status {0}")]
    Status(u16),
    /// The answer is not what the form promises, or is too large.
    #[error("the answer cannot be read")]
    Answer,
    /// The model declined to answer.
    #[error("the model declined")]
    Declined,
    /// The answer ended before it was complete.
    #[error("the answer is not complete")]
    CutShort,
    /// The command of a program or its arguments cannot be used.
    #[error("the command cannot be used")]
    Command,
    /// This computer has no such program.
    #[error("the program was not found")]
    NoProgram,
    /// The program is a script of the system. The app starts only programs, because a script reads its arguments
    /// in another way.
    #[error("the program is a script")]
    Script,
    /// The program has no account that is signed in.
    #[error("the program is not signed in")]
    SignedOut,
    /// The program ended without an answer.
    #[error("the program gave no answer")]
    Failed,
    /// The program started to use a tool or asked for a permission, and it was stopped.
    #[error("the program started to use a tool")]
    Tools,
}

/// Whether a host is this computer.
fn is_local(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// The address of the request, when the address of the server can be used.
///
/// # Errors
///
/// When the address is not a server with an optional path, when it has no encryption and is not this computer, or when
/// it must be this computer and is not.
pub fn target(form: Form, address: &str, local: bool) -> Result<Url, Refusal> {
    let address = address.trim();
    if address.is_empty() || address.len() > LONGEST_ADDRESS {
        return Err(Refusal::Address);
    }
    let mut url = Url::parse(address).map_err(|_| Refusal::Address)?;
    let host = url.host_str().ok_or(Refusal::Address)?;
    let here = is_local(host);
    let plain = match url.scheme() {
        "https" => false,
        "http" => true,
        _ => return Err(Refusal::Address),
    };
    let more = !url.username().is_empty() || url.password().is_some();
    if more || url.query().is_some() || url.fragment().is_some() {
        return Err(Refusal::Address);
    }
    if local && !here {
        return Err(Refusal::NotLocal);
    }
    if plain && !here {
        return Err(Refusal::Address);
    }
    let base = url.path().trim_end_matches('/');
    let path = match form {
        // The address of this form is written with or without its version.
        Form::Anthropic => format!("{}/v1/messages", base.trim_end_matches("/v1")),
        Form::OpenAi => format!("{base}/chat/completions"),
    };
    url.set_path(&path);
    Ok(url)
}

/// The headers and the body of a request.
fn written(service: &Service, text: &str) -> Result<(HeaderMap, Value), Refusal> {
    let model = service.model.trim();
    if model.is_empty() || model.len() > LONGEST_MODEL || model.chars().any(char::is_control) {
        return Err(Refusal::Model);
    }
    let secret = |text: String| {
        let mut value = HeaderValue::from_str(&text).map_err(|_| Refusal::BadKey)?;
        value.set_sensitive(true);
        Ok(value)
    };
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let messages = json!([{ "role": "user", "content": text }]);
    let body = match service.form {
        Form::Anthropic => {
            let version = HeaderValue::from_static(ANTHROPIC_VERSION);
            headers.insert(HeaderName::from_static("anthropic-version"), version);
            if let Some(key) = service.key {
                headers.insert(
                    HeaderName::from_static("x-api-key"),
                    secret(key.to_owned())?,
                );
            }
            json!({ "model": model, "max_tokens": MOST_TOKENS, "messages": messages })
        }
        Form::OpenAi => {
            if let Some(key) = service.key {
                headers.insert(AUTHORIZATION, secret(format!("Bearer {key}"))?);
            }
            json!({ "model": model, "messages": messages })
        }
    };
    Ok((headers, body))
}

/// An answer in the messages form.
#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    stop_reason: Option<String>,
    content: Vec<Block>,
}

/// A part of an answer in the messages form. Only a part of the kind `text` is the answer.
#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: Option<String>,
}

/// An answer in the chat completions form.
#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

/// One answer of a completion.
#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    finish_reason: Option<String>,
    message: Said,
}

/// The message of a choice.
#[derive(Deserialize)]
struct Said {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    refusal: Option<String>,
}

/// The text of an answer.
fn text_of(form: Form, body: &[u8]) -> Result<String, Refusal> {
    let text = match form {
        Form::Anthropic => {
            let message: Message = serde_json::from_slice(body).map_err(|_| Refusal::Answer)?;
            match message.stop_reason.as_deref() {
                Some("refusal") => return Err(Refusal::Declined),
                Some("max_tokens") => return Err(Refusal::CutShort),
                _ => {}
            }
            let texts = message.content.into_iter();
            let texts = texts.filter(|block| block.kind == "text");
            texts.filter_map(|block| block.text).collect::<String>()
        }
        Form::OpenAi => {
            let completion: Completion =
                serde_json::from_slice(body).map_err(|_| Refusal::Answer)?;
            let choice = completion.choices.into_iter().next();
            let choice = choice.ok_or(Refusal::Answer)?;
            match choice.finish_reason.as_deref() {
                Some("content_filter") => return Err(Refusal::Declined),
                Some("length") => return Err(Refusal::CutShort),
                _ => {}
            }
            if choice.message.refusal.is_some_and(|said| !said.is_empty()) {
                return Err(Refusal::Declined);
            }
            choice.message.content.unwrap_or_default()
        }
    };
    if text.trim().is_empty() {
        return Err(Refusal::Answer);
    }
    Ok(text)
}

/// Why a server refused.
fn refused(status: StatusCode) -> Refusal {
    match status.as_u16() {
        401 | 403 => Refusal::Key,
        404 => Refusal::NotFound,
        402 | 429 => Refusal::Limit,
        500..=599 => Refusal::Busy,
        other => Refusal::Status(other),
    }
}

/// Why a request did not end.
fn failed(error: &reqwest::Error) -> Refusal {
    if error.is_timeout() {
        Refusal::Slow
    } else if error.is_connect() || error.is_request() {
        Refusal::Unreachable
    } else {
        Refusal::Answer
    }
}

/// The body of an answer, up to a limit.
async fn body_of(mut response: Response, most: usize) -> Result<Vec<u8>, Refusal> {
    let mut body = Vec::new();
    while let Some(piece) = response.chunk().await.map_err(|error| failed(&error))? {
        if body.len() + piece.len() > most {
            return Err(Refusal::Answer);
        }
        body.extend_from_slice(&piece);
    }
    Ok(body)
}

/// Chooses the library for encryption that the rest of the program already has.
///
/// The other provider needs a C compiler and more tools on every system that builds the app. This one has no key
/// exchange that resists a quantum computer, which is why the function is marked.
#[expect(
    deprecated,
    reason = "the other provider needs a C build, see the notes on dependencies"
)]
fn install_provider() {
    // An error means that another part of the program already chose a provider.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Looks if the model and the key of a service can be sent. The address has its own check, [`target`].
///
/// # Errors
///
/// When the name of the model is empty or too long, or the key has a letter that a request cannot carry.
pub fn check(service: &Service) -> Result<(), Refusal> {
    written(service, "").map(|_| ())
}

/// Sends a text to a model and gives its answer.
///
/// # Errors
///
/// When the address, the model or the key cannot be used, and nothing is sent then. Or when the server does not answer
/// with a complete text.
pub fn ask(service: &Service, text: &str) -> Result<String, Refusal> {
    ask_within(service, text, Limits::default())
}

/// As [`ask`], with other limits.
///
/// # Errors
///
/// As [`ask`].
pub fn ask_within(service: &Service, text: &str, limits: Limits) -> Result<String, Refusal> {
    let url = target(service.form, service.address, service.local)?;
    let (headers, body) = written(service, text)?;
    let body = serde_json::to_vec(&body).map_err(|_| Refusal::Answer)?;
    install_provider();
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .https_only(url.scheme() == "https")
        .connect_timeout(limits.connect)
        .timeout(limits.total)
        .user_agent(concat!("datasmith/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| Refusal::Unreachable)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let runtime = runtime.map_err(|_| Refusal::Unreachable)?;
    count();
    runtime.block_on(async {
        let request = client.post(url).headers(headers).body(body);
        let response = request.send().await.map_err(|error| failed(&error))?;
        let status = response.status();
        if status != StatusCode::OK {
            return Err(refused(status));
        }
        let body = body_of(response, limits.answer).await?;
        text_of(service.form, &body)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    /// A server on this computer that answers one request with a fixed answer and gives back what it received.
    fn server(status: &str, extra: &str, body: &str) -> (String, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let answer = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let received = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut all = Vec::new();
            let mut piece = [0_u8; 4096];
            loop {
                let count = stream.read(&mut piece).unwrap();
                if count == 0 {
                    break;
                }
                all.extend_from_slice(&piece[..count]);
                let text = String::from_utf8_lossy(&all).to_lowercase();
                let Some(end) = text.find("\r\n\r\n") else {
                    continue;
                };
                let length = text.split("content-length: ").nth(1);
                let length = length.and_then(|rest| rest.split("\r\n").next());
                let length: usize = length.map_or(0, |digits| digits.parse().unwrap());
                if all.len() >= end + 4 + length {
                    break;
                }
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(all).unwrap()
        });
        (address, received)
    }

    fn service<'a>(form: Form, address: &'a str, key: Option<&'a str>) -> Service<'a> {
        Service {
            form,
            address,
            model: "model-of-the-test",
            key,
            local: false,
        }
    }

    #[test]
    fn the_messages_form_sends_its_headers_and_reads_the_text_after_the_thinking() {
        let body = r#"{"id":"m","stop_reason":"end_turn","new_field":1,"content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"steps\":"},{"type":"text","text":"[]}"}]}"#;
        let (address, received) = server("200 OK", "", body);
        let answer = ask(
            &service(Form::Anthropic, &address, Some("planted-key")),
            "The text",
        );
        assert_eq!(answer.as_deref(), Ok(r#"{"steps":[]}"#));
        let received = received.join().unwrap();
        let lower = received.to_lowercase();
        assert!(
            received.starts_with("POST /v1/messages HTTP/1.1\r\n"),
            "{received}"
        );
        assert!(lower.contains("x-api-key: planted-key\r\n"));
        assert!(lower.contains("anthropic-version: 2026-10-21\r\n"));
        assert!(lower.contains("content-type: application/json\r\n"));
        let sent: Value = serde_json::from_str(received.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        let wanted = json!({
            "model": "model-of-the-test",
            "max_tokens": 16000,
            "messages": [{ "role": "user", "content": "The text" }],
        });
        assert_eq!(sent, wanted);
    }

    #[test]
    fn the_chat_form_sends_the_key_as_a_bearer_and_no_key_when_there_is_none() {
        let body = r#"{"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"fine"}}]}"#;
        let (address, received) = server("200 OK", "", body);
        let base = format!("{address}/v1/");
        let answer = ask(
            &service(Form::OpenAi, &base, Some("planted-key")),
            "The text",
        );
        assert_eq!(answer.as_deref(), Ok("fine"));
        let received = received.join().unwrap();
        assert!(
            received.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"),
            "{received}"
        );
        assert!(
            received
                .to_lowercase()
                .contains("authorization: bearer planted-key\r\n")
        );
        let sent: Value = serde_json::from_str(received.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        let wanted = json!({
            "model": "model-of-the-test",
            "messages": [{ "role": "user", "content": "The text" }],
        });
        assert_eq!(sent, wanted);

        let (address, received) = server("200 OK", "", body);
        let mut local = service(Form::OpenAi, &address, None);
        local.local = true;
        assert_eq!(ask(&local, "The text").as_deref(), Ok("fine"));
        let received = received.join().unwrap().to_lowercase();
        assert!(!received.contains("authorization") && !received.contains("api-key"));
    }

    #[test]
    fn a_refused_request_keeps_its_kind_and_no_text_of_the_server() {
        let cases = [
            ("401 Unauthorized", Refusal::Key),
            ("403 Forbidden", Refusal::Key),
            ("404 Not Found", Refusal::NotFound),
            ("429 Too Many Requests", Refusal::Limit),
            ("529 Overloaded", Refusal::Busy),
            ("400 Bad Request", Refusal::Status(400)),
        ];
        for (status, wanted) in cases {
            let body = r#"{"error":{"message":"planted-value in the request"}}"#;
            let (address, received) = server(status, "", body);
            let refusal = ask(&service(Form::Anthropic, &address, None), "x").unwrap_err();
            assert_eq!(refusal, wanted);
            assert!(!format!("{refusal} {refusal:?}").contains("planted"));
            received.join().unwrap();
        }
    }

    #[test]
    fn a_redirect_is_not_followed() {
        let (other, _never) = server("200 OK", "", "{}");
        let extra = format!("location: {other}/v1/messages\r\n");
        let (address, received) = server("307 Temporary Redirect", &extra, "");
        let refusal = ask(
            &service(Form::Anthropic, &address, Some("planted-key")),
            "x",
        );
        assert_eq!(refusal, Err(Refusal::Status(307)));
        received.join().unwrap();
    }

    #[test]
    fn an_answer_that_is_not_a_complete_text_is_refused() {
        let cases = [
            (
                Form::Anthropic,
                r#"{"stop_reason":"refusal","content":[]}"#,
                Refusal::Declined,
            ),
            (
                Form::Anthropic,
                r#"{"stop_reason":"max_tokens","content":[{"type":"text","text":"{"}]}"#,
                Refusal::CutShort,
            ),
            (
                Form::Anthropic,
                r#"{"content":[{"type":"thinking"}]}"#,
                Refusal::Answer,
            ),
            (Form::Anthropic, "<html>", Refusal::Answer),
            (Form::OpenAi, r#"{"choices":[]}"#, Refusal::Answer),
            (
                Form::OpenAi,
                r#"{"choices":[{"finish_reason":"length","message":{"content":"{"}}]}"#,
                Refusal::CutShort,
            ),
            (
                Form::OpenAi,
                r#"{"choices":[{"message":{"content":null,"refusal":"no"}}]}"#,
                Refusal::Declined,
            ),
        ];
        for (form, body, wanted) in cases {
            let (address, received) = server("200 OK", "", body);
            assert_eq!(
                ask(&service(form, &address, None), "x"),
                Err(wanted),
                "{body}"
            );
            received.join().unwrap();
        }
    }

    #[test]
    fn an_answer_that_is_too_large_or_too_slow_is_refused() {
        let body = format!(
            r#"{{"content":[{{"type":"text","text":"{}"}}]}}"#,
            "a".repeat(5_000)
        );
        let (address, received) = server("200 OK", "", &body);
        let limits = Limits {
            answer: 1_000,
            ..Limits::default()
        };
        let asked = ask_within(&service(Form::Anthropic, &address, None), "x", limits);
        assert_eq!(asked, Err(Refusal::Answer));
        received.join().unwrap();

        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", silent.local_addr().unwrap());
        let limits = Limits {
            total: Duration::from_millis(300),
            ..Limits::default()
        };
        let asked = ask_within(&service(Form::Anthropic, &address, None), "x", limits);
        assert_eq!(asked, Err(Refusal::Slow));

        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", free.local_addr().unwrap());
        drop(free);
        let asked = ask(&service(Form::Anthropic, &address, None), "x");
        assert_eq!(asked, Err(Refusal::Unreachable));
    }

    #[test]
    fn an_address_without_encryption_is_only_accepted_on_this_computer() {
        let path = |form, address, local| target(form, address, local).map(String::from);
        let good = |text: &str| Ok(text.to_owned());
        let anthropic = "https://api.anthropic.com/v1/messages";
        assert_eq!(
            path(Form::Anthropic, "https://api.anthropic.com", false),
            good(anthropic)
        );
        assert_eq!(
            path(Form::Anthropic, " https://api.anthropic.com/v1/ ", false),
            good(anthropic)
        );
        let openai = "https://api.openai.com/v1/chat/completions";
        assert_eq!(
            path(Form::OpenAi, "https://api.openai.com/v1", false),
            good(openai)
        );
        let local = "http://localhost:11434/v1/chat/completions";
        assert_eq!(
            path(Form::OpenAi, "http://localhost:11434/v1", true),
            good(local)
        );
        assert!(target(Form::OpenAi, "http://127.0.0.1:8080/v1", true).is_ok());
        assert!(target(Form::OpenAi, "http://[::1]:8080/v1", true).is_ok());
        for bad in [
            "",
            "api.example.org",
            "http://api.example.org/v1",
            "http://192.168.1.20:11434/v1",
            "http://localhost.example.org/v1",
            "ftp://localhost/v1",
            "file:///etc/passwd",
            "https://user:word@api.example.org/v1",
            "https://api.example.org/v1?key=1",
            "https://api.example.org/v1#part",
        ] {
            assert_eq!(
                target(Form::OpenAi, bad, false),
                Err(Refusal::Address),
                "{bad}"
            );
        }
        let far = target(Form::OpenAi, "https://api.example.org/v1", true);
        assert_eq!(far, Err(Refusal::NotLocal));
    }

    #[test]
    fn nothing_is_sent_when_the_model_or_the_key_cannot_be_used() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let mut asked = service(Form::OpenAi, &address, None);
        asked.model = " ";
        assert_eq!(ask(&asked, "x"), Err(Refusal::Model));
        let asked = service(Form::OpenAi, &address, Some("line\nbreak"));
        assert_eq!(ask(&asked, "x"), Err(Refusal::BadKey));
        assert!(listener.accept().is_err());
    }
}
