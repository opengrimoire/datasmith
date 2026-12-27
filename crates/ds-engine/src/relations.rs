//! Rows that refer to a row of another table.
//!
//! The steps of a table never look at its relations. They count after all steps, on the final tables, because only there
//! the values have their types. All relations of a table look at the same values, so their order changes nothing.

use crate::lookup::Finished;
use crate::pages::{POSITION, column};
use crate::rows::{
    FINISHED, GONE, ORIGIN, Order, PART, Problem, Reason, Rows, UNSAID, counts, create, list, write,
};
use crate::share::Files;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::ids::{ColumnId, RelationId};
use ds_recipe::recipe::WithoutPartner;
use std::ops::Range;

/// The tables that say for each final row which relations find nothing have names that start with it.
const LOST: &str = "l";
/// The tables with keys that another table needs have names that start with it.
const NEW: &str = "k";

/// A relation of a table to the key of another one.
#[derive(Clone, Copy, Debug)]
pub struct Reference<'a> {
    /// The relation.
    pub relation: RelationId,
    /// The columns that refer.
    pub columns: &'a [ColumnId],
    /// What happens to rows that refer to nothing. They wait while nobody decided.
    pub without_partner: Option<WithoutPartner>,
    /// The other table with the rows that stay there.
    pub other: &'a Finished,
    /// Its key, in the order of the columns.
    pub key: &'a [ColumnId],
    /// The table with the keys that a database has already, from [`crate::kept::KeptKeys`].
    pub kept: Option<&'a str>,
}

impl Reference<'_> {
    const fn sets_aside(&self) -> bool {
        matches!(self.without_partner, None | Some(WithoutPartner::SetAside))
    }
}

/// A table after its relations.
#[derive(Clone, Debug)]
pub struct Related {
    /// The rows of the last stage, with the ones that a relation set aside.
    pub rows: Rows,
    /// The final table.
    pub finished: Finished,
    /// For each relation, the rows that refer to nothing, among those that are there after the steps.
    pub alone: Vec<(RelationId, u64)>,
    /// Says for each row after the steps which relations find nothing.
    lost: String,
}

/// Looks for the partners of all rows of a table, and does what its relations say. `own` is the final table of its
/// steps, and `rows` are the ones that made it.
///
/// # Errors
///
/// When a relation has a column that is not there, the engine fails or the work was stopped.
pub fn relate(
    work: &Work,
    own: &Finished,
    rows: &Rows,
    references: &[Reference<'_>],
) -> Result<Related, EngineError> {
    let lost = lost(work, own, rows, references)?;
    let totals = (0..references.len()).map(|place| format!(", count(*) FILTER (WHERE r{place})"));
    let totals = format!(
        "SELECT 0{} FROM {}",
        totals.collect::<String>(),
        quote::name(&lost)
    );
    let alone = work.connection().query_row(&totals, [], |row| {
        let places = references.iter().enumerate();
        let alone = places.map(|(place, own)| Ok((own.relation, row.get(place + 1)?)));
        alone.collect::<Result<Vec<(RelationId, u64)>, _>>()
    })?;

    let found = references.iter().zip(&alone).enumerate();
    let found = found.filter(|(_, (_, (_, rows)))| *rows > 0);
    let found: Vec<(usize, &Reference<'_>)> = found.map(|(place, (own, _))| (place, own)).collect();
    let (rows, taken) = set_aside(work, rows, &lost, references)?;
    let empties = |wanted: ColumnId| -> Vec<String> {
        let own = found.iter().filter(|(_, reference)| {
            reference.without_partner == Some(WithoutPartner::Empty)
                && reference.columns.contains(&wanted)
        });
        own.map(|(place, _)| format!("l.r{place}")).collect()
    };
    let mut changes = !taken.is_empty();
    let mut cells = String::new();
    let mut emptied = Vec::new();
    for (place, known) in own.columns.iter().enumerate() {
        let name = quote::name(&column(place));
        let when = empties(known.id);
        if when.is_empty() {
            cells.push_str(&format!(", t.{name}"));
        } else {
            changes = true;
            let when = when.join(" OR ");
            emptied.push(format!("CASE WHEN {when} THEN {place} END"));
            cells.push_str(&format!(
                ", CASE WHEN {when} THEN NULL ELSE t.{name} END AS {name}"
            ));
        }
    }
    let table = if changes {
        let stays = if taken.is_empty() {
            String::new()
        } else {
            format!(" WHERE NOT ({})", taken.join(" OR "))
        };
        let unsaid = if emptied.is_empty() {
            format!("t.{UNSAID}")
        } else {
            format!(
                "list_concat(coalesce(t.{UNSAID}, []), CAST([{}] AS UINTEGER[]))",
                emptied.join(", ")
            )
        };
        let sql = format!(
            "SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS {POSITION}, * FROM \
             (SELECT t.{ORIGIN}{cells}, {unsaid} AS {UNSAID} FROM {} AS t \
             POSITIONAL JOIN {} AS l{stays})",
            quote::name(&own.table),
            quote::name(&lost)
        );
        write(work, FINISHED, &sql.into(), rows.kept)?
    } else {
        own.table.clone()
    };
    Ok(Related {
        rows,
        finished: Finished {
            table,
            columns: own.columns.clone(),
        },
        alone,
        lost,
    })
}

/// Writes for each row which relations find nothing. A reference without all its values refers to nothing on purpose.
fn lost(
    work: &Work,
    own: &Finished,
    rows: &Rows,
    references: &[Reference<'_>],
) -> Result<String, EngineError> {
    let mut answers = String::new();
    let mut others = String::new();
    for (place, reference) in references.iter().enumerate() {
        let mut same = Vec::with_capacity(reference.columns.len());
        let mut complete = Vec::with_capacity(reference.columns.len());
        for (from, to) in reference.columns.iter().zip(reference.key) {
            let from = own.name(*from)?;
            same.push(format!(
                "o{place}.{} = t.{from}",
                reference.other.name(*to)?
            ));
            complete.push(format!("t.{from} IS NOT NULL"));
        }
        answers.push_str(&format!(
            ", ({} AND o{place}.there IS NULL) AS r{place}",
            complete.join(" AND ")
        ));
        // Each key counts one time, so a row never becomes two.
        others.push_str(&format!(
            " LEFT JOIN {} AS o{place} ON {}",
            keys(reference)?,
            same.join(" AND ")
        ));
    }
    let sql = format!(
        "SELECT t.{POSITION}, t.{ORIGIN}{answers} FROM {} AS t{others} ORDER BY t.{POSITION}",
        quote::name(&own.table)
    );
    write(work, LOST, &sql.into(), rows.kept)
}

/// The different complete keys of the other table and of the database, as a table of a query.
fn keys(reference: &Reference<'_>) -> Result<String, EngineError> {
    let Reference {
        other, key, kept, ..
    } = reference;
    let names = key.iter().map(|id| other.name(*id));
    let names = names.collect::<Result<Vec<_>, _>>()?;
    let filled = names.iter().map(|name| format!("{name} IS NOT NULL"));
    let filled = filled.collect::<Vec<_>>().join(" AND ");
    let mut from = quote::name(&other.table);
    if let Some(kept) = kept {
        let own = names.join(", ");
        let places = names.iter().enumerate();
        let places =
            places.map(|(place, name)| format!("{} AS {name}", quote::name(&column(place))));
        from = format!(
            "(SELECT {own} FROM {from} UNION ALL SELECT {} FROM {})",
            places.collect::<Vec<_>>().join(", "),
            quote::name(kept)
        );
    }
    Ok(format!(
        "(SELECT DISTINCT {}, true AS there FROM {from} WHERE {filled})",
        names.join(", "),
    ))
}

/// Puts a reason at the rows that a relation sets aside, and gives the conditions that find them.
fn set_aside(
    work: &Work,
    rows: &Rows,
    lost: &str,
    references: &[Reference<'_>],
) -> Result<(Rows, Vec<String>), EngineError> {
    let mut rows = rows.clone();
    let mut cases = String::new();
    let mut taken = Vec::new();
    let own = references.iter().enumerate();
    for (place, reference) in own.filter(|(_, reference)| reference.sets_aside()) {
        rows.reasons
            .push((Reason::NoPartner(reference.relation), 0));
        cases.push_str(&format!(" WHEN r{place} THEN {}", rows.reasons.len()));
        taken.push(format!("r{place}"));
    }
    if taken.is_empty() {
        return Ok((rows, taken));
    }
    let when = taken.join(" OR ");
    let mut before = 0;
    let mut total = 0;
    for (fates, count) in &mut rows.parts {
        let sql = format!(
            "SELECT o.{POSITION}, CAST(coalesce(l.{GONE}, o.{GONE}) AS UINTEGER) AS {GONE} FROM {} AS o LEFT JOIN \
             (SELECT {ORIGIN} - {before} AS place, CASE{cases} END AS {GONE} FROM {} WHERE {ORIGIN} >= {before} \
             AND {ORIGIN} < {before} + {count} AND ({when})) AS l ON l.place = o.{POSITION} ORDER BY o.{POSITION}",
            quote::name(fates),
            quote::name(lost),
        );
        let table = write(work, "o", &sql.into(), *count)?;
        for (gone, found) in counts(work, &table)? {
            let reason = gone.checked_sub(1);
            let Some(reason) = reason.and_then(|place| rows.reasons.get_mut(place)) else {
                continue;
            };
            if matches!(reason.0, Reason::NoPartner(_)) {
                reason.1 += found;
                total += found;
            }
        }
        *fates = table;
        before += *count;
    }
    rows.kept = rows.kept.checked_sub(total).ok_or(EngineError::Query)?;
    if total == 0 {
        taken.clear();
    }
    let taken = taken.iter().map(|name| format!("l.{name}")).collect();
    Ok((rows, taken))
}

/// Gives a table a row for each key that other tables refer to and that neither it nor the database has. The new rows
/// only have their key, and come after the others in the order of the rows that refer to them. `others` are final tables
/// with the columns that refer, `in_database` is a table of [`crate::kept::KeptKeys`], and `all` is the number of rows
/// that the steps of the table read.
///
/// The answer has the new table and the number of new rows.
///
/// # Errors
///
/// When a column is not there, the engine fails or the work was stopped.
pub fn with_missing(
    work: &Work,
    (own, key): (&Finished, &[ColumnId]),
    (all, kept): (u64, u64),
    others: &[(&Finished, &[ColumnId])],
    in_database: Option<&str>,
) -> Result<(Finished, u64), EngineError> {
    let places: Vec<String> = (0..key.len()).map(|place| format!("k{place}")).collect();
    let mut found = Vec::with_capacity(others.len());
    for (place, (other, columns)) in others.iter().enumerate() {
        let mut cells = String::new();
        let mut filled = Vec::with_capacity(columns.len());
        for (name, id) in places.iter().zip(*columns) {
            let own = other.name(*id)?;
            cells.push_str(&format!(", {own} AS {name}"));
            filled.push(format!("{own} IS NOT NULL"));
        }
        found.push(format!(
            "SELECT {{'table': {place}, 'row': {POSITION}}} AS place{cells} FROM {} WHERE {}",
            quote::name(&other.table),
            filled.join(" AND ")
        ));
    }
    let mut same = Vec::with_capacity(key.len());
    for (name, id) in places.iter().zip(key) {
        same.push(format!("o.{} = f.{name}", own.name(*id)?));
    }
    let names = places.join(", ");
    let in_database = in_database.map_or_else(String::new, |table| {
        let same = places.iter().enumerate();
        let same =
            same.map(|(place, name)| format!("a.{} = f.{name}", quote::name(&column(place))));
        format!(
            " AND NOT EXISTS (SELECT 1 FROM {} AS a WHERE {})",
            quote::name(table),
            same.collect::<Vec<_>>().join(" AND ")
        )
    });
    let sql = format!(
        "SELECT CAST(row_number() OVER (ORDER BY place) - 1 AS UBIGINT) AS {POSITION}, {names} FROM \
         (SELECT min(place) AS place, {names} FROM ({}) AS f WHERE NOT EXISTS (SELECT 1 FROM {} AS o WHERE {}){in_database} \
         GROUP BY {names}) ORDER BY {POSITION}",
        found.join(" UNION ALL "),
        quote::name(&own.table),
        same.join(" AND ")
    );
    let new = create(work, NEW, &sql.into(), None)?;
    let added = crate::pages::count(work.connection(), &new)?;
    if added == 0 {
        return Ok((own.clone(), 0));
    }
    let mut cells = String::new();
    // Nothing is known about these rows, except their key.
    let mut unsaid = Vec::new();
    for (place, known) in own.columns.iter().enumerate() {
        match key.iter().position(|id| *id == known.id) {
            Some(place) => cells.push_str(&format!(", k{place}")),
            None => {
                cells.push_str(", NULL");
                unsaid.push(place.to_string());
            }
        }
        cells.push_str(&format!(" AS {}", quote::name(&column(place))));
    }
    cells.push_str(&format!(
        ", CAST([{}] AS UINTEGER[]) AS {UNSAID}",
        unsaid.join(", ")
    ));
    let sql = format!(
        "SELECT * FROM {} UNION ALL SELECT {POSITION} + {kept}, {POSITION} + {all}{cells} FROM {}",
        quote::name(&own.table),
        quote::name(&new)
    );
    let table = write(work, FINISHED, &sql.into(), kept + added)?;
    let columns = own.columns.clone();
    Ok((Finished { table, columns }, added))
}

/// How many rows of a file are there after the steps, and how many of them each relation finds nothing for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alone {
    /// The rows.
    pub rows: u64,
    /// Rows without a partner, for each relation.
    pub alone: Vec<u64>,
}

impl Related {
    /// Counts the rows without a partner for each file of a source table. `files` has the number of rows of each one, in
    /// the order of the table.
    ///
    /// # Errors
    ///
    /// When the engine fails or the work was stopped.
    pub fn of_files(
        &self,
        work: &Work,
        (index, files): (usize, &[u64]),
    ) -> Result<Vec<Alone>, EngineError> {
        let own = self.place_of(index)?;
        if files.iter().sum::<u64>() != own.end - own.start {
            return Err(EngineError::Query);
        }
        let empty = Alone {
            rows: 0,
            alone: vec![0; self.alone.len()],
        };
        let mut found = vec![empty; files.len()];
        let places = 0..self.alone.len();
        let names = places.clone().map(|place| format!(", r{place}"));
        let totals = places
            .clone()
            .map(|place| format!(", count(*) FILTER (WHERE r{place})"));
        let rows = format!(
            "SELECT {ORIGIN} - {} AS place{} FROM {} WHERE {ORIGIN} >= {} AND {ORIGIN} < {}",
            own.start,
            names.collect::<String>(),
            quote::name(&self.lost),
            own.start,
            own.end
        );
        let what = format!("count(*){}", totals.collect::<String>());
        Files::new(files).count(work, &rows, &what, "GROUP BY file", |file, row| {
            if let Some(file) = found.get_mut(file) {
                file.rows = row.get(1)?;
                for (place, count) in file.alone.iter_mut().enumerate() {
                    *count = row.get(place + 2)?;
                }
            }
            Ok(())
        })?;
        Ok(found)
    }

    /// The first different values that refer to nothing, as the texts of a recipe: one list for each row of the answer.
    /// `own` is the final table before the relations, and `wanted` are rows of a source table by its place, or all.
    ///
    /// # Errors
    ///
    /// When the table has no such relation or column, the engine fails or the work was stopped.
    pub fn examples(
        &self,
        work: &Work,
        own: &Finished,
        (relation, columns): (RelationId, &[ColumnId]),
        wanted: Option<(usize, Range<u64>)>,
        most: usize,
    ) -> Result<Vec<Vec<String>>, EngineError> {
        let place = self.alone.iter().position(|(known, _)| *known == relation);
        let place = place.ok_or(EngineError::Query)?;
        let texts = columns.iter().map(|id| own.text(*id));
        let texts = texts.collect::<Result<Vec<_>, _>>()?;
        let mut when = format!("l.r{place}");
        if let Some((index, rows)) = wanted {
            let start = self.place_of(index)?.start;
            when.push_str(&format!(
                " AND l.{ORIGIN} >= {} AND l.{ORIGIN} < {}",
                start + rows.start,
                start + rows.end
            ));
        }
        let texts = texts.join(", ");
        let sql = format!(
            "SELECT {texts} FROM {} AS t POSITIONAL JOIN {} AS l WHERE {when} GROUP BY ALL \
             ORDER BY min(l.{POSITION}) LIMIT {most}",
            quote::name(&own.table),
            quote::name(&self.lost)
        );
        work.check()?;
        let mut read = work.connection().prepare(&sql)?;
        let rows = read.query_map([], |row| {
            (0..columns.len()).map(|place| row.get(place)).collect()
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Writes the order of the rows that refer to nothing, for each relation, so a person can look at them.
    ///
    /// # Errors
    ///
    /// When the engine fails or the work was stopped.
    pub fn orders(&self, work: &Work) -> Result<Vec<(RelationId, Order)>, Problem> {
        let mut orders = Vec::with_capacity(self.alone.len());
        for (place, (relation, rows)) in self.alone.iter().enumerate() {
            let mut parts = Vec::with_capacity(self.rows.parts.len());
            for part in 0..self.rows.parts.len() {
                let own = self.place_of(part)?;
                parts.push(format!(
                    "SELECT CAST({part} AS UINTEGER) AS {PART}, {ORIGIN} - {} AS {ORIGIN} FROM {} \
                     WHERE r{place} AND {ORIGIN} >= {} AND {ORIGIN} < {}",
                    own.start,
                    quote::name(&self.lost),
                    own.start,
                    own.end
                ));
            }
            let order = list(work, &parts.join(" UNION ALL ").into(), *rows)?;
            orders.push((*relation, order));
        }
        Ok(orders)
    }

    /// The rows of a source table among those of all of them.
    fn place_of(&self, index: usize) -> Result<Range<u64>, EngineError> {
        let sizes = self.rows.parts.iter().map(|(_, rows)| *rows);
        let start: u64 = sizes.clone().take(index).sum();
        let size = sizes.clone().nth(index).ok_or(EngineError::Query)?;
        Ok(start..start + size)
    }
}
