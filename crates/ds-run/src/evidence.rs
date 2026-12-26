//! What the rows of finished tables say about their keys.

use crate::RunError;
use crate::prepare::Snapshot;
use crate::tables::{Areas, count, finish_read, plan};
use ds_engine::Work;
use ds_engine::facts;
use ds_engine::rows::{finish, keep_finished};
use ds_model::structure::{
    self, ColumnFacts, Evidence, Overlap, Place, Repetition, Spread, TableFacts,
};
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::reading::Reading;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{Key, Table};
use std::collections::BTreeMap;

/// Counts of finished tables, by their place in the list.
struct Tables<'a> {
    work: &'a Work,
    names: &'a [String],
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
    ) -> Result<Repetition, RunError> {
        let found = facts::repetition(self.work, self.name(table)?, by, decided)?;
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

fn describe(
    work: &Work,
    table: &str,
    rows: u64,
    columns: &[Column],
) -> Result<TableFacts, RunError> {
    let texts = facts::texts(work, table, columns.len())?;
    let columns = columns.iter().zip(texts).map(|(column, text)| ColumnFacts {
        header: column.name.clone(),
        reading: reading(column.kind),
        longest: usize::try_from(text.longest).unwrap_or(usize::MAX),
        has_digits: text.has_digits,
    });
    Ok(TableFacts {
        rows,
        columns: columns.collect(),
    })
}

/// Columns that can name each row of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    ready.extend(areas.finished.into_values());
    keep_finished(work, &ready)?;
    Ok(found)
}

fn key(
    work: &Work,
    snapshot: &Snapshot,
    areas: &mut Areas,
    table: &Table,
    ready: &mut Vec<String>,
) -> Result<Option<KeyFacts>, RunError> {
    if matches!(table.key, Some(Key::Generated { .. })) {
        return Ok(None);
    }
    let decisions = (
        snapshot.recipe.as_ref(),
        snapshot.checked.as_ref(),
        snapshot.private.as_ref(),
    );
    finish_read(work, decisions, areas, table.id)?;
    let plan = plan(
        &snapshot.recipe,
        &snapshot.checked,
        &snapshot.private,
        areas,
        table.id,
    )?;
    let (rows, _) = count(work, &plan)?;
    let columns = &plan.states.last;
    let name = finish(work, &plan, &rows)?;
    ready.push(name.clone());
    if let Some(Key::Columns { columns: chosen }) = &table.key {
        return Ok(Some(KeyFacts {
            columns: chosen.clone(),
            repeated: repeated(work, &name, columns, chosen)?,
        }));
    }
    let facts = describe(work, &name, rows.kept, columns)?;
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
    let place = |id: &ColumnId| columns.iter().position(|column| column.id == *id);
    let places: Option<Vec<usize>> = key.iter().map(place).collect();
    let found = facts::spread(work, table, &places.ok_or(RunError::Unknown)?)?;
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
        assert_eq!(tables.repetition(0, 0, 1), Ok(expected));
        let expected = Overlap {
            different: 2,
            without_partner: 2,
            rows_without_partner: 4,
        };
        assert_eq!(tables.overlap(&place(0), &place(1)), Ok(expected));
        assert!(tables.repetition(1, 0, 1).is_err());
    }
}
