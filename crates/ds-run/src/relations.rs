//! What the relations of a project do with the rows of its tables, after all their steps.

use crate::RunError;
use crate::tables::{Areas, Count, Decisions, end, finished};
use ds_engine::Work;
use ds_engine::lookup::Finished;
use ds_engine::relations::{Reference, Related, relate, with_missing};
use ds_engine::rows::Rows;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::recipe::{Key, Recipe, WithoutPartner};
use std::collections::BTreeMap;

/// A table after its relations.
#[derive(Clone, Debug)]
pub struct Ended {
    /// The rows of each stage. The last one also says which rows a relation set aside.
    pub stages: Vec<Rows>,
    /// Where the rows of the files ended.
    pub count: Count,
    /// The final table.
    pub table: Finished,
    /// The final table before its relations.
    pub own: Finished,
    /// The number of its rows.
    pub there: u64,
    /// What its relations found. A table without relations has nothing here.
    pub related: Option<Related>,
}

/// The columns of the key that a relation can refer to.
pub(crate) fn key(recipe: &Recipe, table: TableId) -> Option<&[ColumnId]> {
    let table = recipe.tables.iter().find(|known| known.id == table)?;
    match table.key.as_ref()? {
        Key::Columns { columns } => Some(columns),
        Key::Generated { .. } => None,
    }
}

/// The tables that a relation connects.
#[must_use]
pub fn is_related(recipe: &Recipe, table: TableId) -> bool {
    let mut relations = recipe.relations.iter();
    relations.any(|relation| relation.from == table || relation.to == table)
}

/// Finishes tables that have the rows of all their stages, and does what their relations say. A relation to a table that
/// is not among them does nothing.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn end_all(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    counted: Vec<(TableId, Vec<Rows>, Count)>,
) -> Result<BTreeMap<TableId, Ended>, RunError> {
    let checked = decisions.1;
    let recipe = checked.usable(decisions.0);
    let counted = counted.into_iter();
    let mut counted: BTreeMap<_, _> = counted
        .map(|(id, rows, count)| (id, (rows, count)))
        .collect();
    let mut all: BTreeMap<TableId, Ended> = BTreeMap::new();
    for id in &checked.by_relation {
        let Some((mut stages, mut count)) = counted.remove(id) else {
            continue;
        };
        let states = checked.tables.get(id).ok_or(RunError::Unknown)?;
        let own = Finished {
            table: finished(work, decisions, areas, (*id, &stages))?,
            columns: states.last.clone(),
        };
        let last = stages.last_mut().ok_or(RunError::Unknown)?;
        let there = last.kept;
        let relations = recipe.relations.iter().filter(|known| known.from == *id);
        let references = relations.filter_map(|relation| {
            Some(Reference {
                relation: relation.id,
                columns: &relation.columns,
                without_partner: relation.without_partner,
                other: &all.get(&relation.to)?.table,
                key: key(recipe, relation.to)?,
                kept: areas.kept.get(&relation.to).map(String::as_str),
            })
        });
        let references: Vec<Reference<'_>> = references.collect();
        let related = if references.is_empty() {
            None
        } else {
            Some(relate(work, &own, last, &references)?)
        };
        let mut table = own.clone();
        if let Some(related) = &related {
            table = related.finished.clone();
            *last = related.rows.clone();
            count = end(work, checked, areas, *id, &stages)?;
        }
        let ended = Ended {
            stages,
            count,
            table,
            own,
            there,
            related,
        };
        all.insert(*id, ended);
    }

    // The rows that wait are out of all tables now, so nobody adds a key only for them.
    for id in &checked.by_relation {
        let adds = recipe.relations.iter().filter(|relation| {
            relation.to == *id && relation.without_partner == Some(WithoutPartner::Add)
        });
        let others = adds.filter_map(|relation| {
            let other = all.get(&relation.from)?;
            Some((&other.table, relation.columns.as_slice()))
        });
        let others: Vec<(&Finished, &[ColumnId])> = others.collect();
        let (Some(own), Some(key), false) = (all.get(id), key(recipe, *id), others.is_empty())
        else {
            continue;
        };
        let last = own.stages.last().ok_or(RunError::Unknown)?;
        let rows = (last.all(), last.kept);
        let kept = areas.kept.get(id).map(String::as_str);
        let (table, added) = with_missing(work, (&own.table, key), rows, &others, kept)?;
        if let Some(own) = all.get_mut(id) {
            own.table = table;
            own.count.added = added;
            own.count.rows += added;
        }
    }
    Ok(all)
}
