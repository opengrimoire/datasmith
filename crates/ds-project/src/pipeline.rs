//! A pipeline folder: everything that a project needs to run without the app.
//!
//! The folder has the recipe, the values of its steps, the settings with the places, and a folder with what its runs
//! learned. The app never writes a password or a key here. The settings name a file or a variable of the environment
//! for each one, and a file that other users can read is refused.

mod settings;

pub use settings::{Api, Entry, Settings, Tls};

use crate::files::{self, Readers, private_folder};
use crate::project::ProjectError;
use crate::runs::{Outcome, Runs};
use crate::store::{LARGEST_PRIVATE, private_text, read_private};
use ds_protect::key::{BYTES, Key};
use ds_recipe::copies::{CopyKey, Language};
use ds_recipe::file::{self, OpenError};
use ds_recipe::ids::{AreaId, CopyId, KeyId, ProjectId, SourceId, TableId};
use ds_recipe::place::Place;
use ds_recipe::private::{FolderFile, Looks, Private, Shape, Share};
use ds_recipe::recipe::{Destination, Recipe};
use jiff::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

/// The name of the recipe in the folder.
pub const RECIPE: &str = "recipe.datasmith.json";
/// The name of the file with the values of the steps.
pub const PRIVATE: &str = "private.json";
/// The name of the file that says what the folder is.
pub const MANIFEST: &str = "pipeline.json";
/// The name of the settings.
pub const SETTINGS: &str = "settings.toml";
/// The folder of the state, when the settings name no other one.
pub const STATE: &str = "state";
/// The folder where the settings look for passwords and keys, when a person changes nothing.
pub const SECRETS: &str = "secrets";

/// Format of the files of the folder. A file with a larger number is from a newer version.
const FORMAT: u32 = 1;
const LOCK: &str = "lock";
const LEARNED: &str = "learned";
const KEYS: &str = "keys";
const LARGEST_MANIFEST: usize = 64 * 1024;
const LARGEST_SETTINGS: usize = 1024 * 1024;
/// A password or a key is short. A longer file is another thing.
const LARGEST_SECRET: usize = 4096;

/// A file of the folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// What the folder is.
    Manifest,
    /// The recipe.
    Recipe,
    /// The values of the steps.
    Private,
    /// A file of the state.
    State,
}

/// Something that has a place, and maybe a password or a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    /// A source.
    Source(SourceId),
    /// The destination.
    Destination,
    /// A protected copy.
    Copy(CopyId),
}

/// Why a pipeline folder cannot be used. It never has a value.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PipelineError {
    /// The folder has no pipeline.
    #[error("the folder is not a pipeline folder")]
    NotAPipeline,
    /// The folder has other things, so a pipeline cannot start in it.
    #[error("the folder has other files")]
    NotEmpty,
    /// The folder has the pipeline of another project.
    #[error("the folder has the pipeline of another project")]
    OtherProject,
    /// The recipe of the folder has an answer that the export would lose.
    #[error("the recipe of the folder changed after its export")]
    Answered,
    /// A file is not what the program wrote.
    #[error("a file of the pipeline folder is damaged")]
    Damaged(Part),
    /// The settings cannot be read. It has the line, when the reader knows it.
    #[error("the settings cannot be read")]
    Settings(Option<usize>),
    /// A newer version wrote the folder.
    #[error("a newer version of the program made this folder")]
    Newer,
    /// The parts of the recipe do not fit together.
    #[error("the parts of the recipe do not fit together")]
    Faults,
    /// The settings do not say where something is.
    #[error("the settings do not say where something is")]
    NoPlace(Thing),
    /// The settings have a place that is not complete, or that is not of the kind that the recipe needs.
    #[error("a place of the settings is not complete")]
    Place(Thing),
    /// The password or the key is not where the settings say.
    #[error("a password or a key is not there")]
    NoSecret(Thing),
    /// The file is not a password or a key.
    #[error("a file is not a password or a key")]
    NotASecret(Thing),
    /// Other users of the computer can read the file of a password or a key.
    #[error("other users can read a password or a key")]
    Readable(Thing),
    /// The key is not the one that the app used for this copy.
    #[error("a key is not the one of the copy")]
    OtherKey(Thing),
    /// The folder where a file must be written does not exist.
    #[error("the folder of a place does not exist")]
    NoFolder(Thing),
    /// Another run uses the folder.
    #[error("another run uses the folder")]
    InUse,
    /// The disk has no space.
    #[error("the disk is full")]
    Full,
    /// The system does not allow to read or write.
    #[error("a file cannot be read or written")]
    Storage,
}

#[allow(clippy::needless_pass_by_value, reason = "it is used with map_err")]
fn storage(error: io::Error) -> PipelineError {
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => PipelineError::Full,
        _ => PipelineError::Storage,
    }
}

/// What the folder is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    /// The format of the folder.
    pub format: u32,
    /// The project.
    pub project: ProjectId,
    /// It goes up with each export, and with each answer that changes the recipe.
    pub revision: u64,
    /// The SHA-256 of the recipe as the app exported it. Another recipe in the folder has an answer.
    pub exported: String,
    /// The version of the program that exported.
    pub version: String,
    /// The copies that each kept key had at the export.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<KeyId, u64>,
    /// The mark of the kept key of each copy. A run refuses a key with another mark, because its tokens would
    /// not be the ones of the copies before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<CopyId, String>,
}

#[derive(Deserialize)]
struct Format {
    format: u32,
}

#[derive(Serialize, Deserialize)]
struct StateFile<T> {
    format: u32,
    content: T,
}

/// What the runs learned about the files. It is the part of [`Private`] that a run changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Learned {
    contents: BTreeMap<SourceId, String>,
    shapes: BTreeMap<AreaId, Shape>,
    folders: BTreeMap<SourceId, Vec<FolderFile>>,
    tables: BTreeMap<TableId, Share>,
    looks: BTreeMap<AreaId, Looks>,
}

impl Learned {
    fn of(private: &Private) -> Self {
        Self {
            contents: private.contents.clone(),
            shapes: private.shapes.clone(),
            folders: private.folders.clone(),
            tables: private.tables.clone(),
            looks: private.looks.clone(),
        }
    }

    fn put(self, private: &mut Private) {
        private.contents = self.contents;
        private.shapes = self.shapes;
        private.folders = self.folders;
        private.tables = self.tables;
        private.looks = self.looks;
    }

    /// Takes what the other one knows and this one does not.
    fn fill(&mut self, other: Self) {
        for (id, content) in other.contents {
            self.contents.entry(id).or_insert(content);
        }
        for (id, shape) in other.shapes {
            self.shapes.entry(id).or_insert(shape);
        }
        for (id, files) in other.folders {
            self.folders.entry(id).or_insert(files);
        }
        for (id, share) in other.tables {
            self.tables.entry(id).or_insert(share);
        }
        for (id, looks) in other.looks {
            self.looks.entry(id).or_insert(looks);
        }
    }
}

/// The lock of a folder. The system releases it when the program ends, also after a crash.
#[derive(Debug)]
pub struct Lock(#[allow(dead_code, reason = "it only has to live")] File);

/// Finds the value of a variable of the environment.
pub type Environment = fn(&str) -> Option<String>;

fn environment(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// An open pipeline folder.
#[derive(Clone, Debug)]
pub struct Pipeline {
    folder: PathBuf,
    state: PathBuf,
    manifest: Manifest,
    settings: Settings,
    environment: Environment,
}

impl Pipeline {
    /// Opens the folder, and makes the folder of its state when it is not there.
    ///
    /// # Errors
    ///
    /// When the folder is no pipeline, or a file of it cannot be used.
    pub fn open(folder: &Path) -> Result<Self, PipelineError> {
        let folder = std::path::absolute(folder).map_err(storage)?;
        let manifest = read_manifest(&folder)?.ok_or(PipelineError::NotAPipeline)?;
        let text = match files::read(&folder.join(SETTINGS), LARGEST_SETTINGS) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(PipelineError::Settings(None));
            }
            Err(error) if error.kind() == ErrorKind::FileTooLarge => {
                return Err(PipelineError::Settings(None));
            }
            Err(error) => return Err(storage(error)),
        };
        let settings = Settings::read(&text)?;
        let state = folder.join(settings.state.as_deref().unwrap_or(Path::new(STATE)));
        private_folder(&state).map_err(storage)?;
        close_to_others(&state).map_err(storage)?;
        Ok(Self {
            folder,
            state,
            manifest,
            settings,
            environment,
        })
    }

    /// Uses another source for the variables of the environment.
    #[must_use]
    pub fn with_environment(mut self, environment: Environment) -> Self {
        self.environment = environment;
        self
    }

    /// The folder.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// What the folder is.
    #[must_use]
    pub const fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The settings.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The language of the person.
    #[must_use]
    pub const fn language(&self) -> Language {
        self.settings.language
    }

    /// The records of the runs.
    #[must_use]
    pub fn runs(&self) -> Runs {
        Runs::new(self.state.join("runs"))
    }

    /// The records of the runs of a copy.
    #[must_use]
    pub fn runs_of(&self, copy: CopyId) -> Runs {
        let copies = self.state.join("copies");
        Runs::new(copies.join(copy.to_string()).join("runs"))
    }

    /// The folder for the working data. It can be deleted at any time.
    #[must_use]
    pub fn working(&self) -> PathBuf {
        self.state.join("work")
    }

    /// Takes the folder for one run.
    ///
    /// # Errors
    ///
    /// [`PipelineError::InUse`] when another run has it.
    pub fn lock(&self) -> Result<Lock, PipelineError> {
        let file = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.state.join(LOCK))
            .map_err(storage)?;
        match file.try_lock() {
            Err(TryLockError::WouldBlock) => Err(PipelineError::InUse),
            // A folder on a system without locks still works, without this protection.
            Err(TryLockError::Error(error)) if error.kind() != ErrorKind::Unsupported => {
                Err(PipelineError::Storage)
            }
            _ => Ok(Lock(file)),
        }
    }

    /// The recipe of the folder.
    ///
    /// # Errors
    ///
    /// When the file is not a recipe that this version can use.
    pub fn recipe(&self) -> Result<Recipe, PipelineError> {
        Ok(self.read_recipe()?.0)
    }

    /// True when the recipe of the folder is not the one of the export, because an answer changed it.
    ///
    /// # Errors
    ///
    /// When the file is not a recipe that this version can use.
    pub fn is_answered(&self) -> Result<bool, PipelineError> {
        Ok(self.read_recipe()?.1 != self.manifest.exported)
    }

    fn read_recipe(&self) -> Result<(Recipe, String), PipelineError> {
        let content = files::read(&self.folder.join(RECIPE), ds_recipe::check::limits::FILE);
        let content = content.map_err(|error| match error.kind() {
            ErrorKind::NotFound | ErrorKind::FileTooLarge => PipelineError::Damaged(Part::Recipe),
            _ => storage(error),
        })?;
        let (recipe, _) = file::read(&content).map_err(|error| match error {
            OpenError::Newer => PipelineError::Newer,
            OpenError::Faults(_) => PipelineError::Faults,
            OpenError::TooLarge | OpenError::NotARecipe => PipelineError::Damaged(Part::Recipe),
        })?;
        if recipe.id != self.manifest.project {
            return Err(PipelineError::OtherProject);
        }
        Ok((recipe, hash(&content)))
    }

    /// Writes a recipe that has one more answer, and raises the revision.
    ///
    /// # Errors
    ///
    /// When the system does not allow it. The old recipe is still there then.
    pub fn change_recipe(&mut self, recipe: &Recipe) -> Result<(), PipelineError> {
        let text = file::write(recipe).map_err(|_| PipelineError::Storage)?;
        files::replace(&self.folder.join(RECIPE), text.as_bytes(), Readers::Normal)
            .map_err(storage)?;
        self.manifest.revision = self.manifest.revision.saturating_add(1);
        write_manifest(&self.folder, &self.manifest)
    }

    /// The private part: the values of the steps, the places of the settings, and what the runs learned.
    ///
    /// # Errors
    ///
    /// When a file cannot be used, or the settings do not have the place of a source.
    pub fn private(&self, recipe: &Recipe) -> Result<Private, PipelineError> {
        let mut private = match files::read(&self.folder.join(PRIVATE), LARGEST_PRIVATE) {
            Ok(content) => read_private(&content).map_err(|error| match error {
                ProjectError::Newer => PipelineError::Newer,
                _ => PipelineError::Damaged(Part::Private),
            })?,
            Err(error) if error.kind() == ErrorKind::NotFound => Private::default(),
            Err(error) if error.kind() == ErrorKind::FileTooLarge => {
                return Err(PipelineError::Damaged(Part::Private));
            }
            Err(error) => return Err(storage(error)),
        };
        // Only the settings say where things are, so that a person changes one file.
        private.places.clear();
        private.copies.clear();
        private.destination = None;
        for source in &recipe.sources {
            let thing = Thing::Source(source.id);
            let entry = self.settings.sources.get(&source.id);
            let entry = entry.ok_or(PipelineError::NoPlace(thing))?;
            let place = entry
                .place(&self.folder)
                .ok_or(PipelineError::Place(thing))?;
            private.places.insert(source.id, place);
        }
        let placed = self.settings.destination.as_ref();
        let placed = placed.filter(|entry| entry.is_placed());
        if let (Some(destination), Some(entry)) = (&recipe.destination, placed) {
            let thing = Thing::Destination;
            let place = entry
                .place(&self.folder)
                .ok_or(PipelineError::Place(thing))?;
            if place.server().is_some() != matches!(destination, Destination::Postgres { .. }) {
                return Err(PipelineError::Place(thing));
            }
            private.destination = Some(place);
        }
        for copy in &recipe.copies {
            let entry = self.settings.copies.get(&copy.id);
            let Some(entry) = entry.filter(|entry| entry.is_placed()) else {
                continue;
            };
            let thing = Thing::Copy(copy.id);
            let place = entry
                .place(&self.folder)
                .ok_or(PipelineError::Place(thing))?;
            if place.server().is_some() != matches!(copy.destination, Destination::Postgres { .. })
            {
                return Err(PipelineError::Place(thing));
            }
            private.copies.insert(copy.id, place);
        }
        let learned: Learned = self.read_state(LEARNED)?.unwrap_or_default();
        learned.put(&mut private);
        Ok(private)
    }

    /// Keeps what a run learned about the files. The next run compares with it.
    ///
    /// # Errors
    ///
    /// When the system does not allow it.
    pub fn learn(&self, private: &Private) -> Result<(), PipelineError> {
        self.write_state(LEARNED, &Learned::of(private))
    }

    fn entry(&self, thing: Thing) -> Option<&Entry> {
        match thing {
            Thing::Source(source) => self.settings.sources.get(&source),
            Thing::Destination => self.settings.destination.as_ref(),
            Thing::Copy(copy) => self.settings.copies.get(&copy),
        }
    }

    /// The password of a server, or `None` when the settings name no place for it.
    ///
    /// # Errors
    ///
    /// When the settings name a place and the password is not there, or other users can read its file.
    pub fn password(&self, thing: Thing) -> Result<Option<String>, PipelineError> {
        let Some(entry) = self.entry(thing) else {
            return Ok(None);
        };
        let file = entry.password_file.as_deref();
        let Some(mut bytes) = self.secret(thing, entry.password_env.as_deref(), file)? else {
            return Ok(None);
        };
        // Editors end a file with a new line, which is not a part of the password.
        let end = bytes.strip_suffix(b"\r\n").or(bytes.strip_suffix(b"\n"));
        let text = std::str::from_utf8(end.unwrap_or(&bytes)).map(str::to_owned);
        bytes.fill(0);
        text.map(Some).map_err(|_| PipelineError::NotASecret(thing))
    }

    /// The kept key of a copy.
    ///
    /// # Errors
    ///
    /// When the key is not there, or is no key, or other users can read its file.
    pub fn key(&self, copy: CopyId) -> Result<Key, PipelineError> {
        let thing = Thing::Copy(copy);
        let entry = self.entry(thing).ok_or(PipelineError::NoSecret(thing))?;
        let file = entry.key_file.as_deref();
        let bytes = self.secret(thing, entry.key_env.as_deref(), file)?;
        let mut bytes = bytes.ok_or(PipelineError::NoSecret(thing))?;
        let key = read_key(&bytes);
        bytes.fill(0);
        let key = key.ok_or(PipelineError::NotASecret(thing))?;
        let mark = self.manifest.marks.get(&copy);
        if mark.is_some_and(|mark| *mark != key.mark()) {
            return Err(PipelineError::OtherKey(thing));
        }
        Ok(key)
    }

    /// The secret that a problem is about: its file or its variable, to say it to a person.
    #[must_use]
    pub fn secret_of(&self, problem: &PipelineError) -> Option<Secret> {
        let mut secrets = self.secrets().into_iter();
        secrets.find(|secret| secret.problem.as_ref() == Some(problem))
    }

    /// Checks that the folder of a place that is a file exists. A run does not make folders for a person, because
    /// a path with a mistake would then be a new folder with a new database.
    ///
    /// # Errors
    ///
    /// When the folder is not there.
    pub fn has_folder_of(thing: Thing, place: &Place) -> Result<(), PipelineError> {
        let Place::File(file) = place else {
            return Ok(());
        };
        let folder = file
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty());
        if folder.is_none_or(Path::is_dir) {
            Ok(())
        } else {
            Err(PipelineError::NoFolder(thing))
        }
    }

    /// The bytes of a secret: first the variable of the environment, then the file.
    fn secret(
        &self,
        thing: Thing,
        variable: Option<&str>,
        file: Option<&Path>,
    ) -> Result<Option<Vec<u8>>, PipelineError> {
        if let Some(value) = variable.and_then(|name| (self.environment)(name)) {
            return Ok(Some(value.into_bytes()));
        }
        let Some(file) = file else {
            return match variable {
                Some(_) => Err(PipelineError::NoSecret(thing)),
                None => Ok(None),
            };
        };
        let file = self.folder.join(file);
        if is_open_to_others(&file).map_err(|_| PipelineError::NoSecret(thing))? {
            return Err(PipelineError::Readable(thing));
        }
        match files::read(&file, LARGEST_SECRET) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::FileTooLarge => {
                Err(PipelineError::NotASecret(thing))
            }
            Err(_) => Err(PipelineError::NoSecret(thing)),
        }
    }

    /// The copies that were written with a kept key: the ones at the export and the ones of the runs of the folder.
    ///
    /// # Errors
    ///
    /// When the state cannot be read.
    pub fn copies_with(&self, key: KeyId) -> Result<u64, PipelineError> {
        let counted: BTreeMap<KeyId, u64> = self.read_state(KEYS)?.unwrap_or_default();
        let before = self.manifest.keys.get(&key).copied().unwrap_or(0);
        Ok(before.saturating_add(counted.get(&key).copied().unwrap_or(0)))
    }

    /// Counts one more copy for a kept key.
    ///
    /// # Errors
    ///
    /// When the state cannot be read or written.
    pub fn count_copy(&self, key: KeyId) -> Result<(), PipelineError> {
        let mut counted: BTreeMap<KeyId, u64> = self.read_state(KEYS)?.unwrap_or_default();
        let count = counted.entry(key).or_insert(0);
        *count = count.saturating_add(1);
        self.write_state(KEYS, &counted)
    }

    fn state_file(&self, name: &str) -> PathBuf {
        self.state.join(format!("{name}.json"))
    }

    /// Reads a file of the state, or `None` when it is not there.
    ///
    /// # Errors
    ///
    /// When the file is damaged or from a newer version.
    pub fn read_state<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, PipelineError> {
        let content = match files::read(&self.state_file(name), LARGEST_PRIVATE) {
            Ok(content) => content,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) if error.kind() == ErrorKind::FileTooLarge => {
                return Err(PipelineError::Damaged(Part::State));
            }
            Err(error) => return Err(storage(error)),
        };
        let damaged = |_| PipelineError::Damaged(Part::State);
        let Format { format } = serde_json::from_slice(&content).map_err(damaged)?;
        if format > FORMAT {
            return Err(PipelineError::Newer);
        }
        let file: StateFile<T> = serde_json::from_slice(&content).map_err(damaged)?;
        Ok(Some(file.content))
    }

    /// Writes a file of the state. Only this user can read it.
    ///
    /// # Errors
    ///
    /// When the system does not allow it. The old file is still there then.
    pub fn write_state<T: Serialize>(&self, name: &str, content: &T) -> Result<(), PipelineError> {
        let file = StateFile {
            format: FORMAT,
            content,
        };
        let content = serde_json::to_vec(&file).map_err(|_| PipelineError::Storage)?;
        files::replace(&self.state_file(name), &content, Readers::Owner).map_err(storage)
    }

    /// Removes a file of the state.
    ///
    /// # Errors
    ///
    /// When the system does not allow it.
    pub fn remove_state(&self, name: &str) -> Result<(), PipelineError> {
        match fs::remove_file(self.state_file(name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(storage(error)),
            _ => Ok(()),
        }
    }
}

/// A secret that the settings of a folder name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secret {
    /// Whose secret it is.
    pub thing: Thing,
    /// True for the key of a copy, false for the password of a server.
    pub is_key: bool,
    /// Its file, when the settings name one. A path that does not start at the root starts at the folder.
    pub file: Option<PathBuf>,
    /// Its variable of the environment, when the settings name one.
    pub variable: Option<String>,
    /// Why a run cannot use it at this moment.
    pub problem: Option<PipelineError>,
}

impl Pipeline {
    /// True when this recipe is the one that the last export wrote.
    #[must_use]
    pub fn has_export_of(&self, recipe: &Recipe) -> bool {
        file::write(recipe).is_ok_and(|text| hash(text.as_bytes()) == self.manifest.exported)
    }

    /// The secrets that the settings name, and whether a run can use each one.
    #[must_use]
    pub fn secrets(&self) -> Vec<Secret> {
        let settings = &self.settings;
        let sources = settings.sources.iter();
        let sources = sources.map(|(id, entry)| (Thing::Source(*id), entry));
        let destination = settings.destination.iter();
        let destination = destination.map(|entry| (Thing::Destination, entry));
        let copies = settings.copies.iter();
        let copies = copies.map(|(id, entry)| (Thing::Copy(*id), entry));
        let mut secrets = Vec::new();
        for (thing, entry) in sources.chain(destination).chain(copies) {
            if entry.password_file.is_some() || entry.password_env.is_some() {
                secrets.push(Secret {
                    thing,
                    is_key: false,
                    file: entry.password_file.clone(),
                    variable: entry.password_env.clone(),
                    problem: self.password(thing).err(),
                });
            }
            let Thing::Copy(copy) = thing else {
                continue;
            };
            if entry.key_file.is_some() || entry.key_env.is_some() {
                secrets.push(Secret {
                    thing,
                    is_key: true,
                    file: entry.key_file.clone(),
                    variable: entry.key_env.clone(),
                    problem: self.key(copy).err(),
                });
            }
        }
        secrets
    }

    /// Writes the password of a server into the file that the settings name. Only the owner can read the file.
    ///
    /// # Errors
    ///
    /// When the settings name no file for it, or the system does not allow it.
    pub fn put_password(&self, thing: Thing, password: &str) -> Result<(), PipelineError> {
        let entry = self.entry(thing);
        let file = entry.and_then(|entry| entry.password_file.as_deref());
        let file = file.ok_or(PipelineError::NoSecret(thing))?;
        self.put_secret(file, password.as_bytes())
    }

    /// Writes the kept key of a copy into the file that the settings name. Only the owner can read the file.
    ///
    /// # Errors
    ///
    /// When the settings name no file for it, or the system does not allow it.
    pub fn put_key(&self, copy: CopyId, key: &Key) -> Result<(), PipelineError> {
        let thing = Thing::Copy(copy);
        let entry = self.entry(thing);
        let file = entry.and_then(|entry| entry.key_file.as_deref());
        let file = file.ok_or(PipelineError::NoSecret(thing))?;
        let mut text = key_text(key).into_bytes();
        let done = self.put_secret(file, &text);
        text.fill(0);
        done
    }

    fn put_secret(&self, file: &Path, content: &[u8]) -> Result<(), PipelineError> {
        let place = self.folder.join(file);
        if let Some(parent) = place.parent() {
            private_folder(parent).map_err(storage)?;
        }
        files::replace(&place, content, Readers::Owner).map_err(storage)
    }

    /// Writes one more file of the folder, or a new version of it.
    ///
    /// # Errors
    ///
    /// When the name leaves the folder or is a file of the pipeline, or the system does not allow it.
    pub fn add(&self, extra: &Extra<'_>) -> Result<(), PipelineError> {
        write_extra(&self.folder, extra)
    }

    /// Removes one file that [`Self::add`] wrote. A file that is not there is not an error.
    ///
    /// # Errors
    ///
    /// When the name leaves the folder or is a file of the pipeline, or the system does not allow it.
    pub fn remove_extra(&self, name: &str) -> Result<(), PipelineError> {
        match fs::remove_file(extra_place(&self.folder, name)?) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(storage(error)),
            _ => Ok(()),
        }
    }
}

/// The text of a key for its file: 64 signs. Who has it can find the original of each secret code.
#[must_use]
pub fn key_text(key: &Key) -> String {
    let mut text = String::with_capacity(BYTES * 2 + 1);
    for byte in key.reveal() {
        let _ = write!(text, "{byte:02x}");
    }
    text.push('\n');
    text
}

fn read_key(text: &[u8]) -> Option<Key> {
    let text = std::str::from_utf8(text).ok()?.trim();
    if text.len() != BYTES * 2 || !text.is_ascii() {
        return None;
    }
    let mut bytes = [0_u8; BYTES];
    for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).ok()?;
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    let key = Key::new(&bytes);
    bytes.fill(0);
    key
}

fn hash(content: &[u8]) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(content) {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// True when other users of the computer can read the file. Windows gives the files of a user only to that user and
/// to the administrators, unless somebody changed it.
fn is_open_to_others(file: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Ok(fs::metadata(file)?.permissions().mode() & 0o077 != 0)
    }
    #[cfg(not(unix))]
    {
        fs::metadata(file).map(|_| false)
    }
}

/// Takes the folder of the state away from other users, when somebody made it by hand.
fn close_to_others(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(folder)?.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        }
    }
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

fn read_manifest(folder: &Path) -> Result<Option<Manifest>, PipelineError> {
    let content = match files::read(&folder.join(MANIFEST), LARGEST_MANIFEST) {
        Ok(content) => content,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) if error.kind() == ErrorKind::FileTooLarge => {
            return Err(PipelineError::Damaged(Part::Manifest));
        }
        Err(error) => return Err(storage(error)),
    };
    let damaged = |_| PipelineError::Damaged(Part::Manifest);
    let Format { format } = serde_json::from_slice(&content).map_err(damaged)?;
    if format > FORMAT {
        return Err(PipelineError::Newer);
    }
    serde_json::from_slice(&content).map(Some).map_err(damaged)
}

fn write_manifest(folder: &Path, manifest: &Manifest) -> Result<(), PipelineError> {
    let content = serde_json::to_vec_pretty(manifest).map_err(|_| PipelineError::Storage)?;
    files::replace(&folder.join(MANIFEST), &content, Readers::Normal).map_err(storage)
}

/// One more file of the folder: the program, a start file or the instructions.
#[derive(Clone, Copy, Debug)]
pub struct Extra<'a> {
    /// Its name in the folder. It can have folders before it.
    pub name: &'a str,
    /// What it has.
    pub content: Content<'a>,
    /// True when the system must be able to start it.
    pub starts: bool,
}

/// What an [`Extra`] has.
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    /// This text.
    Text(&'a str),
    /// What this file has.
    Copy(&'a Path),
    /// These bytes, for a file that is not in UTF-8.
    Bytes(&'a [u8]),
}

/// What the app gives to a pipeline folder.
#[derive(Clone, Copy, Debug)]
pub struct Export<'a> {
    /// The recipe.
    pub recipe: &'a Recipe,
    /// The private part of the app. Its places become the first settings.
    pub private: &'a Private,
    /// The language of the person.
    pub language: Language,
    /// The version of the program.
    pub version: &'a str,
    /// The copies that each kept key has.
    pub keys: &'a BTreeMap<KeyId, u64>,
    /// The mark of the kept key of each copy.
    pub marks: &'a BTreeMap<CopyId, String>,
    /// When the app saved the last time. What it learned then counts, unless the folder saved after that.
    pub saved: Option<Timestamp>,
    /// The runs of the app: of the database, and of each copy. The folder takes the last one that saved in each
    /// place, so that its runs know who made what is there, and do not ask.
    pub runs: &'a [(Option<CopyId>, Runs)],
    /// True when the person saw the answer of the folder, and the recipe of the app is the one that stays.
    pub replaces_answer: bool,
    /// The other files.
    pub extras: &'a [Extra<'a>],
}

/// Writes or renews a pipeline folder. A new export replaces the recipe, the values and the other files, and keeps
/// the settings and the state. The settings only get the places that they do not have yet.
///
/// # Errors
///
/// When the folder has other things, the pipeline of another project, an answer that nobody saw, or a run at this
/// moment. Nothing changed then.
pub fn export(folder: &Path, export: &Export<'_>) -> Result<Pipeline, PipelineError> {
    let folder = std::path::absolute(folder).map_err(storage)?;
    // A name that is refused must not leave half of an export.
    for extra in export.extras {
        extra_place(&folder, extra.name)?;
    }
    fs::create_dir_all(&folder).map_err(storage)?;
    let old = read_manifest(&folder)?;
    let text = file::write(export.recipe).map_err(|_| PipelineError::Storage)?;
    let fresh = Settings::first(export.recipe, export.private, export.language);
    let _lock;
    let revision = if let Some(old) = &old {
        if old.project != export.recipe.id {
            return Err(PipelineError::OtherProject);
        }
        let before = Pipeline::open(&folder)?;
        _lock = before.lock()?;
        if !export.replaces_answer && before.is_answered()? {
            return Err(PipelineError::Answered);
        }
        let known = files::read(&folder.join(SETTINGS), LARGEST_SETTINGS).map_err(storage)?;
        let known = String::from_utf8(known).map_err(|_| PipelineError::Settings(None))?;
        let more = fresh.missing_in(before.settings(), export.recipe)?;
        if !more.is_empty() {
            let text = format!("{}\n{more}", known.trim_end());
            // A text that cannot be read again must not take the place of the settings of a person.
            Settings::read(text.as_bytes())?;
            files::replace(&folder.join(SETTINGS), text.as_bytes(), Readers::Normal)
                .map_err(storage)?;
        }
        old.revision.saturating_add(1)
    } else {
        let mut entries = fs::read_dir(&folder).map_err(storage)?;
        if entries.next().is_some() {
            return Err(PipelineError::NotEmpty);
        }
        let text = fresh.text(export.recipe)?;
        files::replace(&folder.join(SETTINGS), text.as_bytes(), Readers::Normal)
            .map_err(storage)?;
        1
    };
    let values = Private {
        values: export.private.values.clone(),
        ..Private::default()
    };
    let values = private_text(&values).map_err(|_| PipelineError::Damaged(Part::Private))?;
    files::replace(&folder.join(PRIVATE), &values, Readers::Owner).map_err(storage)?;
    files::replace(&folder.join(RECIPE), text.as_bytes(), Readers::Normal).map_err(storage)?;
    for extra in export.extras {
        write_extra(&folder, extra)?;
    }
    let manifest = Manifest {
        format: FORMAT,
        project: export.recipe.id,
        revision,
        exported: hash(text.as_bytes()),
        version: export.version.to_owned(),
        keys: export.keys.clone(),
        marks: export.marks.clone(),
    };
    write_manifest(&folder, &manifest)?;
    let pipeline = Pipeline::open(&folder)?;
    let theirs: Option<Learned> = pipeline.read_state(LEARNED)?;
    let ours = Learned::of(export.private);
    let learned = match theirs {
        // The run that saved last knows what the destination has.
        Some(mut theirs) if pipeline.saved_after(export.saved) => {
            theirs.fill(ours);
            theirs
        }
        _ => ours,
    };
    pipeline.write_state(LEARNED, &learned)?;
    for (copy, runs) in export.runs {
        let own = copy.map_or_else(|| pipeline.runs(), |copy| pipeline.runs_of(copy));
        own.take_saved(runs).map_err(|_| PipelineError::Storage)?;
    }
    // The app counted these copies now.
    pipeline.remove_state(KEYS)?;
    Ok(pipeline)
}

impl Pipeline {
    /// True when a run of the folder saved after this moment.
    fn saved_after(&self, moment: Option<Timestamp>) -> bool {
        let Ok(runs) = self.runs().last(usize::MAX) else {
            return false;
        };
        let mut saved = runs
            .iter()
            .filter(|(_, record)| matches!(record.outcome, Outcome::Saved | Outcome::NothingNew));
        let last = saved.find_map(|(_, record)| record.ended);
        match (last, moment) {
            (Some(last), Some(moment)) => last > moment,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// Gives the app what the runs of the folder know: what they learned goes into this private part, and the last
    /// run that saved in each place goes into these runs. After it, the app does not take the work of its own folder
    /// for the work of somebody else.
    ///
    /// What the runs learned is only taken when the folder saves in the place of the app, and saved there after
    /// `saved`, the moment of the last save of the app. Says whether the private part changed.
    ///
    /// # Errors
    ///
    /// When the state of the folder cannot be read, or the runs of the app cannot be written.
    pub fn teach(
        &self,
        private: &mut Private,
        saved: Option<Timestamp>,
        runs: &[(Option<CopyId>, Runs)],
    ) -> Result<bool, PipelineError> {
        for (copy, theirs) in runs {
            let own = copy.map_or_else(|| self.runs(), |copy| self.runs_of(copy));
            theirs
                .take_saved(&own)
                .map_err(|_| PipelineError::Storage)?;
        }
        let entry = self.settings.destination.as_ref();
        let place = entry.and_then(|entry| entry.place(&self.folder));
        let is_same = match (&place, &private.destination) {
            (Some(theirs), Some(ours)) => theirs.is_same(ours),
            _ => false,
        };
        if !is_same || !self.saved_after(saved) {
            return Ok(false);
        }
        let Some(mut learned) = self.read_state::<Learned>(LEARNED)? else {
            return Ok(false);
        };
        learned.fill(Learned::of(private));
        learned.put(private);
        Ok(true)
    }
}

/// Where another file of the folder goes. A name that leaves the folder, or that is one of the files of the pipeline,
/// has no place.
fn extra_place(folder: &Path, extra: &str) -> Result<PathBuf, PipelineError> {
    let name = Path::new(extra);
    let is_plain = name
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let first = name.components().next();
    let is_ours = [RECIPE, PRIVATE, MANIFEST, SETTINGS, STATE, SECRETS]
        .iter()
        .any(|ours| first == Some(Component::Normal(ours.as_ref())));
    if !is_plain || is_ours || extra.is_empty() {
        return Err(PipelineError::Storage);
    }
    Ok(folder.join(name))
}

fn write_extra(folder: &Path, extra: &Extra<'_>) -> Result<(), PipelineError> {
    let place = extra_place(folder, extra.name)?;
    if let Some(parent) = place.parent() {
        fs::create_dir_all(parent).map_err(storage)?;
    }
    match extra.content {
        Content::Text(text) => {
            files::replace(&place, text.as_bytes(), Readers::Normal).map_err(storage)?;
        }
        Content::Bytes(bytes) => {
            files::replace(&place, bytes, Readers::Normal).map_err(storage)?;
        }
        Content::Copy(from) => {
            // The program that runs at this moment can be the old file, so the new one takes its name at the end.
            let parent = place.parent().ok_or(PipelineError::Storage)?;
            let temporary = tempfile::Builder::new()
                .prefix(".datasmith-")
                .tempfile_in(parent)
                .map_err(storage)?;
            fs::copy(from, temporary.path()).map_err(storage)?;
            temporary
                .persist(&place)
                .map_err(|error| storage(error.error))?;
        }
    }
    if extra.starts {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&place, fs::Permissions::from_mode(0o755)).map_err(storage)?;
        }
    }
    Ok(())
}

/// The key that a copy needs from the settings, when it has a kept one.
#[must_use]
pub const fn kept_key(key: CopyKey) -> Option<KeyId> {
    match key {
        CopyKey::Kept { id } => Some(id),
        CopyKey::Once {} => None,
    }
}

#[cfg(test)]
mod tests;
