//! The settings of a pipeline folder: where the sources, the destination and the copies are on this computer, and
//! where their passwords and keys wait. A person changes this file by hand, so the program never writes it again
//! after the first export. A later export only adds what the file does not have.

use super::{PipelineError, SECRETS};
use ds_recipe::copies::{CopyKey, Language};
use ds_recipe::ids::{CopyId, SourceId};
use ds_recipe::place::{Place, Protection, Server};
use ds_recipe::private::Private;
use ds_recipe::recipe::{Destination, Recipe};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::{Display, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// The port of Postgres, when the settings name no other one.
const PORT: u16 = 5432;
/// The schema of Postgres, when the settings name no other one.
const SCHEMA: &str = "public";

/// The settings.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The language of the messages.
    #[serde(default = "english")]
    pub language: Language,
    /// The folder of the state, when it is not the one inside the pipeline folder.
    #[serde(default)]
    pub state: Option<PathBuf>,
    /// The sources.
    #[serde(default)]
    pub sources: BTreeMap<SourceId, Entry>,
    /// The destination.
    #[serde(default)]
    pub destination: Option<Entry>,
    /// The protected copies.
    #[serde(default)]
    pub copies: BTreeMap<CopyId, Entry>,
    /// The local API.
    #[serde(default)]
    pub api: Api,
}

/// What `datasmith serve` does. A person writes this part by hand.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Api {
    /// What it serves: `original`, or the name or the identifier of a protected copy. Without it, the original is
    /// served only when the project has no protected copy, so the two cannot be confused.
    #[serde(default)]
    pub serves: Option<String>,
    /// The port, when it is not the usual one.
    #[serde(default)]
    pub port: Option<u16>,
    /// The address to listen on, when other computers can ask. Without it, only this computer can.
    #[serde(default)]
    pub listen: Option<IpAddr>,
    /// More names that a request can use for this computer, for example the one that a proxy sends.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// The largest file that a program can send, in megabytes.
    #[serde(default)]
    pub upload_mb: Option<u32>,
}

const fn english() -> Language {
    Language::En
}

/// How a connection to a server is protected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tls {
    /// With TLS, and the certificate must be the one of this computer name.
    #[default]
    Checked,
    /// With TLS, but nobody knows who answers.
    Unchecked,
    /// Without TLS.
    Off,
}

impl Tls {
    const fn word(self) -> &'static str {
        match self {
            Self::Checked => "checked",
            Self::Unchecked => "unchecked",
            Self::Off => "off",
        }
    }
}

/// Where one thing is: a path, or a schema of a database on a server. A path that does not start at the root starts
/// at the pipeline folder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Entry {
    /// A file or a folder.
    pub path: Option<PathBuf>,
    /// The name or the address of a server.
    pub host: Option<String>,
    /// Its port.
    pub port: Option<u16>,
    /// The name of the database.
    pub database: Option<String>,
    /// The schema that has the tables.
    pub schema: Option<String>,
    /// Who connects.
    pub user: Option<String>,
    /// How the connection is protected. Without a word it is the strongest way.
    pub tls: Option<Tls>,
    /// A file with the authority that signed the certificate of the server.
    pub authority: Option<PathBuf>,
    /// A file that only has the password.
    pub password_file: Option<PathBuf>,
    /// The name of a variable of the environment that has the password. It counts before the file.
    pub password_env: Option<String>,
    /// A file that only has the key of a protected copy.
    pub key_file: Option<PathBuf>,
    /// The name of a variable of the environment that has the key. It counts before the file.
    pub key_env: Option<String>,
}

impl Entry {
    /// True when it says where the thing is.
    #[must_use]
    pub const fn is_placed(&self) -> bool {
        self.path.is_some() || self.host.is_some()
    }

    /// The place, or `None` when the entry is not complete or says two places.
    #[must_use]
    pub fn place(&self, folder: &Path) -> Option<Place> {
        match (&self.path, &self.host) {
            (Some(path), None) => Some(Place::File(folder.join(path))),
            (None, Some(host)) => {
                let protection = match self.tls.unwrap_or_default() {
                    Tls::Checked => Protection::Checked {
                        authority: self.authority.as_ref().map(|file| folder.join(file)),
                    },
                    Tls::Unchecked => Protection::Unchecked {},
                    Tls::Off => Protection::Off {},
                };
                Some(Place::Server(Server {
                    host: host.clone(),
                    port: self.port.unwrap_or(PORT),
                    database: self.database.clone()?,
                    schema: self.schema.clone().unwrap_or_else(|| SCHEMA.to_owned()),
                    user: self.user.clone()?,
                    protection,
                }))
            }
            _ => None,
        }
    }

    /// The entry of a place of the app. `secret` is the name of the file of its password.
    fn of(place: &Place, secret: &str) -> Self {
        match place {
            Place::File(path) => Self {
                path: Some(path.clone()),
                ..Self::default()
            },
            Place::Server(server) => {
                let (tls, authority) = match &server.protection {
                    Protection::Checked { authority } => (Tls::Checked, authority.clone()),
                    Protection::Unchecked {} => (Tls::Unchecked, None),
                    Protection::Off {} => (Tls::Off, None),
                };
                Self {
                    host: Some(server.host.clone()),
                    port: Some(server.port),
                    database: Some(server.database.clone()),
                    schema: Some(server.schema.clone()),
                    user: Some(server.user.clone()),
                    tls: Some(tls),
                    authority,
                    password_file: Some(secret_file(secret, "password")),
                    ..Self::default()
                }
            }
        }
    }

    /// The lines of the entry, or `None` when a path cannot be written as text.
    fn text(&self) -> Option<String> {
        let mut text = String::new();
        let words = [
            ("path", written(self.path.as_deref())?),
            ("host", self.host.as_deref()),
        ];
        for (name, word) in words {
            line(&mut text, name, word.map(quoted));
        }
        line(&mut text, "port", self.port);
        let words = [
            ("database", self.database.as_deref()),
            ("schema", self.schema.as_deref()),
            ("user", self.user.as_deref()),
            ("tls", self.tls.map(Tls::word)),
            ("authority", written(self.authority.as_deref())?),
            ("password_file", written(self.password_file.as_deref())?),
            ("password_env", self.password_env.as_deref()),
            ("key_file", written(self.key_file.as_deref())?),
            ("key_env", self.key_env.as_deref()),
        ];
        for (name, word) in words {
            line(&mut text, name, word.map(quoted));
        }
        Some(text)
    }
}

/// A path as text. The outer `None` says that it cannot be written.
fn written(path: Option<&Path>) -> Option<Option<&str>> {
    match path {
        Some(path) => path.to_str().map(Some),
        None => Some(None),
    }
}

fn secret_file(name: &str, ending: &str) -> PathBuf {
    // A slash works on every system, and the settings stay the same text everywhere.
    PathBuf::from(format!("{SECRETS}/{name}.{ending}"))
}

fn line(text: &mut String, name: &str, value: Option<impl Display>) {
    if let Some(value) = value {
        let _ = writeln!(text, "{name} = {value}");
    }
}

/// A text between quotes, as TOML reads it.
fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for sign in text.chars() {
        match sign {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            sign if sign.is_control() => {
                let _ = write!(quoted, "\\u{:04X}", u32::from(sign));
            }
            sign => quoted.push(sign),
        }
    }
    quoted.push('"');
    quoted
}

/// A name for a comment. A sign that ends the line would let the name write a setting.
fn comment(name: &str) -> String {
    let name = name.chars().map(|sign| match sign {
        sign if sign.is_control() => ' ',
        '\u{2028}' | '\u{2029}' => ' ',
        sign => sign,
    });
    format!("# {}\n", name.collect::<String>().trim())
}

impl Settings {
    /// Reads the settings.
    ///
    /// # Errors
    ///
    /// [`PipelineError::Settings`] with the line that cannot be read.
    pub fn read(content: &[u8]) -> Result<Self, PipelineError> {
        let content = content.strip_prefix(b"\xef\xbb\xbf").unwrap_or(content);
        let text = std::str::from_utf8(content).map_err(|_| PipelineError::Settings(None))?;
        toml::from_str(text).map_err(|error| {
            let line = error.span().map(|span| {
                let before = text.get(..span.start).unwrap_or(text);
                before.matches('\n').count() + 1
            });
            PipelineError::Settings(line)
        })
    }

    /// The first settings of a folder: the places that the app knows.
    pub(super) fn first(recipe: &Recipe, private: &Private, language: Language) -> Self {
        let mut settings = Self {
            language,
            state: None,
            sources: BTreeMap::new(),
            destination: None,
            copies: BTreeMap::new(),
            api: Api::default(),
        };
        for source in &recipe.sources {
            let entry = private.places.get(&source.id);
            let entry = entry.map(|place| Entry::of(place, &source.id.to_string()));
            settings
                .sources
                .insert(source.id, entry.unwrap_or_default());
        }
        if recipe.destination.is_some() {
            let entry = private.destination.as_ref();
            let entry = entry.map(|place| Entry::of(place, "destination"));
            settings.destination = Some(entry.unwrap_or_default());
        }
        for copy in &recipe.copies {
            let entry = private.copies.get(&copy.id);
            let mut entry = entry
                .map(|place| Entry::of(place, &copy.id.to_string()))
                .unwrap_or_default();
            if let CopyKey::Kept { id } = copy.key {
                entry.key_file = Some(secret_file(&id.to_string(), "key"));
            }
            settings.copies.insert(copy.id, entry);
        }
        settings
    }

    /// The text of the settings. Each entry has the name that the person gave to the thing.
    ///
    /// # Errors
    ///
    /// When a path is not a text.
    pub(super) fn text(&self, recipe: &Recipe) -> Result<String, PipelineError> {
        let mut text = String::new();
        let language = match self.language {
            Language::Es => "es",
            Language::En => "en",
        };
        line(&mut text, "language", Some(quoted(language)));
        let state = self.state.as_ref().map(|state| state.to_str());
        if let Some(state) = state {
            let state = state.ok_or(PipelineError::Settings(None))?;
            line(&mut text, "state", Some(quoted(state)));
        }
        let all = Self {
            language: self.language,
            state: None,
            sources: BTreeMap::new(),
            destination: None,
            copies: BTreeMap::new(),
            api: Api::default(),
        };
        text.push_str(&self.missing_in(&all, recipe)?);
        Ok(text)
    }

    /// The text of the entries that the other settings do not have.
    ///
    /// # Errors
    ///
    /// When a path is not a text.
    pub(super) fn missing_in(
        &self,
        known: &Self,
        recipe: &Recipe,
    ) -> Result<String, PipelineError> {
        let mut text = String::new();
        let mut add = |name: &str, table: String, entry: &Entry| {
            let lines = entry.text().ok_or(PipelineError::Settings(None))?;
            let _ = write!(text, "\n{}[{table}]\n{lines}", comment(name));
            Ok::<(), PipelineError>(())
        };
        for source in &recipe.sources {
            if let (Some(entry), false) = (
                self.sources.get(&source.id),
                known.sources.contains_key(&source.id),
            ) {
                add(&source.name, format!("sources.{}", source.id), entry)?;
            }
        }
        if let (Some(entry), None, Some(destination)) =
            (&self.destination, &known.destination, &recipe.destination)
        {
            let kind = match destination {
                Destination::Sqlite { .. } => "SQLite",
                Destination::Postgres { .. } => "Postgres",
                Destination::Files { .. } => "",
            };
            add(kind, "destination".to_owned(), entry)?;
        }
        for copy in &recipe.copies {
            if let (Some(entry), false) = (
                self.copies.get(&copy.id),
                known.copies.contains_key(&copy.id),
            ) {
                add(&copy.name, format!("copies.{}", copy.id), entry)?;
            }
        }
        Ok(text)
    }
}
