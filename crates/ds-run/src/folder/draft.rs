//! A folder that is not in the recipe yet.
//!
//! The columns come from the first file that looks like most of the others. Each other file gives its rows when it has
//! the same tables, and when its values do not prove another way to read a column. The others stay outside, with the
//! reason.

use super::{hash_all, list, merge, once_each};
use crate::RunError;
use crate::files::{FileTables, FoundArea, Opened, Placed, found_in};
use crate::prepare::Context;
use crate::propose::{ColumnStudy, Draft, DraftTable, KnownSource, study};
use crate::run::Run;
use ds_engine::{Work, cache};
use ds_import::ReadError;
use ds_import::source::hash_of;
use ds_recipe::ids::{AreaId, ColumnId, SourceId};
use ds_recipe::private::{FolderFile, Twin};
use ds_recipe::reading::Reading;
use ds_recipe::reading::text::{Encoding, TextFormat};
use ds_recipe::recipe::{Area, AreaColumn, AreaDoubt, FileFormat, RowChoices};
use ds_recipe::words::plain;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// What is known about a folder before it is read.
#[derive(Clone, Copy)]
pub struct Wanted<'a> {
    /// Where it is.
    pub folder: &'a Path,
    /// How to read the text files, when a person said it.
    pub format: Option<TextFormat>,
    /// What a person said about a content: use it, or leave it out.
    pub choices: &'a BTreeMap<String, bool>,
    /// The contents that other sources of the project have.
    pub already: &'a BTreeMap<String, SourceId>,
    /// The files that the project uses now, when it has this folder.
    pub accepted: &'a [FolderFile],
    /// The tables of the project, when it has this folder.
    pub known: &'a KnownSource,
}

/// The files of a draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftFolder {
    /// The files that the app can read, in the order of their rows.
    pub files: Vec<DraftFile>,
    /// How many files have another ending.
    pub others: usize,
    /// How many files have a name that is not a text.
    pub unnamed: usize,
    /// The place of the file that the columns come from.
    pub model: usize,
    /// The name of the column with the name of the file, when the tables get one.
    pub column: Option<String>,
}

/// A file of a draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftFile {
    /// Its name.
    pub name: String,
    /// The SHA-256 of its content. It is empty when the file cannot be opened.
    pub hash: String,
    /// What happens with it.
    pub state: FileState,
    /// The rows of data of its tables.
    pub rows: u64,
    /// Rows with a value that are in none of its tables.
    pub outside: u64,
    /// Tables that the first reading found and nobody takes.
    pub others: usize,
    /// Headers that it does not have.
    pub lacks: Vec<String>,
    /// Headers that only this file has. Nobody takes them.
    pub more: Vec<String>,
    /// Its table for each one of the draft.
    pub found: Vec<Option<FoundArea>>,
}

/// What happens with a file of a draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    /// Its rows are in the tables.
    Used,
    /// It has the same content as the file with this name.
    Repeats(String),
    /// Another source of the project has the same content.
    Already(SourceId),
    /// A person left it out.
    Out,
    /// It does not go with the others.
    Unfit(Unfit),
}

/// Why a file does not go with the others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// It cannot be read.
    Read(ReadError),
    /// It is a spreadsheet and the others are text files, or the other way around.
    OtherKind,
    /// Its letters show another encoding.
    Letters,
    /// It does not have the tables of the others.
    NoTable,
    /// Several of its tables can be the same one.
    Unclear,
    /// Its values prove another order of the date or another decimal mark in these columns.
    OtherWay(Vec<String>),
}

impl DraftFile {
    fn new(name: &str, hash: &str, state: FileState) -> Self {
        Self {
            name: name.to_owned(),
            hash: hash.to_owned(),
            state,
            rows: 0,
            outside: 0,
            others: 0,
            lacks: Vec::new(),
            more: Vec::new(),
            found: Vec::new(),
        }
    }

    fn is_used(&self) -> bool {
        self.state == FileState::Used
    }

    /// What the project remembers of it. `areas` are the tables of the recipe, each with its place in the draft.
    pub(crate) fn remembered(&self, areas: &[(AreaId, usize)]) -> Option<FolderFile> {
        let is_out = match self.state {
            FileState::Used => false,
            FileState::Repeats(_) => return None,
            FileState::Already(_) | FileState::Out | FileState::Unfit(_) => true,
        };
        let shapes = areas.iter().filter(|_| !is_out).filter_map(|(id, place)| {
            let found = self.found.get(*place)?.as_ref()?;
            Some((*id, found.remembered(&self.hash)))
        });
        // The next run tries again to open a file without a known content.
        (!self.hash.is_empty()).then(|| FolderFile {
            name: self.name.clone(),
            hash: self.hash.clone(),
            shapes: shapes.collect(),
            out: is_out,
        })
    }
}

impl DraftFolder {
    /// The files that give rows to a table, with what each one has.
    pub(crate) fn used(&self, table: usize) -> impl Iterator<Item = (&DraftFile, &FoundArea)> {
        let files = self.files.iter().filter(|file| file.is_used());
        files.filter_map(move |file| Some((file, file.found.get(table)?.as_ref()?)))
    }
}

/// The headers of the tables of a file that a person can see, in an order that does not depend on the file.
type Signature = Vec<Vec<String>>;

/// The first reading of a file, when nobody said anything about it.
struct First {
    /// Its place in the files of the draft.
    at: usize,
    file: FileTables,
    signature: Signature,
}

fn signature(file: &FileTables) -> Signature {
    let is_seen = |sheet: &Option<String>| {
        let mut hidden = file.sheets.iter().filter(|known| known.hidden);
        !hidden.any(|known| known.name == *sheet)
    };
    let tables = file.tables.iter().filter(|table| is_seen(&table.sheet));
    let mut all: Signature = tables
        .map(|table| {
            let mut headers: Vec<String> =
                table.columns.iter().map(|header| plain(header)).collect();
            headers.sort_unstable();
            headers
        })
        .collect();
    all.sort_unstable();
    all
}

/// The value that most have. The first one wins when two have the same number.
fn most<T: PartialEq + Copy>(all: impl Iterator<Item = T>) -> Option<T> {
    let mut counts: Vec<(T, usize)> = Vec::new();
    for one in all {
        match counts.iter_mut().find(|(known, _)| *known == one) {
            Some((_, count)) => *count += 1,
            None => counts.push((one, 1)),
        }
    }
    let best = counts.iter().map(|(_, count)| *count).max()?;
    counts
        .into_iter()
        .find(|(_, count)| *count == best)
        .map(|(one, _)| one)
}

/// Reads a folder and proposes its tables. `follow` changes the tables of the first file as a person decided before.
///
/// # Errors
///
/// When the folder cannot be read, none of its files has a table, or a person stopped it.
pub fn draft(
    run: &Run,
    work: &Work,
    wanted: Wanted<'_>,
    context: Context,
    follow: &mut dyn FnMut(&mut Opened, &mut Draft) -> Result<(), RunError>,
) -> Result<Draft, RunError> {
    let listed = list(wanted.folder)?;
    let mut files = states(run, &listed.files, wanted, context)?;
    let open = |name: &str, format: Option<TextFormat>| {
        let path = wanted.folder.join(name);
        let format = format.map(|read| FileFormat::Text { read });
        let opened = Opened::new(&path, format.as_ref(), context.limits, run.watch())?;
        match opened.format() {
            // A folder is one table, and the lists of two files are not joined.
            FileFormat::Json { .. } => Err(ReadError::Unsupported.into()),
            FileFormat::Text { .. } | FileFormat::Book {} | FileFormat::Database {} => Ok(opened),
        }
    };

    let mut firsts = Vec::new();
    for (at, file) in files
        .iter_mut()
        .enumerate()
        .filter(|(_, file)| file.is_used())
    {
        let read = open(&file.name, wanted.format).and_then(|mut opened| opened.tables(work));
        if let Some(read) = readable(file, read)? {
            firsts.push(First {
                at,
                signature: signature(&read),
                file: read,
            });
        }
    }
    // A database or a JSON file never comes to this place: a folder does not read them.
    let is_book = |first: &First| match first.file.format {
        FileFormat::Text { .. } => false,
        FileFormat::Book {} | FileFormat::Database {} | FileFormat::Json { .. } => true,
    };
    // Text files win a tie.
    let books = firsts.iter().filter(|first| is_book(first)).count();
    let wants_books = books * 2 > firsts.len();
    for first in firsts.iter().filter(|first| is_book(first) != wants_books) {
        files[first.at].state = FileState::Unfit(Unfit::OtherKind);
    }
    firsts.retain(|first| is_book(first) == wants_books);
    let common = most(firsts.iter().map(|first| &first.signature));
    let model = firsts.iter().find(|first| Some(&first.signature) == common);
    let Some(model) = model else {
        let mut reasons = files.iter().filter_map(|file| match file.state {
            FileState::Unfit(Unfit::Read(error)) => Some(error),
            _ => None,
        });
        return Err(reasons.next().unwrap_or(ReadError::NoTable).into());
    };
    let format = format_of(&firsts, model, wanted.format);
    let text = match format {
        FileFormat::Text { read } => Some(read),
        FileFormat::Book {} | FileFormat::Database {} | FileFormat::Json { .. } => None,
    };

    let model_at = model.at;
    let mut opened = open(&files[model_at].name, text)?;
    let mut first = Draft::new(work, opened.tables(work)?, context.this_year)?;
    first.known = wanted.known.clone();
    follow(&mut opened, &mut first)?;
    let mut areas = areas_of(&first)?;
    files[model_at].found = areas
        .iter()
        .zip(&first.tables)
        .map(|((area, _), table)| {
            let mut found = found_in(&first, area, &table.loaded)?;
            found.places.resize(area.columns.len(), None);
            Ok(Some(found))
        })
        .collect::<Result<_, RunError>>()?;
    let asked: Vec<(&Area, Option<Twin>)> =
        areas.iter().map(|(area, twin)| (area, *twin)).collect();
    for first in firsts.iter().filter(|first| first.at != model_at) {
        let file = &mut files[first.at];
        let read = open(&file.name, text)
            .map(Opened::in_folder)
            .and_then(|mut opened| {
                let placed = opened.areas(work, &asked)?;
                Ok((opened.letters(), placed))
            });
        let Some((letters, placed)) = readable(file, read)? else {
            continue;
        };
        if !letters.fit {
            file.state = FileState::Unfit(Unfit::Letters);
        } else if placed.contains(&Placed::Unclear) {
            file.state = FileState::Unfit(Unfit::Unclear);
        } else {
            file.found = placed.into_iter().map(Placed::found).collect();
        }
    }
    leave_incomplete(&mut files, first.tables.len());
    forget_unused(&mut files, &mut areas, &first);
    describe(&mut files, &firsts, &areas);

    let is_doubtful = firsts.iter().any(|first| {
        let mut tables = first.file.tables.iter();
        tables.any(|table| table.doubts.contains(&AreaDoubt::Letters))
    });
    let mut folder = DraftFolder {
        files,
        others: listed.others,
        unnamed: listed.unnamed,
        model: model_at,
        column: None,
    };
    let headers: Vec<Vec<String>> = areas
        .iter()
        .map(|(area, _)| {
            let columns = area.columns.iter();
            columns.map(|column| column.header.clone()).collect()
        })
        .collect();
    let rows: Vec<RowChoices> = first.tables.iter().map(|table| table.rows).collect();
    leave_other_ways(work, &mut folder, (&headers, &rows), context.this_year)?;
    for (place, table) in first.tables.iter_mut().enumerate() {
        let used: Vec<(&str, &FoundArea)> = folder
            .used(place)
            .map(|(file, found)| (file.name.as_str(), found))
            .collect();
        let mut loaded = merge(work, &headers[place], &used)?.loaded;
        if is_doubtful && !loaded.doubts.contains(&AreaDoubt::Letters) {
            loaded.doubts.push(AreaDoubt::Letters);
            loaded.doubts.sort_unstable();
        }
        // A question that a person closed for the first file is closed for all of them.
        let closed = table
            .loaded
            .doubts
            .iter()
            .filter(|doubt| !table.open.contains(doubt));
        let closed: Vec<AreaDoubt> = closed.copied().collect();
        *table = DraftTable {
            columns: study(work, &loaded, table.rows, context.this_year)?,
            open: loaded
                .doubts
                .iter()
                .filter(|doubt| !closed.contains(doubt))
                .copied()
                .collect(),
            rows: table.rows,
            loaded,
        };
    }
    let used = folder.files.iter().filter(|file| file.is_used());
    first.hash = hash_all(used.map(|file| (file.name.as_str(), file.hash.as_str())));
    first.folder = Some(folder);
    Ok(first)
}

/// What is known about each file before its tables are read.
fn states(
    run: &Run,
    names: &[String],
    wanted: Wanted<'_>,
    context: Context,
) -> Result<Vec<DraftFile>, RunError> {
    let mut hashes: Vec<(&str, String)> = Vec::with_capacity(names.len());
    let mut unread = BTreeMap::new();
    for name in names {
        match hash_of(&wanted.folder.join(name), &context.limits, &run.watch()) {
            Ok(hash) => hashes.push((name, hash)),
            Err(ReadError::Stopped) => return Err(ReadError::Stopped.into()),
            Err(error) => {
                unread.insert(name.as_str(), error);
            }
        }
    }
    let holders: BTreeMap<&str, &str> = once_each(&hashes, wanted.accepted)
        .map(|(name, hash)| (hash, name))
        .collect();
    let known: BTreeMap<&str, &str> = hashes
        .iter()
        .map(|(name, hash)| (*name, hash.as_str()))
        .collect();
    let files = names.iter().map(|name| {
        let Some(hash) = known.get(name.as_str()) else {
            let error = unread
                .get(name.as_str())
                .copied()
                .unwrap_or(ReadError::Unreadable);
            return DraftFile::new(name, "", FileState::Unfit(Unfit::Read(error)));
        };
        let holder = holders.get(hash).filter(|holder| *holder != name);
        let state = match (holder, wanted.choices.get(*hash), wanted.already.get(*hash)) {
            (Some(holder), ..) => FileState::Repeats((*holder).to_owned()),
            (None, Some(false), _) => FileState::Out,
            (None, None, Some(source)) => FileState::Already(*source),
            (None, ..) => FileState::Used,
        };
        DraftFile::new(name, hash, state)
    });
    Ok(files.collect())
}

/// Gives what was read. A problem of the file goes into its state, and every other one ends the work.
fn readable<T>(file: &mut DraftFile, read: Result<T, RunError>) -> Result<Option<T>, RunError> {
    match read {
        Ok(read) => Ok(Some(read)),
        Err(RunError::Read(error)) if error != ReadError::Stopped => {
            file.state = FileState::Unfit(Unfit::Read(error));
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// How to read all files: as the first one, but with the encoding of the files that show one. A file with only plain
/// letters says nothing about the others.
fn format_of(firsts: &[First], model: &First, chosen: Option<TextFormat>) -> FileFormat {
    let FileFormat::Text { read } = model.file.format else {
        return model.file.format.clone();
    };
    if let Some(chosen) = chosen {
        return FileFormat::Text { read: chosen };
    }
    let shown = most(firsts.iter().filter_map(|first| first.file.letters.found));
    let encoding: Encoding = shown.unwrap_or(read.encoding);
    FileFormat::Text {
        read: TextFormat { encoding, ..read },
    }
}

/// Describes the tables of a draft to find them in the other files. The columns that only the project has come at the
/// end.
fn areas_of(draft: &Draft) -> Result<Vec<(Area, Option<Twin>)>, RunError> {
    let mut areas = Vec::with_capacity(draft.tables.len());
    let places: Vec<usize> = (0..draft.tables.len()).collect();
    let earlier = draft.earlier(&draft.known.areas, &places)?;
    for ((place, table), earlier) in draft.tables.iter().enumerate().zip(earlier) {
        let loaded = &table.loaded;
        // The working data remembers where a table is by this number. It says the table, and no recipe has it.
        let name = cache::name("t", &[loaded.source.as_bytes(), &place.to_le_bytes()]);
        let number = name.bytes().fold(0_u32, |number, byte| {
            number.wrapping_mul(16_777_619) ^ u32::from(byte)
        });
        let headers = draft.headers(table).into_iter().zip(0..);
        let mut columns: Vec<AreaColumn> = headers
            .map(|(header, id)| AreaColumn::new(ColumnId(id), header))
            .collect();
        let mut ignored = Vec::new();
        if let Some(earlier) = earlier {
            add_known(&mut columns, draft.known.columns(&earlier.area));
            ignored = earlier.area.ignored;
        }
        let area = Area {
            id: AreaId(number | 0x8000_0000),
            sheet: loaded.sheet.clone(),
            positions: Vec::new(),
            header_rows: loaded.header_rows(),
            columns,
            file: None,
            rows: table.rows,
            open: Vec::new(),
            ignored,
        };
        let twin = found_in(draft, &area, loaded)?.twin;
        areas.push((area, twin));
    }
    Ok(areas)
}

/// Gives the columns of a file the other headers that they have in the project, and adds the ones that it does not
/// have. Other files of the folder can have them.
fn add_known(columns: &mut Vec<AreaColumn>, known: impl Iterator<Item = AreaColumn>) {
    let mut taken: BTreeSet<String> = columns.iter().map(|one| plain(&one.header)).collect();
    for known in known {
        let is_same =
            |column: &AreaColumn| known.is(&column.header) || known.is_like(&column.header);
        let own = columns.iter_mut().find(|column| is_same(column));
        let mut headers: Vec<String> = known.headers().map(str::to_owned).collect();
        headers.retain(|header| taken.insert(plain(header)));
        if let Some(own) = own {
            own.also.extend(headers);
        } else if !headers.is_empty() {
            let id = u32::try_from(columns.len()).unwrap_or(u32::MAX);
            let mut column = AreaColumn::new(ColumnId(id), headers.remove(0));
            column.also = headers;
            columns.push(column);
        }
    }
}

/// Takes away the columns of the project that no file has now.
fn forget_unused(files: &mut [DraftFile], areas: &mut [(Area, Option<Twin>)], model: &Draft) {
    for (place, ((area, _), table)) in areas.iter_mut().zip(&model.tables).enumerate() {
        for column in (model.headers(table).len()..area.columns.len()).rev() {
            let mut used = files.iter().filter(|file| file.is_used());
            let is_there = used.any(|file| {
                let found = file.found.get(place).and_then(Option::as_ref);
                found.is_some_and(|found| found.places.get(column).is_some_and(Option::is_some))
            });
            if is_there {
                continue;
            }
            area.columns.remove(column);
            let found = files
                .iter_mut()
                .filter_map(|file| file.found.get_mut(place));
            for found in found.flatten() {
                if column < found.places.len() {
                    found.places.remove(column);
                }
            }
        }
    }
}

/// Leaves out the files without a table that most files have. A table that only some have is no reason.
fn leave_incomplete(files: &mut [DraftFile], tables: usize) {
    let has = |file: &DraftFile, table: usize| file.found.get(table).is_some_and(Option::is_some);
    let used = files.iter().filter(|file| file.is_used()).count();
    let is_common = |table: &usize| {
        let with = files
            .iter()
            .filter(|file| file.is_used() && has(file, *table));
        with.count() * 2 >= used
    };
    let common: Vec<usize> = (0..tables).filter(is_common).collect();
    for file in files.iter_mut().filter(|file| file.is_used()) {
        let lacks_one = common.iter().any(|table| !has(file, *table));
        if lacks_one || (0..tables).all(|table| !has(file, table)) {
            file.state = FileState::Unfit(Unfit::NoTable);
        }
    }
}

/// Counts what each file gives, and what nobody takes from it.
fn describe(files: &mut [DraftFile], firsts: &[First], areas: &[(Area, Option<Twin>)]) {
    for first in firsts {
        let file = &mut files[first.at];
        let mut taken = 0;
        let (mut lacks, mut more) = (Vec::new(), Vec::new());
        let mut outside: BTreeMap<&Option<String>, u64> = BTreeMap::new();
        for ((area, _), found) in areas.iter().zip(&file.found) {
            let Some(found) = found else { continue };
            taken += 1;
            outside.insert(&found.loaded.sheet, found.outside);
            let columns = area.columns.iter().zip(&found.places);
            let gone = columns.filter(|(_, place)| place.is_none());
            lacks.extend(gone.map(|(column, _)| column.header.clone()));
            let headers = found.loaded.columns.iter().enumerate();
            let new = headers.filter(|(place, _)| !found.places.contains(&Some(*place)));
            let new = new.filter(|(_, header)| !area.ignores(header));
            more.extend(new.map(|(_, header)| header.clone()));
            file.rows += found.data_rows();
        }
        file.outside = outside.values().sum();
        file.others = first.file.tables.len().saturating_sub(taken);
        file.lacks = lacks;
        file.more = more;
    }
}

/// How the values of a column in one file have to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    DayFirst,
    MonthFirst,
    Comma,
    Point,
}

/// The way that the values of a file prove. Values that can be read in two ways prove nothing, and a file that proves
/// both ways is a question about the column and not about the file.
fn way(study: &ColumnStudy) -> Option<Way> {
    let one = |first: u64, second: u64, ways: (Way, Way)| match (first > 0, second > 0) {
        (true, false) => Some(ways.0),
        (false, true) => Some(ways.1),
        _ => None,
    };
    let (dates, numbers) = (&study.summary.dates, &study.summary.numbers);
    match study.guess.reading {
        Reading::Date { .. } | Reading::DateTime { .. } => one(
            dates.only_day_first,
            dates.only_month_first,
            (Way::DayFirst, Way::MonthFirst),
        ),
        Reading::Integer { .. } | Reading::Decimal { .. } => one(
            numbers.only_comma,
            numbers.only_point,
            (Way::Comma, Way::Point),
        ),
        Reading::Text | Reading::Time | Reading::Boolean { .. } => None,
    }
}

/// Leaves out the files that prove another way than most. One column has one way to be read, so together one part of
/// the values would be wrong.
fn leave_other_ways(
    work: &Work,
    folder: &mut DraftFolder,
    (headers, rows): (&[Vec<String>], &[RowChoices]),
    this_year: u16,
) -> Result<(), RunError> {
    for (table, (headers, rows)) in headers.iter().zip(rows).enumerate() {
        let mut ways: Vec<(usize, Vec<Option<Way>>)> = Vec::new();
        for (at, file) in folder
            .files
            .iter()
            .enumerate()
            .filter(|(_, file)| file.is_used())
        {
            let Some(Some(found)) = file.found.get(table) else {
                continue;
            };
            let studies = study(work, &found.loaded, *rows, this_year)?;
            let own = found
                .places
                .iter()
                .map(|place| way(studies.get((*place)?)?));
            ways.push((at, own.collect()));
        }
        for (column, header) in headers.iter().enumerate() {
            let own = |ways: &[Option<Way>]| ways.get(column).copied().flatten();
            let of_used = |at: usize| folder.files[at].is_used();
            let shown = ways.iter().filter(|(at, _)| of_used(*at));
            let Some(common) = most(shown.filter_map(|(_, ways)| own(ways))) else {
                continue;
            };
            for (at, ways) in &ways {
                if own(ways).is_none_or(|way| way == common) {
                    continue;
                }
                match &mut folder.files[*at].state {
                    FileState::Unfit(Unfit::OtherWay(columns)) => columns.push(header.clone()),
                    state => *state = FileState::Unfit(Unfit::OtherWay(vec![header.clone()])),
                }
            }
        }
    }
    Ok(())
}
