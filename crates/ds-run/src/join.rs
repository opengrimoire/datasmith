//! A table of a file that goes into a table of the project, below the rows that are there, or in place of an earlier
//! reading of the same file.
//!
//! The steps of the project stay. When the new values show another way to write dates or numbers, the step asks again,
//! because the same text would become another value without a warning.

use crate::RunError;
use crate::propose::{ColumnStudy, Keep, steps_of};
use ds_model::{ColumnQuestion, ColumnSummary};
use ds_recipe::check::{columns_of, made_by};
use ds_recipe::ids::{AreaId, ColumnId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::Value;
use ds_recipe::reading::Reading;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::reading::number::{Mark, Unit};
use ds_recipe::recipe::{
    Action, Area, AreaColumn, Input, InputColumn, Key, Recipe, Step, Table, TypeChoice,
};
use ds_recipe::words::plain;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How the columns of a table of a file go with a table of the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fitting {
    /// The table of the project.
    pub table: TableId,
    /// The number of columns that both have.
    pub same: usize,
    /// Headers that the table of the project does not have.
    pub new: Vec<String>,
    /// Columns of the project that the file does not have.
    pub gone: Vec<String>,
    /// Headers whose dates or numbers can mean something else there.
    pub other_ways: Vec<String>,
}

impl Fitting {
    /// True when the rows of the file can go below the others without a question about the columns.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.new.is_empty() && self.gone.is_empty() && self.other_ways.is_empty()
    }
}

/// The tables of the project that share at least half of the columns with a table of a file, the best one first.
#[must_use]
pub fn fittings(recipe: &Recipe, headers: &[String], studies: &[ColumnStudy]) -> Vec<Fitting> {
    let fitting = |table: &Table| {
        let Input::Areas { columns, .. } = &table.input else {
            return None;
        };
        let places = places(recipe, table, columns, headers);
        let mut fitting = Fitting {
            table: table.id,
            same: 0,
            new: Vec::new(),
            gone: Vec::new(),
            other_ways: Vec::new(),
        };
        for ((header, place), study) in headers.iter().zip(&places).zip(studies) {
            let Some(column) = place.and_then(|place| columns.get(place)) else {
                fitting.new.push(header.clone());
                continue;
            };
            fitting.same += 1;
            let to = type_of(table, column.id);
            if to.is_some_and(|to| is_other_way(to, study)) {
                fitting.other_ways.push(header.clone());
            }
        }
        let is_gone = |(place, _): &(usize, &InputColumn)| !places.contains(&Some(*place));
        let gone = columns.iter().enumerate().filter(is_gone);
        fitting.gone = gone.map(|(_, column)| column.name.clone()).collect();
        (fitting.same > 0 && fitting.same * 2 >= headers.len()).then_some(fitting)
    };
    let mut found: Vec<Fitting> = recipe.tables.iter().filter_map(fitting).collect();
    found.sort_by_key(|fitting| (!fitting.is_complete(), Reverse(fitting.same)));
    found
}

/// For each header of a file, the place of the column of the table that has it. Case and accents do not matter.
fn places(
    recipe: &Recipe,
    table: &Table,
    columns: &[InputColumn],
    headers: &[String],
) -> Vec<Option<usize>> {
    let areas = recipe.sources.iter().flat_map(|source| &source.areas);
    let known: HashMap<ColumnId, &str> = areas
        .flat_map(|area| &area.columns)
        .map(|column| (column.id, column.header.as_str()))
        .collect();
    let mut names: Vec<BTreeSet<String>> = columns
        .iter()
        .map(|column| {
            let headers = column.from.iter().filter_map(|id| known.get(id).copied());
            let renamed = table.steps.iter().filter_map(|step| match &step.action {
                Action::Rename {
                    column: renamed,
                    name,
                } if *renamed == column.id && !step.off => Some(name.as_str()),
                _ => None,
            });
            let all = headers.chain([column.name.as_str()]).chain(renamed);
            all.map(plain).collect()
        })
        .collect();
    let mut place = |header: &String| {
        let header = plain(header);
        let place = names.iter().position(|names| names.contains(&header))?;
        // A column takes one header only.
        names[place].clear();
        Some(place)
    };
    headers.iter().map(&mut place).collect()
}

/// The type that a step gives to a column.
fn type_of(table: &Table, column: ColumnId) -> Option<&TypeChoice> {
    table.steps.iter().find_map(|step| match &step.action {
        Action::SetType {
            column: known, to, ..
        } if *known == column && !step.off => Some(to),
        _ => None,
    })
}

/// True when the values can mean something else than what the type of the table reads.
fn is_other_way(to: &TypeChoice, study: &ColumnStudy) -> bool {
    let ColumnStudy { summary, guess } = study;
    let asks = |questions: &[ColumnQuestion]| {
        let mut asked = guess.questions.iter();
        asked.any(|question| questions.contains(question))
    };
    let asks_order = guess
        .questions
        .iter()
        .any(|question| matches!(question, ColumnQuestion::MixedFormats { .. }));
    match to {
        TypeChoice::Date { formats, .. } | TypeChoice::DateTime { formats, .. } => {
            let guessed = match &guess.reading {
                Reading::Date { formats, .. } | Reading::DateTime { formats, .. } => {
                    order_of(formats)
                }
                _ => None,
            };
            asks_order
                || asks(&[
                    ColumnQuestion::DateOrder,
                    ColumnQuestion::SerialDates,
                    ColumnQuestion::Century,
                ])
                || is_other_order(order_of(formats), guessed, summary)
        }
        TypeChoice::Integer { mark, unit } | TypeChoice::Decimal { mark, unit, .. } => {
            let guessed = match guess.reading {
                Reading::Integer { mark, .. } | Reading::Decimal { mark, .. } => Some(mark),
                _ => None,
            };
            asks(&[
                ColumnQuestion::DecimalMark,
                ColumnQuestion::Percentages,
                ColumnQuestion::Currencies,
            ]) || is_other_mark(*mark, guessed, summary)
                || is_other_unit(*unit, summary)
        }
        TypeChoice::Text {} | TypeChoice::Time {} | TypeChoice::Boolean { .. } => false,
    }
}

fn order_of(formats: &[DateFormat]) -> Option<DateFormat> {
    let is_order =
        |format: &&DateFormat| matches!(format, DateFormat::DayFirst | DateFormat::MonthFirst);
    formats.iter().find(is_order).copied()
}

fn is_other_order(
    order: Option<DateFormat>,
    guessed: Option<DateFormat>,
    summary: &ColumnSummary,
) -> bool {
    let Some(order) = order else { return false };
    let dates = &summary.dates;
    let proof = if order == DateFormat::DayFirst {
        dates.only_month_first
    } else {
        dates.only_day_first
    };
    proof > 0 || (dates.two_ways > 0 && guessed.is_some_and(|guessed| guessed != order))
}

fn is_other_mark(mark: Mark, guessed: Option<Mark>, summary: &ColumnSummary) -> bool {
    let numbers = &summary.numbers;
    let proof = match mark {
        Mark::Point => numbers.only_comma,
        Mark::Comma => numbers.only_point,
    };
    let two_ways = numbers.with_point_like_group + numbers.with_comma_like_group;
    proof > 0 || (two_ways > 0 && guessed.is_some_and(|guessed| guessed != mark))
}

/// True when some numbers have a unit that the column does not accept, or miss the percent sign that it needs.
fn is_other_unit(unit: Option<Unit>, new: &ColumnSummary) -> bool {
    let numbers = &new.numbers;
    let has_other = numbers
        .currencies
        .keys()
        .any(|&currency| Some(currency) != unit);
    if unit == Some(Unit::PERCENT) {
        numbers.percent < numbers.all
    } else {
        has_other || numbers.percent > 0
    }
}

/// Gives a column of numbers without a unit the only currency of the new ones. The step is open, so a person says
/// whether the other numbers have it too.
fn take_unit(to: &mut TypeChoice, study: &ColumnStudy) {
    let numbers = &study.summary.numbers;
    let mut currencies = numbers.currencies.keys();
    let (TypeChoice::Integer { unit, .. } | TypeChoice::Decimal { unit, .. }) = to else {
        return;
    };
    if let (None, Some(&only), None, 0) =
        (*unit, currencies.next(), currencies.next(), numbers.percent)
    {
        *unit = Some(only);
    }
}

/// Everything that a change of the recipe needs.
pub struct Target<'a, 'k> {
    /// The recipe.
    pub recipe: &'a mut Recipe,
    /// Keeps a new value.
    pub keep: &'a mut Keep<'k>,
    /// The values that are there already.
    pub values: &'a BTreeMap<ValueId, Value>,
}

/// Puts a table of a file into a table of the project. Columns that the project does not have come at its end, with
/// the proposed types. The area is in the recipe already.
pub(crate) fn join(
    target: &mut Target<'_, '_>,
    id: TableId,
    area: &Area,
    studies: &[ColumnStudy],
) -> Result<(), RunError> {
    let place = target.recipe.tables.iter().position(|table| table.id == id);
    let place = place.ok_or(RunError::Unknown)?;
    let mut table = target.recipe.tables[place].clone();
    let mut names = names_of(&table);
    let Input::Areas { areas, columns } = &table.input else {
        return Err(RunError::Unknown);
    };
    let (mut areas, mut columns) = (areas.clone(), columns.clone());
    if !areas.contains(&area.id) {
        areas.push(area.id);
    }
    // In a new reading of a file, most columns have their place already.
    let here = |new: &AreaColumn| {
        let mut columns = columns.iter();
        columns.position(|column| column.from.contains(&new.id))
    };
    let known: Vec<Option<usize>> = area.columns.iter().map(here).collect();
    let is_free = |(place, _): &(usize, &InputColumn)| !known.contains(&Some(*place));
    let free: Vec<usize> = columns
        .iter()
        .enumerate()
        .filter(is_free)
        .map(|(place, _)| place)
        .collect();
    let candidates: Vec<InputColumn> = free.iter().map(|&place| columns[place].clone()).collect();
    let is_new = |(_, known): &(&AreaColumn, &Option<usize>)| known.is_none();
    let new = area.columns.iter().zip(&known).filter(is_new);
    let headers: Vec<String> = new.map(|(column, _)| column.header.clone()).collect();
    let mut found = places(target.recipe, &table, &candidates, &headers).into_iter();

    let is_only_file = areas == [area.id];
    let mut steps = Vec::new();
    for ((new, known), study) in area.columns.iter().zip(known).zip(studies) {
        let matched = known.or_else(|| Some(free[found.next()??]));
        let column = if let Some(place) = matched {
            let column = &mut columns[place];
            if !column.from.contains(&new.id) {
                column.from.push(new.id);
            }
            let id = column.id;
            let has_steps = || {
                let mut steps = table.steps.iter();
                steps.any(|step| columns_of(&step.action).contains(&id))
            };
            if !is_only_file || has_steps() {
                ask_again(target, &mut table, id, study)?;
                continue;
            }
            id
        } else {
            let id = ColumnId(target.recipe.take_id());
            columns.push(InputColumn {
                id,
                name: names.make(&new.header),
                from: vec![new.id],
            });
            id
        };
        steps.extend(steps_of(target.recipe, target.keep, column, &study.guess)?);
    }
    ask_made(&mut table);
    table.steps.splice(0..0, steps);
    table.input = Input::Areas { areas, columns };
    target.recipe.tables[place] = table;
    Ok(())
}

/// All names that a column of a table has at some step.
fn names_of(table: &Table) -> Names {
    let mut names = Names::default();
    if let Input::Areas { columns, .. } = &table.input {
        columns.iter().for_each(|column| names.take(&column.name));
    }
    for step in &table.steps {
        if let Action::Rename { name, .. } = &step.action {
            names.take(name);
        }
        let made = made_by(&step.action).iter();
        made.for_each(|column| names.take(&column.name));
    }
    if let Some(Key::Generated { column }) = &table.key {
        names.take(&column.name);
    }
    names
}

/// Opens the types of the columns that steps make, when the same text can mean something else in the new rows. Nobody
/// studied these texts, because the steps make them later.
fn ask_made(table: &mut Table) {
    let mut made = BTreeSet::new();
    for step in &mut table.steps {
        made.extend(made_by(&step.action).iter().map(|column| column.id));
        if let Action::SetType { column, to, .. } = &step.action {
            step.open |= made.contains(column) && to.other_way().is_some();
        }
    }
}

/// Opens the questions that the new values of a column bring, and takes their words for a missing value.
fn ask_again(
    target: &mut Target<'_, '_>,
    table: &mut Table,
    column: ColumnId,
    study: &ColumnStudy,
) -> Result<(), RunError> {
    let is_word = |question: &ColumnQuestion| matches!(question, ColumnQuestion::MissingWord(_));
    let asks_word = study.guess.questions.iter().any(is_word);
    let mut has_words = false;
    for step in &mut table.steps {
        match &mut step.action {
            Action::SetType {
                column: known, to, ..
            } if *known == column => {
                step.open |= is_other_way(to, study);
                take_unit(to, study);
            }
            Action::Missing {
                column: known,
                words,
            } if *known == column => {
                has_words = true;
                let Some(Value::Texts(old)) = target.values.get(words) else {
                    return Err(RunError::NeedsValues(step.id));
                };
                let is_new = |word: &&String| !old.contains(word);
                let new: Vec<String> = study.guess.missing.iter().filter(is_new).cloned().collect();
                if !new.is_empty() {
                    *words = (target.keep)(Value::Texts([old.clone(), new].concat()))?;
                }
                step.open |= asks_word;
            }
            _ => {}
        }
    }
    if !has_words {
        let mut guess = study.guess.clone();
        guess.reading = Reading::Text;
        guess.questions.retain(is_word);
        let steps = steps_of(target.recipe, target.keep, column, &guess)?;
        // A step that makes another column from it must not see the words either.
        let uses = |step: &Step| match &step.action {
            Action::Copy { .. }
            | Action::Join { .. }
            | Action::Cut { .. }
            | Action::Fill { .. } => columns_of(&step.action).contains(&column),
            action => own_column(action) == Some(column),
        };
        let place = table.steps.iter().position(uses).unwrap_or(0);
        table.steps.splice(place..place, steps);
    }
    Ok(())
}

/// The column of a step that is only about one.
const fn own_column(action: &Action) -> Option<ColumnId> {
    match action {
        Action::Rename { column, .. }
        | Action::Missing { column, .. }
        | Action::Replace { column, .. }
        | Action::SetType { column, .. } => Some(*column),
        Action::Remove { .. }
        | Action::Clean { .. }
        | Action::Copy { .. }
        | Action::Join { .. }
        | Action::Cut { .. }
        | Action::Fill { .. }
        | Action::Filter { .. }
        | Action::Duplicates { .. }
        | Action::Split { .. } => None,
    }
}

/// An earlier table of a file that a new reading replaces.
pub(crate) struct Earlier {
    /// The table.
    pub area: Area,
    /// True when it is the only one that the new table can be, so columns in the same place are the same ones.
    pub by_place: bool,
}

/// A table of a new reading.
pub(crate) struct Reread<'a> {
    pub sheet: &'a Option<String>,
    pub headers: &'a [String],
    /// True when the sheet has no other table.
    pub is_only: bool,
}

/// How a header is without the letters that change with the encoding of a file.
fn bones(header: &str) -> String {
    let letters = header.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|letter| letter.to_ascii_lowercase()).collect()
}

/// For each old header, the place of the new one that is the same.
fn same_headers(old: &[AreaColumn], new: &[String]) -> Vec<Option<usize>> {
    let mut found = vec![None; old.len()];
    let mut free = vec![true; new.len()];
    for form in [plain, bones] {
        let new: Vec<String> = new.iter().map(|header| form(header)).collect();
        for (column, found) in old.iter().zip(&mut found) {
            let wanted = form(&column.header);
            if found.is_some() || wanted.is_empty() {
                continue;
            }
            *found = (0..new.len()).find(|&place| free[place] && new[place] == wanted);
            if let Some(place) = *found {
                free[place] = false;
            }
        }
    }
    found
}

/// Says which earlier table of the file each table of a new reading is. The best pairs come first, and a table with
/// less than half of the headers is another one.
pub(crate) fn pairs(earlier: &[Area], tables: &[Reread<'_>]) -> Vec<Option<Earlier>> {
    let mut scores = Vec::new();
    for (new, table) in tables.iter().enumerate() {
        let of_sheet = earlier.iter().filter(|area| area.sheet == *table.sheet);
        let is_only = table.is_only && of_sheet.count() == 1;
        for (old, area) in earlier.iter().enumerate() {
            if area.sheet != *table.sheet {
                continue;
            }
            let same = same_headers(&area.columns, table.headers);
            let same = same.iter().flatten().count();
            let by_place = is_only && area.columns.len() == table.headers.len();
            if by_place || (same > 0 && same * 2 >= area.columns.len()) {
                scores.push((Reverse(same), new, old, by_place));
            }
        }
    }
    scores.sort_unstable();
    let mut used = BTreeSet::new();
    let mut found: Vec<Option<Earlier>> = tables.iter().map(|_| None).collect();
    for (_, new, old, by_place) in scores {
        if found[new].is_none() && used.insert(old) {
            let area = earlier[old].clone();
            found[new] = Some(Earlier { area, by_place });
        }
    }
    found
}

/// Puts a new reading of a table of a file in the place of an earlier one. A column with the same header keeps its id,
/// so its steps stay.
pub(crate) fn replace(recipe: &mut Recipe, earlier: &Earlier, new: &mut Area) {
    let old = &earlier.area;
    new.id = old.id;
    let headers: Vec<String> = new.columns.iter().map(|one| one.header.clone()).collect();
    let mut same = same_headers(&old.columns, &headers);
    if earlier.by_place {
        for place in 0..same.len() {
            if same[place].is_none() && !same.contains(&Some(place)) {
                same[place] = Some(place);
            }
        }
    }
    let mut renamed = Vec::new();
    let mut gone = Vec::new();
    for (column, place) in old.columns.iter().zip(same) {
        let Some(place) = place else {
            gone.push(column.id);
            continue;
        };
        let new = &mut new.columns[place];
        new.id = column.id;
        if plain(&column.header) != plain(&new.header) {
            renamed.push((column.id, plain(&column.header), new.header.clone()));
        }
    }
    for area in recipe
        .sources
        .iter_mut()
        .flat_map(|source| &mut source.areas)
    {
        if area.id == new.id {
            area.clone_from(new);
        }
    }
    for table in &mut recipe.tables {
        let mut names = names_of(table);
        if let Input::Areas { columns, .. } = &mut table.input {
            for (id, old, header) in &renamed {
                let mut columns = columns.iter_mut();
                let is_it =
                    |column: &&mut InputColumn| column.from == [*id] && plain(&column.name) == *old;
                if let Some(column) = columns.find(is_it) {
                    column.name = names.make(header);
                }
            }
        }
    }
    forget(recipe, new.id, &gone);
}

/// Takes columns of a file away that a new reading does not have. A column of the project without a source goes with
/// its own steps, unless something else needs it. Then it stays, and it is empty.
fn forget(recipe: &mut Recipe, area: AreaId, gone: &[ColumnId]) {
    let related: BTreeSet<ColumnId> = recipe
        .relations
        .iter()
        .flat_map(|relation| relation.columns.iter().copied())
        .collect();
    for table in &mut recipe.tables {
        let Input::Areas { areas, columns } = &mut table.input else {
            continue;
        };
        if !areas.contains(&area) {
            continue;
        }
        let mut empty = BTreeSet::new();
        for column in columns.iter_mut() {
            let before = column.from.len();
            column.from.retain(|id| !gone.contains(id));
            if column.from.is_empty() && before > 0 {
                empty.insert(column.id);
            }
        }
        let shared = table.steps.iter().map(|step| &step.action);
        let shared = shared.filter(|action| own_column(action).is_none());
        let mut needed: BTreeSet<ColumnId> = shared.flat_map(columns_of).collect();
        needed.extend(&related);
        needed.extend(&table.required);
        if let Some(Key::Columns { columns }) = &table.key {
            needed.extend(columns);
        }
        empty.retain(|column| !needed.contains(column));
        columns.retain(|column| !empty.contains(&column.id));
        let is_gone = |step: &Step| own_column(&step.action).is_some_and(|id| empty.contains(&id));
        table.steps.retain(|step| !is_gone(step));
        let is_left = |column: ColumnId| !empty.contains(&column);
        table.notes.retain(|note| note.column.is_none_or(is_left));
    }
}

/// The tables that take rows of a table of a file.
pub(crate) fn users(recipe: &Recipe, area: AreaId) -> Vec<TableId> {
    let tables = recipe.tables.iter();
    let uses = |table: &&Table| matches!(&table.input, Input::Areas { areas, .. } if areas.contains(&area));
    tables.filter(uses).map(|table| table.id).collect()
}
