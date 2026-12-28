//! The server that a person chose, as the form shows it. Its password only goes in.

use crate::projects::Done;
use crate::session::Session;
use crate::{App, Problem};
use ds_postgres::{Password, Purpose, connect, never};
use ds_project::secrets::Secrets;
use ds_recipe::place::{Protection, Server};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// How a connection is protected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ProtectionChoice {
    /// With TLS, and the certificate must be the one of this computer name.
    Checked,
    /// With TLS, but nobody knows who answers.
    Unchecked,
    /// Without TLS.
    Off,
}

/// A schema of a database on a server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    /// The name or the address of the computer.
    pub host: String,
    /// The port.
    pub port: u16,
    /// The name of the database.
    pub database: String,
    /// The schema that has the tables.
    pub schema: String,
    /// Who connects.
    pub user: String,
    /// How the connection is protected.
    pub protection: ProtectionChoice,
    /// The file with the authority that signed the certificate. Without it, the ones of the system count.
    pub authority: Option<String>,
    /// True when this computer keeps a password for it.
    pub has_password: bool,
}

impl ServerView {
    pub(crate) fn new(server: &Server, secrets: &Secrets) -> Self {
        let (protection, authority) = match &server.protection {
            Protection::Checked { authority } => (ProtectionChoice::Checked, authority.as_ref()),
            Protection::Unchecked {} => (ProtectionChoice::Unchecked, None),
            Protection::Off {} => (ProtectionChoice::Off, None),
        };
        let password = secrets.read(server);
        Self {
            host: server.host.clone(),
            port: server.port,
            database: server.database.clone(),
            schema: server.schema.clone(),
            user: server.user.clone(),
            protection,
            authority: authority.map(|file| file.to_string_lossy().into_owned()),
            has_password: matches!(password, Ok(Some(_))),
        }
    }
}

/// The server that a person writes in the form.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerInput {
    /// The name or the address of the computer.
    pub host: String,
    /// The port.
    pub port: u16,
    /// The name of the database.
    pub database: String,
    /// The schema for the tables.
    pub schema: String,
    /// Who connects.
    pub user: String,
    /// How the connection is protected.
    pub protection: ProtectionChoice,
    /// The file with the authority that signed the certificate.
    pub authority: Option<PathBuf>,
    /// The password, or nothing to use the one that this computer keeps.
    pub password: Option<String>,
}

impl App {
    /// Looks if the tables of a server can be read. It keeps nothing and needs no open project.
    pub(crate) fn try_server(&self, input: ServerInput) -> Result<Done, Problem> {
        let (server, password) = input.read(&Secrets::new(&self.folders.data))?;
        connect(&server, &password, Purpose::Source, never())?.close();
        Ok(Done {})
    }

    /// Looks if a server can be used, and then keeps its password and does `then` with the project.
    pub(crate) fn connected<T>(
        &self,
        input: ServerInput,
        purpose: Purpose,
        then: impl FnOnce(&Session, Server) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let key = |session: &Session| session.state().snapshot.recipe.id;
        let project = self.with(|session| Ok(key(session)))?;
        let secrets = Secrets::new(&self.folders.data);
        let (server, password) = input.read(&secrets)?;
        // A server can take long to answer, so nothing waits for it here.
        connect(&server, &password, purpose, never())?.close();
        self.with(|session| {
            // Somebody opened another project in this time.
            if key(session) != project {
                return Err(Problem::Stale);
            }
            match password.reveal() {
                "" => secrets.forget(&server)?,
                text => secrets.save(&server, text)?,
            }
            then(session, server)
        })
    }
}

impl ServerInput {
    /// The server and the password. A space around a name comes from copying it.
    pub(crate) fn read(self, secrets: &Secrets) -> Result<(Server, Password), Problem> {
        let name = |text: String| text.trim().to_owned();
        let server = Server {
            host: name(self.host),
            port: self.port,
            database: name(self.database),
            schema: name(self.schema),
            user: name(self.user),
            protection: match self.protection {
                ProtectionChoice::Checked => Protection::Checked {
                    authority: self.authority,
                },
                ProtectionChoice::Unchecked => Protection::Unchecked {},
                ProtectionChoice::Off => Protection::Off {},
            },
        };
        let password = match self.password {
            Some(password) => password,
            None => secrets.read(&server)?.unwrap_or_default(),
        };
        Ok((server, Password::new(password)))
    }
}
