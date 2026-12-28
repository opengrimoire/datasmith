//! A table of a file that goes into a table of the project, below the rows that are there, or in place of an earlier
//! reading of the same file. Two tables of the project become one in the same way.
//!
//! The steps of the project stay. When the new values show another way to write dates or numbers, the step asks again,
//! because the same text would become another value without a warning.

use crate::RunError;
use crate::propose::{ColumnStudy, Keep, steps_of};
use ds_model::{ColumnQuestion, ColumnSummary};
use ds_recipe::check::{columns_of, made_by, read_by};
use ds_recipe::ids::{AreaId, ColumnId, StepId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::Value;
use ds_recipe::reading::Reading;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::reading::number::{Mark, Unit};
use ds_recipe::recipe::{
    Action, Area, AreaColumn, Input, InputColumn, Key, Recipe, Refused, Step, Table, TypeChoice,
};
use ds_recipe::words::plain;
use std::borrow::Cow;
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
    let studied = headers.iter().map(String::as_str).zip(studies);
    let studied: Vec<(&str, &ColumnStudy)> = studied.collect();
    let tables = recipe.tables.iter();
    let mut found: Vec<Fitting> = tables
        .filter_map(|table| fitting(recipe, table, &studied))
        .collect();
    found.sort_by_key(|fitting| (!fitting.is_complete(), Reverse(fitting.same)));
    found
}

/// How some columns go with one table of the project, when it has at least half of them.
fn fitting(recipe: &Recipe, table: &Table, new: &[(&str, &ColumnStudy)]) -> Option<Fitting> {
    let Input::Areas { columns, .. } = &table.input else {
        return None;
    };
    let headers: Vec<&str> = new.iter().map(|(header, _)| *header).collect();
    let places = places(recipe, table, columns, &headers);
    let mut fitting = Fitting {
        table: table.id,
        same: 0,
        new: Vec::new(),
        gone: Vec::new(),
        other_ways: Vec::new(),
    };
    for ((header, study), place) in new.iter().zip(&places) {
        let Some(column) = place.and_then(|place| columns.get(place)) else {
            fitting.new.push((*header).to_owned());
            continue;
        };
        fitting.same += 1;
        let to = type_of(table, column.id);
        if to.is_some_and(|to| is_other_way(to, study)) {
            fitting.other_ways.push((*header).to_owned());
        }
    }
    let is_gone = |(place, _): &(usize, &InputColumn)| !places.contains(&Some(*place));
    let gone = columns.iter().enumerate().filter(is_gone);
    fitting.gone = gone.map(|(_, column)| column.name.clone()).collect();
    (fitting.same > 0 && fitting.same * 2 >= headers.len()).then_some(fitting)
}

/// Another table of the project whose rows can go below the rows of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Union {
    /// The other table. It disappears.
    pub table: TableId,
    /// How its columns go with the table that stays.
    pub fitting: Fitting,
    /// Its steps that disappear with it. The table that stays has its own types and words for a missing value.
    pub lost: Vec<StepId>,
}

/// What the values of each table of a file show.
pub type Studies = BTreeMap<AreaId, Vec<ColumnStudy>>;

/// The tables of the project whose rows can go below the rows of one table, the best one first. A table is not here
/// while nobody studied its files, or while something else of the project needs it.
#[must_use]
pub fn unions(recipe: &Recipe, into: TableId, studies: &Studies) -> Vec<Union> {
    let Some(stays) = recipe.tables.iter().find(|table| table.id == into) else {
        return Vec::new();
    };
    let union = |table: &Table| {
        if table.id == into || is_needed(recipe, table) {
            return None;
        }
        let (_, columns) = incoming(recipe, table, studies)?;
        let studied = columns.iter();
        let studied: Vec<(&str, &ColumnStudy)> = studied
            .map(|column| (column.header.as_str(), column.study.as_ref()))
            .collect();
        let is_lost = |step: &&Step| {
            let stays = matches!(
                step.action,
                Action::SetType { .. } | Action::Missing { .. } | Action::Rename { .. }
            );
            !step.off && !stays
        };
        Some(Union {
            table: table.id,
            fitting: fitting(recipe, stays, &studied)?,
            lost: table
                .steps
                .iter()
                .filter(is_lost)
                .map(|step| step.id)
                .collect(),
        })
    };
    let mut found: Vec<Union> = recipe.tables.iter().filter_map(union).collect();
    found.sort_by_key(|union| {
        let fitting = &union.fitting;
        (!fitting.is_complete(), Reverse(fitting.same))
    });
    found
}

/// Two tables of the project with the same columns, such as the sheets of two months.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SameTables {
    /// The table that goes below the other one.
    pub table: TableId,
    /// The table that takes its rows. It comes first in the project.
    pub into: TableId,
}

/// The tables that probably are one table. A person decides, because their names can say something that no column says,
/// such as two branches. A table that has steps of its own is not here, and neither is a pair that a person refused.
#[must_use]
pub fn same_tables(recipe: &Recipe, studies: &Studies) -> Vec<SameTables> {
    let mut found: Vec<SameTables> = Vec::new();
    for (place, into) in recipe.tables.iter().enumerate() {
        if found.iter().any(|same| same.table == into.id) {
            continue;
        }
        let later = recipe.tables.get(place + 1..).unwrap_or_default();
        let union = unions(recipe, into.id, studies);
        let is_same = |table: &&Table| {
            let refused = Refused::Same { with: into.id };
            let mut union = union.iter();
            !table.refused.contains(&refused)
                && !found.iter().any(|same| same.table == table.id)
                && union.any(|union| {
                    union.table == table.id && union.fitting.is_complete() && union.lost.is_empty()
                })
        };
        let new: Vec<SameTables> = later
            .iter()
            .filter(is_same)
            .map(|table| SameTables {
                table: table.id,
                into: into.id,
            })
            .collect();
        found.extend(new);
    }
    found
}

/// Puts the rows of one table of [`unions`] below the rows of another one. The first table disappears.
///
/// # Errors
///
/// When the tables cannot go together, or a value is not on this computer. The recipe can then have a part of the
/// change, so the caller works on a copy.
pub fn unite(
    target: &mut Target<'_, '_>,
    table: TableId,
    into: TableId,
    studies: &Studies,
) -> Result<(), RunError> {
    let mut tables = target.recipe.tables.iter();
    let place = tables.position(|known| known.id == table);
    let gone = target.recipe.tables[place.ok_or(RunError::Unknown)?].clone();
    let (areas, columns) = incoming(target.recipe, &gone, studies).ok_or(RunError::Unknown)?;
    take(target, into, &areas, &columns)?;
    target.recipe.tables.retain(|known| known.id != table);
    Ok(())
}

/// True when another part of the project needs a table.
fn is_needed(recipe: &Recipe, table: &Table) -> bool {
    let reads = |other: &Table| {
        matches!(other.input, Input::Split { table: from, .. } if from == table.id)
            || read_by(other).contains(&table.id)
    };
    let mut relations = recipe.relations.iter();
    recipe.tables.iter().any(reads)
        || relations.any(|relation| relation.from == table.id || relation.to == table.id)
}

/// A column that comes into a table of the project.
struct Incoming<'a> {
    /// Its name there.
    header: String,
    /// The columns of the files that have its values.
    from: Vec<ColumnId>,
    /// What the values show.
    study: Cow<'a, ColumnStudy>,
}

/// The tables of the files that a table has, and its columns with the names that the person sees. There is nothing
/// when nobody studied one of them.
fn incoming<'a>(
    recipe: &Recipe,
    table: &Table,
    studies: &'a Studies,
) -> Option<(Vec<AreaId>, Vec<Incoming<'a>>)> {
    let Input::Areas { areas, columns } = &table.input else {
        return None;
    };
    let mut known: HashMap<ColumnId, &ColumnStudy> = HashMap::new();
    let all = recipe.sources.iter().flat_map(|source| &source.areas);
    for area in all.filter(|area| areas.contains(&area.id)) {
        known.extend(area.ids().zip(studies.get(&area.id)?));
    }
    let mut found = Vec::with_capacity(columns.len());
    for column in columns {
        let mut parts = column.from.iter().filter_map(|id| known.get(id).copied());
        // A column that no file has anymore has nothing to bring.
        let Some(first) = parts.next() else { continue };
        let mut study = Cow::Borrowed(first);
        parts.for_each(|part| study.to_mut().join(part));
        let mut header = &column.name;
        for step in table.steps.iter().filter(|step| !step.off) {
            if let Action::Rename { column: id, name } = &step.action
                && *id == column.id
            {
                header = name;
            }
        }
        found.push(Incoming {
            header: header.clone(),
            from: column.from.clone(),
            study,
        });
    }
    Some((areas.clone(), found))
}

/// For each header of a file, the place of the column of the table that has it. Case and accents do not matter.
fn places(
    recipe: &Recipe,
    table: &Table,
    columns: &[InputColumn],
    headers: &[&str],
) -> Vec<Option<usize>> {
    let areas = recipe.sources.iter().flat_map(|source| &source.areas);
    let known: HashMap<ColumnId, &AreaColumn> = areas
        .flat_map(|area| &area.columns)
        .map(|column| (column.id, column))
        .collect();
    let mut names: Vec<BTreeSet<String>> = columns
        .iter()
        .map(|column| {
            let headers = column.from.iter().filter_map(|id| known.get(id));
            let headers = headers.flat_map(|column| column.headers());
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
    let mut place = |header: &&str| {
        let header = plain(header);
        let place = names.iter().position(|names| names.contains(&header))?;
        // A column takes one header only.
        names[place].clear();
        Some(place)
    };
    headers.iter().map(&mut place).collect()
}

/// The type that a step gives to a column.
pub(crate) fn type_of(table: &Table, column: ColumnId) -> Option<&TypeChoice> {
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
    (area, columns): (AreaId, &[AreaColumn]),
    studies: &[ColumnStudy],
) -> Result<(), RunError> {
    let columns = columns.iter().zip(studies);
    let columns: Vec<Incoming<'_>> = columns
        .map(|(column, study)| Incoming {
            header: column.header.clone(),
            from: vec![column.id],
            study: Cow::Borrowed(study),
        })
        .collect();
    take(target, id, &[area], &columns)
}

/// Puts columns of some tables of files into a table of the project.
fn take(
    target: &mut Target<'_, '_>,
    id: TableId,
    new_areas: &[AreaId],
    incoming: &[Incoming<'_>],
) -> Result<(), RunError> {
    let place = target.recipe.tables.iter().position(|table| table.id == id);
    let place = place.ok_or(RunError::Unknown)?;
    let mut table = target.recipe.tables[place].clone();
    let mut names = names_of(&table);
    let Input::Areas { areas, columns } = &table.input else {
        return Err(RunError::Unknown);
    };
    let (mut areas, mut columns) = (areas.clone(), columns.clone());
    for area in new_areas {
        if !areas.contains(area) {
            areas.push(*area);
        }
    }
    // In a new reading of a file, most columns have their place already.
    let here = |new: &Incoming<'_>| {
        let mut columns = columns.iter();
        columns.position(|column| new.from.iter().any(|id| column.from.contains(id)))
    };
    let known: Vec<Option<usize>> = incoming.iter().map(here).collect();
    let is_free = |(place, _): &(usize, &InputColumn)| !known.contains(&Some(*place));
    let free: Vec<usize> = columns
        .iter()
        .enumerate()
        .filter(is_free)
        .map(|(place, _)| place)
        .collect();
    let candidates: Vec<InputColumn> = free.iter().map(|&place| columns[place].clone()).collect();
    let is_new = |(_, known): &(&Incoming<'_>, &Option<usize>)| known.is_none();
    let new = incoming.iter().zip(&known).filter(is_new);
    let headers: Vec<&str> = new.map(|(column, _)| column.header.as_str()).collect();
    let mut found = places(target.recipe, &table, &candidates, &headers).into_iter();

    let is_only_file = areas == new_areas;
    let mut steps = Vec::new();
    for (new, known) in incoming.iter().zip(known) {
        let matched = known.or_else(|| Some(free[found.next()??]));
        let column = if let Some(place) = matched {
            let column = &mut columns[place];
            for id in &new.from {
                if !column.from.contains(id) {
                    column.from.push(*id);
                }
            }
            let id = column.id;
            let has_steps = || {
                let mut steps = table.steps.iter();
                steps.any(|step| columns_of(&step.action).contains(&id))
            };
            if !is_only_file || has_steps() {
                ask_again(target, &mut table, id, &new.study)?;
                continue;
            }
            id
        } else {
            let id = ColumnId(target.recipe.take_id());
            columns.push(InputColumn {
                id,
                name: names.make(&new.header),
                from: new.from.clone(),
            });
            id
        };
        steps.extend(steps_of(
            target.recipe,
            target.keep,
            column,
            &new.study.guess,
        )?);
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
        let made = made_by(&step.action).into_iter();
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
        // No step that reads the column must see the words. Only the cleaning comes before, because it can show them.
        let uses = |step: &Step| match &step.action {
            Action::Clean { .. } => false,
            Action::Duplicates { columns, .. } if columns.is_empty() => true,
            action => columns_of(action).contains(&column),
        };
        let place = table.steps.iter().position(uses).unwrap_or(0);
        table.steps.splice(place..place, steps);
    }
    Ok(())
}

/// The column of a step that is only about one.
pub(crate) const fn own_column(action: &Action) -> Option<ColumnId> {
    match action {
        Action::Rename { column, .. }
        | Action::Missing { column, .. }
        | Action::Replace { column, .. }
        | Action::SetType { column, .. } => Some(*column),
        Action::Remove { .. }
        | Action::Clean { .. }
        | Action::Copy { .. }
        | Action::Join { .. }
        | Action::Formula { .. }
        | Action::Cut { .. }
        | Action::Fill { .. }
        | Action::Filter { .. }
        | Action::Duplicates { .. }
        | Action::Lookup { .. }
        | Action::Unpivot { .. }
        | Action::Group { .. }
        | Action::Pivot { .. }
        | Action::Rule { .. }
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
    pub headers: Vec<String>,
    /// True when the sheet has no other table.
    pub is_only: bool,
}

/// How a header is without the letters that change with the encoding of a file.
fn bones(header: &str) -> String {
    let letters = header.chars().filter(char::is_ascii_alphanumeric);
    letters.map(|letter| letter.to_ascii_lowercase()).collect()
}

/// For each old column, the place of the new header that is the same. The other headers of a column only count when
/// its main one is not there.
fn same_headers(old: &[AreaColumn], new: &[String]) -> Vec<Option<usize>> {
    let mut found = vec![None; old.len()];
    let mut free = vec![true; new.len()];
    for form in [plain, bones] {
        let new: Vec<String> = new.iter().map(|header| form(header)).collect();
        for others in [false, true] {
            for (column, found) in old.iter().zip(&mut found) {
                if found.is_some() {
                    continue;
                }
                let (first, most) = if others { (1, usize::MAX) } else { (0, 1) };
                let mut headers = column.headers().skip(first).take(most);
                *found = headers.find_map(|header| {
                    let wanted = form(header);
                    let is_it = |&place: &usize| free[place] && new[place] == wanted;
                    (0..new.len()).find(is_it).filter(|_| !wanted.is_empty())
                });
                if let Some(place) = *found {
                    free[place] = false;
                }
            }
        }
    }
    found
}

/// Keeps what a person said about the headers of a table: other names of its columns, and columns that nobody needs. A
/// header of the new reading is only what it is there.
fn keep_headers(old: &Area, new: &mut Area) {
    let mut taken: BTreeSet<String> = new.columns.iter().map(|one| plain(&one.header)).collect();
    for column in &mut new.columns {
        let Some(before) = old.columns.iter().find(|known| known.id == column.id) else {
            continue;
        };
        if !before.is(&column.header) && !before.is_like(&column.header) {
            // The header was damaged or read in another way, so the old one names nothing.
            column.also.extend(before.also.iter().cloned());
        } else {
            column.also.extend(before.headers().map(str::to_owned));
        }
        let also = &mut column.also;
        also.retain(|header| taken.insert(plain(header)));
        column.never.clone_from(&before.never);
    }
    new.ignored.retain(|header| taken.insert(plain(header)));
    let ignored = old.ignored.iter();
    let ignored = ignored.filter(|header| taken.insert(plain(header)));
    new.ignored.extend(ignored.cloned());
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
            let same = same_headers(&area.columns, &table.headers);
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
pub(crate) fn replace(recipe: &mut Recipe, earlier: &Earlier, new: &mut Area, keeps_file: bool) {
    let old = &earlier.area;
    new.id = old.id;
    if new.file.is_some() {
        new.file = old.file.or(new.file);
    }
    let headers: Vec<String> = new.columns.iter().map(|one| one.header.clone()).collect();
    let mut same = same_headers(&old.columns, &headers);
    if earlier.by_place {
        for place in 0..same.len() {
            if same[place].is_none() && !same.contains(&Some(place)) {
                same[place] = Some(place);
            }
        }
    }
    let is_position = |column: &AreaColumn| new.positions.contains(&column.id);
    let positions: Vec<bool> = new.columns.iter().map(is_position).collect();
    let mut renamed = Vec::new();
    let mut gone = Vec::new();
    gone.extend(old.file.filter(|_| !keeps_file));
    for (column, place) in old.columns.iter().zip(same) {
        let Some(place) = place else {
            gone.push(column.id);
            continue;
        };
        let new = &mut new.columns[place];
        new.id = column.id;
        if !column.is(&new.header) && !column.is_like(&new.header) {
            renamed.push((column.id, plain(&column.header), new.header.clone()));
        }
    }
    let columns = new.columns.iter().zip(positions);
    let positions = columns.filter(|(_, is_position)| *is_position);
    new.positions = positions.map(|(column, _)| column.id).collect();
    keep_headers(old, new);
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
        table.about.keep(is_left);
    }
}

/// The tables that take rows of a table of a file.
pub(crate) fn users(recipe: &Recipe, area: AreaId) -> Vec<TableId> {
    let tables = recipe.tables.iter();
    let uses = |table: &&Table| matches!(&table.input, Input::Areas { areas, .. } if areas.contains(&area));
    tables.filter(uses).map(|table| table.id).collect()
}
