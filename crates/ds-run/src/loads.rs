//! The rows of tables that have no key of their own, in a database that keeps its rows.
//!
//! Nothing in such a row says if the database has it already: two equal sales can be two sales. So a run writes down
//! which files it loaded and which rows each one gave. The same file with the same rows is never loaded two times, and
//! in every other case where rows can be there already, a person decides.

use crate::RunError;
use crate::compare::Accepted;
use crate::save::{Decision, Files, Finished};
use crate::tables::Areas;
use ds_engine::Work;
use ds_engine::export::texts;
use ds_engine::prints::{self, ByFile, Chosen, Prints, Summary, Writer};
use ds_output::OutputError;
use ds_output::sqlite::{self, Before};
use ds_output::table::Table;
use ds_project::runs::{Loaded, LoadedFile};
use ds_recipe::ids::{AreaId, ColumnId, SourceId, TableId};
use ds_recipe::recipe::{self, Action, Input, Key, Misfits, Recipe, WithoutPartner};
use std::collections::BTreeMap;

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

/// True when each row of the table comes from one file, and no row of another file changes it.
fn has_rows_of_files(table: &recipe::Table) -> bool {
    !steps(table).any(|action| {
        let compares_some =
            matches!(action, Action::Duplicates { columns, .. } if !columns.is_empty());
        action.joins_rows() || compares_some
    })
}

/// The columns with the name of the file of each row. They are not a part of what a row says: the same sale in a
/// corrected file with another name is still the same sale.
fn names_of_files(recipe: &Recipe, table: &recipe::Table) -> Vec<ColumnId> {
    let Input::Areas { areas, columns } = &table.input else {
        return Vec::new();
    };
    let known = recipe.sources.iter().flat_map(|source| &source.areas);
    let known = known.filter(|area| areas.contains(&area.id));
    let names: Vec<ColumnId> = known.filter_map(|area| area.file).collect();
    let columns = columns.iter();
    let columns = columns.filter(|column| column.from.iter().any(|from| names.contains(from)));
    columns.map(|column| column.id).collect()
}

/// True when no two rows of the table are equal, because a step keeps only one of them.
fn has_no_copies(recipe: &Recipe, table: &recipe::Table) -> bool {
    // The step also compares the names of the files, so it keeps the same row of two files.
    if !names_of_files(recipe, table).is_empty() {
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

/// The first table that can only be made again: its rows say something about several files, so a new file changes rows
/// that the database has, and no key says which ones.
pub(crate) fn needs_key(recipe: &Recipe) -> Option<TableId> {
    let mut tables = recipe.tables.iter();
    let table = tables.find(|table| !has_own_key(table) && !has_rows_of_files(table));
    table.map(|table| table.id)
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

    /// True when every table has a key of its own.
    pub(crate) fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// What a new database has, whose rows get the numbers from 1.
    pub(crate) fn all(
        &self,
        finished: &BTreeMap<TableId, Finished>,
    ) -> Result<Vec<Loaded>, RunError> {
        let tables = self.tables.iter().map(|(id, load)| {
            let rows = finished.get(id).ok_or(RunError::Unknown)?.count.rows;
            let files = load.as_ref();
            Ok(Loaded {
                table: *id,
                files: files.map(|load| load.files.iter().map(File::loaded).collect()),
                highest: i64::try_from(rows).map_err(|_| OutputError::Value)?,
            })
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
    before.rows::<RunError>(table, without, |number, row| {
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
    let without = names_of_files(recipe, table);
    let rows = own(work, described, &without, ready)?;
    let rows = rows.by_file(&ready.name, &ready.stages, &borders, &order)?;
    for (file, summary) in files.iter_mut().zip(rows.summaries()?) {
        file.summary = summary;
    }
    Ok(Load {
        rows,
        without,
        files,
        has_no_copies: has_no_copies(recipe, table),
    })
}
