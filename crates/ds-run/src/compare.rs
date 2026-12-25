//! Compares a file with the one that a person accepted the last time.
//!
//! A file with the same content is never compared again. Everything else that changed in a way that can give wrong
//! values is a decision of a person, and an answer is only good for the content that the person saw.

use crate::RunError;
use crate::files::{FoundArea, Letters};
use crate::save::Decision;
use ds_engine::Work;
use ds_engine::column::{SourceColumn, different};
use ds_recipe::cells::{Program, State};
use ds_recipe::ids::{AreaId, SourceId, StepId};
use ds_recipe::private::{Private, Shape};
use ds_recipe::reading::text::Encoding;
use ds_recipe::recipe::{Action, Area, Input, Table};
use std::collections::{BTreeMap, BTreeSet};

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
}

/// Answers of a person that are only good for what they saw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Accepted {
    /// What can be different, with the hash of the content of the file.
    pub files: BTreeSet<(Asked, String)>,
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

    /// Gives the decision when nobody accepted it yet.
    fn open(&self, decision: Decision) -> Option<Decision> {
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

/// Asks when a table of a file lost most of its rows, or when its sheet has more than the tables that a person saw.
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
    [few, tables, outside]
        .into_iter()
        .flatten()
        .find_map(|decision| accepted.open(decision))
}

/// Asks when values of a file that changed do not fit a step, and fit it with the other order of the date or the other
/// decimal mark. The values that fit both ways can then be wrong too.
pub(crate) fn other_way(
    work: &Work,
    table: &Table,
    sources: &BTreeMap<AreaId, &Area>,
    private: &Private,
    files: &[(AreaId, FoundArea, String)],
    accepted: &Accepted,
) -> Result<Option<Decision>, RunError> {
    let Input::Areas { areas, columns } = &table.input else {
        return Ok(None);
    };
    for (id, found, hash) in files.iter().filter(|(id, ..)| areas.contains(id)) {
        let shape = private.shapes.get(id);
        if shape.is_none_or(|shape| shape.hash == *hash) {
            continue;
        }
        let area = sources.get(id).ok_or(RunError::Unknown)?;
        for (at, step) in table.steps.iter().enumerate() {
            let Action::SetType { column, to, .. } = &step.action else {
                continue;
            };
            let Some(other) = to.other_way().filter(|_| !step.off) else {
                continue;
            };
            let from = columns.iter().find(|known| known.id == *column);
            let is_from = |id| from.is_some_and(|column| column.from.contains(&id));
            let mut places = area.columns.iter().zip(&found.places);
            let place = places.find_map(|(known, place)| is_from(known.id).then_some(*place)?);
            let decision = Decision::OtherWay {
                area: *id,
                table: table.id,
                step: step.id,
                hash: hash.clone(),
            };
            let (Some(index), Some(decision)) = (place, accepted.open(decision)) else {
                continue;
            };
            let mut steps = table.steps[..=at].to_vec();
            let program = |steps: &[_]| {
                Program::of(steps, *column, private).map_err(|error| RunError::NeedsValues(error.0))
            };
            let now = program(&steps)?;
            if let Some(Action::SetType { to, .. }) = steps.last_mut().map(|step| &mut step.action)
            {
                *to = other;
            }
            let other = program(&steps)?;
            let source = SourceColumn {
                table: &found.loaded.source,
                shape: found.loaded.shape(),
                index,
            };
            let mut is_other = false;
            different(work, source, area.rows, |text, stored, _| {
                is_other = is_other
                    || (is_misfit(now.run(text, stored).state)
                        && other.run(text, stored).state == State::Value);
            })?;
            if is_other {
                return Ok(Some(decision));
            }
        }
    }
    Ok(None)
}

const fn is_misfit(state: State) -> bool {
    matches!(state, State::Misfit | State::MisfitEmptied)
}
