//! Compares a file with the one that a person accepted the last time.
//!
//! A file with the same content is never compared again. Everything else that changed in a way that can give wrong
//! values is a decision of a person, and an answer is only good for the content that the person saw.

use crate::RunError;
use crate::files::{FoundArea, Letters};
use crate::save::{Decision, ReadArea};
use ds_engine::Work;
use ds_engine::column::results;
use ds_engine::table::{Part, Plan};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::ids::{AreaId, SourceId, StepId};
use ds_recipe::private::{Private, Shape};
use ds_recipe::program::Program;
use ds_recipe::reading::text::Encoding;
use ds_recipe::recipe::{Action, AreaDoubt};
use std::collections::BTreeSet;

/// What a person can accept about a file that changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asked {
    /// Its letters.
    Letters(SourceId),
    /// Far fewer rows in one of its tables.
    FewRows(AreaId),
    /// More rows that are in no table.
    RowsOutside(AreaId),
    /// More tables in the sheet.
    MoreTables(AreaId),
    /// Values of a step that only fit the other order of a date or the other decimal mark.
    OtherWay(StepId),
    /// Rows of a kind that nobody saw in the file before.
    Rows(AreaId),
    /// Files that are not in the folder anymore.
    FilesGone(SourceId),
}

/// Answers of a person that are only good for what they saw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accepted {
    /// What can be different, with the hash of the content of the file.
    pub files: BTreeSet<(Asked, String)>,
    /// The files of a folder that the run leaves out, by the hash of their content.
    pub out: BTreeSet<(SourceId, String)>,
    /// The mark of the database that can be replaced.
    pub database: Option<String>,
}

impl Accepted {
    /// Accepts what a decision asks. It says no when only a change of the project or of a file helps.
    pub fn accept(&mut self, decision: &Decision) -> bool {
        if let Decision::Destination { mark, .. } = decision {
            self.database = Some(mark.clone());
            return true;
        }
        let Some((asked, hash)) = decision.asked() else {
            return false;
        };
        self.files.insert((asked, hash.to_owned()));
        true
    }

    /// Goes on without the file of a folder that a decision is about. It says no when it is about something else.
    pub fn leave_out(&mut self, decision: &Decision) -> bool {
        match decision {
            Decision::InFolder { source, hash, .. } if decision.can_be_left_out() => {
                self.out.insert((*source, hash.clone()));
                true
            }
            _ => false,
        }
    }

    /// Gives the decision when nobody accepted it yet.
    pub(crate) fn open(&self, decision: Decision) -> Option<Decision> {
        let is_accepted = decision
            .asked()
            .is_some_and(|(asked, hash)| self.files.contains(&(asked, hash.to_owned())));
        (!is_accepted).then_some(decision)
    }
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
        let mut parts = stages.iter().take(1).flat_map(|plan| &plan.parts);
        let Some(all) = parts.find(|part| part.area.id == id) else {
            continue;
        };
        // The part of a folder has all its files together, and only the new one is in question.
        let places = all.area.ids().zip(&changed.found.places);
        let own = Part {
            source: changed.found.loaded.source.clone(),
            shape: changed.found.loaded.shape(),
            area: all.area,
            places: places
                .filter_map(|(column, place)| Some((column, (*place)?)))
                .collect(),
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
            let decision = Decision::OtherWay {
                area: id,
                table: table.id,
                step: step.id,
                hash: changed.hash.clone(),
            };
            let Some(decision) = accepted.open(decision) else {
                continue;
            };
            let mut steps = table.steps[..=at].to_vec();
            let program = |steps: &[_]| {
                Program::of(steps, *column, &plan.states.found, private)
                    .map_err(|error| RunError::NeedsValues(error.0))
            };
            let now = program(&steps)?;
            if let Some(Action::SetType { to, .. }) = steps.last_mut().map(|step| &mut step.action)
            {
                *to = other;
            }
            let other = program(&steps)?;
            let mut is_other = false;
            let see = |outcomes: &[Outcome<'_>], _| {
                if let [now, other] = outcomes {
                    is_other |= is_misfit(now.state) && other.state == State::Value;
                }
            };
            results(
                work,
                &part.source,
                part.shape,
                part.area.rows,
                &[&now, &other],
                // A step can make the column from others, so all of them count.
                |column| plan.place(part, column),
                see,
            )?;
            if is_other {
                return Ok(Some(match &changed.file {
                    Some((source, name)) => decision.in_folder(*source, name, &changed.hash),
                    None => decision,
                }));
            }
        }
    }
    Ok(None)
}

const fn is_misfit(state: State) -> bool {
    matches!(state, State::Misfit | State::MisfitEmptied)
}
