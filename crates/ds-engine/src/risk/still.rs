//! What a copy is still good for: its numbers and its different values beside the ones of the original. Nothing here is
//! the value of a row.

use super::{Pair, Site};
use crate::pages::column;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;

/// The number columns of one table whose relations are compared. More columns give too many pairs to read.
const RELATED: usize = 6;

/// One column of a copy beside its original.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    /// The column.
    pub site: Site,
    /// The rows with a value, in the original and in the copy.
    pub filled: (u64, u64),
    /// The different values, in the original and in the copy.
    pub different: (u64, u64),
    /// The average, in the original and in the copy. Only for a column that is a number in both.
    pub average: Option<(f64, f64)>,
    /// How far the numbers are from their average (the standard deviation), in the original and in the copy.
    pub spread: Option<(f64, f64)>,
}

/// How two number columns of one table go together: the correlation from -1 to 1, in the original and in the copy.
#[derive(Clone, Debug, PartialEq)]
pub struct Related {
    /// The first column.
    pub one: Site,
    /// The second column.
    pub other: Site,
    /// The correlation in the original and in the copy.
    pub together: (f64, f64),
}

/// What the columns of a copy still say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    /// Each column of the copy.
    pub columns: Vec<Still>,
    /// The pairs of number columns.
    pub related: Vec<Related>,
}

/// One side of a column: the table, the place of the column and its type.
#[derive(Clone, Copy)]
struct Side<'a> {
    table: &'a str,
    place: usize,
    kind: ColumnType,
}

impl Side<'_> {
    const fn is_number(&self) -> bool {
        matches!(self.kind, ColumnType::Integer | ColumnType::Decimal { .. })
    }

    fn cell(&self) -> String {
        quote::name(&column(self.place))
    }

    fn number(&self) -> String {
        format!("CAST({} AS DOUBLE)", self.cell())
    }

    /// The rows with a value, the different values, and for a number its average and its spread.
    fn count(&self, work: &Work, with_numbers: bool) -> Result<Counted, EngineError> {
        let cell = self.cell();
        let numbers = match with_numbers {
            true => format!("avg({0}), stddev_pop({0})", self.number()),
            false => "CAST(NULL AS DOUBLE), CAST(NULL AS DOUBLE)".to_owned(),
        };
        let sql = format!(
            "SELECT count({cell}), count(DISTINCT {cell}), {numbers} FROM {}",
            quote::name(self.table)
        );
        work.check()?;
        let found = work.connection().query_row(&sql, [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        Ok(found)
    }
}

/// The rows with a value, the different values, the average and the spread.
type Counted = (u64, u64, Option<f64>, Option<f64>);

/// Compares each column of a copy with its original.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn still(work: &Work, pairs: &[Pair<'_>]) -> Result<Use, EngineError> {
    let mut found = Use::default();
    for (place, pair) in pairs.iter().enumerate().filter(|(_, pair)| pair.is_copied) {
        let mut numbers = Vec::new();
        for compared in pair.columns {
            let Some((after, kind, _)) = compared.after else {
                continue;
            };
            let before = Side {
                table: pair.before,
                place: compared.before.0,
                kind: compared.before.1,
            };
            let after = Side {
                table: pair.after,
                place: after,
                kind,
            };
            let is_number = before.is_number() && after.is_number();
            let old = before.count(work, is_number)?;
            let new = after.count(work, is_number)?;
            let site = (place, compared.id);
            found.columns.push(Still {
                site,
                filled: (old.0, new.0),
                different: (old.1, new.1),
                average: old.2.zip(new.2),
                spread: old.3.zip(new.3),
            });
            if is_number && numbers.len() < RELATED {
                numbers.push((site, before, after));
            }
        }
        for (first, one) in numbers.iter().enumerate() {
            for other in numbers.iter().skip(first + 1) {
                let old = together(work, one.1, other.1)?;
                let new = together(work, one.2, other.2)?;
                if let Some(together) = old.zip(new) {
                    found.related.push(Related {
                        one: one.0,
                        other: other.0,
                        together,
                    });
                }
            }
        }
    }
    Ok(found)
}

/// The correlation of two columns of one table. Nothing when one of them has only one value.
fn together(work: &Work, one: Side<'_>, other: Side<'_>) -> Result<Option<f64>, EngineError> {
    let sql = format!(
        "SELECT corr({}, {}) FROM {}",
        one.number(),
        other.number(),
        quote::name(one.table)
    );
    work.check()?;
    let found: Option<f64> = work.connection().query_row(&sql, [], |row| row.get(0))?;
    Ok(found.filter(|found| found.is_finite()))
}
