//! What the copy tells about each person, for the search of a copy that tells less, and the people that a copy leaves
//! out.

use super::{Change, Look, Pair, Risk, Site};
use crate::copied::PERSON;
use crate::kept::exact;
use crate::pages::{POSITION, column};
use crate::work::Work;
use crate::{EngineError, quote};

/// One value of a description: the exact text in the copy, and the exact text of the original. A value that the copy
/// keeps secret has no original here.
pub type Said = (Option<String>, Option<String>);

/// The descriptions of the people of a copy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// The columns that describe a person with one value: the place of the table in the pairs, and the column.
    pub columns: Vec<Site>,
    /// Each different description, with a value for each column, and the number of people that have it.
    pub rows: Vec<(Vec<Said>, u64)>,
}

/// A relation between two copied tables, by the places of the tables in the pairs and of the columns in the copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tie {
    /// The table that refers.
    pub from: usize,
    /// Its columns.
    pub columns: Vec<usize>,
    /// The table that it refers to.
    pub to: usize,
    /// The key there, in the same order.
    pub key: Vec<usize>,
}

/// The people and the rows that a copy leaves out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// The people.
    pub people: u64,
    /// The rows of each table, by its place in the pairs.
    pub rows: Vec<u64>,
}

/// Reads the different descriptions of the people of a copy. They are the same columns and the same people as in
/// [`super::measure`]. `None` when there are more than `most` different ones.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn descriptions(
    work: &Work,
    pairs: &[Pair<'_>],
    most: usize,
) -> Result<Option<Told>, EngineError> {
    let look = Look {
        work,
        pairs,
        group: 0,
    };
    let (fixed, _) = look.sort_descriptions()?;
    let mut from = look.everybody();
    for (pair, own) in look.about_people() {
        let own_columns = fixed.iter().enumerate().filter(|(_, one)| one.pair == pair);
        let cells: Vec<String> = own_columns
            .map(|(number, one)| {
                let new = format!("c.{}", quote::name(&column(one.place)));
                let kind = one
                    .column
                    .after
                    .map_or(one.column.before.1, |after| after.1);
                let now = exact(&format!("min({new})"), kind);
                let (place, kind) = one.column.before;
                let old = exact(&format!("t.{}", quote::name(&column(place))), kind);
                let before = match one.change {
                    Change::Open => format!("arg_min({old}, {new})"),
                    _ => "CAST(NULL AS VARCHAR)".to_owned(),
                };
                format!(", {now} AS n{number}, {before} AS o{number}")
            })
            .collect();
        if !cells.is_empty() {
            from.push_str(&format!(
                " LEFT JOIN (SELECT c.{PERSON}{} FROM {} AS c JOIN {} AS t USING ({POSITION}) \
                 GROUP BY c.{PERSON}) USING ({PERSON})",
                cells.concat(),
                quote::name(own.after),
                quote::name(own.before)
            ));
        }
    }
    let cells = (0..fixed.len()).map(|number| format!("n{number}, o{number}, "));
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    let sql = format!(
        "SELECT {}count(*) FROM {from} GROUP BY ALL LIMIT {limit}",
        cells.collect::<String>()
    );
    work.check()?;
    let mut read = work.connection().prepare(&sql)?;
    let mut found = read.query([])?;
    let mut rows = Vec::new();
    while let Some(row) = found.next()? {
        if rows.len() == most {
            return Ok(None);
        }
        let mut values = Vec::with_capacity(fixed.len());
        for number in 0..fixed.len() {
            values.push((row.get(number * 2)?, row.get(number * 2 + 1)?));
        }
        rows.push((values, row.get(fixed.len() * 2)?));
    }
    let site = |one: &super::Described| (one.pair, one.column.id);
    Ok(Some(Told {
        columns: fixed.iter().map(site).collect(),
        rows,
    }))
}

/// Takes the people out of a copy that share their descriptions with fewer than `group` people, with all their rows.
/// A row of another person that refers to one of these rows goes too, so the relations of the copy stay true.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn leave_out(
    work: &Work,
    pairs: &[Pair<'_>],
    group: u32,
    ties: &[Tie],
) -> Result<Left, EngineError> {
    let look = Look {
        work,
        pairs,
        group: u64::from(group),
    };
    look.remove()?;
    let left = look.leave(ties);
    // The help tables have original values, so they go away also after an error.
    let removed = look.remove();
    let left = left?;
    removed?;
    Ok(left)
}

impl Look<'_> {
    /// All people of the copy, as the start of a `FROM`.
    pub(super) fn everybody(&self) -> String {
        let all = self
            .about_people()
            .map(|(_, pair)| format!("SELECT DISTINCT {PERSON} FROM {}", quote::name(pair.after)));
        format!("({})", all.collect::<Vec<_>>().join(" UNION "))
    }

    fn leave(&self, ties: &[Tie]) -> Result<Left, EngineError> {
        let mut left = Left {
            people: 0,
            rows: vec![0; self.pairs.len()],
        };
        if self.about_people().next().is_none() {
            return Ok(left);
        }
        let (fixed, _) = self.sort_descriptions()?;
        let mut risk = Risk::default();
        self.groups(&fixed, &mut risk)?;
        left.people = risk.few;
        if left.people == 0 {
            return Ok(left);
        }
        let small = format!(
            "SELECT {PERSON} FROM r_groups WHERE size < {}",
            self.group.max(2)
        );
        for (pair, own) in self.about_people() {
            let table = quote::name(own.after);
            let sql = format!("DELETE FROM {table} WHERE {PERSON} IN ({small})");
            self.delete(&sql, left.rows.get_mut(pair))?;
        }
        // A row can refer to a row that refers to a row of these people, so this repeats until nothing goes.
        loop {
            let mut gone = 0;
            for tie in ties {
                let (Some(from), Some(to)) = (self.pairs.get(tie.from), self.pairs.get(tie.to))
                else {
                    continue;
                };
                let own = |place: &usize| format!("f.{}", quote::name(&column(*place)));
                let same = tie.columns.iter().zip(&tie.key).map(|(place, key)| {
                    format!("p.{} = {}", quote::name(&column(*key)), own(place))
                });
                let filled = tie
                    .columns
                    .iter()
                    .map(|place| format!("{} IS NOT NULL", own(place)));
                let sql = format!(
                    "DELETE FROM {} AS f WHERE {} AND NOT EXISTS (SELECT 1 FROM {} AS p WHERE {})",
                    quote::name(from.after),
                    filled.collect::<Vec<_>>().join(" AND "),
                    quote::name(to.after),
                    same.collect::<Vec<_>>().join(" AND ")
                );
                gone += self.delete(&sql, left.rows.get_mut(tie.from))?;
            }
            if gone == 0 {
                return Ok(left);
            }
        }
    }

    /// Runs a statement that takes rows away, adds their number to a count, and gives it.
    fn delete(&self, sql: &str, count: Option<&mut u64>) -> Result<u64, EngineError> {
        self.work.check()?;
        let gone = self.work.connection().execute(sql, [])?;
        let gone = u64::try_from(gone).unwrap_or(u64::MAX);
        if let Some(count) = count {
            *count = count.saturating_add(gone);
        }
        Ok(gone)
    }
}
