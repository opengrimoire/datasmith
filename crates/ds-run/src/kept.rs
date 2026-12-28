//! The keys that the rows of a database have. When it keeps them, a new row can refer to one that no file has.

use crate::RunError;
use crate::destination::last_inside;
use crate::inside::Kept;
use crate::prepare::Snapshot;
use crate::relations::key;
use crate::site::{Reach, Site, There};
use ds_engine::kept::KeptKeys;
use ds_engine::{EngineError, Work};
use ds_output::sqlite::resolve;
use ds_postgres::Password;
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
    Kept { site, last, .. }: Kept<'_>,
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
        let is_there = site.keys(&saved.name, &columns, |cells| Ok(kept.add(cells)?))?;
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
pub fn kept_tables(
    work: &Work,
    snapshot: &Snapshot,
    runs: &Runs,
    password: &Password,
) -> Result<KeptTables, RunError> {
    if snapshot.recipe.way() == Way::Replace || snapshot.recipe.relations.is_empty() {
        return Ok(KeptTables::new());
    }
    let find = || -> Result<KeptTables, RunError> {
        let recipe = &snapshot.recipe;
        let (path, reach);
        let site = match &snapshot.private.destination {
            Some(Place::File(place)) if !recipe.is_on_server() => {
                path = resolve(place)?;
                Site::File(&path)
            }
            Some(Place::Server(server)) if recipe.is_on_server() => {
                reach = Reach::new(server, password, recipe.id.to_string(), Some(work));
                Site::Server(&reach)
            }
            _ => return Ok(KeptTables::new()),
        };
        let there = site.there(recipe.way())?;
        if !there.is_some_and(|There { is_ours, .. }| is_ours) {
            return Ok(KeptTables::new());
        }
        let (last, known) = last_inside(runs, site)?;
        let found = last.as_ref().map(|last| {
            let kept = Kept {
                site,
                last,
                known: known.as_ref(),
            };
            read(work, snapshot, kept)
        });
        Ok(found.transpose()?.and_then(Result::ok).unwrap_or_default())
    };
    match find() {
        Err(error) if error.is_stopped() => Err(RunError::Engine(EngineError::Interrupted)),
        found => Ok(found.unwrap_or_default()),
    }
}
