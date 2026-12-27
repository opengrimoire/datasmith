//! What is at the place of the files, and the steps that replace it.

use crate::sqlite::{ENDING, Mark, PREFIX, sync_folder};
use crate::{OutputError, dictionary};
use ds_recipe::recipe::FilesFormat;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// How the name of a folder ends that was put aside.
const ASIDE: &str = ".before";
/// How each workbook starts, because it is a compressed file.
const WORKBOOK: &[u8] = b"PK\x03\x04";
/// Bytes that are read together.
const PART: usize = 64 * 1024;

/// What is at a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Nothing, or a file or folder without content.
    Nothing,
    /// The folder has something that no run wrote. This is its name.
    Strange(String),
    /// Files. The mark is another one after any change of their names or their content.
    Files(Mark),
}

fn hash_of(path: &Path) -> Result<String, OutputError> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; PART];
    loop {
        let size = file.read(&mut part)?;
        let Some(read) = part.get(..size).filter(|read| !read.is_empty()) else {
            return Ok(text(hash));
        };
        hash.update(read);
    }
}

fn text(hash: Sha256) -> String {
    let hash = hash.finalize();
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Looks at the place of files. `known` has the names of the files that the last run wrote in this folder.
///
/// # Errors
///
/// When the folder is not there, or the place has something else.
pub fn look(place: &Path, format: FilesFormat, known: &[String]) -> Result<Found, OutputError> {
    let about = match fs::metadata(place) {
        Ok(about) => about,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let folder = place.parent().ok_or(OutputError::NoFolder)?;
            return if folder.is_dir() {
                Ok(Found::Nothing)
            } else {
                Err(OutputError::NoFolder)
            };
        }
        Err(error) => return Err(error.into()),
    };
    if about.is_dir() != format.is_folder() || !(about.is_dir() || about.is_file()) {
        return Err(OutputError::Occupied);
    }
    if about.is_dir() {
        return inside(place, known);
    }
    if about.len() == 0 {
        return Ok(Found::Nothing);
    }
    let mut start = [0; WORKBOOK.len()];
    let is_workbook = File::open(place)?.read_exact(&mut start).is_ok() && start == WORKBOOK;
    if !is_workbook {
        return Err(OutputError::Occupied);
    }
    Ok(Found::Files(Mark::of_files(hash_of(place)?)))
}

/// Looks at a folder. What no run wrote is found before any file is read, because it can be a folder with a lot in it.
fn inside(place: &Path, known: &[String]) -> Result<Found, OutputError> {
    let mut names = Vec::new();
    let mut strange = Vec::new();
    let mut has_dictionary = false;
    for entry in fs::read_dir(place)? {
        let entry = entry?;
        let name = entry.file_name();
        match name.to_str() {
            // It is written after the files, so it is not a part of what a run compares.
            Some(name) if dictionary::is_ours(place, name) => has_dictionary = true,
            Some(name) if entry.file_type()?.is_file() && known.iter().any(|one| one == name) => {
                names.push(name.to_owned());
            }
            _ => strange.push(name.to_string_lossy().into_owned()),
        }
    }
    if let Some(name) = strange.into_iter().min() {
        return Ok(Found::Strange(name));
    }
    if names.is_empty() && !has_dictionary {
        return Ok(Found::Nothing);
    }
    names.sort();
    let mut all = Sha256::new();
    for name in names {
        all.update((name.len() as u64).to_le_bytes());
        all.update(&name);
        all.update(hash_of(&place.join(&name))?);
    }
    Ok(Found::Files(Mark::of_files(text(all))))
}

/// A new name for the old folder while the new one gets its place. It is on the same disk.
///
/// # Errors
///
/// When the place has no folder, or the system gives no random numbers.
pub fn aside(place: &Path) -> Result<PathBuf, OutputError> {
    let mut name = crate::sqlite::unfinished(place)?.into_os_string();
    name.push(ASIDE);
    Ok(PathBuf::from(name))
}

/// True for a name of [`aside`].
fn is_aside(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    let name = name.and_then(|name| name.strip_suffix(ASIDE));
    name.is_some_and(|name| name.starts_with(PREFIX) && name.ends_with(ENDING))
}

/// Gives the old folder its name again, when a crash came before the new one had it. A place that has something stays
/// as it is.
///
/// # Errors
///
/// When the system does not allow it. The old folder is still there then.
pub fn put_back(place: &Path, aside: &Path) -> Result<(), OutputError> {
    if !is_aside(aside) || !aside.is_dir() || fs::symlink_metadata(place).is_ok() {
        return Ok(());
    }
    fs::rename(aside, place)?;
    sync_folder(place);
    Ok(())
}

/// Removes the files that a run wrote in the old folder, and the folder when nothing else is there.
///
/// # Errors
///
/// When the system does not allow it, such as when a program has one of the files open.
pub fn remove_aside(aside: &Path, files: &[String]) -> Result<(), OutputError> {
    if !is_aside(aside) || !aside.is_dir() {
        return Ok(());
    }
    let own = dictionary::NAMES.into_iter();
    let own = own.filter(|name| dictionary::is_ours(aside, name));
    for name in files.iter().map(String::as_str).chain(own) {
        match fs::remove_file(aside.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
    }
    Ok(fs::remove_dir(aside)?)
}
