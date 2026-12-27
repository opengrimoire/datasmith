//! What the rows of finished tables say about their keys.

use crate::RunError;
use crate::declared;
use crate::files::{read_note, write_note};
use crate::prepare::Snapshot;
use crate::tables::{Areas, chain, finish_read, finished, finished_name};
use ds_engine::facts;
use ds_engine::rows::{Order, Rows, alike, keep_finished};
use ds_engine::{Work, cache};
use ds_model::structure::{
    self, ColumnFacts, Evidence, Overlap, Place, Repetition, Spread, TableFacts, Versions,
};
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::reading::Reading;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{Key, Table};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Version of the rules for a key. Results of another version are not found, so they are looked for again.
const VERSION: u8 = 5;

/// Counts of finished tables, by their place in the list.
pub(crate) struct Tables<'a> {
    pub(crate) work: &'a Work,
    pub(crate) names: &'a [String],
}

impl Tables<'_> {
    fn name(&self, table: usize) -> Result<&str, RunError> {
        let name = self.names.get(table).ok_or(RunError::Unknown)?;
        Ok(name.as_str())
    }
}

impl Evidence for Tables<'_> {
    type Error = RunError;

    fn spread(&mut self, place: &Place) -> Result<Spread, RunError> {
        let found = facts::spread(self.work, self.name(place.table)?, &place.columns)?;
        Ok(Spread {
            filled: found.filled,
            different: found.different,
        })
    }

    fn repetition(
        &mut self,
        table: usize,
        by: usize,
        decided: usize,
        among: Option<usize>,
    ) -> Result<Repetition, RunError> {
        let found = facts::repetition(self.work, self.name(table)?, (by, decided), among)?;
        // Two rows that are chosen without looking have the same value this often.
        let all = u128::from(found.rows).pow(2).max(1);
        let others = all.saturating_sub(found.squares);
        let by_chance = u128::from(found.repeated) * others / all;
        Ok(Repetition {
            repeated: found.repeated,
            exceptions: found.exceptions,
            by_chance: u64::try_from(by_chance).unwrap_or(u64::MAX),
        })
    }

    fn range(&mut self, table: usize, column: usize) -> Result<Option<u64>, RunError> {
        Ok(facts::range(self.work, self.name(table)?, column)?)
    }

    fn overlap(&mut self, from: &Place, to: &Place) -> Result<Overlap, RunError> {
        let from = (self.name(from.table)?, from.columns.as_slice());
        let to = (self.name(to.table)?, to.columns.as_slice());
        let found = facts::overlap(self.work, from, to)?;
        Ok(Overlap {
            different: found.different,
            without_partner: found.without_partner,
            rows_without_partner: found.rows_without_partner,
        })
    }
}

/// How the rules see a type. The decimals and the order of a date do not matter for them.
const fn reading(kind: ColumnType) -> Reading {
    match kind {
        ColumnType::Raw | ColumnType::Text => Reading::Text,
        ColumnType::Integer => Reading::Integer {
            mark: Mark::Point,
            unit: None,
        },
        ColumnType::Decimal { scale } => Reading::Decimal {
            mark: Mark::Point,
            scale,
            unit: None,
        },
        ColumnType::Date | ColumnType::DateTime => Reading::Date {
            formats: Vec::new(),
            short_years: None,
        },
        ColumnType::Time => Reading::Time,
        ColumnType::Boolean => Reading::Boolean { values: None },
    }
}

pub(crate) fn describe(
    work: &Work,
    name: &str,
    table: &str,
    (rows, columns): (u64, &[Column]),
) -> Result<TableFacts, RunError> {
    let texts = facts::texts(work, table, columns.len())?;
    let columns = columns.iter().zip(texts).map(|(column, text)| ColumnFacts {
        header: column.name.clone(),
        reading: reading(column.kind),
        longest: usize::try_from(text.longest).unwrap_or(usize::MAX),
        has_digits: text.has_digits,
        has_letters: text.has_letters,
    });
    Ok(TableFacts {
        name: name.to_owned(),
        rows,
        columns: columns.collect(),
        is_decided: false,
    })
}

/// Columns that can name each row of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyFacts {
    /// The columns.
    pub columns: Vec<ColumnId>,
    /// Rows with the name of an earlier row, or without a complete name when nobody chose the key yet.
    pub repeated: u64,
}

/// What the final rows of each table say about its key: the one that a person chose, or the best one. `None` when no
/// columns can name a row, and when a number names them.
pub type Keys = BTreeMap<TableId, Result<Option<KeyFacts>, RunError>>;

/// Looks at the keys of all tables. Finished tables of earlier decisions are removed.
///
/// # Errors
///
/// When the work was stopped. Another problem belongs to its table.
pub fn keys(work: &Work, snapshot: &Snapshot, areas: &Areas) -> Result<Keys, RunError> {
    let mut found = Keys::new();
    let mut ready = Vec::new();
    let mut areas = areas.clone();
    for table in &snapshot.checked.usable(&snapshot.recipe).tables {
        let result = key(work, snapshot, &mut areas, table, &mut ready);
        if let Err(error) = result
            && error.is_stopped()
        {
            return Err(error);
        }
        found.insert(table.id, result);
    }
    ready.extend(areas.made());
    keep_finished(work, &ready)?;
    Ok(found)
}

pub(crate) fn key(
    work: &Work,
    snapshot: &Snapshot,
    areas: &mut Areas,
    table: &Table,
    ready: &mut Vec<String>,
) -> Result<Option<KeyFacts>, RunError> {
    if matches!(table.key, Some(Key::Generated { .. })) {
        return Ok(None);
    }
    let decisions = snapshot.decisions();
    finish_read(work, decisions, areas, table.id)?;
    let (stages, count) = chain(work, decisions, areas, table.id)?.whole()?;
    let states = snapshot.checked.tables.get(&table.id);
    let columns = &states.ok_or(RunError::Unknown)?.last;
    let place = (table.id, stages.as_slice());
    let name = finished_name(work, decisions, areas, place)?;
    ready.push(name.clone());
    let declared = declared::key(&snapshot.recipe, areas, table);
    // The headers and types take part in the choice of a key, and the ids are in its result.
    let known: Vec<_> = columns
        .iter()
        .map(|column| (column.id, &column.name, column.kind))
        .collect();
    let known = serde_json::to_vec(&(known, &table.key, &declared));
    let known = known.map_err(|_| RunError::Unknown)?;
    let note = cache::name("p", &[&[VERSION], b"key", name.as_bytes(), &known]);
    if let Some(found) = read_note(work, &note)? {
        return Ok(found);
    }
    finished(work, decisions, areas, place)?;
    let found = look(work, table, name, (columns, count.rows), &declared)?;
    write_note(work, &note, &found)?;
    Ok(found)
}

/// Finds the rows that the key of a table does not tell apart. `None` when no columns are the key.
///
/// # Errors
///
/// When the work was stopped, or the table has a problem.
pub fn same_key(
    work: &Work,
    snapshot: &Snapshot,
    areas: &Areas,
    table: TableId,
    stages: &[Rows],
) -> Result<Option<Order>, RunError> {
    let mut areas = areas.clone();
    let mut tables = snapshot.recipe.tables.iter();
    let known = tables.find(|known| known.id == table);
    let known = known.ok_or(RunError::Unknown)?;
    let Some(found) = key(work, snapshot, &mut areas, known, &mut Vec::new())? else {
        return Ok(None);
    };
    let decisions = snapshot.decisions();
    let states = snapshot.checked.tables.get(&table);
    let places = places(&states.ok_or(RunError::Unknown)?.last, &found.columns)?;
    let name = finished(work, decisions, &areas, (table, stages))?;
    let rows = stages.last().ok_or(RunError::Unknown)?;
    Ok(Some(alike(work, rows, &name, &places)?))
}

/// The places of the columns of a key.
fn places(columns: &[Column], key: &[ColumnId]) -> Result<Vec<usize>, RunError> {
    let place = |id: &ColumnId| columns.iter().position(|column| column.id == *id);
    let places: Option<_> = key.iter().map(place).collect();
    places.ok_or(RunError::Unknown)
}

/// Looks for the key in a finished table. The one that a database declares counts when it names each row.
fn look(
    work: &Work,
    table: &Table,
    name: String,
    (columns, rows): (&[Column], u64),
    declared: &[ColumnId],
) -> Result<Option<KeyFacts>, RunError> {
    if let Some(Key::Columns { columns: chosen }) = &table.key {
        return Ok(Some(KeyFacts {
            columns: chosen.clone(),
            repeated: repeated(work, &name, columns, chosen)?,
        }));
    }
    // A step can remove a column of the declared key. Then the table looks for another one.
    if rows > 0
        && !declared.is_empty()
        && let Ok(places) = places(columns, declared)
    {
        let found = facts::spread(work, &name, &places)?;
        if found.filled == rows && found.different == rows {
            return Ok(Some(KeyFacts {
                columns: declared.to_vec(),
                repeated: 0,
            }));
        }
    }
    let facts = describe(work, &table.name, &name, (rows, columns))?;
    let mut tables = Tables {
        work,
        names: &[name],
    };
    let found = structure::key(0, &facts, &mut tables)?;
    Ok(found.map(|key| KeyFacts {
        columns: key
            .columns
            .iter()
            .filter_map(|place| Some(columns.get(*place)?.id))
            .collect(),
        repeated: key.repeated,
    }))
}

/// Looks for several versions of the same things in a finished table.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub(crate) fn versions(
    work: &Work,
    table: &str,
    rows: u64,
    columns: &[Column],
) -> Result<Option<Versions>, RunError> {
    let facts = describe(work, "", table, (rows, columns))?;
    let mut tables = Tables {
        work,
        names: &[table.to_owned()],
    };
    structure::versions(0, &facts, &mut tables)
}

/// Rows that have the same key as an earlier row.
///
/// # Errors
///
/// When the table does not have the columns, the engine fails, or the work was stopped.
pub(crate) fn repeated(
    work: &Work,
    table: &str,
    columns: &[Column],
    key: &[ColumnId],
) -> Result<u64, RunError> {
    let found = facts::spread(work, table, &places(columns, key)?)?;
    Ok(found.filled - found.different)
}

#[cfg(test)]
mod tests {
    use super::Tables;
    use ds_engine::{Resources, Work};
    use ds_model::structure::{Evidence, Overlap, Place, Repetition, Spread};

    #[test]
    fn the_engine_gives_the_counts_that_the_rules_expect() {
        let folder = tempfile::tempdir().unwrap();
        let resources = Resources {
            memory_mb: 256,
            threads: 2,
            disk_mb: 256,
        };
        let work = Work::open(folder.path(), "work.duckdb", resources).unwrap();
        let sql = "\
            CREATE TABLE t_a (c0 VARCHAR, c1 VARCHAR);
            INSERT INTO t_a VALUES ('a', 'x'), ('a', 'x'), ('a', 'y'), ('b', NULL), (NULL, 'x');";
        work.connection().execute_batch(sql).unwrap();
        let names = ["t_a".to_owned()];
        let mut tables = Tables {
            work: &work,
            names: &names,
        };
        let place = |column| Place {
            table: 0,
            columns: vec![column],
        };
        let (filled, different) = (4, 2);
        let expected = Spread { filled, different };
        assert_eq!(tables.spread(&place(0)), Ok(expected));
        // Of 16 pairs of rows, 6 have the same second value, so 2 of 10 / 16 are left over.
        let expected = Repetition {
            repeated: 2,
            exceptions: 1,
            by_chance: 2 * 10 / 16,
        };
        assert_eq!(tables.repetition(0, 0, 1, None), Ok(expected));
        let expected = Overlap {
            different: 2,
            without_partner: 2,
            rows_without_partner: 4,
        };
        assert_eq!(tables.overlap(&place(0), &place(1)), Ok(expected));
        assert!(tables.repetition(1, 0, 1, None).is_err());
        assert_eq!(tables.range(0, 0), Ok(None));
    }
}
