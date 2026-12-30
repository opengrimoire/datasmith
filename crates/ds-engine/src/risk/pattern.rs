//! What makes a secret of a person useless: the same one for a complete column, which somebody finds with a single
//! known person, and another column that still says when something happened.

use super::{Change, Compared, Look, Pair, Site, seconds};
use crate::copied::PERSON;
use crate::pages::{POSITION, column};
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;
use ds_recipe::ids::ColumnId;

/// A value says when something happened if its rows are not further apart than this.
const MONTH: u64 = 31 * 24 * 60 * 60;
/// Of 100 rows with a value of several people, the ones that must be near each other.
const NEAR: u64 = 90;
/// A number that grows with the time has at least this correlation with it.
const GROWS: f64 = 0.95;
/// Fewer rows can grow together by chance.
const ROWS: u64 = 10;

impl Look<'_> {
    /// The columns where the most common offset or factor explains more than half of the rows, of more than one person.
    pub(super) fn patterns(&self) -> Result<Vec<Site>, EngineError> {
        let mut found = Vec::new();
        for (pair, own) in self.about_people() {
            for one in own.columns {
                let Some((place, _, change)) = one.after else {
                    continue;
                };
                let old = format!("t.{}", quote::name(&column(one.before.0)));
                let new = format!("c.{}", quote::name(&column(place)));
                let step = match change {
                    Change::Moved => format!("{} - {}", seconds(&new), seconds(&old)),
                    Change::Scaled => {
                        format!(
                            "round(CAST({new} AS DOUBLE) / nullif(CAST({old} AS DOUBLE), 0), 2)"
                        )
                    }
                    Change::Open | Change::Secret | Change::Exchanged => continue,
                };
                let [most, people, all] = self.numbers(&format!(
                    "SELECT coalesce(max(n), 0), coalesce(arg_max(p, n), 0), CAST(coalesce(sum(n), 0) AS UBIGINT) \
                     FROM (SELECT count(*) AS n, count(DISTINCT {PERSON}) AS p FROM \
                     (SELECT {PERSON}, {step} AS step FROM {} AS c JOIN {} AS t USING ({POSITION})) \
                     WHERE step IS NOT NULL GROUP BY step)",
                    quote::name(own.after),
                    quote::name(own.before)
                ))?;
                if people > 1 && most.saturating_mul(2) > all {
                    found.push((pair, one.id));
                }
            }
        }
        Ok(found)
    }

    /// The columns that stayed as they were and say when a moved date was, each with that date. An example is the name
    /// of a file for each month, or a number that grows with each sale.
    pub(super) fn telling(&self) -> Result<Vec<(Site, ColumnId)>, EngineError> {
        let mut found = Vec::new();
        for (pair, own) in self.about_people() {
            let of = |wanted: Change| {
                let columns = own.columns.iter();
                columns.filter_map(move |one| {
                    let (place, kind, change) = one.after?;
                    (change == wanted).then_some((one, place, kind))
                })
            };
            for (date, _, _) in of(Change::Moved) {
                for (one, place, kind) in of(Change::Open) {
                    if self.says_when(own, date, place)? || self.grows(own, date, (place, kind))? {
                        found.push(((pair, one.id), date.id));
                    }
                }
            }
        }
        Ok(found)
    }

    /// Whether most rows have a value that several people share, and all rows with that value are of the same days.
    fn says_when(
        &self,
        own: &Pair<'_>,
        date: &Compared,
        place: usize,
    ) -> Result<bool, EngineError> {
        let when = seconds(&format!("t.{}", quote::name(&column(date.before.0))));
        let [all, shared, near, whole] = self.numbers(&format!(
            "SELECT CAST(coalesce(sum(n), 0) AS UBIGINT), CAST(coalesce(sum(n) FILTER (WHERE p > 1), 0) AS UBIGINT), \
             CAST(coalesce(sum(n) FILTER (WHERE p > 1 AND latest - earliest <= {MONTH}), 0) AS UBIGINT), \
             CAST(coalesce(max(latest) - min(earliest), 0) AS UBIGINT) FROM \
             (SELECT count(*) AS n, count(DISTINCT {PERSON}) AS p, max(moment) AS latest, min(moment) AS earliest FROM \
             (SELECT {PERSON}, {when} AS moment, c.{} AS value FROM {} AS c JOIN {} AS t USING ({POSITION})) \
             WHERE moment IS NOT NULL AND value IS NOT NULL GROUP BY value)",
            quote::name(&column(place)),
            quote::name(own.after),
            quote::name(own.before)
        ))?;
        // When everything happened in few months, the date says nothing new.
        Ok(whole > 3 * MONTH
            && shared.saturating_mul(2) > all
            && near.saturating_mul(100) >= shared.saturating_mul(NEAR))
    }

    /// Whether a number or another date grows with the date.
    fn grows(
        &self,
        own: &Pair<'_>,
        date: &Compared,
        (place, kind): (usize, ColumnType),
    ) -> Result<bool, EngineError> {
        let cell = format!("c.{}", quote::name(&column(place)));
        let number = match kind {
            ColumnType::Integer | ColumnType::Decimal { .. } => format!("CAST({cell} AS DOUBLE)"),
            ColumnType::Date | ColumnType::DateTime => {
                format!("CAST({} AS DOUBLE)", seconds(&cell))
            }
            ColumnType::Raw | ColumnType::Text | ColumnType::Time | ColumnType::Boolean => {
                return Ok(false);
            }
        };
        let when = seconds(&format!("t.{}", quote::name(&column(date.before.0))));
        self.work.check()?;
        // Values that are all equal have no correlation.
        let sql = format!(
            "SELECT count(*), CASE WHEN count(DISTINCT moment) > 1 AND count(DISTINCT value) > 1 \
             THEN corr(moment, value) END FROM (SELECT CAST({when} AS DOUBLE) AS moment, {number} AS value \
             FROM {} AS c JOIN {} AS t USING ({POSITION})) WHERE moment IS NOT NULL AND value IS NOT NULL",
            quote::name(own.after),
            quote::name(own.before)
        );
        let (rows, together): (u64, Option<f64>) =
            self.work
                .connection()
                .query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows >= ROWS && together.is_some_and(|together| together.abs() >= GROWS))
    }
}
