//! Passwords of saved connections.
//!
//! Each one is a file in the data folder that only this user can open. It is never in a project, so a copy of a project
//! or its recipe does not have it.

use crate::files::{Readers, private_folder, read, replace};
use crate::project::ProjectError;
use crate::store::storage;
use ds_recipe::place::Server;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The largest password, in bytes.
pub const LONGEST: usize = 4_096;

/// The passwords of this user.
#[derive(Clone, Debug)]
pub struct Secrets {
    folder: PathBuf,
}

impl Secrets {
    /// The passwords in this data folder.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self {
            folder: data.join("secrets"),
        }
    }

    /// The file of the secret that these parts name.
    fn named(&self, parts: &[&str]) -> PathBuf {
        let mut hash = Sha256::new();
        for part in parts {
            hash.update(part.len().to_le_bytes());
            hash.update(part.as_bytes());
        }
        let mut name = String::new();
        for byte in hash.finalize() {
            // Writing to a text does not fail.
            let _ = write!(name, "{byte:02x}");
        }
        self.folder.join(name)
    }

    /// A password belongs to a user of a server. Another schema or another protection is the same user.
    fn place(&self, server: &Server) -> PathBuf {
        let host = server.host.to_ascii_lowercase();
        let port = server.port.to_string();
        self.named(&[&host, &port, &server.database, &server.user])
    }

    /// A key belongs to the address of a service, so that it is never sent to another address.
    fn key_place(&self, address: &str) -> PathBuf {
        self.named(&["key of a service", address.trim()])
    }

    /// Keeps the key of the service at an address.
    ///
    /// # Errors
    ///
    /// When the key is too long, or the system does not allow the file.
    pub fn save_key(&self, address: &str, key: &str) -> Result<(), ProjectError> {
        if key.len() > LONGEST {
            return Err(storage(io::Error::from(ErrorKind::InvalidInput)));
        }
        private_folder(&self.folder).map_err(storage)?;
        replace(&self.key_place(address), key.as_bytes(), Readers::Owner).map_err(storage)
    }

    /// The key of the service at an address, when this computer has it.
    ///
    /// # Errors
    ///
    /// When the file is there and cannot be read.
    pub fn read_key(&self, address: &str) -> Result<Option<String>, ProjectError> {
        Self::content(&self.key_place(address))
    }

    /// Forgets the key of the service at an address.
    ///
    /// # Errors
    ///
    /// When the system does not allow it.
    pub fn forget_key(&self, address: &str) -> Result<(), ProjectError> {
        Self::remove(&self.key_place(address))
    }

    /// The content of the file of a secret, when it is there.
    fn content(place: &Path) -> Result<Option<String>, ProjectError> {
        match read(place, LONGEST) {
            Ok(content) => {
                let text = String::from_utf8(content);
                let damaged = |_| storage(io::Error::from(ErrorKind::InvalidData));
                text.map(Some).map_err(damaged)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(storage(error)),
        }
    }

    /// Removes the file of a secret.
    fn remove(place: &Path) -> Result<(), ProjectError> {
        match fs::remove_file(place) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(storage(error)),
            _ => Ok(()),
        }
    }

    /// Keeps the password of a connection.
    ///
    /// # Errors
    ///
    /// When the password is too long, or the system does not allow the file.
    pub fn save(&self, server: &Server, password: &str) -> Result<(), ProjectError> {
        if password.len() > LONGEST {
            return Err(storage(io::Error::from(ErrorKind::InvalidInput)));
        }
        private_folder(&self.folder).map_err(storage)?;
        let place = self.place(server);
        replace(&place, password.as_bytes(), Readers::Owner).map_err(storage)
    }

    /// The password of a connection, when this computer has it.
    ///
    /// # Errors
    ///
    /// When the file is there and cannot be read.
    pub fn read(&self, server: &Server) -> Result<Option<String>, ProjectError> {
        Self::content(&self.place(server))
    }

    /// Forgets the password of a connection.
    ///
    /// # Errors
    ///
    /// When the system does not allow it.
    pub fn forget(&self, server: &Server) -> Result<(), ProjectError> {
        Self::remove(&self.place(server))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds_recipe::place::Protection;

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
    fn a_password_belongs_to_a_user_of_a_server() {
        let home = tempfile::tempdir().unwrap();
        let secrets = Secrets::new(home.path());
        assert_eq!(secrets.read(&server()).unwrap(), None);
        secrets.save(&server(), "planted-1").unwrap();
        secrets.save(&server(), "planted-2").unwrap();
        let of = |change: fn(&mut Server)| {
            let mut server = server();
            change(&mut server);
            secrets.read(&server).unwrap()
        };
        let kept = Some("planted-2".to_owned());
        assert_eq!(of(|server| server.schema = "other".to_owned()), kept);
        assert_eq!(of(|server| server.host = "DB.example.org".to_owned()), kept);
        assert_eq!(of(|server| server.user = "ana".to_owned()), None);
        assert_eq!(of(|server| server.port = 5433), None);
        secrets.forget(&server()).unwrap();
        secrets.forget(&server()).unwrap();
        assert_eq!(secrets.read(&server()).unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn only_this_user_can_open_a_password() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let secrets = Secrets::new(home.path());
        secrets.save(&server(), "planted").unwrap();
        let mode = |place: &Path| fs::metadata(place).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&secrets.folder), 0o700);
        assert_eq!(mode(&secrets.place(&server())), 0o600);
        let name = secrets.place(&server());
        assert!(!name.to_string_lossy().contains("reports"));
    }
}
