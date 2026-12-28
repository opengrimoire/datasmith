//! People that share all their descriptions.

use super::{Change, Described, Look, Risk};
use crate::copied::PERSON;
use crate::pages::column;
use crate::{EngineError, quote};
use ds_recipe::about::Class;

impl Look<'_> {
    /// Counts the people that are alone with their descriptions, or nearly.
    pub(super) fn groups(
        &self,
        descriptions: &[Described],
        risk: &mut Risk,
    ) -> Result<(), EngineError> {
        let all = self
            .about_people()
            .map(|(_, pair)| format!("SELECT DISTINCT {PERSON} FROM {}", quote::name(pair.after)));
        let mut from = format!("({})", all.collect::<Vec<_>>().join(" UNION "));
        for (pair, own) in self.about_people() {
            let cells: Vec<String> = descriptions
                .iter()
                .enumerate()
                .filter(|(_, one)| one.pair == pair)
                .map(|(number, one)| {
                    format!(", min({}) AS d{number}", quote::name(&column(one.place)))
                })
                .collect();
            if !cells.is_empty() {
                from.push_str(&format!(
                    " LEFT JOIN (SELECT {PERSON}{} FROM {} GROUP BY {PERSON}) USING ({PERSON})",
                    cells.concat(),
                    quote::name(own.after)
                ));
            }
        }
        self.help("r_people", &format!("SELECT * FROM {from}"))?;
        let marks = (0..descriptions.len()).map(|number| format!(", d{number}"));
        let mark = format!("hash(0{})", marks.collect::<String>());
        self.help(
            "r_groups",
            &format!(
                "SELECT *, count(*) OVER (PARTITION BY mark) AS size FROM \
                 (SELECT {PERSON}, {mark} AS mark FROM r_people)"
            ),
        )?;
        [risk.people, risk.alone, risk.few] = self.numbers(&format!(
            "SELECT count(*), count(*) FILTER (WHERE size = 1), \
             count(*) FILTER (WHERE size < {}) FROM r_groups",
            self.group.max(2)
        ))?;
        Ok(())
    }

    /// Counts the people whose group says something sensitive about them, because all people in it have it.
    pub(super) fn same_secret(&self, risk: &mut Risk) -> Result<(), EngineError> {
        self.help("r_shared", "SELECT mark, size FROM r_groups LIMIT 0")?;
        for (pair, own) in self.about_people() {
            for one in own
                .columns
                .iter()
                .filter(|one| one.class == Class::Sensitive)
            {
                // A value of another person, or one that the factor changed, says nothing true.
                let Some((place, _, Change::Open | Change::Secret)) = one.after else {
                    continue;
                };
                risk.secrets.push((pair, one.id));
                let cell = quote::name(&column(place));
                self.work.check()?;
                self.work.connection().execute_batch(&format!(
                    "INSERT INTO r_shared SELECT mark, any_value(size) FROM \
                     (SELECT DISTINCT {PERSON}, {cell} AS secret FROM {} WHERE {cell} IS NOT NULL) \
                     JOIN r_groups USING ({PERSON}) WHERE size > 1 \
                     GROUP BY mark, secret HAVING count(*) = any_value(size)",
                    quote::name(own.after)
                ))?;
            }
        }
        [risk.same_secret] = self.numbers(
            "SELECT CAST(coalesce(sum(size), 0) AS UBIGINT) FROM (SELECT DISTINCT mark, size FROM r_shared)",
        )?;
        Ok(())
    }
}
