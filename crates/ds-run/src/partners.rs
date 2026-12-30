//! Asks about rows that refer to a row of another table that is not there.

use crate::RunError;
use crate::compare::{Accepted, Asked};
use crate::relations::Ended;
use crate::save::{Decision, ReadArea};
use crate::shares::{EXAMPLES, Measured, areas_of, is_worse};
use crate::tables::{Decisions, reads};
use ds_engine::relations::Related;
use ds_engine::{Work, cache};
use ds_recipe::ids::{AreaId, RelationId, TableId};
use ds_recipe::private::{Portion, Share};
use ds_recipe::recipe::{Input, Recipe, Relation};
use std::collections::BTreeMap;
use std::ops::Range;

/// What a relation finds nothing for, among the rows that are there after the steps.
type Alone = BTreeMap<RelationId, Portion>;

/// Measures the relations of a table, and asks when nobody decided about rows without a partner, or when there are more
/// of them than before.
pub(crate) fn partners(
    work: &Work,
    decisions: Decisions<'_>,
    (id, ended): (TableId, &Ended),
    read: &[ReadArea],
    measured: &mut Measured,
    accepted: &Accepted,
) -> Result<Option<Decision>, RunError> {
    let Some(related) = &ended.related else {
        return Ok(None);
    };
    let recipe = decisions.1.usable(decisions.0);
    let relations = related.alone.iter().map(|(relation, rows)| {
        let mut all = recipe.relations.iter();
        let relation = all.find(|known| known.id == *relation);
        Ok((relation.ok_or(RunError::Unknown)?, *rows))
    });
    let relations: Vec<(&Relation, u64)> = relations.collect::<Result<_, RunError>>()?;
    let table = Found {
        work,
        id,
        ended,
        related,
    };
    for (relation, rows) in &relations {
        if relation.without_partner.is_none() && *rows > 0 {
            return Ok(Some(Decision::NoPartner {
                table: id,
                relation: relation.id,
                rows: *rows,
                examples: table.examples(relation, None)?,
            }));
        }
    }

    // A relation without a decision has nothing to compare: the next rows without a partner are a question of their own.
    let decided = |rows: &[u64], of: u64| -> Alone {
        let all = relations.iter().zip(rows);
        let all = all.filter(|((relation, _), _)| relation.without_partner.is_some());
        all.map(|((relation, _), rows)| (relation.id, Portion { rows: *rows, of }))
            .collect()
    };
    let rows: Vec<u64> = relations.iter().map(|(_, rows)| *rows).collect();
    measured.table.relations = decided(&rows, ended.there);
    let files = own_files(recipe, id, ended);
    for (place, area) in files.iter().enumerate() {
        let read = read.iter().find(|read| read.area == *area);
        let files = &read.ok_or(RunError::Unknown)?.files;
        let sizes: Vec<u64> = files.iter().map(|file| file.rows).collect();
        for (file, found) in related.of_files(work, (place, &sizes))?.iter().enumerate() {
            measured.relate((*area, file), decided(&found.alone, found.rows));
        }
    }
    for (relation, _) in relations {
        if relation.without_partner.is_some() {
            let own = (relation, files);
            if let Some(decision) = more(&table, decisions, own, read, measured, accepted)? {
                return Ok(Some(decision));
            }
        }
    }
    Ok(None)
}

/// The tables of files whose rows are still the rows of the table.
fn own_files<'a>(recipe: &'a Recipe, id: TableId, ended: &Ended) -> &'a [AreaId] {
    let table = recipe.tables.iter().find(|known| known.id == id);
    match table.map(|table| &table.input) {
        Some(Input::Areas { areas, .. }) if ended.stages.len() == 1 => areas,
        _ => &[],
    }
}

/// A table with what its relations found.
struct Found<'a> {
    work: &'a Work,
    id: TableId,
    ended: &'a Ended,
    related: &'a Related,
}

impl Found<'_> {
    /// Values without a partner, of some rows of a table of files or of all. Several columns are one text.
    fn examples(
        &self,
        relation: &Relation,
        rows: Option<(usize, Range<u64>)>,
    ) -> Result<Vec<String>, RunError> {
        let own = (relation.id, relation.columns.as_slice());
        let found = self
            .related
            .examples(self.work, &self.ended.own, own, rows, EXAMPLES)?;
        Ok(found.iter().map(|values| values.join(", ")).collect())
    }
}

/// Asks when a relation finds nothing for clearly more rows than before.
fn more(
    table: &Found<'_>,
    decisions: Decisions<'_>,
    (relation, files): (&Relation, &[AreaId]),
    read: &[ReadArea],
    measured: &Measured,
    accepted: &Accepted,
) -> Result<Option<Decision>, RunError> {
    let of = |share: Option<&Share>| share?.relations.get(&relation.id).copied();
    let decision = |area, before, now, examples, hash| Decision::FewPartners {
        area,
        table: table.id,
        relation: relation.id,
        before,
        now,
        examples,
        hash,
    };
    let mut answered = Portion::default();
    for (place, area) in files.iter().enumerate() {
        let read = read.iter().find(|read| read.area == *area);
        let read = read.ok_or(RunError::Unknown)?;
        let mut start = 0;
        for (index, file) in read.files.iter().enumerate() {
            let rows = start..start + file.rows;
            start = rows.end;
            let mut changed = read.changed.iter();
            let Some(changed) = changed.find(|changed| changed.hash == file.hash) else {
                continue;
            };
            // Without a last time, a person decided after it, and saw how many there are.
            let (Some(before), Some(now)) = (
                of(changed.before.get(&table.id)),
                of(measured.share_of(*area, index)),
            ) else {
                continue;
            };
            if !is_worse(now, before) {
                continue;
            }
            let asked = (Asked::NoPartner(relation.id), changed.hash.clone());
            if accepted.files.contains(&asked) {
                answered.rows += now.rows;
                answered.of += now.of;
                continue;
            }
            let examples = table.examples(relation, Some((place, rows)))?;
            let hash = changed.hash.clone();
            let decision = decision(Some(*area), before, now, examples, hash);
            return Ok(Some(match &changed.file {
                Some((source, name)) => decision.in_folder(*source, name, &changed.hash),
                None => decision,
            }));
        }
    }

    // What a file cannot say alone: the other table, and rows that are not the rows of a file anymore.
    let (recipe, checked, private) = decisions;
    let with_read = |id: TableId| {
        let mut all = reads(recipe, checked, id);
        all.push(id);
        areas_of(recipe, read, &all)
    };
    let own = with_read(table.id);
    let others = with_read(relation.to);
    let is_changed = |areas: &[&ReadArea]| {
        let mut areas = areas.iter();
        areas.any(|area| area.has_lost || !area.changed.is_empty())
    };
    if !(is_changed(&others) || files.is_empty() && is_changed(&own)) {
        return Ok(None);
    }
    let (Some(before), Some(now)) = (of(private.tables.get(&table.id)), of(Some(&measured.table)))
    else {
        return Ok(None);
    };
    // An answer about a new file says nothing about the other rows, which can miss what the other table lost.
    let left = Portion {
        rows: now.rows.saturating_sub(answered.rows),
        of: now.of.saturating_sub(answered.of),
    };
    if !is_worse(left, before) {
        return Ok(None);
    }
    let hashes = own.iter().chain(&others).map(|area| area.hash.as_bytes());
    let hash = cache::name("", &hashes.collect::<Vec<_>>());
    let examples = table.examples(relation, None)?;
    Ok(accepted.open(decision(None, before, now, examples, hash)))
}
