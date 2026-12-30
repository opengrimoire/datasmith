//! Files that are complete or not there, and that other users cannot read.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

/// Who can read a new file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readers {
    /// Only this user.
    Owner,
    /// What the system does for a normal file.
    Normal,
}

/// Creates a folder that only this user can open. A folder that exists keeps its permissions.
///
/// # Errors
///
/// When the system does not allow it.
pub fn private_folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Replaces a file. After a failure, also of the electricity, the old file or the new one is there, never a part.
///
/// # Errors
///
/// When the folder is not there, or the disk is full, or the system does not allow it. After an error, the old file did
/// not change.
pub fn replace(path: &Path, content: &[u8], readers: Readers) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".datasmith-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = match (readers, fs::metadata(path)) {
            (Readers::Owner, _) => 0o600,
            (Readers::Normal, Ok(old)) => old.permissions().mode() & 0o777,
            (Readers::Normal, Err(_)) => 0o644,
        };
        builder.permissions(fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = readers;
    let mut file = builder.tempfile_in(folder)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    // The new file is there for every program. An error now would say the opposite, and the only thing in doubt is a
    // failure of the electricity in the next seconds, which leaves the complete old file.
    let _ = sync_folder(folder);
    Ok(())
}

/// Makes the new name of a file durable. Windows does it with the file.
fn sync_folder(folder: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// Reads a file up to a limit. A longer file is an error of the kind [`io::ErrorKind::FileTooLarge`].
///
/// # Errors
///
/// When the file cannot be read, or is too long.
pub fn read(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    let most = u64::try_from(most).unwrap_or(u64::MAX);
    File::open(path)?
        .take(most.saturating_add(1))
        .read_to_end(&mut content)?;
    if u64::try_from(content.len()).unwrap_or(u64::MAX) > most {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::{Readers, private_folder, read, replace};
    use std::io::ErrorKind;

    #[test]
    fn a_file_is_replaced_completely() {
        let folder = tempfile::tempdir().unwrap();
        let inside = folder.path().join("a/b");
        private_folder(&inside).unwrap();
        let file = inside.join("x.json");
        replace(&file, b"first", Readers::Owner).unwrap();
        replace(&file, b"second", Readers::Owner).unwrap();
        assert_eq!(read(&file, 6).unwrap(), b"second");
        assert_eq!(read(&file, 5).unwrap_err().kind(), ErrorKind::FileTooLarge);
        assert_eq!(std::fs::read_dir(&inside).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&file), 0o600);
            assert_eq!(mode(&inside), 0o700);
        }
    }
}
