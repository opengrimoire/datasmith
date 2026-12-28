//! The dictionary of a destination: what each table and column is and where it comes from, as a page for people and as
//! JSON for programs. It never has a value of a row.

pub(crate) mod page;
#[cfg(test)]
mod tests;

use crate::OutputError;
use crate::report;
use crate::table::Table;
use ds_recipe::check::{ColumnType, made_by};
use ds_recipe::copies::Method;
use ds_recipe::formula::Language;
use ds_recipe::ids::{AreaId, ColumnId, TableId};
use ds_recipe::recipe::{self, Action, Area, Input, Recipe, Source};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The names of the files in a folder of the destination, first the page.
pub const NAMES: [&str; 2] = ["dictionary.html", "dictionary.json"];
/// How the files start, to know them again. The app never writes over a file that starts in another way.
const STARTS: [&str; 2] = [
    "<!doctype html>\n<!-- DataSmith dictionary -->\n",
    "{\n  \"maker\": \"DataSmith dictionary\",\n",
];

/// What the tables of a destination are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dictionary {
    maker: &'static str,
    format: u32,
    name: String,
    /// True for a protected copy, whose values are not all the original ones.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    protected: bool,
    tables: Vec<TableEntry>,
}

/// What happened to the values of a column in a protected copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Changed {
    /// They were calculated again from other columns of the copy.
    Calculated {},
    /// Each value was changed.
    #[serde(untagged)]
    By(Method),
}

/// One table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct TableEntry {
    /// Its name in the destination.
    name: String,
    /// Its name in the project.
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    meaning: Option<String>,
    from: Vec<Origin>,
    /// The columns of the key. A column with a number for each row is one too.
    key: Vec<String>,
    /// Texts with a mark before them, so that a spreadsheet does not run them as formulas.
    #[serde(skip_serializing_if = "is_none")]
    guarded: u64,
    columns: Vec<ColumnEntry>,
    references: Vec<ReferenceEntry>,
}

/// One column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ColumnEntry {
    name: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    meaning: Option<String>,
    #[serde(flatten)]
    kind: ColumnType,
    /// The type that the destination has for it, when it says more than the type of the values.
    #[serde(skip_serializing_if = "Option::is_none")]
    stored: Option<String>,
    /// True when every row has a value.
    required: bool,
    from: Vec<Origin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<Changed>,
}

/// Columns whose values are the key of another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReferenceEntry {
    columns: Vec<String>,
    table: String,
    key: Vec<String>,
}

/// Where a table or a column comes from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Origin {
    /// A table of a file, or one of its columns.
    File {
        source: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        sheet: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        header: Option<String>,
        /// The number of the column, from 1, in a file without a header.
        #[serde(skip_serializing_if = "Option::is_none")]
        column: Option<usize>,
    },
    /// The name of the file of each row.
    FileName { source: String },
    /// The position of each row in its file.
    Position { source: String },
    /// Another table of the project.
    Table { table: String },
    /// A step of the project.
    Step { step: Maker },
    /// The app gives a number to each row.
    Numbered {},
}

/// The kinds of steps that make a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
enum Maker {
    Copy,
    Join,
    Formula,
    Cut,
    Lookup,
    Unpivot,
    Group,
    Pivot,
    /// Another step.
    Other,
}

/// What only the run knows about the destination.
pub struct Written<'a> {
    /// The type that the destination has for a column, when it says more than the type of the values.
    pub stored: &'a dyn Fn(TableId, ColumnId) -> Option<String>,
    /// How many texts of a table got a mark.
    pub guarded: &'a dyn Fn(TableId) -> u64,
}

impl Dictionary {
    /// Describes the tables of a recipe. `tables` has their names in the destination, from [`crate::tables`].
    #[must_use]
    pub fn new(recipe: &Recipe, tables: &[Table], written: &Written<'_>) -> Self {
        let entries = tables.iter().filter_map(|table| {
            let own = recipe.tables.iter().find(|own| own.id == table.id)?;
            Some(entry(recipe, own, table, written))
        });
        Self {
            maker: "DataSmith dictionary",
            format: 1,
            name: recipe.name.clone(),
            protected: false,
            tables: entries.collect(),
        }
    }

    /// Describes a protected copy. It says nothing about where a table comes from and nothing that a person wrote about
    /// it, because a note can name somebody. `changed` says what happened to the values of a column.
    #[must_use]
    pub fn of_copy(
        recipe: &Recipe,
        tables: &[Table],
        written: &Written<'_>,
        changed: &dyn Fn(TableId, ColumnId) -> Option<Changed>,
    ) -> Self {
        let mut dictionary = Self::new(recipe, tables, written);
        dictionary.protected = true;
        for (entry, table) in dictionary.tables.iter_mut().zip(tables) {
            entry.from.clear();
            entry.meaning = None;
            for column in &mut entry.columns {
                column.from.clear();
                column.meaning = None;
                let own = table.columns.iter().find(|own| own.name == column.name);
                column.changed = own.and_then(|own| changed(table.id, own.id));
            }
        }
        dictionary
    }

    /// The dictionary as JSON. It is the same in every language.
    ///
    /// # Errors
    ///
    /// Never for a dictionary of [`Dictionary::new`].
    pub fn json(&self) -> Result<String, OutputError> {
        let mut text = serde_json::to_string_pretty(self).map_err(|_| OutputError::Write)?;
        text.push('\n');
        Ok(text)
    }

    /// The dictionary as a page that works without a network and has no script.
    #[must_use]
    pub fn page(&self, language: Language) -> String {
        page::page(self, language)
    }

    /// Writes both files for a destination, and gives the name of the page. Files that are already the same stay as
    /// they are.
    ///
    /// # Errors
    ///
    /// When another file has one of the names, or the system does not allow to write there.
    pub fn write(&self, place: &Path, language: Language) -> Result<String, OutputError> {
        let texts = [self.page(language), self.json()?];
        let paths = paths(place)?;
        for ((path, start), text) in paths.iter().zip(STARTS).zip(&texts) {
            debug_assert!(text.starts_with(start), "the start of a file is known");
            if matches!(find(path, start)?, There::Other) {
                return Err(OutputError::Occupied);
            }
        }
        for (path, text) in paths.iter().zip(&texts) {
            put(place, path, text)?;
        }
        let [page, _] = &paths;
        let name = page.file_name().ok_or(OutputError::NoFolder)?;
        Ok(name.to_string_lossy().into_owned())
    }
}

/// Writes a text that describes a destination, when the file does not have it already.
fn put(place: &Path, path: &Path, text: &str) -> Result<(), OutputError> {
    if fs::read(path).is_ok_and(|now| now == text.as_bytes()) {
        return Ok(());
    }
    fs::write(path, text)?;
    // It is for the same people as the destination.
    if let Ok(about) = fs::metadata(place)
        && about.is_file()
        && !about.permissions().readonly()
    {
        fs::set_permissions(path, about.permissions())?;
    }
    Ok(())
}

/// Writes one file of the app that describes a destination. A file that starts in another way is of somebody else and
/// stays.
pub(crate) fn write_own(
    place: &Path,
    path: &Path,
    start: &str,
    text: &str,
) -> Result<(), OutputError> {
    debug_assert!(text.starts_with(start), "the start of a file is known");
    if matches!(find(path, start)?, There::Other) {
        return Err(OutputError::Occupied);
    }
    put(place, path, text)
}

/// The paths of the page and of the JSON file: in a folder with files, or beside a database or a workbook.
fn paths(place: &Path) -> Result<[PathBuf; 2], OutputError> {
    let [page, json] = NAMES;
    Ok([beside(place, page)?, beside(place, json)?])
}

/// The path of a file that describes a destination: in a folder with files, or beside a database or a workbook.
pub(crate) fn beside(place: &Path, name: &str) -> Result<PathBuf, OutputError> {
    if place.is_dir() {
        return Ok(place.join(name));
    }
    let own = place.file_name().ok_or(OutputError::NoFolder)?;
    // The complete name, because a database and a workbook can have the same one before the ending.
    let mut file = own.to_owned();
    file.push(".");
    file.push(name);
    Ok(place.with_file_name(file))
}

/// The names that the app gives to the files that describe a folder of files.
pub(crate) const OWN: [&str; 3] = [NAMES[0], NAMES[1], report::NAME];

/// True for a file of a folder that is a dictionary of the app, or the report of a protected copy.
pub(crate) fn is_ours(folder: &Path, name: &str) -> bool {
    let starts = [STARTS[0], STARTS[1], report::START];
    let mut starts = OWN.iter().zip(starts);
    starts.any(|(own, start)| {
        *own == name && matches!(find(&folder.join(name), start), Ok(There::Ours))
    })
}

/// What has the name of a dictionary.
enum There {
    Nothing,
    /// A dictionary of the app. A crash can leave an empty one.
    Ours,
    Other,
}

fn find(path: &Path, start: &str) -> Result<There, OutputError> {
    match fs::symlink_metadata(path) {
        Ok(about) if about.is_file() => {}
        // Writing to a link would change a file in another place.
        Ok(_) => return Ok(There::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(There::Nothing),
        Err(error) => return Err(error.into()),
    }
    let mut read = Vec::new();
    File::open(path)?
        .take(start.len() as u64)
        .read_to_end(&mut read)?;
    if read.is_empty() || read == start.as_bytes() {
        Ok(There::Ours)
    } else {
        Ok(There::Other)
    }
}

fn entry(recipe: &Recipe, own: &recipe::Table, table: &Table, written: &Written<'_>) -> TableEntry {
    let name_of = |place: &usize| table.columns.get(*place).map(|column| column.name.clone());
    let numbered = table.generated.iter().map(|name| ColumnEntry {
        name: name.clone(),
        title: name.clone(),
        meaning: None,
        kind: ColumnType::Integer,
        stored: None,
        required: true,
        from: vec![Origin::Numbered {}],
        changed: None,
    });
    let columns = table
        .columns
        .iter()
        .enumerate()
        .map(|(place, column)| ColumnEntry {
            name: column.name.clone(),
            title: column.title.clone(),
            meaning: meaning(own, Some(column.id)),
            // A column without a type is saved as text.
            kind: if column.kind == ColumnType::Raw {
                ColumnType::Text
            } else {
                column.kind
            },
            stored: (written.stored)(table.id, column.id),
            required: column.required || table.key.contains(&place),
            from: origins(recipe, own, column.id),
            changed: None,
        });
    let columns = numbered.chain(columns).collect();
    let key = table.key.iter().filter_map(name_of);
    TableEntry {
        name: table.name.clone(),
        title: table.title.clone(),
        meaning: meaning(own, None),
        from: sources(recipe, own),
        key: table.generated.iter().cloned().chain(key).collect(),
        guarded: (written.guarded)(table.id),
        columns,
        references: table
            .references
            .iter()
            .map(|reference| ReferenceEntry {
                columns: reference.columns.iter().filter_map(name_of).collect(),
                table: reference.table.clone(),
                key: reference.key.clone(),
            })
            .collect(),
    }
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde gives a reference")]
const fn is_none(count: &u64) -> bool {
    *count == 0
}

fn meaning(table: &recipe::Table, column: Option<ColumnId>) -> Option<String> {
    let mut notes = table.notes.iter();
    let note = notes.find(|note| note.column == column)?;
    Some(note.text.clone())
}

/// The areas of a table with their files, in order.
fn areas<'a>(recipe: &'a Recipe, table: &'a recipe::Table) -> Vec<(&'a Source, &'a Area)> {
    let Input::Areas { areas, .. } = &table.input else {
        return Vec::new();
    };
    let find = |id: &AreaId| {
        let mut all = recipe
            .sources
            .iter()
            .flat_map(|source| source.areas.iter().map(move |area| (source, area)));
        all.find(|(_, area)| area.id == *id)
    };
    areas.iter().filter_map(find).collect()
}

fn sources(recipe: &Recipe, table: &recipe::Table) -> Vec<Origin> {
    if let Input::Split { table, .. } = &table.input {
        return title(recipe, *table).into_iter().collect();
    }
    let files = areas(recipe, table).into_iter();
    let files = files.map(|(source, area)| Origin::File {
        source: source.name.clone(),
        sheet: area.sheet.clone(),
        header: None,
        column: None,
    });
    files.collect()
}

fn title(recipe: &Recipe, table: TableId) -> Option<Origin> {
    let table = recipe.tables.iter().find(|one| one.id == table)?;
    Some(Origin::Table {
        table: table.name.clone(),
    })
}

/// Where the values of a column come from. A column that another table gave away keeps its id, so its origin is there.
fn origins(recipe: &Recipe, table: &recipe::Table, column: ColumnId) -> Vec<Origin> {
    let mut table = table;
    // Each table comes from another one at most, so this ends also in a recipe that is not good.
    for _ in &recipe.tables {
        let mut steps = table.steps.iter().filter(|step| !step.off);
        let step = steps.find(|step| made_by(&step.action).iter().any(|made| made.id == column));
        if let Some(step) = step {
            let own = Origin::Step {
                step: maker(&step.action),
            };
            let other = match &step.action {
                Action::Lookup { table, .. } => title(recipe, *table),
                _ => None,
            };
            return std::iter::once(own).chain(other).collect();
        }
        match &table.input {
            Input::Areas { columns, .. } => {
                let from = columns.iter().find(|one| one.id == column);
                let from = from.map_or(&[][..], |one| &*one.from);
                let areas = areas(recipe, table).into_iter();
                return areas
                    .filter_map(|(source, area)| in_file(source, area, from))
                    .collect();
            }
            Input::Split { table: parent, .. } => {
                let Some(parent) = recipe.tables.iter().find(|one| one.id == *parent) else {
                    return Vec::new();
                };
                table = parent;
            }
        }
    }
    Vec::new()
}

fn in_file(source: &Source, area: &Area, from: &[ColumnId]) -> Option<Origin> {
    let name = source.name.clone();
    if area.file.is_some_and(|file| from.contains(&file)) {
        return Some(Origin::FileName { source: name });
    }
    if area.positions.iter().any(|place| from.contains(place)) {
        return Some(Origin::Position { source: name });
    }
    let mut columns = area.columns.iter().zip(1..);
    let (column, number) = columns.find(|(column, _)| from.contains(&column.id))?;
    let has_header = area.header_rows > 0;
    Some(Origin::File {
        source: name,
        sheet: area.sheet.clone(),
        header: has_header.then(|| column.header.clone()),
        column: (!has_header).then_some(number),
    })
}

const fn maker(action: &Action) -> Maker {
    match action {
        Action::Copy { .. } => Maker::Copy,
        Action::Join { .. } => Maker::Join,
        Action::Formula { .. } => Maker::Formula,
        Action::Cut { .. } => Maker::Cut,
        Action::Lookup { .. } => Maker::Lookup,
        Action::Unpivot { .. } => Maker::Unpivot,
        Action::Group { .. } => Maker::Group,
        Action::Pivot { .. } => Maker::Pivot,
        _ => Maker::Other,
    }
}
