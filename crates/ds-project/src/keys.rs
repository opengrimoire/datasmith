//! Keys of protected copies.
//!
//! Each one is a file in the data folder that only this user can open, with the number of copies that were made with
//! it. A project and its recipe only have the name of the key. Who has the key can find out which original belongs to a
//! token, so it never goes with a copy.

use crate::files::{Readers, private_folder, read, replace};
use crate::project::ProjectError;
use crate::store::{random, storage};
use ds_protect::key::{BYTES, Key};
use ds_recipe::ids::KeyId;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Bytes of the number of copies, after the key.
const COUNT: usize = 8;

/// The keys of this user.
#[derive(Clone, Debug)]
pub struct Keys {
    folder: PathBuf,
}

/// A key that this computer keeps.
#[derive(Debug)]
pub struct KeptKey {
    /// The key.
    pub key: Key,
    /// Copies that were written with it. Somebody who has two of them can combine them.
    pub copies: u64,
}

impl Keys {
    /// The keys in this data folder.
    #[must_use]
    pub fn new(data: &Path) -> Self {
        Self {
            folder: data.join("keys"),
        }
    }

    fn place(&self, id: KeyId) -> PathBuf {
        self.folder.join(id.to_string())
    }

    /// Keeps a key.
    ///
    /// # Errors
    ///
    /// When the system does not allow the file.
    pub fn save(&self, id: KeyId, kept: &KeptKey) -> Result<(), ProjectError> {
        private_folder(&self.folder).map_err(storage)?;
        let mut content = kept.key.reveal().to_vec();
        content.extend(kept.copies.to_le_bytes());
        let result = replace(&self.place(id), &content, Readers::Owner);
        content.fill(0);
        result.map_err(storage)
    }

    /// Makes a random key and keeps it. No copy has it yet.
    ///
    /// # Errors
    ///
    /// When the system has no random numbers or does not allow the file.
    pub fn add(&self) -> Result<KeyId, ProjectError> {
        let id = KeyId(random()?);
        let key = Key::random().ok_or(ProjectError::Storage)?;
        self.save(id, &KeptKey { key, copies: 0 })?;
        Ok(id)
    }

    /// A key, when this computer has it.
    ///
    /// # Errors
    ///
    /// When the file is there and is no key, or cannot be read.
    pub fn read(&self, id: KeyId) -> Result<Option<KeptKey>, ProjectError> {
        let mut content = match read(&self.place(id), BYTES + COUNT) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(storage(error)),
        };
        let kept = content.split_at_checked(BYTES).and_then(|(key, count)| {
            Some(KeptKey {
                key: Key::new(key)?,
                copies: u64::from_le_bytes(count.try_into().ok()?),
            })
        });
        content.fill(0);
        let damaged = || storage(io::Error::from(ErrorKind::InvalidData));
        kept.map(Some).ok_or_else(damaged)
    }

    /// Forgets a key. Nobody can make a copy that matches the earlier ones after it.
    ///
    /// # Errors
    ///
    /// When the system does not allow it.
    pub fn forget(&self, id: KeyId) -> Result<(), ProjectError> {
        match fs::remove_file(self.place(id)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(storage(error)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(byte: u8, copies: u64) -> KeptKey {
        KeptKey {
            key: Key::new(&[byte; BYTES]).unwrap(),
            copies,
        }
    }

    #[test]
    fn a_new_key_is_another_one_each_time() {
        let home = tempfile::tempdir().unwrap();
        let keys = Keys::new(home.path());
        let (one, other) = (keys.add().unwrap(), keys.add().unwrap());
        assert_ne!(one, other);
        let read = |id| keys.read(id).unwrap().unwrap();
        assert_ne!(read(one).key.reveal(), read(other).key.reveal());
        assert_eq!(read(one).copies, 0);
    }

    #[test]
    fn a_key_stays_with_the_number_of_its_copies() {
        let home = tempfile::tempdir().unwrap();
        let keys = Keys::new(home.path());
        assert!(keys.read(KeyId(7)).unwrap().is_none());
        keys.save(KeyId(7), &kept(1, 0)).unwrap();
        keys.save(KeyId(7), &kept(1, 3)).unwrap();
        keys.save(KeyId(8), &kept(2, 0)).unwrap();
        let found = keys.read(KeyId(7)).unwrap().unwrap();
        assert_eq!((found.key.reveal(), found.copies), (&[1; BYTES][..], 3));
        keys.forget(KeyId(7)).unwrap();
        keys.forget(KeyId(7)).unwrap();
        assert!(keys.read(KeyId(7)).unwrap().is_none());
        assert!(keys.read(KeyId(8)).unwrap().is_some());
    }

    #[test]
    fn a_damaged_file_is_not_taken_for_another_key() {
        let home = tempfile::tempdir().unwrap();
        let keys = Keys::new(home.path());
        keys.save(KeyId(7), &kept(1, 0)).unwrap();
        fs::write(keys.place(KeyId(7)), [1; BYTES]).unwrap();
        assert!(keys.read(KeyId(7)).is_err());
    }

    #[test]
    fn a_key_is_never_in_a_message() {
        let text = format!("{:?}", kept(77, 1));
        assert!(!text.contains("77") && text.contains("copies"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn only_this_user_can_open_a_key() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let keys = Keys::new(home.path());
        keys.save(KeyId(7), &kept(1, 0)).unwrap();
        let mode = |place: &Path| fs::metadata(place).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&keys.folder), 0o700);
        assert_eq!(mode(&keys.place(KeyId(7))), 0o600);
    }
}
