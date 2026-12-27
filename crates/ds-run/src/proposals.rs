//! The tables and relations that a database can have. Each proposal comes from the finished rows of the tables, and a
//! person decides about it.

use crate::RunError;
use crate::declared::{self, DeclaredReference};
use crate::evidence::{KeyFacts, Tables, describe, key};
use crate::files::{read_note, write_note};
use crate::loads;
use crate::prepare::Snapshot;
use crate::tables::{Areas, Decisions, chain, exceptions, finished};
use ds_engine::rows::keep_finished;
use ds_engine::{Work, cache};
use ds_model::structure::{
    self, Evidence, Key as KeyPlaces, Place, TableFacts, name_of_things, splits, still_holds,
};
use ds_recipe::check::{Checked, Column, ColumnType, check_with};
use ds_recipe::edit::NotThere;
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::names::Names;
use ds_recipe::recipe::{Key, Recipe, Refused, Table};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Version of the rules. Results of another version are not found, so they are looked for again.
const VERSION: u8 = 9;

/// Columns that say something about a thing, and not about each row. They can move to a table of these things.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Things {
    /// The table that has the columns.
    pub table: TableId,
    /// A name for the new table.
    pub name: String,
    /// The column that names each thing.
    pub key: ColumnId,
    /// The columns that move.
    pub columns: Vec<ColumnId>,
    /// Different things.
    pub things: u64,
    /// Rows of the table that name a thing.
    pub rows: u64,
    /// Rows that say something else about a thing than most of its rows.
    pub conflicts: u64,
    /// Rows that say something about a thing without its name.
    pub without_key: u64,
    /// Rows without a value that other rows of the same thing have.
    pub filled: u64,
    /// True when the column is the usual name of a thing.
    pub is_clear: bool,
}

/// Columns whose values are the key of rows in another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// The table that has the columns.
    pub table: TableId,
    /// The columns, in the order of the key.
    pub columns: Vec<ColumnId>,
    /// The other table.
    pub to: TableId,
    /// The key of the other table. Accepting the relation also decides it.
    pub key: Vec<ColumnId>,
    /// Different values.
    pub different: u64,
    /// Different values that the other table does not have.
    pub without_partner: u64,
    /// Rows with such a value.
    pub rows: u64,
    /// The columns with whole numbers that become texts, because the other side of the relation has texts.
    pub texts: Vec<(TableId, ColumnId)>,
    /// True when the names or the values say it without a doubt.
    pub is_clear: bool,
}

/// Something that a database can have.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Proposal {
    /// A table inside another one.
    Split(Things),
    /// A relation between two tables.
    Relation(Reference),
}

impl Proposal {
    /// True when some rows say something else, so a person has to decide about them.
    #[must_use]
    pub const fn has_exceptions(&self) -> bool {
        match self {
            Self::Split(things) => {
                things.conflicts > 0 || things.without_key > 0 || things.filled > 0
            }
            Self::Relation(reference) => reference.rows > 0,
        }
    }

    /// True when every row agrees and nothing else explains it, so a person can accept it together with others. The
    /// other ones need a look, one by one.
    #[must_use]
    pub const fn is_certain(&self) -> bool {
        let is_clear = match self {
            Self::Split(things) => things.is_clear,
            Self::Relation(reference) => reference.is_clear,
        };
        is_clear && !self.has_exceptions()
    }

    /// The table that changes.
    #[must_use]
    pub const fn table(&self) -> TableId {
        match self {
            Self::Split(things) => things.table,
            Self::Relation(reference) => reference.table,
        }
    }

    /// What the recipe remembers when a person does not want it.
    #[must_use]
    pub fn refusals(&self) -> Vec<Refused> {
        match self {
            Self::Split(things) => vec![Refused::Split { column: things.key }],
            Self::Relation(Reference { columns, to, .. }) => columns
                .iter()
                .map(|&column| Refused::Relation { column, to: *to })
                .collect(),
        }
    }

    /// Changes the recipe as the proposal says. `checked` has the types from before.
    ///
    /// # Errors
    ///
    /// When the recipe does not have its tables or columns any more.
    fn accept(&self, recipe: &mut Recipe, checked: &Checked) -> Result<(), NotThere> {
        match self {
            Self::Split(things) => {
                let mut names = Names::default();
                recipe
                    .tables
                    .iter()
                    .for_each(|known| names.take(&known.name));
                let name = names.make(&things.name);
                recipe.split(things.table, name, vec![things.key], things.columns.clone())?;
            }
            Self::Relation(reference) => {
                let mut tables = recipe.tables.iter();
                let other = tables.find(|known| known.id == reference.to);
                if other.ok_or(NotThere)?.key.is_none() {
                    let columns = reference.key.clone();
                    recipe.set_key(reference.to, Some(Key::Columns { columns }))?;
                }
                let columns = reference.columns.clone();
                // A relation that is already there is nothing that a person can still accept.
                let mut relations = recipe.relations.iter();
                let is_there = relations.any(|known| {
                    (known.from, known.to) == (reference.table, reference.to)
                        && known.columns == columns
                });
                if is_there {
                    return Err(NotThere);
                }
                recipe.relate_as_text(checked, reference.table, columns, reference.to)?;
            }
        }
        Ok(())
    }
}

/// A finished table with what the rules need.
struct Known<'a> {
    table: &'a Table,
    columns: &'a [Column],
    rows: u64,
    key: Option<KeyFacts>,
}

impl Known<'_> {
    fn id(&self, place: usize) -> Option<ColumnId> {
        Some(self.columns.get(place)?.id)
    }

    fn ids(&self, places: &[usize]) -> Option<Vec<ColumnId>> {
        places.iter().map(|&place| self.id(place)).collect()
    }

    fn place(&self, id: ColumnId) -> Option<usize> {
        self.columns.iter().position(|column| column.id == id)
    }

    /// The key when it names each row, so other tables can refer to it.
    fn names_rows(&self) -> Option<KeyPlaces> {
        let key = self.key.as_ref().filter(|key| key.repeated == 0)?;
        let columns: Option<Vec<usize>> = key.columns.iter().map(|&id| self.place(id)).collect();
        Some(KeyPlaces {
            columns: columns?,
            repeated: 0,
        })
    }
}

/// Everything that can change the proposals, besides the rows.
#[derive(Serialize)]
struct Seen<'a> {
    table: TableId,
    name: &'a str,
    finished: &'a str,
    columns: Vec<(ColumnId, &'a str, ColumnType)>,
    key: Option<&'a KeyFacts>,
    is_decided: bool,
    refused: &'a [Refused],
}

/// Looks for the tables and relations that nobody decided about. The ones that a person refused do not come back, and
/// neither does one that cannot be used.
///
/// The areas have all files that can be read. A table that cannot be calculated has no proposal, and neither has one of
/// `waiting`: a person first decides if it is a table of its own.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn proposals(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    waiting: &BTreeSet<TableId>,
) -> Result<Vec<Proposal>, RunError> {
    let decisions = snapshot.decisions();
    let mut areas = areas.clone();
    let mut names = Vec::new();
    let mut tables = Vec::new();
    let all = &snapshot.checked.usable(&snapshot.recipe).tables;
    for table in all.iter().filter(|table| !waiting.contains(&table.id)) {
        match finish(work, snapshot, &mut areas, table, &mut names) {
            Ok(known) => tables.push(known),
            Err(error) if error.is_of_table() => {}
            Err(error) => return Err(error),
        }
    }
    let seen: Vec<Seen<'_>> = tables
        .iter()
        .zip(&names)
        .map(|(known, name)| Seen {
            table: known.table.id,
            name: &known.table.name,
            finished: name,
            columns: known
                .columns
                .iter()
                .map(|column| (column.id, column.name.as_str(), column.kind))
                .collect(),
            key: known.key.as_ref(),
            is_decided: known.table.key.is_some(),
            refused: &known.table.refused,
        })
        .collect();
    let declared = declared::references(&snapshot.recipe, &areas);
    let seen = serde_json::to_vec(&(seen, &snapshot.recipe.relations, &declared));
    let seen = seen.map_err(|_| RunError::Unknown)?;
    let note = cache::name("p", &[&[VERSION], b"proposals", &seen]);
    if let Some(found) = read_note(work, &note)? {
        return Ok(found);
    }
    let found = look(work, decisions, &areas, (&tables, &names), &declared)?;
    names.extend(areas.made());
    keep_finished(work, &names)?;
    write_note(work, &note, &found)?;
    Ok(found)
}

/// Finishes a table and adds its name to the others.
fn finish<'a>(
    work: &Work,
    snapshot: &'a Snapshot,
    areas: &mut Areas,
    table: &'a Table,
    names: &mut Vec<String>,
) -> Result<Known<'a>, RunError> {
    let decisions = snapshot.decisions();
    let key = key(work, snapshot, areas, table, &mut Vec::new())?;
    let (stages, count) = chain(work, decisions, areas, table.id)?.whole()?;
    let states = snapshot.checked.tables.get(&table.id);
    let columns = &states.ok_or(RunError::Unknown)?.last;
    names.push(finished(work, decisions, areas, (table.id, &stages))?);
    Ok(Known {
        table,
        columns,
        rows: count.rows,
        key,
    })
}

fn look(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    (tables, names): (&[Known<'_>], &[String]),
    declared: &[DeclaredReference],
) -> Result<Vec<Proposal>, RunError> {
    let facts: Result<Vec<TableFacts>, RunError> = tables
        .iter()
        .zip(names)
        .map(|(known, name)| {
            let rows = (known.rows, known.columns);
            Ok(TableFacts {
                is_decided: known.table.key.is_some(),
                ..describe(work, &known.table.name, name, rows)?
            })
        })
        .collect();
    let facts = facts?;
    let mut evidence = Tables { work, names };
    let mut references = Vec::new();
    let found = self::references(tables, &facts, &mut evidence)?;
    let declared = self::declared(tables, declared, &mut evidence)?;
    // What the source says about a column counts more than its name and its values. A place only refers to what the
    // source says.
    let places: Vec<Vec<ColumnId>> = tables
        .iter()
        .map(|known| loads::places(decisions.0, known.table))
        .collect();
    let is_place = |id: &ColumnId| places.iter().any(|known| known.contains(id));
    let is_new = |guess: &Reference| {
        let mut declared = declared.iter();
        !guess.columns.iter().chain(&guess.key).any(is_place)
            && !declared.any(|known| (known.table, &known.columns) == (guess.table, &guess.columns))
    };
    let mut all: Vec<Reference> = found.into_iter().filter(is_new).collect();
    all.extend(declared);
    all.retain(|reference| is_open(decisions.0, tables, reference));
    for reference in all {
        references.extend(measured(work, decisions, areas, reference)?);
    }
    let mut found = Vec::new();
    for (place, (known, facts)) in tables.iter().zip(&facts).enumerate() {
        // A column that already refers to a table names nothing new. The second table would have the same things.
        let refers = |id: ColumnId| {
            let known = decisions.0.relations.iter().map(|known| &known.columns);
            let mut columns = known.chain(references.iter().map(|known| &known.columns));
            columns.any(|columns| *columns == [id])
        };
        let refused = |column: ColumnId| known.table.refused.contains(&Refused::Split { column });
        let without: Vec<usize> = known
            .columns
            .iter()
            .enumerate()
            .filter(|(_, column)| refers(column.id) || refused(column.id) || is_place(&column.id))
            .map(|(place, _)| place)
            .collect();
        let mut offered = Vec::new();
        for split in splits(place, facts, &without, &mut evidence)? {
            let columns: Vec<usize> = split.columns.iter().map(|(column, _)| *column).collect();
            let (Some(key), Some(moved)) = (known.id(split.key), known.ids(&columns)) else {
                continue;
            };
            let header = |place: usize| Some(facts.columns.get(place)?.header.as_str());
            let texts: Vec<&str> = columns.iter().filter_map(|&place| header(place)).collect();
            let rows = evidence.spread(&Place {
                table: place,
                columns: vec![split.key],
            })?;
            let things = Things {
                table: known.table.id,
                name: name_of_things(header(split.key).unwrap_or_default(), &texts),
                key,
                columns: moved,
                things: split.things,
                rows: rows.filled,
                conflicts: 0,
                without_key: 0,
                filled: 0,
                is_clear: split.is_clear,
            };
            offered.extend(tried(work, decisions, areas, things)?);
        }
        // Pets have an owner: the table of the owners comes first. Without the number of the owner in this table, the
        // phone would be the next best name for one, and the rows that do not agree would not be seen.
        let keys: Vec<ColumnId> = offered.iter().map(|things| things.key).collect();
        let is_last = |things: &Things| !things.columns.iter().any(|column| keys.contains(column));
        if offered.iter().any(is_last) {
            offered.retain(is_last);
        } else {
            offered.truncate(1);
        }
        found.extend(offered.into_iter().map(Proposal::Split));
    }
    found.extend(references.into_iter().map(Proposal::Relation));
    Ok(found)
}

/// The project after a proposal, or nothing when a part of it would not work.
#[must_use]
pub fn accepted(snapshot: &Snapshot, proposal: &Proposal) -> Option<Snapshot> {
    after(snapshot.decisions(), proposal)
}

fn after((recipe, checked, private): Decisions<'_>, proposal: &Proposal) -> Option<Snapshot> {
    let mut next = recipe.clone();
    proposal.accept(&mut next, checked).ok()?;
    let found = check_with(&next, private).ok()?;
    (found.broken.len() <= checked.broken.len()).then(|| Snapshot {
        recipe: Arc::new(next),
        checked: Arc::new(found),
        private: Arc::new(private.clone()),
    })
}

/// Makes the table in the working data, to count the rows that do not repeat it exactly as a run does.
fn tried(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    mut things: Things,
) -> Result<Option<Things>, RunError> {
    let Some(next) = after(decisions, &Proposal::Split(things.clone())) else {
        return Ok(None);
    };
    let is_new = |table: &&Table| !decisions.0.tables.iter().any(|known| known.id == table.id);
    let Some(new) = next.recipe.tables.iter().find(is_new) else {
        return Ok(None);
    };
    match exceptions(work, next.decisions(), areas, new.id) {
        Ok(Some((_, _, found))) => {
            things.conflicts = found.conflicts;
            things.without_key = found.without_key;
            things.filled = found.filled;
            Ok(Some(things))
        }
        Ok(None) => Ok(None),
        Err(error) if error.is_of_table() => Ok(None),
        Err(error) => Err(error),
    }
}

/// Finds what a relation changes. When columns become texts, their values can be written in another way than before, so
/// they are looked for again as a run does. A relation that cannot be used, or that loses its reason, is nothing.
fn measured(
    work: &Work,
    decisions: Decisions<'_>,
    areas: &Areas,
    mut reference: Reference,
) -> Result<Option<Reference>, RunError> {
    let Some(next) = after(decisions, &Proposal::Relation(reference.clone())) else {
        return Ok(None);
    };
    reference.texts = texts(decisions.1, &next.checked);
    if reference.texts.is_empty() {
        return Ok(Some(reference));
    }
    // Only the tables of the files are the same after a change of a type.
    let mut areas = Areas {
        files: areas.files.clone(),
        ..Areas::default()
    };
    let mut names = Vec::new();
    let mut places = Vec::new();
    for (table, columns) in [
        (reference.table, &reference.columns),
        (reference.to, &reference.key),
    ] {
        let mut tables = next.recipe.tables.iter();
        let table = tables.find(|known| known.id == table);
        let table = table.ok_or(RunError::Unknown)?;
        let known = match finish(work, &next, &mut areas, table, &mut names) {
            Ok(known) => known,
            Err(error) if error.is_of_table() => return Ok(None),
            Err(error) => return Err(error),
        };
        let columns: Option<Vec<usize>> = columns.iter().map(|&id| known.place(id)).collect();
        places.push(Place {
            table: places.len(),
            columns: columns.ok_or(RunError::Unknown)?,
        });
    }
    let [from, to] = places.as_slice() else {
        return Err(RunError::Unknown);
    };
    let mut evidence = Tables {
        work,
        names: &names,
    };
    let found = evidence.overlap(from, to)?;
    reference.different = found.different;
    reference.without_partner = found.without_partner;
    reference.rows = found.rows_without_partner;
    Ok(still_holds(found, reference.is_clear).then_some(reference))
}

/// The columns with whole numbers that are texts after a change.
fn texts(before: &Checked, after: &Checked) -> Vec<(TableId, ColumnId)> {
    let mut found = Vec::new();
    for (table, states) in &before.tables {
        let Some(after) = after.tables.get(table) else {
            continue;
        };
        let numbers = states.last.iter();
        let numbers = numbers.filter(|column| column.kind == ColumnType::Integer);
        let turned = numbers.filter(|column| {
            let mut after = after.last.iter();
            after.any(|known| known.id == column.id && known.kind == ColumnType::Text)
        });
        found.extend(turned.map(|column| (*table, column.id)));
    }
    found
}

/// True when a person did not decide about a relation and did not refuse it.
fn is_open(recipe: &Recipe, tables: &[Known<'_>], reference: &Reference) -> bool {
    let mut relations = recipe.relations.iter();
    if relations.any(|known| known.columns == reference.columns) {
        return false;
    }
    let mut tables = tables.iter().map(|known| known.table);
    let table = tables.find(|table| table.id == reference.table);
    let to = reference.to;
    let is_refused = |&column: &ColumnId| {
        let refused = Refused::Relation { column, to };
        table.is_some_and(|table| table.refused.contains(&refused))
    };
    !reference.columns.iter().all(is_refused)
}

/// The references of the databases that the rows confirm. The other table must name its rows with the same columns.
fn declared(
    tables: &[Known<'_>],
    declared: &[DeclaredReference],
    evidence: &mut Tables<'_>,
) -> Result<Vec<Reference>, RunError> {
    let place = |id: TableId| tables.iter().position(|known| known.table.id == id);
    let mut found = Vec::new();
    for reference in declared {
        let (Some(from), Some(to)) = (place(reference.table), place(reference.to)) else {
            continue;
        };
        let Some(key) = tables[to].names_rows() else {
            continue;
        };
        // The key of the other table gives the order.
        let columns = key.columns.iter().map(|&column| {
            let id = tables[to].id(column)?;
            let place = reference.key.iter().position(|known| *known == id)?;
            tables[from].place(*reference.columns.get(place)?)
        });
        let columns: Option<Vec<usize>> = columns.collect();
        let Some(columns) = columns.filter(|found| found.len() == reference.key.len()) else {
            continue;
        };
        let (Some(ids), Some(names)) = (tables[from].ids(&columns), tables[to].ids(&key.columns))
        else {
            continue;
        };
        let from = Place {
            table: from,
            columns,
        };
        let to = Place {
            table: to,
            columns: key.columns,
        };
        let overlap = evidence.overlap(&from, &to)?;
        if still_holds(overlap, true) {
            found.push(Reference {
                table: reference.table,
                columns: ids,
                to: reference.to,
                key: names,
                different: overlap.different,
                without_partner: overlap.without_partner,
                rows: overlap.rows_without_partner,
                texts: Vec::new(),
                is_clear: true,
            });
        }
    }
    Ok(found)
}

fn references(
    tables: &[Known<'_>],
    facts: &[TableFacts],
    evidence: &mut Tables<'_>,
) -> Result<Vec<Reference>, RunError> {
    let keys: Vec<Option<KeyPlaces>> = tables.iter().map(Known::names_rows).collect();
    let found = structure::relations(facts, &keys, evidence)?;
    Ok(found
        .into_iter()
        .filter_map(|relation| {
            let from = tables.get(relation.from.table)?;
            let to = tables.get(relation.to.table)?;
            Some(Reference {
                table: from.table.id,
                columns: from.ids(&relation.from.columns)?,
                to: to.table.id,
                key: to.ids(&relation.to.columns)?,
                different: relation.overlap.different,
                without_partner: relation.overlap.without_partner,
                rows: relation.overlap.rows_without_partner,
                texts: Vec::new(),
                is_clear: relation.is_clear,
            })
        })
        .collect())
}
