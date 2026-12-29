//! How often a few known events point to one person, after "Unique in the Crowd" (de Montjoye and others, 2013).
//!
//! Somebody saw a person at one, two or three events, and looks for them in the copy. When the dates moved, they only
//! know the days between the events, and the same offset must explain all of them.

use super::{Change, Described, Look, Risk, seconds};
use crate::copied::PERSON;
use crate::pages::column;
use crate::{EngineError, quote};

/// The most possible answers for the first known event of all tried people together. People are tried in a random order
/// until this number is reached.
const ANSWERS: u64 = 20_000_000;

impl Look<'_> {
    pub(super) fn events(&self, columns: &[Described], risk: &mut Risk) -> Result<(), EngineError> {
        let mut points = Vec::new();
        for (pair, own) in self.about_people() {
            let own_columns = columns.iter().filter(|one| one.pair == pair);
            let (moved, open): (Vec<&Described>, Vec<&Described>) =
                own_columns.partition(|one| one.change == Change::Moved);
            if moved.is_empty() && open.is_empty() {
                continue;
            }
            let cell = |one: &Described| quote::name(&column(one.place));
            // The first date gives the day of the event. The others are days after it, which stay when all move.
            let day = moved.first().map(|one| seconds(&cell(one)));
            let mut what = vec![pair.to_string()];
            what.extend(open.iter().map(|one| cell(one)));
            if let Some(day) = &day {
                what.push(format!("{day} IS NULL"));
                let later = moved.iter().skip(1);
                what.extend(later.map(|one| {
                    let own = seconds(&cell(one));
                    format!("CASE WHEN {day} IS NULL THEN {own} IS NULL ELSE {own} - {day} END")
                }));
            }
            let there: Vec<String> = open
                .iter()
                .chain(&moved)
                .map(|one| format!("{} IS NOT NULL", cell(one)))
                .collect();
            points.push(format!(
                "SELECT {PERSON}, hash({}) AS what, {} AS day FROM {} WHERE {}",
                what.join(", "),
                day.as_deref().unwrap_or("CAST(NULL AS BIGINT)"),
                quote::name(own.after),
                there.join(" OR ")
            ));
        }
        if points.is_empty() {
            return Ok(());
        }
        let points = points.join(" UNION ALL ");
        self.help("r_points", &format!("SELECT DISTINCT * FROM ({points})"))?;
        // The choice of the known events does not depend on the key, so two copies of the same data have the same
        // result: it uses the days after the first date of the person, which stay when the dates move.
        self.help(
            "r_known",
            &format!(
                "SELECT {PERSON}, what, day, \
                 row_number() OVER (PARTITION BY {PERSON} ORDER BY hash(what, since), what, since) AS turn \
                 FROM (SELECT *, day - min(day) OVER (PARTITION BY {PERSON}) AS since FROM r_points) \
                 QUALIFY turn <= 3"
            ),
        )?;
        self.help(
            "r_fits_0",
            &format!(
                "WITH answers AS (SELECT what, count(*) AS answers FROM r_points GROUP BY what), \
                 tried AS (SELECT {PERSON}, what, day, \
                 sum(answers) OVER (ORDER BY hash({PERSON}), {PERSON}) - answers AS earlier \
                 FROM r_known JOIN answers USING (what) WHERE turn = 1) \
                 SELECT DISTINCT t.{PERSON} AS target, p.{PERSON} AS other, p.day - t.day AS shift \
                 FROM tried AS t JOIN r_points AS p USING (what) WHERE t.earlier < {ANSWERS}"
            ),
        )?;
        for turn in 1..3 {
            let (before, next) = (turn - 1, turn + 1);
            self.help(
                &format!("r_fits_{turn}"),
                &format!(
                    "SELECT DISTINCT f.target, f.other, coalesce(f.shift, p.day - k.day) AS shift \
                     FROM r_fits_{before} AS f \
                     JOIN r_known AS k ON k.{PERSON} = f.target AND k.turn = {next} \
                     JOIN r_points AS p ON p.{PERSON} = f.other AND p.what = k.what \
                     AND (k.day IS NULL OR f.shift IS NULL OR p.day - k.day = f.shift) \
                     UNION ALL SELECT f.* FROM r_fits_{before} AS f WHERE f.target NOT IN \
                     (SELECT {PERSON} FROM r_known WHERE turn = {next})"
                ),
            )?;
        }
        [risk.tried] = self.numbers("SELECT count(DISTINCT target) FROM r_fits_0")?;
        for (turn, found) in risk.found.iter_mut().enumerate() {
            [*found] = self.numbers(&format!(
                "SELECT count(*) FROM (SELECT target FROM r_fits_{turn} GROUP BY target \
                 HAVING count(DISTINCT other) = 1)"
            ))?;
        }
        Ok(())
    }
}
