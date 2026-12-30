//! All projects of this computer.
//!
//! Each project has a folder in the data folder of the app: a card with the place of its recipe, and its private part.
//! There is no list of projects, so nothing can disagree with the folders. The working data is in the cache folder.

use crate::files::{self, Readers};
use crate::project::{Project, ProjectError};
use ds_recipe::file;
use ds_recipe::ids::{ProjectId, SourceId, ValueId};
use ds_recipe::private::Private;
use ds_recipe::recipe::Recipe;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

/// The end of the name of a recipe file.
pub const ENDING: &str = ".datasmith.json";

const CARD: &str = "project.json";
const PRIVATE: &str = "private.json";
const RECIPE: &str = "recipe.datasmith.json";
/// An empty file. The program that has the project open holds a lock of the system on it.
const LOCK: &str = "open";
/// Bytes of a private part. It can have long lists of replacements.
pub(crate) const LARGEST_PRIVATE: usize = 64 * 1024 * 1024;
const LARGEST_CARD: usize = 64 * 1024;
/// How long a deleted project can come back.
const KEPT: SignedDuration = SignedDuration::from_hours(24 * 30);

/// Format of the private file. A file with a larger number is from a newer version.
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
struct PrivateFile<P> {
    format: u32,
    private: P,
}

#[derive(Deserialize)]
struct Format {
    format: u32,
}

/// What the app knows about a project without opening it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    /// Which project the recipe says that it is.
    pub project: ProjectId,
    /// The name, also when the recipe is not there now.
    pub name: String,
    /// Where the recipe is, or `None` when the person never chose a place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<PathBuf>,
    /// When it was opened the last time.
    pub opened: Timestamp,
    /// When it was deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deleted: Option<Timestamp>,
}

/// The name of the folder of a project. It never leaves this computer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Key(String);

impl TryFrom<String> for Key {
    type Error = ProjectError;

    /// Accepts only the form that the app writes, because the text becomes a part of a path.
    fn try_from(text: String) -> Result<Self, ProjectError> {
        match ProjectId::try_from(text.clone()) {
            Ok(_) => Ok(Self(text)),
            Err(_) => Err(ProjectError::NotFound),
        }
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        key.0
    }
}

impl Key {
    /// The text of the key.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The folders of the app.
#[derive(Clone, Debug)]
pub struct Store {
    data: PathBuf,
    cache: PathBuf,
}

/// A random number for an id.
pub(crate) fn random() -> Result<u64, ProjectError> {
    getrandom::u64().map_err(|_| ProjectError::Storage)
}

/// A new id for a value.
///
/// # Errors
///
/// When the system has no random numbers.
pub fn new_value_id() -> Result<ValueId, ProjectError> {
    random().map(ValueId)
}

impl Store {
    /// Uses these folders. They are created when the first project needs them.
    #[must_use]
    pub const fn new(data: PathBuf, cache: PathBuf) -> Self {
        Self { data, cache }
    }

    pub(crate) fn folder(&self, key: &Key) -> PathBuf {
        self.data.join("projects").join(key.as_str())
    }

    /// The folder with the working data of a project. It can be deleted at any time.
    #[must_use]
    pub fn working(&self, key: &Key) -> PathBuf {
        self.cache.join("projects").join(key.as_str())
    }

    /// All projects, with the last opened one first. A folder that cannot be read is left out.
    ///
    /// # Errors
    ///
    /// When the data folder cannot be read.
    pub fn list(&self) -> Result<Vec<(Key, Card)>, ProjectError> {
        let mut found: Vec<(Key, Card)> = keys(&self.data.join("projects"))?
            .into_iter()
            .filter_map(|key| {
                let card = self.card(&key).ok()?;
                Some((key, card))
            })
            .collect();
        found.sort_by_key(|(_, card)| std::cmp::Reverse(card.opened));
        Ok(found)
    }

    /// Takes the project for this place, until the file is dropped.
    fn lock(&self, key: &Key) -> Result<File, ProjectError> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder(key).join(LOCK))
            .map_err(missing)?;
        match file.try_lock() {
            Err(TryLockError::WouldBlock) => Err(ProjectError::InUse),
            // A folder on a system without locks still works, without this protection.
            Err(TryLockError::Error(error)) if error.kind() != io::ErrorKind::Unsupported => {
                Err(ProjectError::Storage)
            }
            _ => Ok(file),
        }
    }

    fn card(&self, key: &Key) -> Result<Card, ProjectError> {
        let content = files::read(&self.folder(key).join(CARD), LARGEST_CARD).map_err(missing)?;
        serde_json::from_slice(&content).map_err(|_| ProjectError::Damaged)
    }

    pub(crate) fn save_card(&self, key: &Key, card: &Card) -> Result<(), ProjectError> {
        let content = serde_json::to_vec_pretty(card).map_err(|_| ProjectError::Storage)?;
        files::replace(&self.folder(key).join(CARD), &content, Readers::Owner).map_err(storage)
    }

    fn private(&self, key: &Key) -> Result<Private, ProjectError> {
        match files::read(&self.folder(key).join(PRIVATE), LARGEST_PRIVATE) {
            Ok(content) => read_private(&content),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Private::default()),
            Err(_) => Err(ProjectError::Storage),
        }
    }

    /// The project of this key, when it has a schedule in the system of this computer.
    ///
    /// # Errors
    ///
    /// When the project cannot be read.
    pub fn scheduled(&self, key: &Key) -> Result<Option<ProjectId>, ProjectError> {
        let card = self.card(key)?;
        Ok(self.private(key)?.schedule.map(|_| card.project))
    }

    pub(crate) fn save_private(&self, key: &Key, private: &Private) -> Result<(), ProjectError> {
        let content = private_text(private)?;
        files::replace(&self.folder(key).join(PRIVATE), &content, Readers::Owner).map_err(storage)
    }

    fn recipe_place(&self, key: &Key, card: &Card) -> PathBuf {
        card.recipe
            .clone()
            .unwrap_or_else(|| self.folder(key).join(RECIPE))
    }

    fn new_folder(&self) -> Result<Key, ProjectError> {
        let key = Key(ProjectId(random()?).to_string());
        files::private_folder(&self.folder(&key)).map_err(storage)?;
        Ok(key)
    }

    /// Creates a project without files, and opens it.
    ///
    /// # Errors
    ///
    /// When the name is not good, or the disk cannot be written.
    pub fn create(&self, name: &str, now: Timestamp) -> Result<Project, ProjectError> {
        let recipe = Recipe::new(ProjectId(random()?), name.trim().to_owned());
        self.add(recipe, Private::default(), None, now)
    }

    fn add(
        &self,
        recipe: Recipe,
        private: Private,
        place: Option<PathBuf>,
        now: Timestamp,
    ) -> Result<Project, ProjectError> {
        ds_recipe::check::check(&recipe).map_err(ProjectError::Faults)?;
        let key = self.new_folder()?;
        let lock = self.lock(&key)?;
        let card = Card {
            project: recipe.id,
            name: recipe.name.clone(),
            recipe: place,
            opened: now,
            deleted: None,
        };
        let path = self.recipe_place(&key, &card);
        self.save_private(&key, &private)?;
        if card.recipe.is_none() {
            let text = file::write(&recipe).map_err(|_| ProjectError::Storage)?;
            files::replace(&path, text.as_bytes(), Readers::Owner).map_err(storage)?;
        }
        // The card comes last, so a folder with a card is complete.
        self.save_card(&key, &card)?;
        Project::start(lock, self.clone(), key, card, path, recipe, private)
    }

    /// Opens a project of the list.
    ///
    /// # Errors
    ///
    /// When it is not there anymore, or its files are damaged, or it is open in another place.
    pub fn open(&self, key: &Key, now: Timestamp) -> Result<Project, ProjectError> {
        self.open_at(key, None, now)
    }

    /// Opens a project, and first gives its recipe a new place.
    fn open_at(
        &self,
        key: &Key,
        moved: Option<PathBuf>,
        now: Timestamp,
    ) -> Result<Project, ProjectError> {
        // The card says if there is a project at all.
        self.card(key)?;
        let lock = self.lock(key)?;
        let mut card = self.card(key)?;
        if moved.is_some() {
            card.recipe = moved;
        }
        let path = self.recipe_place(key, &card);
        let content = files::read(&path, ds_recipe::check::limits::FILE).map_err(missing)?;
        let (recipe, _) = file::read(&content)?;
        let private = self.private(key)?;
        card.opened = now;
        card.deleted = None;
        card.name.clone_from(&recipe.name);
        self.save_card(key, &card)?;
        Project::start(lock, self.clone(), key.clone(), card, path, recipe, private)
    }

    /// Opens a recipe file that the person chose.
    ///
    /// A file that was moved finds its private part again. A copy of a file starts with a copy of the values that this
    /// computer has. A file of another person starts without values, and its steps say so.
    ///
    /// # Errors
    ///
    /// When the file is not a recipe that this version can use.
    pub fn open_file(&self, path: &Path, now: Timestamp) -> Result<Project, ProjectError> {
        let path = std::path::absolute(path).map_err(missing)?;
        let content = files::read(&path, ds_recipe::check::limits::FILE).map_err(missing)?;
        let (recipe, _) = file::read(&content)?;
        let projects = self.list()?;
        if let Some((key, _)) = projects
            .iter()
            .find(|(key, card)| card.project == recipe.id && self.recipe_place(key, card) == path)
        {
            return self.open(key, now);
        }
        let same = || {
            projects
                .iter()
                .filter(|(_, card)| card.project == recipe.id)
        };
        // The file of any of them can be the one that moved.
        let is_gone = |card: &Card| card.recipe.as_ref().is_some_and(|old| !old.exists());
        if let Some((key, _)) = same().find(|(_, card)| is_gone(card)) {
            return self.open_at(key, Some(path), now);
        }
        let mut private = Private::default();
        if let Some((key, _)) = same().next() {
            private = self.private(key)?;
            private.keep_only(&ds_recipe::check::used_values(&recipe));
            let sources: Vec<SourceId> = recipe.sources.iter().map(|source| source.id).collect();
            private.places.retain(|id, _| sources.contains(id));
            private.folders.retain(|id, _| sources.contains(id));
            // Two projects that write to the same place would remove the tables of each other.
            private.destination = None;
            private.copies.clear();
            // The folder and the schedule are the ones of the first project.
            private.pipeline = None;
            private.schedule = None;
        }
        self.add(recipe, private, Some(path), now)
    }

    /// Makes an independent copy of a project, with another name.
    ///
    /// # Errors
    ///
    /// When the project cannot be read, or the name is not good.
    pub fn copy(&self, key: &Key, name: &str, now: Timestamp) -> Result<Project, ProjectError> {
        let card = self.card(key)?;
        let path = self.recipe_place(key, &card);
        let content = files::read(&path, ds_recipe::check::limits::FILE).map_err(missing)?;
        let (mut recipe, _) = file::read(&content)?;
        recipe.id = ProjectId(random()?);
        name.trim().clone_into(&mut recipe.name);
        let mut private = self.private(key)?;
        private.destination = None;
        private.copies.clear();
        // The folder and the schedule are the ones of the first project.
        private.pipeline = None;
        private.schedule = None;
        self.add(recipe, private, None, now)
    }

    /// Takes a project out of the list, and removes its working data. It can come back for 30 days. A recipe in a
    /// place that the person chose is their file, so it stays there.
    ///
    /// # Errors
    ///
    /// When the project is not there, or is open, or the disk cannot be written.
    pub fn delete(&self, key: &Key, now: Timestamp) -> Result<(), ProjectError> {
        self.card(key)?;
        let _lock = self.lock(key)?;
        let mut card = self.card(key)?;
        card.deleted = Some(now);
        self.save_card(key, &card)?;
        remove(&self.working(key))
    }

    /// Brings a deleted project back.
    ///
    /// # Errors
    ///
    /// When its time is over, or the disk cannot be written.
    pub fn restore(&self, key: &Key) -> Result<(), ProjectError> {
        let mut card = self.card(key)?;
        card.deleted = None;
        self.save_card(key, &card)
    }

    /// Removes the projects that were deleted a long time ago, the ones that a crash left without a card, and working
    /// data without a project.
    ///
    /// # Errors
    ///
    /// When a folder cannot be read or removed.
    pub fn tidy(&self, now: Timestamp) -> Result<(), ProjectError> {
        for key in keys(&self.data.join("projects"))? {
            let old = match self.card(&key) {
                Ok(card) => card
                    .deleted
                    .is_some_and(|then| now.duration_since(then) > KEPT),
                Err(ProjectError::NotFound) => true,
                // Its values can still be worth something to the person.
                Err(_) => false,
            };
            // Another place can be creating it now. The lock is released first, because Windows does not remove an
            // open file.
            if old && self.lock(&key).map(drop).is_ok() {
                remove(&self.folder(&key))?;
            }
        }
        for key in keys(&self.cache.join("projects"))? {
            if !self.folder(&key).exists() {
                remove(&self.working(&key))?;
            }
        }
        Ok(())
    }
}

/// The projects that have a folder in a folder of the app.
fn keys(folder: &Path) -> Result<Vec<Key>, ProjectError> {
    match fs::read_dir(folder) {
        Ok(entries) => Ok(entries
            .filter_map(|entry| Key::try_from(entry.ok()?.file_name().into_string().ok()?).ok())
            .collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(ProjectError::Storage),
    }
}

fn remove(folder: &Path) -> Result<(), ProjectError> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(ProjectError::Storage),
        _ => Ok(()),
    }
}

/// The error of a file that a person expects to be there.
#[allow(clippy::needless_pass_by_value, reason = "it is used with map_err")]
pub(crate) fn missing(error: io::Error) -> ProjectError {
    match error.kind() {
        io::ErrorKind::NotFound => ProjectError::NotFound,
        io::ErrorKind::FileTooLarge => ProjectError::Damaged,
        _ => ProjectError::Storage,
    }
}

/// The error of a file that the app writes.
#[allow(clippy::needless_pass_by_value, reason = "it is used with map_err")]
pub(crate) fn storage(error: io::Error) -> ProjectError {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => ProjectError::Full,
        _ => ProjectError::Storage,
    }
}

/// The content of the file of a private part.
pub(crate) fn private_text(private: &Private) -> Result<Vec<u8>, ProjectError> {
    let file = PrivateFile {
        format: FORMAT,
        private,
    };
    let content = serde_json::to_vec(&file).map_err(|_| ProjectError::Storage)?;
    // A file that nobody can read again must not take the place of a good one.
    if content.len() > LARGEST_PRIVATE {
        return Err(ProjectError::TooLarge);
    }
    Ok(content)
}

/// Reads the file of a private part.
pub(crate) fn read_private(content: &[u8]) -> Result<Private, ProjectError> {
    let Format { format } = serde_json::from_slice(content).map_err(|_| ProjectError::Damaged)?;
    if format > FORMAT {
        return Err(ProjectError::Newer);
    }
    serde_json::from_slice::<PrivateFile<Private>>(content)
        .map(|file| file.private)
        .map_err(|_| ProjectError::Damaged)
}
