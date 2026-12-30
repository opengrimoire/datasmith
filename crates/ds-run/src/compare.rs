//! Compares a file with the one that a person accepted the last time.
//!
//! A file with the same content is never compared again. Everything else that changed in a way that can give wrong
//! values is a decision of a person, and an answer is only good for the content that the person saw.

use crate::RunError;
use crate::files::{FoundArea, Letters};
use crate::looks::Reason;
use crate::save::{Changed, Decision, ReadArea};
use ds_engine::Work;
use ds_engine::column::results;
use ds_engine::table::{Part, Plan};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::check::{columns_of, made_by};
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId};
use ds_recipe::private::{Private, Shape};
use ds_recipe::program::Program;
use ds_recipe::reading::date::month_number;
use ds_recipe::reading::text::Encoding;
use ds_recipe::recipe::{Action, AreaDoubt, Input, Recipe, Step, TypeChoice};
use ds_recipe::words::{joined, plain, words};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What a person can accept about a file that changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Asked {
    /// Its letters.
    Letters(SourceId),
    /// Far fewer rows in one of its tables.
    FewRows(AreaId),
    /// More rows that are in no table.
    RowsOutside(AreaId),
    /// More tables in the sheet.
    MoreTables(AreaId),
    /// New sheets.
    MoreSheets(SourceId),
    /// Columns that a step turns into rows, and that the file does not have.
    NoColumns(AreaId),
    /// More rows that a step cannot use.
    NoFit(StepId),
    /// Far fewer rows that arrive in a table.
    FewSaved(TableId),
    /// More rows that refer to nothing.
    NoPartner(RelationId),
    /// Values of some columns that are written in another way. It has the first one, and what is different.
    OtherLook(ColumnId, Reason),
    /// Values of a step that only fit the other order of a date or the other decimal mark.
    OtherWay(StepId),
    /// Rows of a kind that nobody saw in the file before.
    Rows(AreaId),
    /// Files that are not in the folder anymore.
    FilesGone(SourceId),
    /// Numbers that the database would keep in another way, because they are longer.
    LongNumbers,
    /// Rows of a database that somebody changed, which get the values of the files.
    Overwrites(TableId),
    /// All rows of a file, also the ones that a table without a key has already.
    RowsThere(TableId),
    /// What happens with things of other people in the database.
    Others,
}

/// Answers of a person that are only good for what they saw.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Accepted {
    /// What can be different, with the hash of the content of the file.
    pub files: BTreeSet<(Asked, String)>,
    /// The files of a folder that the run leaves out, by the hash of their content.
    pub out: BTreeSet<(SourceId, String)>,
    /// The files of which a database only gets the rows that it does not have.
    pub left: BTreeSet<(TableId, String)>,
    /// The mark of the database that can be replaced.
    pub database: Option<String>,
}

impl Accepted {
    /// Accepts what a decision asks. It says no when only a change of the project or of a file helps.
    pub fn accept(&mut self, decision: &Decision) -> bool {
        if let Decision::Destination { mark, .. } | Decision::Structure { mark, .. } = decision {
            self.database = Some(mark.clone());
            return true;
        }
        let Some((asked, hash)) = decision.asked() else {
            return false;
        };
        self.files.insert((asked, hash.to_owned()));
        if let Decision::RowsThere { table, hash, .. } = decision {
            self.left.remove(&(*table, hash.clone()));
        }
        true
    }

    /// Goes on without the file of a folder that a decision is about, or without the rows that a database has already.
    /// It says no when the decision is about something else.
    pub fn leave_out(&mut self, decision: &Decision) -> bool {
        match decision {
            Decision::InFolder { source, hash, .. } if decision.can_be_left_out() => {
                self.out.insert((*source, hash.clone()));
                true
            }
            Decision::RowsThere { table, hash, .. } => {
                self.files.remove(&(Asked::RowsThere(*table), hash.clone()));
                self.left.insert((*table, hash.clone()));
                true
            }
            _ => false,
        }
    }

    /// Forgets the answers about steps that changed since then. What a person said about the files themselves stays.
    pub fn forget(&mut self, before: &Recipe, now: &Recipe) {
        self.files.retain(|(asked, _)| match asked {
            Asked::NoFit(step) | Asked::OtherWay(step) => {
                let columns = |recipe: &Recipe| {
                    let mut steps = recipe.tables.iter().flat_map(|table| &table.steps);
                    let step = steps.find(|known| known.id == *step);
                    step.map(|step| touched(&step.action))
                };
                let columns = (columns(before), columns(now));
                matches!(&columns, (Some(old), Some(new))
                    if steps_with(before, old) == steps_with(now, new))
            }
            Asked::OtherLook(column, _) => {
                let column = BTreeSet::from([*column]);
                steps_with(before, &column) == steps_with(now, &column)
            }
            Asked::FewSaved(table) => {
                let steps = |recipe: &Recipe| {
                    let table = recipe.tables.iter().find(|known| known.id == *table);
                    table.map(|table| table.steps.clone())
                };
                steps(before) == steps(now)
            }
            Asked::NoPartner(relation) => {
                let compared = |recipe: &Recipe| {
                    let mut relations = recipe.relations.iter();
                    let relation = relations.find(|known| known.id == *relation)?;
                    let other = recipe.tables.iter().find(|table| table.id == relation.to)?;
                    let key = other.key.clone();
                    Some((relation.columns.clone(), other.steps.clone(), key))
                };
                let columns = |recipe: &Recipe| {
                    let columns = compared(recipe).map(|(columns, ..)| columns);
                    columns.into_iter().flatten().collect::<BTreeSet<_>>()
                };
                let (old, new) = (columns(before), columns(now));
                compared(before) == compared(now)
                    && steps_with(before, &old) == steps_with(now, &new)
            }
            Asked::LongNumbers
            | Asked::Overwrites(_)
            | Asked::RowsThere(_)
            | Asked::Others
            | Asked::Letters(_)
            | Asked::FewRows(_)
            | Asked::RowsOutside(_)
            | Asked::MoreTables(_)
            | Asked::MoreSheets(_)
            | Asked::NoColumns(_)
            | Asked::Rows(_)
            | Asked::FilesGone(_) => true,
        });
    }

    /// True when a database only gets the rows of a file that it does not have.
    pub(crate) fn has_left(&self, decision: &Decision) -> bool {
        let Decision::RowsThere { table, hash, .. } = decision else {
            return false;
        };
        self.left.contains(&(*table, hash.clone()))
    }

    /// Gives the decision when nobody accepted it yet.
    pub(crate) fn open(&self, decision: Decision) -> Option<Decision> {
        let is_accepted = decision
            .asked()
            .is_some_and(|(asked, hash)| self.files.contains(&(asked, hash.to_owned())));
        (!is_accepted).then_some(decision)
    }
}

/// The columns that a step reads or makes.
fn touched(action: &Action) -> BTreeSet<ColumnId> {
    let made = made_by(action).into_iter().map(|new| new.id);
    columns_of(action).into_iter().chain(made).collect()
}

/// The steps that read or make one of the columns.
fn steps_with<'a>(recipe: &'a Recipe, columns: &BTreeSet<ColumnId>) -> Vec<&'a Step> {
    let steps = recipe.tables.iter().flat_map(|table| &table.steps);
    let steps = steps.filter(|step| !touched(&step.action).is_disjoint(columns));
    steps.collect()
}

/// Asks when the letters of a file show another encoding than the one that the recipe reads.
pub(crate) fn letters(
    source: SourceId,
    shape: Option<&Shape>,
    (letters, hash): (Letters, &str),
    accepted: &Accepted,
) -> Option<Decision> {
    let shape = shape.filter(|shape| shape.hash != hash)?;
    // The hint of an old encoding can be wrong each month in the same way, and a person already decided about it.
    // Letters that are right in UTF-8 are not an accident.
    let is_known = letters.found != Some(Encoding::Utf8) && letters.found == shape.letters;
    if letters.fit || is_known {
        return None;
    }
    accepted.open(Decision::Letters {
        source,
        damaged: letters.damaged,
        hash: hash.to_owned(),
    })
}

/// True when the columns that both files have are in another order, or have another writing. It changes nothing, so a
/// run only says it.
pub(crate) fn has_other_form(before: &Shape, now: &FoundArea) -> bool {
    let now = &now.loaded.columns;
    let shared = |own: &[String], others: &[String]| {
        let others: BTreeSet<String> = others.iter().map(|header| joined(header)).collect();
        let own = own.iter().filter(|header| others.contains(&joined(header)));
        own.cloned().collect::<Vec<_>>()
    };
    shared(&before.headers, now) != shared(now, &before.headers)
}

/// A sheet without the part of its name that changes with the month: `Notes March` and `Notes April` are the same.
fn kind_of_sheet(name: &str) -> String {
    let words = words(name).into_iter().map(|word| {
        let is_number = word.starts_with(|letter: char| letter.is_ascii_digit());
        if is_number || month_number(&word).is_some() {
            "#".to_owned()
        } else {
            word
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Asks when a file has sheets that no accepted file had. The sheet of a table of the project is never new, also when
/// it has another name in each file. A new file of a folder is compared with all the others, so there a month in a name
/// does not matter.
pub(crate) fn sheets(
    source: SourceId,
    (found, hash): (&[&FoundArea], &str),
    before: &[&Shape],
    is_same_file: bool,
    accepted: &Accepted,
) -> Option<Decision> {
    let now = &found.first()?.sheets;
    if before.is_empty() || before.iter().any(|shape| shape.hash == hash) {
        return None;
    }
    let kind = |name: &String| {
        if is_same_file {
            plain(name)
        } else {
            kind_of_sheet(name)
        }
    };
    let count = |names: &[String], wanted: &String| {
        let kinds = names.iter().map(&kind);
        kinds.filter(|kind| kind == wanted).count()
    };
    let before: Option<Vec<&Vec<String>>> =
        before.iter().map(|shape| shape.sheets.as_ref()).collect();
    let before = before?;
    let is_new = |name: &&String| {
        let kind = kind(name);
        let most = before.iter().map(|names| count(names, &kind)).max();
        let is_read = |found: &&FoundArea| found.loaded.sheet.as_ref() == Some(name);
        !found.iter().any(is_read) && most.is_some_and(|most| count(now, &kind) > most)
    };
    let names: Vec<String> = now.iter().filter(is_new).cloned().collect();
    let decision = Decision::MoreSheets {
        source,
        names,
        hash: hash.to_owned(),
    };
    let is_one = matches!(&decision, Decision::MoreSheets { names, .. } if !names.is_empty());
    accepted.open(decision).filter(|_| is_one)
}

/// Asks when a table of a file lost most of its rows, or when it has something that no person saw before: more tables,
/// more rows outside of them, or a new kind of row that can be a total or a note.
pub(crate) fn size(
    area: AreaId,
    shape: Option<&Shape>,
    (found, hash): (&FoundArea, &str),
    accepted: &Accepted,
) -> Option<Decision> {
    let shape = shape.filter(|shape| shape.hash != hash)?;
    let hash = || hash.to_owned();
    let now = found.data_rows();
    let few = (now < shape.rows.div_ceil(2)).then(|| Decision::FewRows {
        area,
        before: shape.rows,
        now,
        hash: hash(),
    });
    let tables = shape.tables.filter(|before| found.tables > *before);
    let tables = tables.map(|before| Decision::MoreTables {
        area,
        before,
        now: found.tables,
        hash: hash(),
    });
    let outside = shape.outside.filter(|before| found.outside > *before);
    let outside = outside.map(|before| Decision::RowsOutside {
        area,
        before,
        now: found.outside,
        hash: hash(),
    });
    let is_new = |doubt: &AreaDoubt| {
        // The letters have their own question, and a run finds the header of the recipe or no table.
        let is_about_rows = !matches!(doubt, AreaDoubt::Letters | AreaDoubt::Header);
        let known = shape.doubts.as_ref();
        is_about_rows && known.is_some_and(|known| !known.contains(doubt))
    };
    let doubts = found.loaded.doubts.iter().copied().filter(is_new);
    let doubts: Vec<AreaDoubt> = doubts.collect();
    let rows = (!doubts.is_empty()).then(|| Decision::Rows {
        area,
        doubts,
        hash: hash(),
    });
    [few, tables, outside, rows]
        .into_iter()
        .flatten()
        .find_map(|decision| accepted.open(decision))
}

/// Asks when values of a file that changed do not fit a step, and fit it with the other order of the date or the other
/// decimal mark. The values that fit both ways can then be wrong too.
///
/// It gets the plans of all stages of one table. The later stages have the rows of all its files together, so there the
/// question is about the file that changed.
pub(crate) fn other_way(
    work: &Work,
    stages: &[Plan<'_>],
    private: &Private,
    files: &[ReadArea],
    accepted: &Accepted,
) -> Result<Option<Decision>, RunError> {
    let changed = files.iter().flat_map(|file| {
        let changed = file.changed.iter();
        changed.map(|changed| (file.area, changed))
    });
    for (id, changed) in changed {
        let first = stages.first();
        let Some(own) = first.and_then(|plan| own_part(plan, id, changed)) else {
            continue;
        };
        let steps = stages.iter().enumerate().flat_map(|(stage, plan)| {
            let part = if stage == 0 {
                Some(&own)
            } else {
                plan.parts.first()
            };
            let steps = plan.table.steps.iter().enumerate();
            steps.filter_map(move |(at, step)| Some((plan, part?, at, step)))
        });
        for (plan, part, at, step) in steps {
            let table = plan.table;
            let Action::SetType { column, to, .. } = &step.action else {
                continue;
            };
            let Some(other) = to.other_way().filter(|_| !step.off) else {
                continue;
            };
            let decision = |turned| Decision::OtherWay {
                area: id,
                table: table.id,
                step: step.id,
                turned,
                hash: changed.hash.clone(),
            };
            if accepted.open(decision(None)).is_none() {
                continue;
            }
            let mut steps = table.steps[..=at].to_vec();
            let program = |steps: &[_]| {
                Program::of(steps, *column, &plan.states.found, private)
                    .map_err(|error| RunError::NeedsValues(error.0))
            };
            let now = program(&steps)?;
            if let Some(Action::SetType { to, .. }) = steps.last_mut().map(|step| &mut step.action)
            {
                to.clone_from(&other);
            }
            let turned = program(&steps)?;
            let mut is_other = false;
            let mut is_now = false;
            let mut digits = 0;
            let see = |outcomes: &[Outcome<'_>], _| {
                if let [now, other] = outcomes {
                    is_other |= is_misfit(now.state) && other.state == State::Value;
                    is_now |= is_misfit(other.state) && now.state == State::Value;
                    digits = digits.max(digits_of(other));
                }
            };
            results(
                work,
                &part.source,
                part.shape,
                part.area.rows,
                &[&now, &turned],
                // A step can make the column from others, so all of them count.
                |column| plan.place(part, column),
                see,
            )?;
            if is_other {
                // The step reads all files of the table, so it can only turn when this one is alone.
                let is_alone = changed.file.is_none()
                    && matches!(&stages[0].table.input, Input::Areas { areas, .. } if areas.len() == 1);
                let turned = (is_alone && !is_now).then(|| with_digits(other, to, digits));
                let decision = decision(turned);
                return Ok(Some(match &changed.file {
                    Some((source, name)) => decision.in_folder(*source, name, &changed.hash),
                    None => decision,
                }));
            }
        }
    }
    Ok(None)
}

/// A file that changed as the only one of its table. The part of a folder has all its files together.
pub(crate) fn own_part<'a>(plan: &Plan<'a>, area: AreaId, changed: &Changed) -> Option<Part<'a>> {
    let all = plan.parts.iter().find(|part| part.area.id == area)?;
    let places = all.area.ids().zip(&changed.found.places);
    Some(Part {
        source: changed.found.loaded.source.clone(),
        shape: changed.found.loaded.shape(),
        area: all.area,
        places: places
            .filter_map(|(column, place)| Some((column, (*place)?)))
            .collect(),
    })
}

/// The digits after the decimal mark of a value.
fn digits_of(outcome: &Outcome<'_>) -> usize {
    let text = outcome
        .text
        .as_deref()
        .filter(|_| outcome.state == State::Value);
    let decimals = text.and_then(|text| text.split_once('.'));
    decimals.map_or(0, |(_, decimals)| decimals.len())
}

/// The other way with the digits that the values need, and not less than the column has now.
fn with_digits(other: TypeChoice, now: &TypeChoice, seen: usize) -> TypeChoice {
    let TypeChoice::Decimal { mark, scale, unit } = other else {
        return other;
    };
    let before = match now {
        TypeChoice::Decimal { scale, .. } => *scale,
        _ => 0,
    };
    let seen = u8::try_from(seen).unwrap_or(scale);
    match before.max(seen).min(scale) {
        0 => TypeChoice::Integer { mark, unit },
        scale => TypeChoice::Decimal { mark, scale, unit },
    }
}

pub(crate) const fn is_misfit(state: State) -> bool {
    matches!(state, State::Misfit | State::MisfitEmptied)
}
