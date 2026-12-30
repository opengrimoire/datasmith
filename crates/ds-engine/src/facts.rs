//! Counts about the values of finished tables, for keys, relations and the types of a destination.
//!
//! Two values are the same when their exact texts are the same, as in the database that comes out.

use crate::pages::{POSITION, column};
use crate::work::Work;
use crate::{EngineError, quote};
use duckdb::ToSql;

/// Rows with values in all columns of a place, and how many of them are different.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spread {
    /// Rows where no column is empty.
    pub filled: u64,
    /// Different values in these rows.
    pub different: u64,
}

/// How often one column changes while another one stays the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Repetition {
    /// Rows where the deciding column has a value.
    pub rows: u64,
    /// Rows after the first one of each value of the deciding column.
    pub repeated: u64,
    /// Rows whose second value is not the most common one for their first value.
    pub exceptions: u64,
    /// The size of each group with the same second value, times itself, all together.
    pub squares: u128,
}

/// How many values of one place exist in another one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlap {
    /// Different values, without the empty ones.
    pub different: u64,
    /// Different values that the other place does not have.
    pub without_partner: u64,
    /// Rows with such a value.
    pub rows_without_partner: u64,
}

fn name(index: usize) -> String {
    quote::name(&column(index))
}

/// The condition that all columns have a value.
pub(crate) fn filled(columns: &[usize]) -> String {
    let parts: Vec<String> = columns
        .iter()
        .map(|index| format!("{} IS NOT NULL", name(*index)))
        .collect();
    parts.join(" AND ")
}

/// Reads one row of numbers. The engine adds with more digits than a count needs.
fn numbers<const N: usize>(
    work: &Work,
    sql: &str,
    values: &[&dyn ToSql],
) -> Result<[u128; N], EngineError> {
    let mut found = [0; N];
    work.connection().query_row(sql, values, |row| {
        for (place, number) in found.iter_mut().enumerate() {
            let read: i128 = row.get(place)?;
            *number = read.unsigned_abs();
        }
        Ok(())
    })?;
    work.check()?;
    Ok(found)
}

fn small(number: u128) -> Result<u64, EngineError> {
    u64::try_from(number).map_err(|_| EngineError::Query)
}

/// Counts the different values of some columns together. There must be at least one column.
///
/// # Errors
///
/// When the table or a column is not there, the engine fails, or the work was stopped.
pub fn spread(work: &Work, table: &str, columns: &[usize]) -> Result<Spread, EngineError> {
    let cells: Vec<String> = columns.iter().map(|index| name(*index)).collect();
    let sql = format!(
        "SELECT CAST(coalesce(sum(n), 0) AS HUGEINT), CAST(count(*) AS HUGEINT) FROM \
         (SELECT count(*) AS n FROM {} WHERE {} GROUP BY {})",
        quote::name(table),
        filled(columns),
        cells.join(", ")
    );
    let [filled, different] = numbers(work, &sql, &[])?;
    Ok(Spread {
        filled: small(filled)?,
        different: small(different)?,
    })
}

/// Counts the rows that say the same as an earlier one in all columns. There must be at least one column.
///
/// It compares short numbers of the rows, so in a very large table it can be wrong by a row.
///
/// # Errors
///
/// As [`spread`].
pub fn copies(work: &Work, table: &str, columns: usize) -> Result<u64, EngineError> {
    let cells: Vec<String> = (0..columns).map(name).collect();
    let sql = format!(
        "SELECT CAST(count(*) - count(DISTINCT hash({})) AS HUGEINT) FROM {}",
        cells.join(", "),
        quote::name(table)
    );
    let [copies] = numbers(work, &sql, &[])?;
    small(copies)
}

/// Counts the empty cells of a column that only has a value where a new group of rows starts, or gives nothing when it
/// is another kind of column. The columns of larger groups come `before`, and a value of them starts a group too.
///
/// # Errors
///
/// As [`spread`].
pub fn gaps(
    work: &Work,
    table: &str,
    column: usize,
    before: &[usize],
) -> Result<Option<u64>, EngineError> {
    let cell = name(column);
    let mut starts = "false".to_owned();
    for index in before {
        starts.push_str(&format!(" OR {} IS NOT NULL", name(*index)));
    }
    // A value after the same value starts nothing, and a first row without a value has nothing above it.
    let sql = format!(
        "SELECT CAST((SELECT count(*) FROM {table} WHERE {cell} IS NULL) AS HUGEINT), \
         CAST((SELECT count(*) FROM {table} WHERE {POSITION} = 0 AND {cell} IS NULL) AS HUGEINT), \
         CAST(count(*) FILTER (WHERE same AND NOT starts) AS HUGEINT) FROM \
         (SELECT coalesce({cell} = lag({cell}) OVER (ORDER BY {POSITION}), false) AS same, ({starts}) AS starts \
         FROM {table} WHERE {cell} IS NOT NULL)",
        table = quote::name(table),
    );
    let [empty, first, repeated] = numbers(work, &sql, &[])?;
    let is_group = empty > 0 && first == 0 && repeated == 0;
    is_group.then(|| small(empty)).transpose()
}

/// Counts how often `decided` changes while `by` stays the same. An empty cell of `decided` is a value too. With `among`,
/// each value of this column counts one time, and not each of its rows.
///
/// # Errors
///
/// As [`spread`].
pub fn repetition(
    work: &Work,
    table: &str,
    (by, decided): (usize, usize),
    among: Option<usize>,
) -> Result<Repetition, EngineError> {
    let (by, decided) = (name(by), name(decided));
    let source = among.map_or_else(
        || quote::name(table),
        |among| {
            format!(
                "(SELECT min({by}) AS {by}, min({decided}) AS {decided} FROM {} WHERE {among} IS NOT NULL \
                 GROUP BY {among})",
                quote::name(table),
                among = name(among),
            )
        },
    );
    let sql = format!(
        "WITH pairs AS (SELECT {by} AS a, {decided} AS b, count(*) AS n FROM {source} WHERE {by} IS NOT NULL \
         GROUP BY ALL), \
         things AS (SELECT sum(n) AS n, max(n) AS most FROM pairs GROUP BY a), \
         others AS (SELECT CAST(sum(n) AS HUGEINT) AS n FROM pairs GROUP BY b) \
         SELECT CAST(coalesce(sum(n), 0) AS HUGEINT), CAST(count(*) AS HUGEINT), \
         CAST(coalesce(sum(n - most), 0) AS HUGEINT), \
         (SELECT CAST(coalesce(sum(n * n), 0) AS HUGEINT) FROM others) FROM things"
    );
    let [rows, things, exceptions, squares] = numbers(work, &sql, &[])?;
    Ok(Repetition {
        rows: small(rows)?,
        repeated: small(rows.saturating_sub(things))?,
        exceptions: small(exceptions)?,
        squares,
    })
}

/// Counts how many values fit between the smallest and the largest one of a column. For a date they are days. For the other
/// columns they are the numbers at the end of the text, counted for each beginning: `A-1`, `A-9` and `B-5` give ten.
/// Nothing when a value does not end with a number of 18 digits or less, or when there are no values.
///
/// # Errors
///
/// As [`spread`].
pub fn range(work: &Work, table: &str, column: usize) -> Result<Option<u64>, EngineError> {
    let sql = format!(
        "WITH texts AS (SELECT CAST({column} AS VARCHAR) AS t, typeof({column}) IN ('DATE', 'TIMESTAMP') AS is_day \
         FROM {table} WHERE {column} IS NOT NULL), \
         parts AS (SELECT CASE WHEN is_day THEN '' ELSE regexp_extract(t, '^(.*?)[0-9]*$', 1, 's') END AS start, \
         CASE WHEN is_day THEN datediff('day', DATE '1970-01-01', TRY_CAST(left(t, 10) AS DATE)) \
         ELSE TRY_CAST(regexp_extract(t, '(^|[^0-9])([0-9]{{1,18}})$', 2) AS BIGINT) END AS number FROM texts), \
         lists AS (SELECT CAST(max(number) AS HUGEINT) - min(number) + 1 AS n, count(*) - count(number) AS others \
         FROM parts GROUP BY start) \
         SELECT CAST(coalesce(sum(n), 0) AS HUGEINT), CAST(coalesce(sum(others), 0) AS HUGEINT) FROM lists",
        column = name(column),
        table = quote::name(table),
    );
    let [fit, others] = numbers(work, &sql, &[])?;
    let is_list = others == 0 && fit > 0;
    is_list.then(|| small(fit)).transpose()
}

/// Looks for the values of some columns in the same number of columns of another table.
///
/// # Errors
///
/// As [`spread`], or when the places do not have the same number of columns.
pub fn overlap(
    work: &Work,
    from: (&str, &[usize]),
    to: (&str, &[usize]),
) -> Result<Overlap, EngineError> {
    if from.1.len() != to.1.len() {
        return Err(EngineError::Query);
    }
    let texts = |columns: &[usize]| {
        let cells = columns.iter().enumerate();
        let cells =
            cells.map(|(place, index)| format!("CAST({} AS VARCHAR) AS k{place}", name(*index)));
        cells.collect::<Vec<_>>().join(", ")
    };
    let same: Vec<String> = (0..from.1.len())
        .map(|place| format!("here.k{place} = there.k{place}"))
        .collect();
    let sql = format!(
        "WITH here AS (SELECT {}, count(*) AS n FROM {} WHERE {} GROUP BY ALL), \
         there AS (SELECT {} FROM {} WHERE {}), \
         missing AS (SELECT n FROM here ANTI JOIN there ON {}) \
         SELECT (SELECT CAST(count(*) AS HUGEINT) FROM here), CAST(count(*) AS HUGEINT), \
         CAST(coalesce(sum(n), 0) AS HUGEINT) FROM missing",
        texts(from.1),
        quote::name(from.0),
        filled(from.1),
        texts(to.1),
        quote::name(to.0),
        filled(to.1),
        same.join(" AND ")
    );
    let [different, without_partner, rows] = numbers(work, &sql, &[])?;
    Ok(Overlap {
        different: small(different)?,
        without_partner: small(without_partner)?,
        rows_without_partner: small(rows)?,
    })
}

/// The digits that each of these columns with decimals needs, with the decimals. It is zero for an empty column.
///
/// # Errors
///
/// As [`spread`], or when a column is not a number.
pub fn digits(work: &Work, table: &str, columns: &[usize]) -> Result<Vec<u8>, EngineError> {
    if columns.is_empty() {
        return Ok(Vec::new());
    }
    let cells: Vec<String> = columns
        .iter()
        .map(|index| format!("CAST(max(abs({})) AS VARCHAR)", name(*index)))
        .collect();
    let sql = format!("SELECT {} FROM {}", cells.join(", "), quote::name(table));
    let longest = work.connection().query_row(&sql, [], |row| {
        (0..columns.len())
            .map(|place| row.get::<_, Option<String>>(place))
            .collect::<Result<Vec<_>, _>>()
    })?;
    work.check()?;
    let count = |text: String| {
        let digits = text.trim_start_matches('0').bytes();
        u8::try_from(digits.filter(u8::is_ascii_digit).count()).unwrap_or(u8::MAX)
    };
    Ok(longest
        .into_iter()
        .map(|text| text.map_or(0, count))
        .collect())
}

/// What the texts of a column look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// Letters of the longest one.
    pub longest: u64,
    /// True when every one has a digit. It is false for an empty column.
    pub has_digits: bool,
    /// True when every one has something else than digits. It is false for an empty column.
    pub has_letters: bool,
}

/// Looks at the texts of the first `columns` columns.
///
/// # Errors
///
/// As [`spread`].
pub fn texts(work: &Work, table: &str, columns: usize) -> Result<Vec<Texts>, EngineError> {
    let cells: Vec<String> = (0..columns)
        .map(|index| {
            let text = format!("CAST({} AS VARCHAR)", name(index));
            format!(
                "CAST(coalesce(max(length({text})), 0) AS UBIGINT), \
                 coalesce(bool_and(regexp_matches({text}, '[0-9]')), false), \
                 coalesce(bool_and(regexp_matches({text}, '[^0-9]')), false)"
            )
        })
        .collect();
    if cells.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!("SELECT {} FROM {}", cells.join(", "), quote::name(table));
    let found = work.connection().query_row(&sql, [], |row| {
        (0..columns)
            .map(|place| {
                Ok(Texts {
                    longest: row.get(place * 3)?,
                    has_digits: row.get(place * 3 + 1)?,
                    has_letters: row.get(place * 3 + 2)?,
                })
            })
            .collect::<Result<Vec<_>, duckdb::Error>>()
    })?;
    work.check()?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{
        Overlap, Repetition, Spread, Texts, copies, digits, gaps, overlap, range, repetition,
        spread, texts,
    };
    use crate::EngineError;
    use crate::work::tests::Temporary;

    #[test]
    fn things_count_one_time_and_not_each_of_their_rows() {
        let data = Temporary::new();
        let sql = "\
            CREATE TABLE t_c (c0 VARCHAR, c1 VARCHAR, c2 VARCHAR);
            INSERT INTO t_c VALUES
                ('m1', 'adult', '650'), ('m1', 'adult', '650'), ('m1', 'adult', '650'), ('m2', 'child', '350'),
                ('m3', 'adult', '650'), (NULL, 'adult', '1');";
        data.get().connection().execute_batch(sql).unwrap();
        let found = repetition(data.get(), "t_c", (1, 2), Some(0)).unwrap();
        let expected = Repetition {
            rows: 3,
            repeated: 1,
            exceptions: 0,
            squares: 5,
        };
        assert_eq!(found, expected);
    }

    #[test]
    fn a_range_has_the_days_or_the_numbers_after_the_same_letters() {
        let data = Temporary::new();
        let sql = "\
            CREATE TABLE t_d (c0 VARCHAR, c1 DATE, c2 BIGINT, c3 VARCHAR, c4 VARCHAR, c5 VARCHAR, c6 TIMESTAMP);
            INSERT INTO t_d VALUES
                ('A-1', DATE '2026-02-27', 5, '0012', 'A1x', '1234567890123456789', TIMESTAMP '2026-01-01 23:00:00'),
                ('A-09', DATE '2026-03-02', -2, '0231', '7', '3', TIMESTAMP '2026-01-02 01:00:00'),
                ('B-5', NULL, 9, NULL, NULL, NULL, NULL);";
        data.get().connection().execute_batch(sql).unwrap();
        let of = |column| range(data.get(), "t_d", column).unwrap();
        // The letters and the sign come before a number: `-2` has its own beginning.
        let all: Vec<Option<u64>> = (0..7).map(of).collect();
        assert_eq!(
            all,
            [Some(10), Some(4), Some(6), Some(220), None, None, Some(2)]
        );
    }

    fn data() -> Temporary {
        let data = Temporary::new();
        let sql = "\
            CREATE TABLE t_a (position UBIGINT, c0 VARCHAR, c1 VARCHAR, c2 DECIMAL(38, 2), c3 BIGINT);
            INSERT INTO t_a VALUES
                (0, 'a', 'x', 0.50, 1), (1, 'a', 'x', -120.05, 2), (2, 'a', 'y', NULL, 3),
                (3, 'b', NULL, 3, 4), (4, 'b', NULL, 3, 4), (5, NULL, 'x', 3, 5), (6, 'A', 'x', 3, 9);
            CREATE TABLE t_b (position UBIGINT, c0 VARCHAR, c1 DECIMAL(38, 1));
            INSERT INTO t_b VALUES (0, '1', NULL), (1, '2', NULL), (2, '4', NULL), (3, NULL, NULL);";
        data.get().connection().execute_batch(sql).unwrap();
        data
    }

    #[test]
    fn empty_cells_are_not_values_of_a_key() {
        let data = data();
        let count = |columns: &[usize]| spread(data.get(), "t_a", columns).unwrap();
        let of = |filled, different| Spread { filled, different };
        assert_eq!(count(&[0]), of(6, 3));
        assert_eq!(count(&[0, 1]), of(4, 3));
        assert_eq!(count(&[3, 0]), of(6, 5));
    }

    #[test]
    fn rows_that_say_the_same_are_copies_also_with_empty_cells() {
        let data = data();
        assert_eq!(copies(data.get(), "t_a", 2), Ok(2));
        // The fourth column is different in some of them.
        assert_eq!(copies(data.get(), "t_a", 4), Ok(1));
        assert_eq!(copies(data.get(), "t_b", 2), Ok(0));
    }

    #[test]
    fn a_column_with_a_value_only_at_the_start_of_each_group_has_gaps() {
        let data = Temporary::new();
        let sql = "\
            CREATE TABLE t_a (position UBIGINT, c0 VARCHAR, c1 VARCHAR, c2 VARCHAR, c3 VARCHAR, c4 DATE);
            INSERT INTO t_a VALUES
                (0, 'North', 'Lima', 'a', NULL, '2026-01-01'), (1, NULL, NULL, 'a', 'x', NULL),
                (2, NULL, 'Cusco', NULL, NULL, '2026-01-02'), (3, 'South', 'Cusco', 'b', 'y', NULL),
                (4, NULL, NULL, NULL, NULL, NULL);";
        data.get().connection().execute_batch(sql).unwrap();
        let count = |column, before: &[usize]| gaps(data.get(), "t_a", column, before).unwrap();
        assert_eq!(count(0, &[]), Some(3));
        // The same city comes again, but in another region.
        assert_eq!((count(1, &[]), count(1, &[0])), (None, Some(2)));
        assert_eq!((count(2, &[]), count(3, &[])), (None, None));
        assert_eq!(count(4, &[]), Some(3));
        assert_eq!(gaps(data.get(), "t_a", 9, &[]), Err(EngineError::Query));
    }

    #[test]
    fn a_column_that_decides_another_one_has_few_exceptions() {
        let data = data();
        let found = repetition(data.get(), "t_a", (0, 1), None).unwrap();
        // The groups of the second column are x three times, y one time and empty two times.
        let expected = Repetition {
            rows: 6,
            repeated: 3,
            exceptions: 1,
            squares: 9 + 1 + 4,
        };
        assert_eq!(found, expected);
    }

    #[test]
    fn values_without_a_partner_are_counted_as_values_and_as_rows() {
        let data = data();
        let found = overlap(data.get(), ("t_a", &[3]), ("t_b", &[0])).unwrap();
        let expected = Overlap {
            different: 6,
            without_partner: 3,
            rows_without_partner: 3,
        };
        assert_eq!(found, expected);
        let wrong = overlap(data.get(), ("t_a", &[3]), ("t_b", &[0, 1]));
        assert_eq!(wrong, Err(EngineError::Query));
    }

    #[test]
    fn codes_have_a_digit_in_every_value() {
        let data = data();
        let found = texts(data.get(), "t_b", 2).unwrap();
        let of = |longest, has_digits, has_letters| Texts {
            longest,
            has_digits,
            has_letters,
        };
        assert_eq!(found, [of(1, true, false), of(0, false, false)]);
        assert_eq!(texts(data.get(), "t_a", 1).unwrap(), [of(1, false, true)]);
    }

    #[test]
    fn the_longest_number_says_how_many_digits_a_column_needs() {
        let data = data();
        assert_eq!(digits(data.get(), "t_a", &[2]).unwrap(), [5]);
        assert_eq!(digits(data.get(), "t_b", &[1]).unwrap(), [0]);
        assert_eq!(digits(data.get(), "t_a", &[]).unwrap(), [0; 0]);
    }
}
