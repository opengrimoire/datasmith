//! Where tables come from or go to: a file or a folder of this computer, or a schema of a database on a server.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A place. It is private, because it can say the name of a person, a customer or a computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Place {
    /// A file or a folder.
    File(PathBuf),
    /// A schema of a database on a server.
    Server(Server),
}

/// A schema of a database on a server, and how to get there. The password is never here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Server {
    /// The name or the address of the computer, or the folder of a socket, which starts with a slash.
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
    pub protection: Protection,
}

/// How a connection is protected. No choice becomes a weaker one by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Protection {
    /// With TLS, and the certificate must be the one of this computer name.
    Checked {
        /// A file with the authority that signed the certificate. Without it, the ones of the system count.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        authority: Option<PathBuf>,
    },
    /// With TLS, but nobody knows who answers.
    Unchecked {},
    /// Without TLS.
    Off {},
}

impl Place {
    /// The file or the folder, when it is one.
    #[must_use]
    pub fn file(&self) -> Option<&Path> {
        match self {
            Self::File(path) => Some(path),
            Self::Server(_) => None,
        }
    }

    /// The server, when it is one.
    #[must_use]
    pub const fn server(&self) -> Option<&Server> {
        match self {
            Self::File(_) => None,
            Self::Server(server) => Some(server),
        }
    }

    /// Whether both have the same tables. Another user, or another protection, does not make it another place.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(one), Self::File(other)) => one == other,
            (Self::Server(one), Self::Server(other)) => one.is_same(other),
            _ => false,
        }
    }
}

impl From<PathBuf> for Place {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<Server> for Place {
    fn from(server: Server) -> Self {
        Self::Server(server)
    }
}

impl Server {
    /// Whether both are the same schema, as far as their names say it.
    #[must_use]
    pub fn is_same(&self, other: &Self) -> bool {
        self.host.eq_ignore_ascii_case(&other.host)
            && (self.port, &self.database, &self.schema)
                == (other.port, &other.database, &other.schema)
    }

    /// Whether the connection does not leave this computer.
    #[must_use]
    pub fn is_local(&self) -> bool {
        let address = self.host.parse::<std::net::IpAddr>();
        self.host.starts_with('/')
            || self.host.eq_ignore_ascii_case("localhost")
            || address.is_ok_and(|address| address.is_loopback())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        Server {
            host: "db.example.org".to_owned(),
            port: 5432,
            database: "shop".to_owned(),
            schema: "public".to_owned(),
            user: "reports".to_owned(),
            protection: Protection::Checked { authority: None },
        }
    }

    #[test]
    fn a_file_is_written_as_its_path_and_a_server_with_its_names() {
        let file = Place::from(PathBuf::from("/data/shop.sqlite"));
        assert_eq!(
            serde_json::to_string(&file).unwrap(),
            r#""/data/shop.sqlite""#
        );
        let text = concat!(
            r#"{"host":"db.example.org","port":5432,"database":"shop","schema":"public","user":"reports","#,
            r#""protection":{"type":"checked"}}"#
        );
        let place = Place::from(server());
        assert_eq!(serde_json::to_string(&place).unwrap(), text);
        for place in [file, place] {
            let text = serde_json::to_string(&place).unwrap();
            assert_eq!(serde_json::from_str::<Place>(&text).unwrap(), place);
        }
        // A password is not a part of a place, so a file with one is refused.
        let with_more = text.replacen('{', r#"{"password":"x","#, 1);
        assert!(serde_json::from_str::<Place>(&with_more).is_err());
    }

    #[test]
    fn who_connects_and_how_does_not_make_another_place() {
        let place = Place::from(server());
        let other = |change: fn(&mut Server)| {
            let mut server = server();
            change(&mut server);
            Place::from(server)
        };
        assert!(place.is_same(&other(|server| server.user = "owner".to_owned())));
        assert!(place.is_same(&other(|server| server.protection = Protection::Off {})));
        assert!(place.is_same(&other(|server| server.host = "DB.example.org".to_owned())));
        assert!(!place.is_same(&other(|server| server.schema = "copy".to_owned())));
        assert!(!place.is_same(&PathBuf::from("db.example.org").into()));
    }

    #[test]
    fn only_a_socket_and_the_own_addresses_are_this_computer() {
        let is_local = |host: &str| {
            let host = host.to_owned();
            Server { host, ..server() }.is_local()
        };
        assert!(is_local("/run/postgresql"));
        assert!(is_local("localhost"));
        assert!(is_local("127.0.0.1"));
        assert!(is_local("::1"));
        assert!(!is_local("localhost.example.org"));
        assert!(!is_local("192.168.1.4"));
    }
}
