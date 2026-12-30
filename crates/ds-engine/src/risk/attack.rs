//! An attack with the original in the hand: how many people of the copy can somebody name who has the same data from
//! another place.
//!
//! The app makes marks for each person from what the copy still has: their descriptions, the list of their values in a
//! column, the days between their events, the relation between their amounts. A person is found when one mark is there
//! one time in the original and one time in the copy, and both are the same person.

use super::{Change, Described, Look, Risk, seconds};
use crate::copied::PERSON;
use crate::pages::{POSITION, column};
use crate::{EngineError, quote};

/// The mark of the list of all values of a person. The order of the rows says nothing, so it is sorted.
fn list(value: &str) -> String {
    format!("hash(list({value} ORDER BY {value}))")
}

impl Look<'_> {
    pub(super) fn attack(
        &self,
        descriptions: &[Described],
        risk: &mut Risk,
    ) -> Result<(), EngineError> {
        self.help(
            "r_marks",
            &format!(
                "SELECT 0 AS kind, false AS is_sure, {PERSON}, mark AS before, mark AS after FROM r_groups LIMIT 0"
            ),
        )?;
        let open = descriptions.iter().enumerate();
        let open = open.filter(|(_, one)| one.change == Change::Open);
        let open: Vec<String> = open.map(|(number, _)| format!("d{number}")).collect();
        let mut kind = 0;
        if !open.is_empty() {
            let mark = format!("hash({})", open.join(", "));
            self.mark(
                &mut kind,
                true,
                &format!("SELECT {PERSON}, {mark} AS b, {mark} AS a FROM r_people"),
            )?;
        }
        for (_, own) in self.about_people() {
            let (before, after) = (quote::name(own.before), quote::name(own.after));
            let rows = "hash(count(*))";
            self.mark(
                &mut kind,
                true,
                &format!(
                    "SELECT {PERSON}, {rows} AS b, {rows} AS a FROM {after} GROUP BY {PERSON}"
                ),
            )?;
            for one in own.columns {
                let Some((place, _, change)) = one.after else {
                    continue;
                };
                let old = format!("t.{}", quote::name(&column(one.before.0)));
                let new = format!("c.{}", quote::name(&column(place)));
                let both = format!("{after} AS c JOIN {before} AS t USING ({POSITION})");
                let sql = match change {
                    Change::Secret => continue,
                    Change::Open => {
                        let mark = list(&new);
                        format!(
                            "SELECT {PERSON}, {mark} AS b, {mark} AS a FROM {after} AS c GROUP BY {PERSON}"
                        )
                    }
                    Change::Exchanged => format!(
                        "SELECT {PERSON}, {} AS b, {} AS a FROM {both} GROUP BY {PERSON}",
                        list(&old),
                        list(&new)
                    ),
                    Change::Moved => self.beside_the_first(
                        &both,
                        &seconds(&old),
                        &seconds(&new),
                        |value, first| format!("{value} - {first}"),
                    ),
                    Change::Scaled => self.beside_the_first(
                        &both,
                        &format!("CAST({old} AS DOUBLE)"),
                        &format!("CAST({new} AS DOUBLE)"),
                        |value, first| format!("round({value} / nullif({first}, 0), 2)"),
                    ),
                };
                let is_sure = matches!(change, Change::Open | Change::Moved);
                self.mark(&mut kind, is_sure, &sql)?;
            }
        }
        // Everything that must be equal, together.
        self.mark(
            &mut kind,
            false,
            &format!(
                "SELECT {PERSON}, hash(list([CAST(kind AS UBIGINT), before] ORDER BY kind)) AS b, \
                 hash(list([CAST(kind AS UBIGINT), after] ORDER BY kind)) AS a \
                 FROM r_marks WHERE is_sure GROUP BY {PERSON}"
            ),
        )?;
        self.help(
            "r_found",
            &format!(
                "SELECT {PERSON} FROM (SELECT *, count(*) OVER (PARTITION BY kind, before) AS b, \
                 count(*) OVER (PARTITION BY kind, after) AS a FROM r_marks) \
                 WHERE a = 1 AND b = 1 AND before = after"
            ),
        )?;
        [risk.matched] = self.numbers(&format!("SELECT count(DISTINCT {PERSON}) FROM r_found"))?;
        Ok(())
    }

    /// The marks of values that only make sense beside the lowest or highest one of the same person.
    fn beside_the_first(
        &self,
        from: &str,
        old: &str,
        new: &str,
        beside: impl Fn(&str, &str) -> String,
    ) -> String {
        format!(
            "SELECT {PERSON}, {} AS b, {} AS a FROM (SELECT {PERSON}, old, new, \
             max(old) OVER (PARTITION BY {PERSON}) AS old_first, max(new) OVER (PARTITION BY {PERSON}) AS new_first \
             FROM (SELECT {PERSON}, {old} AS old, {new} AS new FROM {from})) GROUP BY {PERSON}",
            list(&beside("old", "old_first")),
            list(&beside("new", "new_first"))
        )
    }

    fn mark(&self, kind: &mut u32, is_sure: bool, sql: &str) -> Result<(), EngineError> {
        self.work.check()?;
        self.work.connection().execute_batch(&format!(
            "INSERT INTO r_marks SELECT {kind}, {is_sure}, {PERSON}, b, a FROM ({sql})"
        ))?;
        *kind += 1;
        Ok(())
    }
}
