//! From the tables of a file to a proposal in the recipe: a source, its tables, and a type for each column.
//!
//! A guess that is not sure becomes an open question in the recipe, and a run waits for its answer.

use crate::RunError;
use crate::files::{FileTables, Loaded};
use ds_engine::Work;
use ds_engine::column::{SourceColumn, different};
use ds_model::{ColumnGuess, ColumnProfile, ColumnQuestion, guess_columns};
use ds_recipe::ids::{AreaId, ColumnId, SourceId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::Value;
use ds_recipe::reading::Reading;
use ds_recipe::recipe::{
    Action, Area, AreaColumn, FileFormat, Input, InputColumn, Misfits, Recipe, RowChoice, Source,
    Step, Table, TypeChoice,
};

/// Keeps a value in the private part and gives its id.
pub type Keep<'a> = dyn FnMut(Value) -> Result<ValueId, RunError> + 'a;

/// A column of a file with what its values show.
#[derive(Clone, Debug)]
pub struct Studied {
    /// What the values show.
    pub profile: ColumnProfile,
    /// What the app proposes.
    pub guess: ColumnGuess,
}

/// Looks at the values of all columns of a table, without the rows that are not data. The year of today says what a year
/// with two digits can mean.
///
/// # Errors
///
/// When the work was stopped, or the engine fails.
pub fn study(
    work: &Work,
    loaded: &Loaded,
    area: &Area,
    this_year: u16,
) -> Result<Vec<Studied>, RunError> {
    let mut profiles = Vec::with_capacity(loaded.columns.len());
    for index in 0..loaded.columns.len() {
        let column = SourceColumn {
            table: &loaded.source,
            shape: loaded.shape(),
            index,
        };
        let mut profile = ColumnProfile::of_table(loaded.columns.len());
        different(work, column, area, |text, stored, rows| {
            profile.add_many(text, stored, rows);
        })?;
        profiles.push(profile);
    }
    let named: Vec<(&str, &ColumnProfile)> = loaded
        .columns
        .iter()
        .map(String::as_str)
        .zip(&profiles)
        .collect();
    let guesses = guess_columns(&named, this_year);
    let studied = profiles.into_iter().zip(guesses);
    Ok(studied
        .map(|(profile, guess)| Studied { profile, guess })
        .collect())
}

/// Describes a table of a file for the recipe, with new ids.
pub fn area(recipe: &mut Recipe, loaded: &Loaded) -> Area {
    let header_rows = loaded.header.map_or(0, |(first, last)| {
        u8::try_from(last.saturating_sub(first) + 1).unwrap_or(1)
    });
    Area {
        id: AreaId(recipe.take_id()),
        sheet: loaded.sheet.clone(),
        header_rows,
        columns: loaded
            .columns
            .iter()
            .map(|header| AreaColumn {
                id: ColumnId(recipe.take_id()),
                header: header.clone(),
            })
            .collect(),
        hidden_rows: RowChoice::Keep,
        doubtful_totals: RowChoice::Remove,
        single_cells: RowChoice::Keep,
        open: loaded.doubts.clone(),
    }
}

/// Adds a source without tables, with a name that no other source has. It gives its place in the recipe.
pub fn add_source(recipe: &mut Recipe, name: &str, format: FileFormat) -> usize {
    let mut names = Names::default();
    recipe
        .sources
        .iter()
        .for_each(|source| names.take(&source.name));
    let source = Source {
        id: SourceId(recipe.take_id()),
        name: names.make(name),
        format,
        areas: Vec::new(),
    };
    recipe.sources.push(source);
    recipe.sources.len() - 1
}

/// Adds a file to a recipe, with one new table for each table of the file. It gives the new tables.
///
/// # Errors
///
/// When the engine fails, the work was stopped, or a value cannot be kept.
pub fn add_file(
    work: &Work,
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    name: &str,
    file: &FileTables,
    this_year: u16,
) -> Result<Vec<TableId>, RunError> {
    let place = add_source(recipe, name, file.format);
    let mut added = Vec::with_capacity(file.tables.len());
    for loaded in &file.tables {
        let area = area(recipe, loaded);
        let table = if file.tables.len() == 1 {
            name
        } else {
            loaded.sheet.as_deref().unwrap_or(name)
        };
        let guesses: Vec<ColumnGuess> = study(work, loaded, &area, this_year)?
            .into_iter()
            .map(|column| column.guess)
            .collect();
        added.push(add_table(recipe, keep, table, &area, &guesses)?);
        if let Some(source) = recipe.sources.get_mut(place) {
            source.areas.push(area);
        }
    }
    Ok(added)
}

/// Adds a table with the rows of one table of a file, and the proposed types as its first steps. It gives the new table.
///
/// # Errors
///
/// When a value cannot be kept.
pub fn add_table(
    recipe: &mut Recipe,
    keep: &mut Keep<'_>,
    name: &str,
    area: &Area,
    guesses: &[ColumnGuess],
) -> Result<TableId, RunError> {
    let mut names = Names::default();
    recipe
        .tables
        .iter()
        .for_each(|table| names.take(&table.name));
    let name = names.make(name);
    let mut names = Names::default();
    let id = TableId(recipe.take_id());
    let columns: Vec<InputColumn> = area
        .columns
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
            areas: vec![area.id],
            columns,
        },
        steps,
        key: None,
        required: Vec::new(),
        notes: Vec::new(),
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
        Reading::Integer { mark } => TypeChoice::Integer { mark: *mark },
        Reading::Decimal { mark, scale } => TypeChoice::Decimal {
            mark: *mark,
            scale: *scale,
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
