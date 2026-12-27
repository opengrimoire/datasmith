//! The keys that the rows of a database have. When it keeps them, a new row can refer to one that no file has.

use crate::RunError;
use crate::destination::last_inside;
use crate::inside::{Kept, see};
use crate::prepare::Snapshot;
use crate::relations::key;
use ds_engine::kept::KeptKeys;
use ds_engine::{EngineError, Work};
use ds_output::sqlite::{Mark, keys, resolve};
use ds_project::runs::Runs;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::TableId;
use ds_recipe::place::Place;
use ds_recipe::recipe::Way;
use std::collections::{BTreeMap, BTreeSet};

/// The tables with the keys, by the table of the recipe.
pub type KeptTables = BTreeMap<TableId, String>;

/// Reads the keys of all tables that others refer to. The answer is the first table that is not in the database as the
/// recipe has it now: the run cannot keep that database.
pub(crate) fn read(
    work: &Work,
    snapshot: &Snapshot,
    Kept { place, last, .. }: Kept<'_>,
) -> Result<Result<KeptTables, TableId>, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let relations = recipe.relations.iter();
    let needed: BTreeSet<TableId> = relations.map(|relation| relation.to).collect();
    let mut found = KeptTables::new();
    for id in needed {
        let own = key(recipe, id).ok_or(RunError::Unknown)?;
        let states = snapshot.checked.tables.get(&id).ok_or(RunError::Unknown)?;
        let saved = last.structure.iter().find(|table| table.table == id);
        let Some(saved) = saved.filter(|saved| saved.key == own) else {
            return Ok(Err(id));
        };
        let columns = own.iter().map(|column| {
            let mut known = saved.columns.iter();
            let known = known.find(|known| known.column == *column)?;
            let mut now = states.last.iter();
            let is_same = now.any(|now| now.id == *column && now.kind == known.kind);
            is_same.then_some((known.name.as_str(), known.kind))
        });
        let Some(columns) = columns.collect::<Option<Vec<(&str, ColumnType)>>>() else {
            return Ok(Err(id));
        };
        let kinds: Vec<ColumnType> = columns.iter().map(|(_, kind)| *kind).collect();
        let mut kept = KeptKeys::new(work, &kinds)?;
        let is_there =
            keys::<RunError>(place, &saved.name, &columns, |cells| Ok(kept.add(cells)?))?;
        if !is_there {
            return Ok(Err(id));
        }
        found.insert(id, kept.finish()?);
    }
    Ok(Ok(found))
}

/// The same for the screens, before a run. A database that cannot be read now has no keys here: the run looks again, and
/// says what is wrong.
///
/// # Errors
///
/// When the work was stopped.
pub fn kept_tables(work: &Work, snapshot: &Snapshot, runs: &Runs) -> Result<KeptTables, RunError> {
    if snapshot.recipe.way() == Way::Replace || snapshot.recipe.relations.is_empty() {
        return Ok(KeptTables::new());
    }
    let destination = snapshot.private.destination.as_ref();
    let Some(place) = destination.and_then(Place::file) else {
        return Ok(KeptTables::new());
    };
    let find = || -> Result<KeptTables, RunError> {
        let place = resolve(place)?;
        let is_ours = see(&place)?.is_some_and(|mark| mark.as_ref().is_none_or(Mark::is_ours));
        if !is_ours {
            return Ok(KeptTables::new());
        }
        let (last, known) = last_inside(runs, &place)?;
        let found = last.as_ref().map(|last| {
            let kept = Kept {
                place: &place,
                last,
                known: known.as_ref(),
            };
            read(work, snapshot, kept)
        });
        Ok(found.transpose()?.and_then(Result::ok).unwrap_or_default())
    };
    match find() {
        Err(RunError::Engine(EngineError::Interrupted)) => {
            Err(RunError::Engine(EngineError::Interrupted))
        }
        found => Ok(found.unwrap_or_default()),
    }
}
