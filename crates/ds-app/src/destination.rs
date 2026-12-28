//! What a run makes, and where it goes.

use crate::session::State;
use crate::{Folders, Problem};
use ds_output::names::{file_stem, names};
use ds_project::runs::Record;
use ds_recipe::copies::ProtectedCopy;
use ds_recipe::ids::CopyId;
use ds_recipe::place::Place;
use ds_recipe::recipe::{Destination, FilesFormat, Recipe, Way};
use ds_run::prepare::Snapshot;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Endings of the files that a project makes. The name of a folder can have a point, so another ending is a part of it.
const ENDINGS: [&str; 5] = ["sqlite", "sqlite3", "db", "db3", "xlsx"];

/// What a run makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum DestinationKind {
    /// A database in one file.
    Sqlite,
    /// A workbook with one sheet for each table.
    Excel,
    /// A folder with a CSV file for each table.
    Csv,
    /// A folder with a Parquet file for each table.
    Parquet,
    /// A schema of a database on a Postgres server.
    Postgres,
}

impl DestinationKind {
    /// What a recipe makes. One that never saved makes a database.
    pub(crate) const fn of(recipe: &Recipe) -> Self {
        match recipe.destination {
            None => Self::Sqlite,
            Some(destination) => Self::of_destination(destination),
        }
    }

    /// The kind of this destination.
    pub(crate) const fn of_destination(destination: Destination) -> Self {
        match destination {
            Destination::Sqlite { .. } => Self::Sqlite,
            Destination::Postgres { .. } => Self::Postgres,
            Destination::Files { format } => Self::of_files(format),
        }
    }

    /// What a run made.
    pub(crate) const fn of_run(record: &Record) -> Self {
        match (record.files, &record.destination) {
            (Some(format), _) => Self::of_files(format),
            (None, Place::Server(_)) => Self::Postgres,
            (None, Place::File(_)) => Self::Sqlite,
        }
    }

    /// The kind of these files.
    pub(crate) const fn of_files(format: FilesFormat) -> Self {
        match format {
            FilesFormat::Excel => Self::Excel,
            FilesFormat::Csv => Self::Csv,
            FilesFormat::Parquet => Self::Parquet,
        }
    }

    /// The ending of the file. A folder has none.
    const fn ending(self) -> Option<&'static str> {
        match self {
            Self::Sqlite => Some("sqlite"),
            Self::Excel => Some("xlsx"),
            Self::Csv | Self::Parquet | Self::Postgres => None,
        }
    }
}

impl From<DestinationKind> for Destination {
    fn from(kind: DestinationKind) -> Self {
        let format = match kind {
            DestinationKind::Sqlite => return Self::Sqlite { way: Way::Replace },
            DestinationKind::Postgres => return Self::Postgres { way: Way::Replace },
            DestinationKind::Excel => FilesFormat::Excel,
            DestinationKind::Csv => FilesFormat::Csv,
            DestinationKind::Parquet => FilesFormat::Parquet,
        };
        Self::Files { format }
    }
}

fn ending(place: &Path) -> Option<String> {
    let ending = place.extension()?.to_str()?;
    Some(ending.to_ascii_lowercase())
}

/// The place without the ending of a file that a project makes.
fn bare(place: &Path) -> PathBuf {
    match ending(place) {
        Some(ending) if ENDINGS.contains(&&*ending) => place.with_extension(""),
        _ => place.to_path_buf(),
    }
}

fn with(place: PathBuf, ending: Option<&str>) -> PathBuf {
    let Some(ending) = ending else { return place };
    let mut place = OsString::from(place);
    place.push(".");
    place.push(ending);
    PathBuf::from(place)
}

/// The place for this kind. One that a person chose for another kind keeps its folder and its name.
fn fitted(place: &Path, kind: DestinationKind) -> PathBuf {
    let ending = ending(place);
    let fits = match kind {
        // A database can have any ending, but the end of a folder such as `sales 1.2` is none.
        DestinationKind::Sqlite => ending.is_some_and(|ending| {
            ending != "xlsx" && ending.contains(|letter: char| letter.is_alphabetic())
        }),
        DestinationKind::Excel => ending.as_deref() == Some("xlsx"),
        DestinationKind::Csv | DestinationKind::Parquet | DestinationKind::Postgres => {
            bare(place) == place
        }
    };
    if fits {
        return place.to_path_buf();
    }
    with(bare(place), kind.ending())
}

/// A name for the file or the folder that each system accepts.
fn file_name(project: &str) -> String {
    let name = names([project], "database").pop().unwrap_or_default();
    file_stem(&name)
}

/// The place that a person chose, or that a run used. A place of another kind does not count.
pub(crate) fn decided(snapshot: &Snapshot) -> Option<&Place> {
    let is_server = DestinationKind::of(&snapshot.recipe) == DestinationKind::Postgres;
    let place = snapshot.private.destination.as_ref()?;
    (place.server().is_some() == is_server).then_some(place)
}

/// The file or the folder for the tables: the one that a person chose, or one beside the first file. A server gets the
/// second one, for what it cannot keep.
pub(crate) fn place(state: &State, folders: &Folders) -> PathBuf {
    let recipe = &state.snapshot.recipe;
    let kind = DestinationKind::of(recipe);
    match decided(&state.snapshot).and_then(Place::file) {
        Some(place) => fitted(place, kind),
        None => free_place(state, folders, (&recipe.name, kind), None),
    }
}

/// The file or the folder of a protected copy: the one that a person chose, or one beside the first file. A server
/// gets the second one, for the pages about the copy.
pub(crate) fn copy_place(state: &State, folders: &Folders, copy: &ProtectedCopy) -> PathBuf {
    let kind = DestinationKind::of_destination(copy.destination);
    let place = state.snapshot.private.copies.get(&copy.id);
    match place.and_then(Place::file) {
        Some(place) => fitted(place, kind),
        None => free_place(state, folders, (&copy.name, kind), Some(copy.id)),
    }
}

/// A place beside the first file that is not the place of a source or of a copy. A copy also stays away from the
/// original.
fn free_place(
    state: &State,
    folders: &Folders,
    (name, kind): (&str, DestinationKind),
    copy: Option<CopyId>,
) -> PathBuf {
    let private = &state.snapshot.private;
    let recipe = &state.snapshot.recipe;
    let mut files = recipe.sources.iter();
    let first = files.find_map(|source| private.places.get(&source.id)?.file());
    let folder = first
        .and_then(Path::parent)
        // Nobody finds a database in the folder of the app.
        .filter(|folder| folder.is_absolute() && !folder.starts_with(&folders.data))
        .unwrap_or(&folders.documents);
    // A project of a file often has the name of that file. The result goes beside it, never into it.
    let lower = |place: &Path| PathBuf::from(place.to_string_lossy().to_lowercase());
    let original = copy.map(|_| self::place(state, folders));
    let mut taken: Vec<PathBuf> = original.iter().map(|place| lower(place)).collect();
    let others = private.copies.iter().filter(|(id, _)| Some(**id) != copy);
    taken.extend(others.filter_map(|(_, place)| Some(lower(place.file()?))));
    let is_source = |place: &Path| {
        let mut files = private.places.values().filter_map(Place::file);
        let place = lower(place);
        files.any(|file| lower(file).starts_with(&place)) || taken.contains(&place)
    };
    let name = file_name(name);
    let mut place = with(folder.join(&name), kind.ending());
    let mut number = 2_u32;
    while is_source(&place) {
        place = with(folder.join(format!("{name}_{number}")), kind.ending());
        number += 1;
    }
    place
}

/// The place that a person chose, with an ending when it needs one.
pub(crate) fn chosen(path: &Path, kind: DestinationKind) -> Result<PathBuf, Problem> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(Problem::Request);
    }
    Ok(fitted(path, kind))
}

/// A place as a person writes it. Windows starts the real place of a file with `\\?\`, which nobody types.
pub(crate) fn written(place: &Place) -> String {
    let place = match place {
        Place::File(place) => place,
        Place::Server(server) => return format!("{} ({})", server.database, server.host),
    };
    let text = place.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        },
        None => text.into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{DestinationKind, chosen, file_name, written};
    use crate::Problem;
    use std::path::Path;

    #[test]
    fn the_file_has_a_name_that_each_system_accepts() {
        assert_eq!(file_name("Ventas de marzo"), "ventas_de_marzo");
        assert_eq!(file_name("Order"), "order");
        assert_eq!(file_name("CON"), "_con");
        assert_eq!(file_name("com1"), "_com1");
        assert_eq!(file_name("Company"), "company");
        assert_eq!(file_name("../.."), "database");
    }

    #[test]
    fn a_place_is_shown_as_a_person_writes_it() {
        let shown = |place: &str| written(&Path::new(place).to_path_buf().into());
        assert_eq!(shown(r"\\?\C:\Sales\a.sqlite"), r"C:\Sales\a.sqlite");
        assert_eq!(
            shown(r"\\?\UNC\server\all\a.sqlite"),
            r"\\server\all\a.sqlite"
        );
        assert_eq!(shown(r"\\server\all\a.sqlite"), r"\\server\all\a.sqlite");
        assert_eq!(shown("/home/sales/a.sqlite"), "/home/sales/a.sqlite");
    }

    #[test]
    fn a_place_gets_the_ending_of_its_kind() {
        let folder = std::env::temp_dir();
        let place = |name: &str, kind| {
            let place = chosen(&folder.join(name), kind).unwrap();
            place.file_name().unwrap().to_str().unwrap().to_owned()
        };
        assert_eq!(place("sales", DestinationKind::Sqlite), "sales.sqlite");
        assert_eq!(place("a.db", DestinationKind::Sqlite), "a.db");
        assert_eq!(place("a.3db", DestinationKind::Sqlite), "a.3db");
        assert_eq!(place("a.xlsx", DestinationKind::Sqlite), "a.sqlite");
        assert_eq!(
            place("sales 1.2", DestinationKind::Sqlite),
            "sales 1.2.sqlite"
        );
        assert_eq!(place("a.db", DestinationKind::Excel), "a.xlsx");
        assert_eq!(place("A.XLSX", DestinationKind::Excel), "A.XLSX");
        assert_eq!(place("sales 1.2", DestinationKind::Excel), "sales 1.2.xlsx");
        assert_eq!(place("sales 1.2", DestinationKind::Csv), "sales 1.2");
        assert_eq!(place("sales.sqlite", DestinationKind::Parquet), "sales");
        let short = chosen(Path::new("sales"), DestinationKind::Csv);
        assert_eq!(short, Err(Problem::Request));
    }
}
