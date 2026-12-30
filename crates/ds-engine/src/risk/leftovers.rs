//! Parts of the original identifiers that are still in a copy.

use super::{Change, Look, Site};
use crate::copied::PERSON;
use crate::kept::exact;
use crate::pages::{POSITION, column};
use crate::{EngineError, quote};
use ds_recipe::about::Class;
use ds_recipe::check::ColumnType;

/// Characters of a part that is enough to know an identifier again.
const PIECE: usize = 8;
/// Shorter identifiers than this are in every text by chance.
const SHORT: usize = 4;
/// A short number is in other columns by chance. It is a leftover when this share of the people has it, of 100.
const BY_CHANCE: u64 = 5;

/// A text in small letters without accents, so that another writing of the same identifier is found too.
fn plain(value: &str) -> String {
    format!("lower(strip_accents({value}))")
}

/// Only the letters and digits of a text.
fn solid(value: &str) -> String {
    format!(r"regexp_replace({value}, '[^\p{{L}}\p{{N}}]', '', 'g')")
}

/// The parts of a solid text, one in each row.
fn pieces(value: &str) -> String {
    format!(
        "substr({value}, CAST(unnest(generate_series(1, length({value}) - {})) AS BIGINT), {PIECE})",
        PIECE - 1
    )
}

impl Look<'_> {
    /// Collects the original identifiers of all people.
    pub(super) fn identifiers(&self) -> Result<(), EngineError> {
        let mut all = Vec::new();
        // Also the ones that stay at home, because a note in the copy can have a phone that only they have.
        for own in self.pairs.iter().filter(|pair| pair.has_people) {
            for one in own
                .columns
                .iter()
                .filter(|one| one.class == Class::Identifies)
            {
                let (place, kind) = one.before;
                let cell = exact(&format!("t.{}", quote::name(&column(place))), kind);
                all.push(format!(
                    "SELECT {PERSON}, {} AS value FROM {} AS c JOIN {} AS t USING ({POSITION})",
                    plain(&cell),
                    quote::name(own.after),
                    quote::name(own.before)
                ));
            }
        }
        if all.is_empty() {
            let nobody = "SELECT CAST(0 AS UHUGEINT) AS person, '' AS id LIMIT 0";
            return self.help("r_ids", nobody);
        }
        self.help(
            "r_ids",
            &format!(
                "SELECT DISTINCT {PERSON}, id FROM (SELECT {PERSON}, {} AS id FROM ({})) WHERE length(id) >= {SHORT}",
                solid("value"),
                all.join(" UNION ALL ")
            ),
        )
    }

    /// For each column with leftovers, the number of people that they belong to.
    pub(super) fn leftovers(&self) -> Result<Vec<(Site, u64)>, EngineError> {
        let mut found = Vec::new();
        for (pair, own) in self.pairs.iter().enumerate() {
            for one in own.columns {
                // The other values come from the key and from our own lists.
                let Some((place, kind, Change::Open | Change::Exchanged)) = one.after else {
                    continue;
                };
                let cell = quote::name(&column(place));
                let text = plain(&exact(&cell, kind));
                let table = quote::name(own.after);
                let people = if own.has_people {
                    self.help(
                        "r_texts",
                        &format!(
                            "SELECT {PERSON}, text, {} AS solid FROM \
                             (SELECT DISTINCT {PERSON}, {text} AS text FROM {table} WHERE {cell} IS NOT NULL)",
                            solid("text")
                        ),
                    )?;
                    self.in_rows_of_people()?
                } else if kind == ColumnType::Text {
                    // Nobody knows whose row it is, so only the complete identifier is a sure sign.
                    let [people] = self.numbers(&format!(
                        "SELECT count(DISTINCT {PERSON}) FROM r_ids WHERE id IN \
                         (SELECT {} FROM {table} WHERE {cell} IS NOT NULL)",
                        solid(&text)
                    ))?;
                    people
                } else {
                    0
                };
                if people > 0 {
                    found.push(((pair, one.id), people));
                }
            }
        }
        Ok(found)
    }

    /// The people with a part of one of their identifiers in the texts of their own rows, when few others have it.
    fn in_rows_of_people(&self) -> Result<u64, EngineError> {
        let words = r"SELECT person, unnest(string_split_regex(text, '[^\p{L}\p{N}]+')) AS part FROM r_texts UNION SELECT person, solid FROM r_texts";
        self.help(
            "r_hits",
            &format!(
                "WITH long AS (SELECT DISTINCT {PERSON}, part FROM \
                 (SELECT t.{PERSON}, t.solid, {} AS part FROM r_texts AS t JOIN r_ids AS i USING ({PERSON}) \
                 WHERE length(i.id) >= {PIECE} AND length(t.solid) >= {PIECE}) WHERE contains(solid, part)), \
                 short AS (SELECT DISTINCT {PERSON}, part FROM ({words}) AS w JOIN r_ids AS i USING ({PERSON}) \
                 WHERE w.part = i.id AND length(i.id) < {PIECE}) \
                 SELECT {PERSON}, part, false AS is_number FROM long \
                 UNION ALL SELECT {PERSON}, part, regexp_full_match(part, '[0-9]+') FROM short",
                pieces("i.id")
            ),
        )?;
        let [hits] = self.numbers("SELECT count(*) FROM r_hits")?;
        if hits == 0 {
            return Ok(0);
        }
        let others = self.group;
        let [sure, numbers, people] = self.numbers(&format!(
            "WITH parts AS (SELECT DISTINCT part FROM r_hits), \
             there AS (SELECT DISTINCT {PERSON}, part FROM (SELECT {PERSON}, {} AS part FROM r_texts \
             WHERE length(solid) >= {PIECE} UNION ALL {words}) WHERE part IN (SELECT part FROM parts)), \
             rare AS (SELECT part FROM there GROUP BY part HAVING count(*) <= {others}), \
             found AS (SELECT {PERSON}, bool_and(is_number) AS is_number FROM r_hits \
             WHERE part IN (SELECT part FROM rare) GROUP BY {PERSON}) \
             SELECT count(*) FILTER (WHERE NOT is_number), count(*) FILTER (WHERE is_number), \
             (SELECT count(DISTINCT {PERSON}) FROM r_texts) FROM found",
            pieces("solid")
        ))?;
        let is_chance = numbers.saturating_mul(100) < people.saturating_mul(BY_CHANCE);
        Ok(if is_chance { sure } else { sure + numbers })
    }

    /// Says for each text if a complete identifier is inside.
    pub(super) fn inside_texts(&self, texts: &[&str]) -> Result<Vec<bool>, EngineError> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM r_ids, (SELECT {} AS text) WHERE \
             (length(id) >= {PIECE} AND contains(text, id)) \
             OR (text = id AND NOT regexp_full_match(id, '[0-9]+')))",
            solid(&plain("CAST(? AS VARCHAR)"))
        );
        let mut read = self.work.connection().prepare(&sql)?;
        let found = texts.iter().map(|text| {
            self.work.check()?;
            Ok(read.query_row([text], |row| row.get(0))?)
        });
        found.collect()
    }
}
