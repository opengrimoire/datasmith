//! The person of each row, also when only another table knows them.

use crate::kept::exact;
use crate::pages::{POSITION, column};
use crate::rows::write;
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;
use std::collections::BTreeSet;

/// The tables with the person of each row have names that start with it.
const WHO: &str = "w";

/// One step from a table to the table that it refers to.
#[derive(Clone, Debug)]
pub struct Hop<'a> {
    /// The places of the columns that refer.
    pub columns: Vec<usize>,
    /// The final table with the rows that they refer to.
    pub table: &'a str,
    /// The places of its key, in the order of the columns.
    pub key: Vec<usize>,
}

/// Writes the person of each row of a final table as an exact text, and gives the name of that table.
///
/// The way goes from the table to the one that has the column of the person. A row that refers to nothing has no
/// person.
///
/// # Errors
///
/// When a key on the way is there more than one time, the engine fails or the work was stopped.
pub fn people(
    work: &Work,
    (table, rows): (&str, u64),
    way: &[Hop<'_>],
    (place, kind): (usize, ColumnType),
) -> Result<String, EngineError> {
    let mut from = format!("{} AS t0", quote::name(table));
    for (step, hop) in way.iter().enumerate() {
        let next = step + 1;
        let pairs = hop.columns.iter().zip(&hop.key).map(|(own, other)| {
            let (own, other) = (quote::name(&column(*own)), quote::name(&column(*other)));
            format!("t{step}.{own} = t{next}.{other}")
        });
        from.push_str(&format!(
            " LEFT JOIN {} AS t{next} ON {}",
            quote::name(hop.table),
            pairs.collect::<Vec<_>>().join(" AND ")
        ));
    }
    let value = format!("t{}.{}", way.len(), quote::name(&column(place)));
    let sql = format!(
        "SELECT t0.{POSITION}, {} AS {} FROM {from} ORDER BY t0.{POSITION}",
        exact(&value, kind),
        quote::name(&column(0))
    );
    write(work, WHO, &sql.into(), rows)
}

/// How many people a table has, and for each column how many of them have at most one value there.
///
/// `people` is the table of [`people`]. Rows without a person do not count.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn with_one_value(
    work: &Work,
    table: &str,
    people: &str,
    columns: &[usize],
) -> Result<(u64, Vec<u64>), EngineError> {
    let who = quote::name(&column(0));
    let same = columns.iter().enumerate().map(|(index, place)| {
        let cell = quote::name(&column(*place));
        format!(", coalesce(min(t.{cell}) = max(t.{cell}), true) AS s{index}")
    });
    let counts = (0..columns.len()).map(|index| format!(", count(*) FILTER (WHERE s{index})"));
    let sql = format!(
        "SELECT count(*){} FROM (SELECT w.{who}{} FROM {} AS t JOIN {} AS w USING ({POSITION}) \
         WHERE w.{who} IS NOT NULL GROUP BY w.{who})",
        counts.collect::<String>(),
        same.collect::<String>(),
        quote::name(table),
        quote::name(people)
    );
    Ok(work.connection().query_row(&sql, [], |row| {
        let each = (1..=columns.len()).map(|place| row.get(place));
        Ok((row.get(0)?, each.collect::<Result<_, _>>()?))
    })?)
}

/// The texts of a column that at least `group` people have. A row without a person counts as a person of its own, as in
/// the measurement, and so does each row of a table that is not about people.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn common(
    work: &Work,
    table: &str,
    people: Option<&str>,
    place: usize,
    group: u32,
) -> Result<BTreeSet<String>, EngineError> {
    let (who, cell) = (quote::name(&column(0)), quote::name(&column(place)));
    let (join, count) = people.map_or_else(
        || (String::new(), "count(*)".to_owned()),
        |people| {
            let join = format!(" JOIN {} AS w USING ({POSITION})", quote::name(people));
            let count =
                format!("count(DISTINCT w.{who}) + count(*) FILTER (WHERE w.{who} IS NULL)");
            (join, count)
        },
    );
    let sql = format!(
        "SELECT CAST(t.{cell} AS VARCHAR) FROM {} AS t{join} \
         WHERE t.{cell} IS NOT NULL GROUP BY t.{cell} HAVING {count} >= {group}",
        quote::name(table)
    );
    let mut read = work.connection().prepare(&sql)?;
    let texts = read.query_map([], |row| row.get(0))?;
    Ok(texts.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::tests::Temporary;

    fn make(work: &Work, sql: &str) {
        work.connection().execute_batch(sql).unwrap();
    }

    fn texts(work: &Work, table: &str) -> Vec<Option<String>> {
        let sql = format!("SELECT c0 FROM {} ORDER BY position", quote::name(table));
        let mut read = work.connection().prepare(&sql).unwrap();
        let rows = read.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    /// Payments refer to orders by two columns, and orders refer to clients.
    const SHOP: &str = "CREATE TABLE clients AS SELECT * FROM (VALUES (0::UBIGINT, 7::BIGINT, 'ana@x.mx'), \
         (1, 8, 'luis@x.mx')) t(position, c0, c1); \
         CREATE TABLE orders AS SELECT * FROM (VALUES (0::UBIGINT, 'A', 1::BIGINT, 8::BIGINT), (1, 'A', 2, 7), \
         (2, 'B', 1, NULL)) t(position, c0, c1, c2); \
         CREATE TABLE payments AS SELECT * FROM (VALUES (0::UBIGINT, 1::BIGINT, 'A', 5), (1, 2, 'A', 5), \
         (2, 1, 'B', 6), (3, 9, 'Z', 6)) t(position, c0, c1, c2)";

    #[test]
    fn a_row_finds_its_person_through_two_relations() {
        let data = Temporary::new();
        let work = data.get();
        make(work, SHOP);
        let way = [
            Hop {
                columns: vec![1, 0],
                table: "orders",
                key: vec![0, 1],
            },
            Hop {
                columns: vec![2],
                table: "clients",
                key: vec![0],
            },
        ];
        let found = people(work, ("payments", 4), &way, (1, ColumnType::Text)).unwrap();
        let expected = [Some("luis@x.mx"), Some("ana@x.mx"), None, None];
        assert_eq!(
            texts(work, &found),
            expected.map(|one| one.map(String::from))
        );
    }

    #[test]
    fn a_key_that_repeats_gives_an_error_and_not_more_rows() {
        let data = Temporary::new();
        let work = data.get();
        make(work, SHOP);
        make(work, "INSERT INTO clients VALUES (2, 7, 'other@x.mx')");
        let way = [Hop {
            columns: vec![2],
            table: "clients",
            key: vec![0],
        }];
        assert!(people(work, ("orders", 3), &way, (1, ColumnType::Text)).is_err());
    }

    #[test]
    fn values_that_stay_the_same_for_a_person_are_counted_by_person() {
        let data = Temporary::new();
        let work = data.get();
        make(
            work,
            "CREATE TABLE visits AS SELECT * FROM (VALUES (0::UBIGINT, 'a', 'x', 1), (1, 'a', 'x', 2), \
             (2, 'b', NULL, 3), (3, 'b', 'y', 3), (4, NULL, 'z', 4), (5, NULL, 'q', 5)) t(position, c0, c1, c2)",
        );
        let found = people(work, ("visits", 6), &[], (0, ColumnType::Text)).unwrap();
        let counts = with_one_value(work, "visits", &found, &[1, 2]).unwrap();
        assert_eq!(counts, (2, vec![2, 1]));
    }

    #[test]
    fn a_value_is_common_when_enough_people_have_it() {
        let data = Temporary::new();
        let work = data.get();
        make(
            work,
            "CREATE TABLE visits AS SELECT * FROM (VALUES (0::UBIGINT, 'a', 'flu'), (1, 'b', 'flu'), \
             (2, 'a', 'rare'), (3, 'a', 'rare'), (4, NULL, 'cold'), (5, NULL, 'cold'), (6, 'b', NULL)) t(position, c0, c1)",
        );
        let found = people(work, ("visits", 7), &[], (0, ColumnType::Text)).unwrap();
        let common = common(work, "visits", Some(&found), 1, 2).unwrap();
        assert_eq!(Vec::from_iter(common), ["cold", "flu"]);
    }
}
