//! One secret for a complete column, which somebody finds with a single known person.

use super::{Change, Look, Site, seconds};
use crate::copied::PERSON;
use crate::pages::{POSITION, column};
use crate::{EngineError, quote};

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
}
