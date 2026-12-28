//! From the tables of a file to a proposal in the recipe: a source, its tables, and a type for each column.
//!
//! A guess that is not sure becomes an open question in the recipe, and a run waits for its answer.

use crate::RunError;
use crate::files::{
    FileTables, FoundArea, Letters, Loaded, SheetInfo, SheetTables, found_in, note_area, read_note,
    remember, write_note,
};
use crate::folder::DraftFolder;
use crate::join::{self, Target};
use ds_engine::column::{SourceColumn, different};
use ds_engine::{Work, cache};
use ds_import::LeftOut;
use ds_model::{ColumnGuess, ColumnProfile, ColumnQuestion, ColumnSummary, guess_columns};
use ds_recipe::about::About;
use ds_recipe::check::limits;
use ds_recipe::ids::{AreaId, ColumnId, SourceId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::{FolderFile, Value};
use ds_recipe::reading::Reading;
use ds_recipe::recipe::{
    Action, Area, AreaColumn, AreaDoubt, Existing, FileFormat, Input, InputColumn, Misfits, Recipe,
    RowChoice, RowChoices, Source, Step, Table, TypeChoice,
};
use ds_recipe::words::{is_blank, plain};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::mem::discriminant;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

/// Keeps a value in the private part and gives its id.
pub type Keep<'a> = dyn FnMut(Value) -> Result<ValueId, RunError> + 'a;

/// A column of a file with what its values show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnStudy {
    /// What the values show.
    pub summary: ColumnSummary,
    /// What the app proposes.
    pub guess: ColumnGuess,
}

impl ColumnStudy {
    /// Adds the study of the same column in another file. The first proposal stays, and the questions come together.
    pub fn join(&mut self, other: &Self) {
        self.summary.join(&other.summary);
        for word in &other.guess.missing {
            if !self.guess.missing.contains(word) {
                self.guess.missing.push(word.clone());
            }
        }
        for question in &other.guess.questions {
            let is_known = |known: &ColumnQuestion| match (known, question) {
                (ColumnQuestion::MissingWord(known), ColumnQuestion::MissingWord(word)) => {
                    known == word
                }
                _ => discriminant(known) == discriminant(question),
            };
            if !self.guess.questions.iter().any(is_known) {
                self.guess.questions.push(question.clone());
            }
        }
        for warning in &other.guess.warnings {
            let mut known = self.guess.warnings.iter_mut();
            match known.find(|known| discriminant(*known) == discriminant(warning)) {
                Some(known) => known.add(*warning),
                None => self.guess.warnings.push(*warning),
            }
        }
    }
}

/// Looks at the values of all columns of a table, without the rows that are not data. The year of today says what a year
/// with two digits can mean. The working data remembers the result, so the evidence is there after a restart.
///
/// # Errors
///
/// When the work was stopped, or the engine fails.
pub fn study(
    work: &Work,
    loaded: &Loaded,
    choices: RowChoices,
    this_year: u16,
) -> Result<Vec<ColumnStudy>, RunError> {
    let decided = serde_json::to_vec(&(choices, this_year, &loaded.numbers))
        .map_err(|_| RunError::Unknown)?;
    let note = cache::name("p", &[loaded.source.as_bytes(), &decided]);
    if let Some(known) = read_note(work, &note)? {
        return Ok(known);
    }
    let profiles = profiles(work, loaded, choices)?;
    let named: Vec<(&str, &ColumnProfile)> = loaded
        .columns
        .iter()
        .map(String::as_str)
        .zip(&profiles)
        .collect();
    let guesses = guess_columns(&named, this_year);
    let studied: Vec<ColumnStudy> = profiles
        .iter()
        .zip(guesses)
        .map(|(profile, guess)| ColumnStudy {
            summary: ColumnSummary::of(profile),
            guess,
        })
        .collect();
    write_note(work, &note, &studied)?;
    Ok(studied)
}

/// Counts the values of each column. The columns do not depend on each other, so the threads share them.
fn profiles(
    work: &Work,
    loaded: &Loaded,
    choices: RowChoices,
) -> Result<Vec<ColumnProfile>, RunError> {
    let columns = loaded.columns.len();
    let next = AtomicUsize::new(0);
    let some = |work: &Work| -> Result<Vec<(usize, ColumnProfile)>, RunError> {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            if index >= columns {
                return Ok(done);
            }
            work.check()?;
            let column = SourceColumn {
                table: &loaded.source,
                shape: loaded.shape(),
                index,
            };
            let mut profile = ColumnProfile::of_table(columns);
            different(work, column, choices, |text, stored, rows| {
                profile.add_many(text, stored, rows);
            })?;
            let shown = loaded.numbers.get(index).copied().unwrap_or_default();
            profile.numbers.shown_scale = shown.decimals();
            done.push((index, profile));
        }
    };
    let helpers = (1..work.threads().min(columns))
        .map(|_| work.helper())
        .collect::<Result<Vec<_>, _>>()?;
    let mut all = thread::scope(|scope| {
        let some = &some;
        let threads: Vec<_> = helpers
            .into_iter()
            .map(|helper| scope.spawn(move || some(&helper)))
            .collect();
        // After an error, the other threads do not start another column.
        let mut all = some(work).inspect_err(|_| next.store(columns, Ordering::Relaxed))?;
        for thread in threads {
            all.extend(thread.join().map_err(|_| RunError::Unknown)??);
        }
        Ok::<_, RunError>(all)
    })?;
    all.sort_by_key(|&(index, _)| index);
    Ok(all.into_iter().map(|(_, profile)| profile).collect())
}

/// A table of a file that is not in the recipe yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftTable {
    /// The table in the working data.
    pub loaded: Loaded,
    /// The decisions about its rows.
    pub rows: RowChoices,
    /// What nobody answered yet.
    pub open: Vec<AreaDoubt>,
    /// Its columns.
    pub columns: Vec<ColumnStudy>,
}

impl DraftTable {
    /// Studies a table with the decisions that the app proposes.
    ///
    /// # Errors
    ///
    /// As [`study`].
    pub fn new(work: &Work, loaded: Loaded, this_year: u16) -> Result<Self, RunError> {
        let rows = RowChoices::PROPOSED;
        Ok(Self {
            columns: study(work, &loaded, rows, this_year)?,
            open: loaded.doubts.clone(),
            rows,
            loaded,
        })
    }

    /// Answers a question about the table. When other rows are data now, the columns are studied again.
    ///
    /// # Errors
    ///
    /// As [`study`].
    pub fn answer(
        &mut self,
        work: &Work,
        doubt: AreaDoubt,
        choice: RowChoice,
        this_year: u16,
    ) -> Result<(), RunError> {
        let mut rows = self.rows;
        rows.answer(doubt, choice);
        self.choose(work, rows, this_year)?;
        self.open.retain(|open| *open != doubt);
        Ok(())
    }

    /// Takes the decisions of an earlier reading of the same table. A question that is closed there stays closed.
    ///
    /// # Errors
    ///
    /// As [`study`].
    pub fn follow(
        &mut self,
        work: &Work,
        rows: RowChoices,
        open: &[AreaDoubt],
        this_year: u16,
    ) -> Result<(), RunError> {
        self.choose(work, rows, this_year)?;
        self.open.retain(|doubt| open.contains(doubt));
        Ok(())
    }

    fn choose(&mut self, work: &Work, rows: RowChoices, this_year: u16) -> Result<(), RunError> {
        if rows != self.rows {
            self.columns = study(work, &self.loaded, rows, this_year)?;
            self.rows = rows;
        }
        Ok(())
    }
}

/// A file that is not in the recipe yet. Everything slow is done here, and [`Draft::add`] is short.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    /// The SHA-256 of the content.
    pub hash: String,
    /// How the file was read.
    pub format: FileFormat,
    /// What its letters show.
    pub letters: Letters,
    /// The sheets, with the rows that no table took.
    pub sheets: Vec<SheetInfo>,
    /// The tables. In a folder, each one has the rows of all files, and its last column is the name of the file.
    pub tables: Vec<DraftTable>,
    /// What a database has and nobody reads.
    pub left_out: Vec<LeftOut>,
    /// The files, when it is a folder.
    pub folder: Option<DraftFolder>,
    /// What the project has of it, when it is read again.
    pub known: KnownSource,
}

/// What a project has of a file that is read again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownSource {
    /// The tables of the file.
    pub areas: Vec<Area>,
    /// Headers that a person wants now as columns of these tables.
    pub wanted: Vec<(AreaId, String)>,
}

impl KnownSource {
    /// True when nobody wants this column of a sheet.
    pub(crate) fn ignores(&self, sheet: Option<&str>, header: &str) -> bool {
        let areas = self.areas.iter();
        let mut areas = areas.filter(|area| area.sheet.as_deref() == sheet);
        areas.clone().any(|area| area.ignores(header))
            && !areas.any(|area| self.columns(area).any(|column| column.is(header)))
    }

    /// The columns of a table, with the ones that a person wants now.
    pub(crate) fn columns(&self, area: &Area) -> impl Iterator<Item = AreaColumn> {
        let wanted = self.wanted.iter().filter(|(id, _)| *id == area.id);
        // Only the headers of the new ones matter here. They get their ids in the recipe.
        let wanted = wanted.map(|(_, header)| AreaColumn::new(ColumnId(0), header.clone()));
        area.columns.iter().cloned().chain(wanted)
    }
}

/// A table of a draft that a person wants, with its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// Its place in the draft.
    pub table: usize,
    /// The name that it gets, or a similar one when another table has it.
    pub name: String,
    /// The table of the project that takes its rows, or nothing for a new one.
    pub into: Option<TableId>,
}

/// What a file became in the recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    /// The source.
    pub source: SourceId,
    /// The tables that took rows, each with the table of the file.
    pub tables: Vec<(TableId, AreaId, FoundArea)>,
    /// The files, when it is a folder.
    pub folder: Option<Vec<FolderFile>>,
}

impl Draft {
    /// Studies the tables of a file.
    ///
    /// # Errors
    ///
    /// As [`study`].
    pub fn new(work: &Work, file: FileTables, this_year: u16) -> Result<Self, RunError> {
        let tables = file.tables.into_iter();
        Ok(Self {
            tables: tables
                .map(|loaded| DraftTable::new(work, loaded, this_year))
                .collect::<Result<_, _>>()?,
            hash: file.hash,
            format: file.format,
            letters: file.letters,
            sheets: file.sheets,
            left_out: file.left_out,
            folder: None,
            known: KnownSource::default(),
        })
    }

    /// The places of the columns of a table that the project reads: all, without the ones that a person never wants. In
    /// a folder, the last one is the name of the file.
    pub(crate) fn places(&self, loaded: &Loaded) -> Vec<usize> {
        let sheet = loaded.sheet.as_deref();
        let headers = loaded.columns.iter().enumerate();
        headers
            .filter(|(_, header)| !self.known.ignores(sheet, header))
            .map(|(place, _)| place)
            .collect()
    }

    /// The columns that the files have for a table, each with its place. The name of the file is not one of them, and
    /// also not a column that a person never wants.
    #[must_use]
    pub fn columns<'a>(&self, table: &'a DraftTable) -> Vec<(usize, &'a str)> {
        let mut places = self.places(&table.loaded);
        if self.folder.is_some() {
            places.pop();
        }
        let columns = &table.loaded.columns;
        let places = places.into_iter();
        places
            .map(|place| (place, columns[place].as_str()))
            .collect()
    }

    /// The headers of [`Draft::columns`].
    #[must_use]
    pub fn headers(&self, table: &DraftTable) -> Vec<String> {
        let columns = self.columns(table).into_iter();
        columns.map(|(_, header)| header.to_owned()).collect()
    }

    /// Takes other tables for a sheet, after a person said where they start.
    ///
    /// # Errors
    ///
    /// As [`study`].
    pub fn replace(
        &mut self,
        work: &Work,
        sheet: Option<&str>,
        found: SheetTables,
        this_year: u16,
    ) -> Result<(), RunError> {
        let is_here = |name: &Option<String>| name.as_deref() == sheet;
        let mut sheets = self.sheets.iter_mut();
        let known = sheets.find(|known| is_here(&known.name));
        let known = known.ok_or(RunError::Unknown)?;
        let tables = found.tables.into_iter();
        let new = tables
            .map(|loaded| DraftTable::new(work, loaded, this_year))
            .collect::<Result<Vec<_>, _>>()?;
        known.outside = found.outside;
        let place = self
            .tables
            .iter()
            .position(|table| is_here(&table.loaded.sheet));
        self.tables.retain(|table| !is_here(&table.loaded.sheet));
        let place = place.unwrap_or(self.tables.len());
        self.tables.splice(place..place, new);
        Ok(())
    }

    /// The tables that the app proposes, with their names. A table of a hidden sheet is not one of them.
    #[must_use]
    pub fn proposed(&self, file_name: &str) -> Vec<Chosen> {
        let is_hidden = |table: &DraftTable| {
            let sheet = &table.loaded.sheet;
            self.sheets
                .iter()
                .any(|known| known.hidden && known.name == *sheet)
        };
        let tables = self.tables.iter().enumerate();
        let mut chosen: Vec<Chosen> = tables
            .filter(|(_, table)| !is_hidden(table))
            .map(|(place, table)| Chosen {
                table: place,
                name: table
                    .loaded
                    .sheet
                    .as_deref()
                    .unwrap_or(file_name)
                    .to_owned(),
                into: None,
            })
            .collect();
        // The only sheet of a workbook often has a name that says nothing. A table of a database has a real one.
        let is_database = matches!(self.format, FileFormat::Database {});
        if let ([only], false) = (&mut chosen[..], is_database) {
            file_name.clone_into(&mut only.name);
        }
        chosen
    }

    /// Adds the file to a recipe. A chosen table becomes a new one, or it goes into a table of the project. With
    /// `again`, the file takes the place of that source: a table that was there keeps its ids, and so its steps.
    ///
    /// # Errors
    ///
    /// When a table still needs an answer about its header, or a value or a note cannot be kept. The recipe can then
    /// have a part of the file, so the caller works on a copy.
    pub fn add(
        &self,
        work: &Work,
        target: &mut Target<'_, '_>,
        file_name: &str,
        chosen: &[Chosen],
        again: Option<SourceId>,
    ) -> Result<Added, RunError> {
        let place = match again {
            Some(id) => {
                let mut sources = target.recipe.sources.iter();
                let place = sources.position(|source| source.id == id);
                place.ok_or(RunError::Unknown)?
            }
            None => add_source(target.recipe, file_name, self.format.clone()),
        };
        target.recipe.sources[place].format = self.format.clone();
        target.recipe.sources[place].folder = self.folder.is_some();
        let file_column = self
            .folder
            .as_ref()
            .and_then(|folder| folder.column.as_deref());
        let places: Vec<usize> = chosen.iter().map(|chosen| chosen.table).collect();
        let mut earlier = self
            .earlier(&target.recipe.sources[place].areas, &places)?
            .into_iter();
        let mut tables = Vec::with_capacity(chosen.len());
        for Chosen { table, name, into } in chosen {
            let draft = self.tables.get(*table).ok_or(RunError::Unknown)?;
            if draft.open.contains(&AreaDoubt::Header) {
                return Err(RunError::NeedsHeader);
            }
            let mut area = self.area(target.recipe, draft);
            area.ignored = self.left_out(*table, &area);
            let mut users: Vec<TableId> = into.iter().copied().collect();
            if let Some(old) = earlier.next().flatten() {
                join::replace(target.recipe, &old, &mut area, file_column.is_some());
                users = join::users(target.recipe, area.id);
            } else {
                target.recipe.sources[place].areas.push(area.clone());
            }
            let mut columns = area.columns.clone();
            if let (Some(id), Some(name)) = (area.file, file_column) {
                let header = name.to_owned();
                columns.push(AreaColumn::new(id, header));
            }
            let places = self.places(&draft.loaded).into_iter();
            let studies: Vec<ColumnStudy> = places
                .filter_map(|place| draft.columns.get(place).cloned())
                .collect();
            for user in &users {
                join::join(target, *user, (area.id, &columns), &studies)?;
            }
            let id = match users.first() {
                Some(user) => *user,
                None => {
                    let guesses = studies.iter().map(|column| &column.guess);
                    let from = (area.id, &columns[..]);
                    add_table(target.recipe, target.keep, name, from, guesses)?
                }
            };
            let found = if self.folder.is_some() {
                found_in(self, &area, &draft.loaded)?
            } else {
                remember(work, self, &area, &draft.loaded)?
            };
            tables.push((id, area.id, found));
        }
        let mut folder = None;
        if let Some(draft) = &self.folder {
            let areas = tables.iter().zip(chosen);
            let areas: Vec<(AreaId, usize)> = areas
                .map(|((_, area, _), chosen)| (*area, chosen.table))
                .collect();
            let source = &target.recipe.sources[place];
            self.note_folder(work, draft, source, &areas)?;
            let files = draft.files.iter();
            folder = Some(files.filter_map(|file| file.remembered(&areas)).collect());
        }
        Ok(Added {
            source: target.recipe.sources[place].id,
            tables,
            folder,
        })
    }

    /// Remembers the tables of each file and of all of them together, so that nobody opens the files again.
    fn note_folder(
        &self,
        work: &Work,
        folder: &DraftFolder,
        source: &Source,
        areas: &[(AreaId, usize)],
    ) -> Result<(), RunError> {
        for (id, table) in areas {
            let mut known = source.areas.iter();
            let area = known.find(|area| area.id == *id).ok_or(RunError::Unknown)?;
            let draft = self.tables.get(*table).ok_or(RunError::Unknown)?;
            let all = found_in(self, area, &draft.loaded)?;
            note_area(work, &self.hash, &self.format, area, &all)?;
            for (file, found) in folder.used(*table) {
                note_area(work, &file.hash, &self.format, area, found)?;
            }
        }
        Ok(())
    }

    /// The headers that the project does not read: the ones that a person never wants, and the ones that only some
    /// files of a folder have. The person saw them before the files were added, so they are no news later.
    fn left_out(&self, table: usize, area: &Area) -> Vec<String> {
        let known = area.columns.iter().map(|column| plain(&column.header));
        let mut seen: BTreeSet<String> = known.collect();
        let headers: Vec<&String> = if let Some(folder) = &self.folder {
            let files = folder.used(table);
            let headers = files.flat_map(|(_, found)| {
                let headers = found.loaded.columns.iter().enumerate();
                headers.filter(|(place, _)| !found.places.contains(&Some(*place)))
            });
            headers.map(|(_, header)| header).collect()
        } else {
            let tables = self.tables.get(table).into_iter();
            tables.flat_map(|table| &table.loaded.columns).collect()
        };
        headers
            .into_iter()
            .filter(|header| !is_blank(header) && header.chars().count() <= limits::NAME)
            .filter(|header| seen.insert(plain(header)))
            .take(limits::COLUMNS)
            .cloned()
            .collect()
    }

    /// The table of the recipe for a table of the draft.
    fn area(&self, recipe: &mut Recipe, draft: &DraftTable) -> Area {
        let loaded = &draft.loaded;
        let id = AreaId(recipe.take_id());
        let headers = self.headers(draft).into_iter();
        let columns: Vec<AreaColumn> = headers
            .map(|header| AreaColumn::new(ColumnId(recipe.take_id()), header))
            .collect();
        let places = self.places(loaded).into_iter().zip(&columns);
        let positions = places.filter(|(place, _)| loaded.links.positions.contains(place));
        Area {
            id,
            sheet: loaded.sheet.clone(),
            header_rows: loaded.header_rows(),
            positions: positions.map(|(_, column)| column.id).collect(),
            columns,
            rows: draft.rows,
            file: self.folder.as_ref().map(|_| ColumnId(recipe.take_id())),
            open: draft.open.clone(),
            ignored: Vec::new(),
        }
    }

    /// For some tables of the draft, the table of the project that each one replaces.
    pub(crate) fn earlier(
        &self,
        areas: &[Area],
        tables: &[usize],
    ) -> Result<Vec<Option<join::Earlier>>, RunError> {
        let tables = tables.iter().map(|place| self.tables.get(*place));
        let tables: Option<Vec<&DraftTable>> = tables.collect();
        let tables: Vec<join::Reread> = tables
            .ok_or(RunError::Unknown)?
            .into_iter()
            .map(|table| {
                let loaded = &table.loaded;
                let sheets = self.tables.iter().map(|table| &table.loaded.sheet);
                join::Reread {
                    sheet: &loaded.sheet,
                    headers: self.headers(table),
                    // A column that a person wants as a new one is never another name of an earlier one.
                    is_only: self.known.wanted.is_empty()
                        && sheets.filter(|sheet| **sheet == loaded.sheet).count() == 1,
                }
            })
            .collect();
        Ok(join::pairs(areas, &tables))
    }
}

/// Adds a source without tables, with a name that no other source has. It gives its place in the recipe.
fn add_source(recipe: &mut Recipe, name: &str, format: FileFormat) -> usize {
    let mut names = Names::default();
    recipe
        .sources
        .iter()
        .for_each(|source| names.take(&source.name));
    let source = Source {
        id: SourceId(recipe.take_id()),
        name: names.make(name),
        format,
        folder: false,
        areas: Vec::new(),
    };
    recipe.sources.push(source);
    recipe.sources.len() - 1
}

/// Adds a table with the rows of one table of a file, and the proposed types as its first steps. It gives the new table.
///
/// # Errors
///
/// When a value cannot be kept.
fn add_table<'g>(
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    name: &str,
    (area, columns): (AreaId, &[AreaColumn]),
    guesses: impl Iterator<Item = &'g ColumnGuess>,
) -> Result<TableId, RunError> {
    let mut names = Names::default();
    recipe
        .tables
        .iter()
        .for_each(|table| names.take(&table.name));
    let name = names.make(name);
    let mut names = Names::default();
    let id = TableId(recipe.take_id());
    let columns: Vec<InputColumn> = columns
        .iter()
        .map(|column| InputColumn {
            id: ColumnId(recipe.take_id()),
            name: names.make(&column.header),
            from: vec![column.id],
        })
        .collect();
    let mut steps = Vec::new();
    for (column, guess) in columns.iter().zip(guesses) {
        steps.extend(steps_of(recipe, keep, column.id, guess)?);
    }
    recipe.tables.push(Table {
        id,
        name,
        input: Input::Areas {
            areas: vec![area],
            columns,
        },
        steps,
        key: None,
        required: Vec::new(),
        notes: Vec::new(),
        refused: Vec::new(),
        existing: Existing::default(),
        about: About::default(),
    });
    Ok(id)
}

/// The steps that a guess about a column needs: the words for a missing value, and the type.
///
/// # Errors
///
/// When a value cannot be kept.
pub fn steps_of(
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    column: ColumnId,
    guess: &ColumnGuess,
) -> Result<Vec<Step>, RunError> {
    let mut steps = Vec::with_capacity(2);
    let is_word = |question: &ColumnQuestion| matches!(question, ColumnQuestion::MissingWord(_));
    // A word can be a question without being proposed. The step then has no words, and it still asks.
    let asks_word = guess.questions.iter().any(is_word);
    if asks_word || !guess.missing.is_empty() {
        steps.push(Step {
            id: StepId(recipe.take_id()),
            off: false,
            open: asks_word,
            action: Action::Missing {
                column,
                words: keep(Value::Texts(guess.missing.clone()))?,
            },
        });
    }
    let open = guess.questions.iter().any(|question| !is_word(question));
    if open || guess.reading != Reading::Text {
        steps.push(Step {
            id: StepId(recipe.take_id()),
            off: false,
            open,
            action: Action::SetType {
                column,
                to: type_choice(&guess.reading, keep)?,
                misfits: Misfits::SetAside,
            },
        });
    }
    Ok(steps)
}

/// The type of a step for a reading.
///
/// # Errors
///
/// When the texts for yes and no cannot be kept.
pub fn type_choice(reading: &Reading, keep: &mut Keep<'_>) -> Result<TypeChoice, RunError> {
    Ok(match reading {
        Reading::Text => TypeChoice::Text {},
        Reading::Integer { mark, unit } => TypeChoice::Integer {
            mark: *mark,
            unit: *unit,
        },
        Reading::Decimal { mark, scale, unit } => TypeChoice::Decimal {
            mark: *mark,
            scale: *scale,
            unit: *unit,
        },
        Reading::Date {
            formats,
            short_years,
        } => TypeChoice::Date {
            formats: formats.clone(),
            short_years: *short_years,
        },
        Reading::DateTime {
            formats,
            short_years,
        } => TypeChoice::DateTime {
            formats: formats.clone(),
            short_years: *short_years,
        },
        Reading::Time => TypeChoice::Time {},
        Reading::Boolean { values: None } => TypeChoice::Boolean { words: None },
        Reading::Boolean {
            values: Some(values),
        } => {
            let texts = std::iter::once(values.yes.clone()).chain(values.no.clone());
            TypeChoice::Boolean {
                words: Some(keep(Value::Texts(texts.collect()))?),
            }
        }
    })
}
