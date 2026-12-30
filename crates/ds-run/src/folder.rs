//! A folder as one file: the same table of each file goes into one table, with the name of the file as its last column.
//!
//! The files come together before the recipe sees them, so the steps, the studies and the counts know nothing about
//! folders. A new file is only read when a person reads the folder again, or when a run saves.

mod draft;

pub use draft::{DraftFile, DraftFolder, FileState, Unfit, Wanted, draft};

use crate::RunError;
use crate::added::new_columns;
use crate::compare::{Accepted, has_other_form, letters, sheets, size};
use crate::files::{
    FoundArea, KindCount, Letters, Loaded, LoadedLinks, Opened, Placed, ShownNumbers, known,
    note_area,
};
use crate::prepare::{Context, Snapshot, opened_as};
use crate::renamed::{Missing, no_columns};
use crate::run::Run;
use crate::save::{Changed, Decision, ReadArea, ReadFile};
use crate::shares::shares_before;
use ds_engine::source::{FileRows, Shape, join};
use ds_engine::{Work, cache};
use ds_import::source::hash_of;
use ds_import::{Limits, ReadError};
use ds_recipe::ids::{AreaId, ColumnId, SourceId};
use ds_recipe::place::Place;
use ds_recipe::private::{self, FolderFile, Looks, Twin};
use ds_recipe::recipe::{Area, AreaColumn, AreaDoubt, Recipe, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Most files that a folder can have. A list is never cut, because rows would then be missing without a word.
const MOST_FILES: usize = 1_000;
/// The endings of files that the app can read.
const ENDINGS: [&str; 8] = ["csv", "tsv", "tab", "txt", "xlsx", "xlsm", "xls", "ods"];

/// True when the app would read a file with this name in a folder.
#[must_use]
pub fn is_read(name: &str) -> bool {
    let ending = Path::new(name)
        .extension()
        .and_then(|ending| ending.to_str());
    let is_hidden = name.starts_with('.') || name.starts_with("~$");
    !is_hidden
        && ending.is_some_and(|ending| ENDINGS.iter().any(|one| ending.eq_ignore_ascii_case(one)))
}

/// The files of a folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listed {
    /// The names of the ones that the app can read, in the same order on every system.
    pub files: Vec<String>,
    /// How many have another ending.
    pub others: usize,
    /// How many have a name that is not a text.
    pub unnamed: usize,
}

/// Lists the files that are directly in a folder. Hidden files and the ones that a spreadsheet program writes next to
/// an open file do not count, and neither does anything that is not a regular file.
pub(crate) fn list(folder: &Path) -> Result<Listed, RunError> {
    let failed = |error: std::io::Error| RunError::Read(ReadError::from(&error));
    let mut listed = Listed::default();
    for entry in std::fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        // A link to a file is as good as the file.
        let is_file = std::fs::metadata(entry.path()).is_ok_and(|about| about.is_file());
        if !is_file {
            continue;
        }
        match entry.file_name().into_string() {
            Ok(name) if is_read(&name) => listed.files.push(name),
            Ok(name) if name.starts_with('.') || name.starts_with("~$") => {}
            Ok(_) => listed.others += 1,
            Err(_) => listed.unnamed += 1,
        }
        if listed.files.len() > MOST_FILES {
            return Err(ReadError::TooMany.into());
        }
    }
    listed.files.sort_unstable();
    Ok(listed)
}

/// Something that changes when a file of the folder, its name or its content changes.
fn hash_all<'a>(files: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let parts: Vec<&[u8]> = files
        .flat_map(|(name, hash)| [name.as_bytes(), hash.as_bytes()])
        .collect();
    cache::name("folder", &parts)
}

/// Puts the same table of some files below each other. `headers` are the ones of the recipe.
fn merge(
    work: &Work,
    headers: &[String],
    files: &[(&str, &FoundArea)],
) -> Result<FoundArea, RunError> {
    let (_, first) = files.first().ok_or(RunError::Read(ReadError::NoTable))?;
    let shape = Shape {
        columns: headers.len() + 1,
        with_stored: first.loaded.with_stored,
    };
    let rows: Vec<FileRows<'_>> = files
        .iter()
        .map(|(name, found)| FileRows {
            source: &found.loaded.source,
            name,
            places: &found.places,
            rows: found.loaded.all_rows(),
        })
        .collect();
    let mut kinds: Vec<KindCount> = Vec::new();
    for count in files.iter().flat_map(|(_, found)| &found.loaded.kinds) {
        let mut known = kinds.iter_mut();
        match known.find(|known| (known.kind, known.hidden) == (count.kind, count.hidden)) {
            Some(known) => known.rows += count.rows,
            None => kinds.push(*count),
        }
    }
    // The last column has the name of the file.
    let mut numbers = vec![ShownNumbers::default(); headers.len() + 1];
    for (_, found) in files {
        for (place, shown) in found.places.iter().zip(&mut numbers) {
            let own = place.and_then(|place| found.loaded.numbers.get(place));
            shown.add(own.copied().unwrap_or_default());
        }
    }
    let doubts = files.iter().flat_map(|(_, found)| &found.loaded.doubts);
    let doubts: BTreeSet<AreaDoubt> = doubts.copied().collect();
    let in_sheet = |place: usize| {
        let column = first.places.get(place).copied().flatten();
        column.and_then(|column| first.loaded.places.get(column).copied())
    };
    let last = first.loaded.places.iter().max().map_or(0, |last| last + 1);
    let mut places: Vec<Option<usize>> = (0..headers.len())
        .map(|place| {
            let has = |(_, found): &(&str, &FoundArea)| {
                found.places.get(place).copied().flatten().is_some()
            };
            files.iter().any(has).then_some(place)
        })
        .collect();
    places.push(Some(headers.len()));
    let mut columns = headers.to_vec();
    // The recipe gives this column its name.
    columns.push(String::new());
    Ok(FoundArea {
        loaded: Loaded {
            source: join(work, &rows, shape)?,
            sheet: first.loaded.sheet.clone(),
            header: first.loaded.header,
            rows: first.loaded.rows,
            columns,
            places: (0..headers.len())
                .map(|place| in_sheet(place).unwrap_or(last))
                .chain([last])
                .collect(),
            with_stored: shape.with_stored,
            kinds,
            numbers,
            doubts: doubts.into_iter().collect(),
            links: LoadedLinks::default(),
        },
        places,
        letters: first.letters,
        outside: files.iter().map(|(_, found)| found.outside).sum(),
        tables: files
            .iter()
            .map(|(_, found)| found.tables)
            .max()
            .unwrap_or(0),
        sheets: Vec::new(),
        twin: None,
    })
}

/// A file of the folder with its tables.
struct Read {
    name: String,
    hash: String,
    /// One for each area of the source. A file can miss one that a person did not need there.
    found: Vec<Option<FoundArea>>,
}

/// Puts the files together, and remembers the result so that the files are not needed the next time. It gives one table
/// for each area of the source, or nothing when no file has it.
fn together(
    work: &Work,
    source: &Source,
    files: &[Read],
) -> Result<(String, Vec<Option<FoundArea>>), RunError> {
    let hash = hash_all(
        files
            .iter()
            .map(|file| (file.name.as_str(), file.hash.as_str())),
    );
    let mut all = Vec::with_capacity(source.areas.len());
    for (place, area) in source.areas.iter().enumerate() {
        if let Some(found) = known(work, &hash, &source.format, area)? {
            all.push(Some(found));
            continue;
        }
        let have: Vec<(&str, &FoundArea)> = files
            .iter()
            .filter_map(|file| Some((file.name.as_str(), file.found.get(place)?.as_ref()?)))
            .collect();
        if have.is_empty() {
            all.push(None);
            continue;
        }
        let headers: Vec<String> = area
            .columns
            .iter()
            .map(|column| column.header.clone())
            .collect();
        let found = merge(work, &headers, &have)?;
        note_area(work, &hash, &source.format, area, &found)?;
        all.push(Some(found));
    }
    Ok((hash, all))
}

/// The tables of the recipe in a file that has this content, when the working data has all of them.
fn known_all(
    work: &Work,
    source: &Source,
    file: &FolderFile,
) -> Result<Option<Vec<Option<FoundArea>>>, RunError> {
    let mut all = Vec::with_capacity(source.areas.len());
    for area in &source.areas {
        let found = if file.shapes.contains_key(&area.id) {
            let Some(found) = known(work, &file.hash, &source.format, area)? else {
                return Ok(None);
            };
            Some(found)
        } else {
            None
        };
        all.push(found);
    }
    Ok(Some(all))
}

/// All tables of a source, each with the one that it was in this file the last time.
fn wanted<'a>(source: &'a Source, file: Option<&FolderFile>) -> Vec<(&'a Area, Option<Twin>)> {
    let twin = |area: &Area| file?.shapes.get(&area.id)?.twin;
    source.areas.iter().map(|area| (area, twin(area))).collect()
}

/// Opens a file of the folder as the recipe reads all of them.
fn open(
    run: &Run,
    folder: &Path,
    name: &str,
    source: &Source,
    limits: Limits,
) -> Result<Opened, RunError> {
    Ok(opened_as(run, &folder.join(name), source.format.clone(), limits)?.in_folder())
}

fn place_of<'a>(snapshot: &'a Snapshot, source: &Source) -> Result<&'a Path, RunError> {
    let place = snapshot.private.places.get(&source.id);
    place
        .and_then(Place::file)
        .ok_or(RunError::Read(ReadError::Gone))
}

/// The tables of a folder with the files that a person accepted. A file that came later waits for the next run.
pub(crate) fn load(
    run: &Run,
    work: &Work,
    snapshot: &Snapshot,
    source: &Source,
    limits: Limits,
) -> Result<(String, Vec<Option<FoundArea>>), RunError> {
    let mut files = Vec::new();
    if let Some(accepted) = snapshot.private.folders.get(&source.id) {
        for file in accepted.iter().filter(|file| !file.out) {
            files.push(match known_all(work, source, file)? {
                Some(found) => Read {
                    name: file.name.clone(),
                    hash: file.hash.clone(),
                    found,
                },
                None => {
                    let folder = place_of(snapshot, source)?;
                    let mut opened = open(run, folder, &file.name, source, limits)?;
                    let placed = opened.areas(work, &wanted(source, Some(file)))?;
                    Read {
                        name: file.name.clone(),
                        hash: opened.hash().to_owned(),
                        found: placed.into_iter().map(Placed::found).collect(),
                    }
                }
            });
        }
    } else {
        // Nobody saw these files with this recipe yet. The run asks about the ones that do not go with it.
        let folder = place_of(snapshot, source)?;
        let mut seen = BTreeSet::new();
        for name in list(folder)?.files {
            let read = |name: &str| -> Result<Read, RunError> {
                let mut opened = open(run, folder, name, source, limits)?;
                let placed = opened.areas(work, &wanted(source, None))?;
                Ok(Read {
                    name: name.to_owned(),
                    hash: opened.hash().to_owned(),
                    found: placed.into_iter().map(Placed::found).collect(),
                })
            };
            match read(&name) {
                Ok(file) if seen.insert(file.hash.clone()) => files.push(file),
                Err(error) if error.is_stopped() || !matches!(error, RunError::Read(_)) => {
                    return Err(error);
                }
                Ok(_) | Err(_) => {}
            }
        }
    }
    together(work, source, &files)
}

/// The files of a folder in a run.
pub(crate) struct Folder {
    /// The tables that the project uses.
    pub areas: Vec<ReadArea>,
    /// What the project remembers when the run saved.
    pub files: Vec<FolderFile>,
}

/// What a run needs of the files.
#[derive(Clone, Copy)]
pub(crate) struct Needs<'a> {
    /// The tables of files that a table of the project reads.
    pub areas: &'a BTreeSet<AreaId>,
    /// Their columns that a table takes.
    pub columns: &'a BTreeSet<ColumnId>,
    /// How the values of the tables were written the last time.
    pub looks: &'a BTreeMap<AreaId, Looks>,
    /// What a person accepted.
    pub accepted: &'a Accepted,
    /// True when the database keeps the rows of files that are not there anymore.
    pub keeps: bool,
}

/// Reads all files of a folder for a run, and asks about each one that is new or different.
pub(crate) fn read(
    run: &Run,
    work: &Work,
    (snapshot, source): (&Snapshot, &Source),
    context: Context,
    needs: Needs<'_>,
) -> Result<Result<Folder, Decision>, RunError> {
    let failed = |error: RunError| match error {
        RunError::Read(problem) if !error.is_stopped() => Ok(Err(Decision::File {
            source: source.id,
            error: problem,
        })),
        _ => Err(error),
    };
    let folder = match place_of(snapshot, source) {
        Ok(folder) => folder,
        Err(error) => return failed(error),
    };
    let names = match list(folder) {
        Ok(listed) => listed.files,
        Err(error) => return failed(error),
    };
    let earlier: &[FolderFile] = snapshot
        .private
        .folders
        .get(&source.id)
        .map_or(&[], Vec::as_slice);
    let mut hashes: Vec<(&str, String)> = Vec::with_capacity(names.len());
    for name in &names {
        match hash_of(&folder.join(name), &context.limits, &run.watch()) {
            Ok(hash) => hashes.push((name, hash)),
            Err(ReadError::Stopped) => return Err(ReadError::Stopped.into()),
            // Without its content nobody can say that the run goes on without it.
            Err(error) => {
                let inner = Decision::File {
                    source: source.id,
                    error,
                };
                return Ok(Err(inner.in_folder(source.id, name, "")));
            }
        }
    }
    if !needs.keeps
        && let Some(decision) = files_gone(source.id, earlier, &hashes, needs.accepted)
    {
        return Ok(Err(decision));
    }

    let compare = Compare {
        work,
        recipe: &snapshot.recipe,
        context,
        source,
        earlier,
        needs,
    };
    let mut files = Vec::new();
    let mut remembered = Vec::new();
    let mut changed: BTreeMap<AreaId, Vec<Changed>> = BTreeMap::new();
    for (name, hash) in once_each(&hashes, earlier) {
        let known = earlier.iter().find(|file| file.hash == hash);
        let is_out = known.is_some_and(|file| file.out);
        let left_out = needs.accepted.out.contains(&(source.id, hash.to_owned()));
        if is_out || left_out {
            remembered.push(FolderFile {
                name: name.to_owned(),
                hash: hash.to_owned(),
                shapes: BTreeMap::new(),
                out: true,
            });
            continue;
        }
        let ready = known
            .map(|file| known_all(work, source, file))
            .transpose()?
            .flatten();
        let found = if let Some(found) = ready {
            found
        } else {
            let ask = |inner: Decision| Ok(Err(inner.in_folder(source.id, name, hash)));
            let same_name = earlier.iter().find(|file| !file.out && file.name == name);
            let read = open(run, folder, name, source, context.limits).and_then(|mut opened| {
                if opened.hash() != hash {
                    return Err(ReadError::Changed.into());
                }
                let placed = opened.areas(work, &wanted(source, known.or(same_name)))?;
                Ok((opened.letters(), placed))
            });
            let (letters, placed) = match read {
                Ok(read) => read,
                Err(RunError::Read(error)) if error != ReadError::Stopped => {
                    return ask(Decision::File {
                        source: source.id,
                        error,
                    });
                }
                Err(error) => return Err(error),
            };
            if known.is_none()
                && let Some(decision) = compare.differs((letters, &placed), same_name, hash)?
            {
                return ask(decision);
            }
            placed.into_iter().map(Placed::found).collect()
        };
        let mut shapes = BTreeMap::new();
        for (area, found) in source.areas.iter().zip(&found) {
            let Some(found) = found else { continue };
            shapes.insert(area.id, found.remembered(hash));
            let known = known.map(|file| file.shapes.get(&area.id));
            // A run compares a content until it saved it.
            let unsaved = known.flatten().filter(|shape| shape.unsaved);
            if known.is_none() || unsaved.is_some() {
                let own = earlier.iter().find(|file| !file.out && file.name == name);
                let own_shape = own.and_then(|file| file.shapes.get(&area.id));
                let is_other = own_shape.is_some_and(|own| has_other_form(own, found));
                let before = unsaved.map_or_else(
                    || {
                        let files: Vec<_> = earlier.iter().filter(|file| !file.out).collect();
                        shares_before(&files, own, area.id)
                    },
                    |shape| shape.shares.clone(),
                );
                changed.entry(area.id).or_default().push(Changed {
                    file: Some((source.id, name.to_owned())),
                    hash: hash.to_owned(),
                    found: found.clone(),
                    before,
                    has_other_form: is_other,
                });
            }
        }
        remembered.push(FolderFile {
            name: name.to_owned(),
            hash: hash.to_owned(),
            shapes,
            out: false,
        });
        files.push(Read {
            name: name.to_owned(),
            hash: hash.to_owned(),
            found,
        });
    }

    let has_lost = earlier.iter().any(|before| {
        let mut files = files.iter();
        !before.out && !files.any(|file| file.hash == before.hash)
    });
    let (hash, tables) = together(work, source, &files)?;
    let mut areas = Vec::new();
    for (place, (area, found)) in source.areas.iter().zip(tables).enumerate() {
        if !needs.areas.contains(&area.id) {
            continue;
        }
        let Some(found) = found else {
            return Ok(Err(Decision::NoTable(area.id)));
        };
        // The rows of the files are below each other in this order.
        let read = files.iter().filter_map(|file| {
            let own = file.found.get(place)?.as_ref()?;
            Some(ReadFile::new(&file.hash, own))
        });
        areas.push(ReadArea {
            area: area.id,
            found,
            hash: hash.clone(),
            files: read.collect(),
            changed: changed.remove(&area.id).unwrap_or_default(),
            has_lost,
        });
    }
    Ok(Ok(Folder {
        areas,
        files: remembered,
    }))
}

/// Each content one time. The name that a person accepted before wins, and then the shortest one, because
/// a copy has more in its name than the original.
fn once_each<'a>(
    hashes: &'a [(&'a str, String)],
    earlier: &[FolderFile],
) -> impl Iterator<Item = (&'a str, &'a str)> {
    let rank = |name: &str, hash: &str| {
        let mut files = earlier.iter();
        let is_accepted = files.any(|file| file.name == name && file.hash == hash);
        (!is_accepted, name.chars().count())
    };
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    for (name, hash) in hashes {
        let holder = names.entry(hash).or_insert(name);
        if rank(name, hash) < rank(holder, hash) {
            *holder = name;
        }
    }
    let files = hashes.iter().map(|(name, hash)| (*name, hash.as_str()));
    files.filter(move |(name, hash)| names.get(hash) == Some(name))
}

/// Asks about files whose rows are not there anymore. A file with another name and the same content is still there. One
/// with its name is there when its content is new. With the content of another file, its own rows are gone.
fn files_gone(
    source: SourceId,
    earlier: &[FolderFile],
    now: &[(&str, String)],
    accepted: &Accepted,
) -> Option<Decision> {
    let has_name = |name: &str| {
        let mut files = earlier.iter().filter(|file| !file.out);
        files.any(|file| file.name == name)
    };
    // A new content in several files is the one that `once_each` reads, so it follows only one of them.
    let follows = |file: &FolderFile, hash: &str| {
        let names = now
            .iter()
            .filter(|(name, one)| one == hash && has_name(name));
        let holder = names.min_by_key(|(name, _)| name.chars().count());
        holder.is_some_and(|(name, _)| *name == file.name)
    };
    let is_there = |file: &&FolderFile| {
        if now.iter().any(|(_, hash)| *hash == file.hash) {
            return true;
        }
        let Some((_, hash)) = now.iter().find(|(name, _)| *name == file.name) else {
            return false;
        };
        let is_new = earlier.iter().all(|known| known.hash != *hash);
        let left_out = accepted.out.contains(&(source, hash.clone()));
        is_new && (left_out || follows(file, hash))
    };
    let gone = earlier.iter().filter(|file| !file.out && !is_there(file));
    let names: Vec<String> = gone.map(|file| file.name.clone()).collect();
    let decision = Decision::FilesGone {
        source,
        names,
        hash: hash_all(now.iter().map(|(name, hash)| (*name, hash.as_str()))),
    };
    let is_one = matches!(&decision, Decision::FilesGone { names, .. } if !names.is_empty());
    accepted.open(decision).filter(|_| is_one)
}

/// Compares a file with the ones that a person accepted.
struct Compare<'a> {
    work: &'a Work,
    recipe: &'a Recipe,
    context: Context,
    source: &'a Source,
    earlier: &'a [FolderFile],
    needs: Needs<'a>,
}

impl Compare<'_> {
    fn differs(
        &self,
        (shown, placed): (Letters, &[Placed]),
        same_name: Option<&FolderFile>,
        hash: &str,
    ) -> Result<Option<Decision>, RunError> {
        self.work.check()?;
        let accepted = self.needs.accepted;
        // A new file is compared with all the others.
        let nothing = private::Shape::default();
        let before = same_name
            .and_then(|file| file.shapes.values().next())
            .unwrap_or(&nothing);
        let is_first = self.earlier.iter().all(|file| file.out);
        let mut all = Vec::with_capacity(placed.len());
        if let Some(decision) = letters(self.source.id, Some(before), (shown, hash), accepted) {
            return Ok(Some(decision));
        }
        for (area, placed) in self.source.areas.iter().zip(placed) {
            if !self.needs.areas.contains(&area.id) {
                continue;
            }
            let found = match placed {
                Placed::Found(found) => found,
                Placed::Missing => return Ok(Some(Decision::NoTable(area.id))),
                Placed::Unclear => return Ok(Some(Decision::Unclear(area.id))),
            };
            let shapes: Vec<&private::Shape> =
                match same_name.and_then(|file| file.shapes.get(&area.id)) {
                    Some(shape) => vec![shape],
                    None => {
                        let files = self.earlier.iter().filter(|file| !file.out);
                        files.filter_map(|file| file.shapes.get(&area.id)).collect()
                    }
                };
            // A person saw that some files do not have a column. It is no news in another one.
            let is_known = |column: &AreaColumn| {
                let mut shapes = shapes.iter();
                shapes.any(|shape| !area.has(column.id, &shape.headers))
            };
            let found = found.as_ref();
            all.push(found);
            let (work, recipe, context) = (self.work, self.recipe, self.context);
            let missing = Missing {
                needed: self.needs.columns,
                looks: self.needs.looks.get(&area.id),
                hash,
                accepted,
            };
            let mut asked = no_columns(work, recipe, context, (area, found), missing, is_known)?;
            if asked.is_none() {
                asked = new_columns(work, recipe, context, (area, found))?;
            }
            if asked.is_some() {
                return Ok(asked);
            }
            if is_first {
                continue;
            }
            let shape = widest(&shapes, same_name.is_some());
            let asked = size(area.id, Some(&shape), (found, hash), accepted);
            if asked.is_some() {
                return Ok(asked);
            }
        }
        // Each table of a file remembers the same sheets.
        let before: Vec<&private::Shape> = match same_name {
            Some(file) => file.shapes.values().take(1).collect(),
            None => {
                let files = self.earlier.iter().filter(|file| !file.out);
                files
                    .filter_map(|file| file.shapes.values().next())
                    .collect()
            }
        };
        let found = (&all[..], hash);
        Ok(sheets(
            self.source.id,
            found,
            &before,
            same_name.is_some(),
            accepted,
        ))
    }
}

/// What a file can have without a question: the most that a person accepted in one of these files. Only a file with the
/// same name says how many rows there have to be.
fn widest(shapes: &[&private::Shape], is_same_file: bool) -> private::Shape {
    let rows = if is_same_file {
        shapes.iter().map(|shape| shape.rows).max()
    } else {
        None
    };
    let is_noted = !shapes.is_empty() && shapes.iter().all(|shape| shape.doubts.is_some());
    let doubts = shapes
        .iter()
        .flat_map(|shape| shape.doubts.iter().flatten().copied());
    let doubts: BTreeSet<AreaDoubt> = doubts.collect();
    private::Shape {
        rows: rows.unwrap_or(0),
        outside: shapes.iter().filter_map(|shape| shape.outside).max(),
        tables: shapes.iter().filter_map(|shape| shape.tables).max(),
        doubts: is_noted.then(|| doubts.into_iter().collect()),
        ..private::Shape::default()
    }
}
