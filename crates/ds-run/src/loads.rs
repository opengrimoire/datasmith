//! The rows of tables that have no key of their own, in a database that keeps its rows.
//!
//! Nothing in such a row says if the database has it already: two equal sales can be two sales. So a run writes down
//! which files it loaded and which rows each one gave. The same file with the same rows is never loaded two times, and
//! in every other case where rows can be there already, a person decides.

use crate::RunError;
use crate::compare::Accepted;
use crate::destination::structure;
use crate::save::{Decision, Files, Finished};
use crate::site::{Before, Site, is_changed};
use crate::tables::Areas;
use ds_engine::Work;
use ds_engine::export::texts;
use ds_engine::prints::{self, ByFile, Chosen, Numbers, Prints, Summary, Writer};
use ds_import::json::PLACE;
use ds_output::OutputError;
use ds_output::sqlite;
use ds_output::table::Table;
use ds_project::runs::{Loaded, LoadedFile, Record, SavedTable};
use ds_recipe::check::{columns_of, made_by};
use ds_recipe::ids::{AreaId, ColumnId, SourceId, TableId};
use ds_recipe::recipe::{
    self, Action, FileFormat, Input, InputColumn, Key, Misfits, Recipe, WithoutPartner,
};
use std::collections::{BTreeMap, BTreeSet};

/// What the runs before put in the tables without a key of their own.
#[derive(Clone, Debug)]
pub(crate) struct Known {
    /// The number of the database, which says that it is the one of these runs.
    pub(crate) number: u32,
    pub(crate) tables: Vec<Loaded>,
}

impl Known {
    fn of(&self, table: TableId) -> Option<&Loaded> {
        self.tables.iter().find(|known| known.table == table)
    }
}

/// True when columns of the table name its rows, so the database says itself which rows it has.
const fn has_own_key(table: &recipe::Table) -> bool {
    matches!(table.key, Some(Key::Columns { .. }))
}

/// The steps that a run does.
fn steps(table: &recipe::Table) -> impl DoubleEndedIterator<Item = &Action> {
    let steps = table.steps.iter().filter(|step| !step.off);
    steps.map(|step| &step.action)
}

/// True when each row of the table comes from one file, and no row of another file changes it. When it is false, a
/// run can only add to the table with columns as its key.
#[must_use]
pub fn has_rows_of_files(table: &recipe::Table) -> bool {
    !steps(table).any(|action| {
        let compares_some =
            matches!(action, Action::Duplicates { columns, .. } if !columns.is_empty());
        action.joins_rows() || compares_some
    })
}

/// The columns that say where a row was: the name of its file, or its position in it. They are not a part of what a row
/// says: the same sale in a corrected file with another name is still the same sale.
fn places_of_rows(recipe: &Recipe, table: &recipe::Table) -> Vec<ColumnId> {
    let wanted = |_: &recipe::Source, area: &recipe::Area| area.places_of_rows().collect();
    // A column that also has something of the row itself says more than the place.
    of_areas(recipe, table, wanted, |from, places| {
        !from.is_empty() && from.iter().all(|column| places.contains(column))
    })
}

/// True when no two rows of the table are equal, because a step keeps only one of them.
fn has_no_copies(recipe: &Recipe, table: &recipe::Table) -> bool {
    // The step also compares the places, so it keeps the same row of two files.
    if !places_of_rows(recipe, table).is_empty() {
        return false;
    }
    // A reference that becomes empty can make two rows equal after the last step.
    let mut relations = recipe.relations.iter();
    if relations.any(|relation| {
        relation.from == table.id && relation.without_partner == Some(WithoutPartner::Empty)
    }) {
        return false;
    }
    let mut last = steps(table).rev().skip_while(|action| {
        let sets_aside = matches!(
            action,
            Action::Rule {
                otherwise: Misfits::SetAside,
                ..
            }
        );
        sets_aside || matches!(action, Action::Filter { .. })
    });
    matches!(last.next(), Some(Action::Duplicates { columns, .. }) if columns.is_empty())
}

/// The first table that can only be made again. Its rows say something about several files, so a new file changes rows
/// that the database has, and no key says which ones. Or its key has the position of a row in its file, and then the
/// same row of a longer file is a new one.
pub(crate) fn needs_key(recipe: &Recipe) -> Option<TableId> {
    let mut tables = recipe.tables.iter();
    let table = tables.find(|table| match &table.key {
        Some(Key::Columns { columns: key }) => {
            let positions = positions(recipe, table);
            key.iter().any(|column| positions.contains(column))
        }
        _ => !has_rows_of_files(table),
    });
    table.map(|table| table.id)
}

/// The columns of a table that have the position of a row in its file, also as a part of their value.
pub(crate) fn positions(recipe: &Recipe, table: &recipe::Table) -> Vec<ColumnId> {
    of_areas(recipe, table, |_, area| area.positions.clone(), has_some)
}

/// True when a step reads one of the columns.
fn has_some(from: &[ColumnId], known: &BTreeSet<ColumnId>) -> bool {
    from.iter().any(|column| known.contains(column))
}

/// The columns that only say where a row was: in its file, or in the list of its parent.
pub(crate) fn places(recipe: &Recipe, table: &recipe::Table) -> Vec<ColumnId> {
    let wanted = |source: &recipe::Source, area: &recipe::Area| {
        let mut places = area.positions.clone();
        if matches!(source.format, FileFormat::Json { .. }) {
            let own = area.columns.iter().filter(|column| column.header == PLACE);
            places.extend(own.map(|column| column.id));
        }
        places
    };
    of_areas(recipe, table, wanted, has_some)
}

/// The columns of a table that come from some columns of its areas. `follows` says if a column that a step makes is
/// one of them too: it gets the columns that the step reads and the ones that are known.
fn of_areas(
    recipe: &Recipe,
    table: &recipe::Table,
    wanted: impl Fn(&recipe::Source, &recipe::Area) -> Vec<ColumnId>,
    follows: impl Fn(&[ColumnId], &BTreeSet<ColumnId>) -> bool,
) -> Vec<ColumnId> {
    // A table that a step made has columns of the other table, with their ids.
    let mut line = vec![table];
    while let Some(Input::Split { table: parent, .. }) = line.last().map(|last| &last.input) {
        let parent = recipe.tables.iter().find(|known| known.id == *parent);
        // A recipe that nobody checked can have a circle.
        let Some(parent) = parent.filter(|_| line.len() <= recipe.tables.len()) else {
            return Vec::new();
        };
        line.push(parent);
    }
    let mut all: BTreeSet<ColumnId> = match line.last().map(|last| &last.input) {
        Some(Input::Areas { areas, columns }) => read_there(recipe, (areas, columns), wanted)
            .into_iter()
            .collect(),
        _ => return Vec::new(),
    };
    for action in line.into_iter().rev().flat_map(steps) {
        if let Action::Copy { .. }
        | Action::Join { .. }
        | Action::Formula { .. }
        | Action::Cut { .. } = action
            && follows(&columns_of(action), &all)
        {
            all.extend(made_by(action).into_iter().map(|made| made.id));
        }
    }
    all.into_iter().collect()
}

/// The columns at the start of a table that come from some columns of its areas.
fn read_there(
    recipe: &Recipe,
    (areas, columns): (&[AreaId], &[InputColumn]),
    wanted: impl Fn(&recipe::Source, &recipe::Area) -> Vec<ColumnId>,
) -> Vec<ColumnId> {
    let known = recipe.sources.iter();
    let known = known.flat_map(|source| source.areas.iter().map(move |area| (source, area)));
    let known = known.filter(|(_, area)| areas.contains(&area.id));
    let found: Vec<ColumnId> = known
        .flat_map(|(source, area)| wanted(source, area))
        .collect();
    let is_found = |column: &&InputColumn| column.from.iter().any(|id| found.contains(id));
    let columns = columns.iter().filter(is_found);
    columns.map(|column| column.id).collect()
}

/// True when the runs before say which files each table without a key of its own has.
pub(crate) fn knows_all(recipe: &Recipe, known: Option<&Known>) -> bool {
    let mut tables = recipe.tables.iter().filter(|table| !has_own_key(table));
    tables.all(|table| {
        let known = known.and_then(|known| known.of(table.id));
        known.is_some_and(|known| known.files.is_some())
    })
}

/// A file that gave rows to a table.
struct File {
    hash: String,
    source: SourceId,
    /// Its name, when it is in a folder.
    name: Option<String>,
    summary: Summary,
}

impl File {
    fn loaded(&self) -> LoadedFile {
        let Summary { rows, high, low } = self.summary;
        LoadedFile {
            hash: self.hash.clone(),
            rows,
            high,
            low,
        }
    }
}

/// The rows of one table, by their file.
struct Load<'a> {
    /// The rows in the order of the table.
    own: Prints<'a>,
    rows: ByFile<'a>,
    /// The columns that are not compared.
    without: Vec<ColumnId>,
    files: Vec<File>,
    has_no_copies: bool,
}

/// The rows that a run found for the tables without a key of their own.
pub(crate) struct Loads<'a> {
    work: &'a Work,
    /// `None` for a table whose steps join rows of several files.
    tables: BTreeMap<TableId, Option<Load<'a>>>,
}

/// The new rows of a table.
pub(crate) struct Choice {
    /// The ones that the database gets.
    pub(crate) rows: Chosen,
    /// The number of the first one.
    pub(crate) first: i64,
}

/// The numbers of the rows of a table in a new database.
pub(crate) struct Numbering {
    /// `None` when all rows get new numbers.
    known: Option<Numbers>,
    /// The first new number.
    first: i64,
    /// The highest number that a row of this table ever had.
    pub(crate) highest: i64,
    /// True when the database had numbers for this table, and no row could keep its own.
    pub(crate) is_new: bool,
}

impl Numbering {
    /// The number of the row at this position.
    pub(crate) fn at(&mut self, position: u64) -> Result<i64, RunError> {
        if let Some(known) = &mut self.known {
            return Ok(known.at(position)?);
        }
        let position = i64::try_from(position).ok();
        let number = position.and_then(|position| self.first.checked_add(position));
        Ok(number.ok_or(OutputError::Value)?)
    }
}

/// The table as the last run left it, when each of its values can be compared with the ones of this run.
fn as_before(table: &Table, last: &SavedTable, site: Site<'_>) -> Option<Table> {
    let now = structure(std::slice::from_ref(table), site);
    let now = &now.first()?.columns;
    if now.len() != last.columns.len() {
        return None;
    }
    let mut before = table.clone();
    before.name.clone_from(&last.name);
    before.generated.clone_from(&last.generated);
    for (column, now) in before.columns.iter_mut().zip(now) {
        let mut known = last.columns.iter();
        let known = known.find(|known| known.column == now.column)?;
        if (known.kind, &known.stored) != (now.kind, &now.stored) {
            return None;
        }
        column.name.clone_from(&known.name);
    }
    Some(before)
}

impl<'a> Loads<'a> {
    /// Finds the file of each row.
    pub(crate) fn new(
        work: &'a Work,
        recipe: &Recipe,
        areas: &Areas,
        read: &Files,
        (described, finished): (&[Table], &BTreeMap<TableId, Finished>),
    ) -> Result<Self, RunError> {
        prints::remove(work)?;
        let mut tables = BTreeMap::new();
        for described in described.iter().filter(|table| !table.has_own_key()) {
            let mut known = recipe.tables.iter();
            let table = known.find(|table| table.id == described.id);
            let table = table.ok_or(RunError::Unknown)?;
            let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
            let load = if has_rows_of_files(table) {
                Some(load(work, (recipe, table, described), areas, read, ready)?)
            } else {
                None
            };
            tables.insert(table.id, load);
        }
        Ok(Self { work, tables })
    }

    /// The rows of tables that get new numbers in each run.
    pub(crate) const fn without_files(work: &'a Work) -> Self {
        Self {
            work,
            tables: BTreeMap::new(),
        }
    }

    /// True when every table has a key of its own.
    pub(crate) fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// Chooses the numbers of all rows for a new database that takes the place of another one. A row that is equal to
    /// one of the old database keeps its number, because other programs can know it.
    pub(crate) fn number(
        &self,
        site: Site<'_>,
        (described, finished): (&[Table], &BTreeMap<TableId, Finished>),
        (last, known): (Option<&Record>, Option<&Known>),
    ) -> Result<BTreeMap<TableId, Numbering>, RunError> {
        let mut all = BTreeMap::new();
        let mut open = None;
        for table in described.iter().filter(|table| table.generated.is_some()) {
            let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
            let rows = i64::try_from(ready.count.rows).map_err(|_| OutputError::Value)?;
            let mut before = last.iter().flat_map(|last| &last.structure);
            let before = before.find(|before| before.table == table.id);
            let before = before.and_then(|before| Some((before, before.generated.as_ref()?)));
            let Some(((before, column), known)) = before.zip(known) else {
                let (known, is_new) = (None, false);
                all.insert(
                    table.id,
                    Numbering {
                        known,
                        first: 1,
                        highest: rows,
                        is_new,
                    },
                );
                continue;
            };
            let database = match &mut open {
                Some(database) => database,
                None => open.insert(site.before()?),
            };
            let highest = database.highest(&before.name, column)?;
            let highest = highest.max(known.of(table.id).map_or(0, |known| known.highest));
            let first = highest.checked_add(1).ok_or(OutputError::Value)?;
            let numbers = match as_before(table, before, site) {
                Some(before) => self.known_numbers(database, (table, &before), ready, first)?,
                None => None,
            };
            let new = numbers.as_ref().map(Numbers::new_rows);
            let new = new.map_or(Ok(rows), i64::try_from);
            let new = new.map_err(|_| OutputError::Value)?;
            all.insert(
                table.id,
                Numbering {
                    is_new: numbers.is_none() && rows > 0,
                    known: numbers,
                    first,
                    highest: highest.checked_add(new).ok_or(OutputError::Value)?,
                },
            );
        }
        if let Some(database) = open {
            database.leave();
        }
        Ok(all)
    }

    /// The numbers of the rows that the old database has too. `None` when somebody changed its columns.
    fn known_numbers(
        &self,
        database: &mut Before,
        (table, before): (&Table, &Table),
        ready: &Finished,
        first: i64,
    ) -> Result<Option<Numbers>, RunError> {
        let load = self.tables.get(&table.id).and_then(Option::as_ref);
        let without = load.map_or(&[][..], |load| &load.without);
        let there = match there(self.work, database, before, without) {
            Err(error) if is_changed(&error) => return Ok(None),
            there => there?,
        };
        let own = match load {
            Some(load) => load.own.clone(),
            None => own(self.work, table, without, ready)?,
        };
        Ok(own.numbers(&there, first)?)
    }

    /// What a new database has.
    pub(crate) fn all(&self, numbering: &BTreeMap<TableId, Numbering>) -> Vec<Loaded> {
        let tables = self.tables.iter().map(|(id, load)| {
            let files = load.as_ref();
            Loaded {
                table: *id,
                files: files.map(|load| load.files.iter().map(File::loaded).collect()),
                highest: numbering.get(id).map_or(0, |numbering| numbering.highest),
            }
        });
        tables.collect()
    }

    /// Chooses the rows that the database does not have yet, or asks.
    pub(crate) fn choose(
        &self,
        before: &mut Before,
        described: &[Table],
        known: Option<&Known>,
        accepted: &Accepted,
    ) -> Result<Result<BTreeMap<TableId, Choice>, Decision>, RunError> {
        let mut choices = BTreeMap::new();
        for table in described {
            let Some(load) = self.tables.get(&table.id) else {
                continue;
            };
            let known = known.ok_or(RunError::Unknown)?;
            let load = load.as_ref().ok_or(RunError::Unknown)?;
            let last = known.of(table.id).ok_or(RunError::Unknown)?;
            let there = there(self.work, before, table, &load.without)?;
            let counts = load.rows.there(&there)?;
            let mut all = Vec::new();
            let mut new = Vec::new();
            for (place, (file, there)) in load.files.iter().zip(counts).enumerate() {
                let mut loaded = last.files.iter().flatten();
                let loaded = loaded.find(|loaded| loaded.hash == file.hash);
                if loaded == Some(&file.loaded()) {
                    continue;
                }
                match answer(load, file, there, loaded.is_some()) {
                    Answer::All => all.push(place),
                    Answer::New => new.push(place),
                    Answer::Asks => {
                        let decision = Decision::RowsThere {
                            table: table.id,
                            source: file.source,
                            name: file.name.clone(),
                            rows: file.summary.rows,
                            there,
                            was_loaded: loaded.is_some(),
                            can_repeat: !load.has_no_copies,
                            hash: digest(file, known.number),
                        };
                        if accepted.has_left(&decision) {
                            new.push(place);
                        } else if let Some(decision) = accepted.open(decision) {
                            return Ok(Err(decision));
                        } else {
                            all.push(place);
                        }
                    }
                }
            }
            let rows = load.rows.choose(&there, &all, &new)?;
            let highest = there.highest()?.unwrap_or_default().max(last.highest);
            let end = i64::try_from(rows.rows()).ok();
            // The numbers end before the last one that a database can have.
            end.and_then(|rows| highest.checked_add(rows)?.checked_add(1))
                .ok_or(OutputError::Value)?;
            let first = highest + 1;
            choices.insert(table.id, Choice { rows, first });
        }
        Ok(Ok(choices))
    }

    /// What the database has after a run that added the chosen rows.
    pub(crate) fn after(
        &self,
        known: Option<&Known>,
        choices: &BTreeMap<TableId, Choice>,
    ) -> Result<Vec<Loaded>, RunError> {
        let tables = self.tables.iter().map(|(id, load)| {
            let before = known.and_then(|known| known.of(*id)?.files.as_ref());
            let load = load.as_ref().ok_or(RunError::Unknown)?;
            let choice = choices.get(id).ok_or(RunError::Unknown)?;
            let mut files = before.ok_or(RunError::Unknown)?.clone();
            files.retain(|known| load.files.iter().all(|file| file.hash != known.hash));
            files.extend(load.files.iter().map(File::loaded));
            let rows = i64::try_from(choice.rows.rows()).map_err(|_| OutputError::Value)?;
            Ok(Loaded {
                table: *id,
                files: Some(files),
                highest: choice.first - 1 + rows,
            })
        });
        tables.collect()
    }

    /// Removes what the run only needed to compare.
    pub(crate) fn close(self) -> Result<(), RunError> {
        Ok(prints::remove(self.work)?)
    }
}

/// What happens with the rows of a file that was not loaded with exactly these rows.
enum Answer {
    All,
    /// Only the ones that the database does not have.
    New,
    Asks,
}

const fn answer(load: &Load<'_>, file: &File, there: u64, was_loaded: bool) -> Answer {
    if load.has_no_copies {
        // The table never has a row two times, so there is nothing to ask. But a row of a loaded file that changed is
        // there with its old values, and the database would keep both.
        return if was_loaded && there < file.summary.rows {
            Answer::Asks
        } else {
            Answer::New
        };
    }
    if was_loaded || there > 0 {
        Answer::Asks
    } else {
        Answer::All
    }
}

/// What a person saw: this file with these rows, and this database.
fn digest(file: &File, number: u32) -> String {
    let Summary { rows, high, low } = file.summary;
    format!("{}:{number}:{rows}:{high:016x}{low:016x}", file.hash)
}

/// The prints of the rows of a finished table.
fn own<'a>(
    work: &'a Work,
    table: &Table,
    without: &[ColumnId],
    ready: &Finished,
) -> Result<Prints<'a>, RunError> {
    let mut writer = Writer::new(work, &format!("{}_own", table.id))?;
    let mut row = sqlite::Prints::new(table, without);
    texts::<RunError>(work, &ready.name, &ready.kinds, |cells| {
        Ok(writer.add(None, row.row(cells)?)?)
    })?;
    let prints = writer.finish()?;
    if prints.rows() != ready.count.rows {
        return Err(RunError::Unknown);
    }
    Ok(prints)
}

/// The prints of the rows that the database has.
fn there<'a>(
    work: &'a Work,
    before: &mut Before,
    table: &Table,
    without: &[ColumnId],
) -> Result<Prints<'a>, RunError> {
    let mut writer = Writer::new(work, &format!("{}_there", table.id))?;
    before.rows(table, without, |number, row| {
        Ok(writer.add(Some(number), row)?)
    })?;
    Ok(writer.finish()?)
}

/// Brings together the rows of each file. A file whose content is there two times counts as one.
fn load<'a>(
    work: &'a Work,
    (recipe, table, described): (&Recipe, &recipe::Table, &Table),
    areas: &Areas,
    read: &Files,
    ready: &Finished,
) -> Result<Load<'a>, RunError> {
    let ids: &[AreaId] = match &table.input {
        Input::Areas { areas, .. } => areas,
        // The key of such a table names its rows.
        Input::Split { .. } => return Err(RunError::Unknown),
    };
    let mut files: Vec<File> = Vec::new();
    let mut order = Vec::new();
    for id in ids {
        for (source, name, file) in read.of_area(recipe, *id)? {
            let place = files.iter().position(|known| known.hash == file.hash);
            order.push((file.rows, place.unwrap_or(files.len())));
            if place.is_none() {
                files.push(File {
                    hash: file.hash.clone(),
                    source,
                    name: name.map(str::to_owned),
                    summary: Summary::default(),
                });
            }
        }
    }
    let borders = (1..ready.stages.len()).map(|stage| areas.borders.get(&(table.id, stage)));
    let borders = borders.collect::<Option<Vec<_>>>();
    let borders = borders.ok_or(RunError::Unknown)?;
    let without = places_of_rows(recipe, table);
    let own = own(work, described, &without, ready)?;
    let rows = own
        .clone()
        .by_file(&ready.name, &ready.stages, &borders, &order)?;
    for (file, summary) in files.iter_mut().zip(rows.summaries()?) {
        file.summary = summary;
    }
    Ok(Load {
        own,
        rows,
        without,
        files,
        has_no_copies: has_no_copies(recipe, table),
    })
}
