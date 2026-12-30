//! Compares the rows of a table that has no key of its own with the ones that a database has already.
//!
//! Each row becomes a print, which is a number of 128 bits from all its values. Equal rows have equal prints, so a table
//! can also have the same row several times, and then the number of times counts.

use crate::batch::{Batch, Builder};
use crate::borders::Border;
use crate::pages::POSITION;
use crate::rows::{ORIGIN, PART, Rows};
use crate::source::define;
use crate::work::Work;
use crate::{EngineError, quote};
use duckdb::Appender;
use duckdb::arrow::array::UInt64Builder;
use duckdb::params;
use sha2::{Digest, Sha256};

/// The tables with prints have names that start with it. They are only there during a run.
pub(crate) const PRINTS: &str = "h";
/// The columns of a table with prints.
const HIGH: &str = "high";
const LOW: &str = "low";
const NUMBER: &str = "number";
/// The place of a file in the list of files.
const FILE: &str = "file";
/// Positions of one query.
const RANGE: u64 = 1_000_000;
/// Numbers in memory at the same time.
const NUMBERS: u64 = 122_880;

/// All rows of a file together. It does not depend on their order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// How many there are.
    pub rows: u64,
    /// The sum of the first halves of their prints.
    pub high: u64,
    /// The sum of the second halves.
    pub low: u64,
}

/// Takes the rows of one table.
pub struct Writer<'a> {
    work: &'a Work,
    appender: Appender<'a>,
    batch: Batch,
    name: String,
    rows: u64,
}

impl<'a> Writer<'a> {
    /// Starts an empty table. The name only says which one it is, and a table with the same name goes away.
    ///
    /// # Errors
    ///
    /// When the engine cannot create it.
    pub fn new(work: &'a Work, name: &str) -> Result<Self, EngineError> {
        let name = format!("{PRINTS}_{name}");
        let columns = [POSITION, NUMBER, HIGH, LOW];
        define(work, &name, columns.iter().map(|name| (*name, "UBIGINT")))?;
        let columns = columns.map(|name| (name.to_owned(), Builder::Large(UInt64Builder::new())));
        Ok(Self {
            work,
            appender: work.connection().appender(&name)?,
            batch: Batch::new(columns.into()),
            name,
            rows: 0,
        })
    }

    /// Adds a row as bytes, with the number that it has in its database. A row of the files has none yet.
    ///
    /// # Errors
    ///
    /// When the engine fails or the work was stopped.
    pub fn add(&mut self, number: Option<i64>, row: &[u8]) -> Result<(), EngineError> {
        let hash = Sha256::digest(row);
        let half = |from: usize| {
            let bytes = hash.iter().skip(from).take(8);
            bytes.fold(0, |all, byte| (all << 8) | u64::from(*byte))
        };
        let values = [
            Some(self.rows),
            number.map(ordered),
            Some(half(0)),
            Some(half(8)),
        ];
        for (builder, value) in self.batch.columns.iter_mut().zip(values) {
            if let Builder::Large(builder) = builder {
                builder.append_option(value);
            }
        }
        self.rows += 1;
        if self.rows.is_multiple_of(1 << 16) {
            self.work.check()?;
        }
        self.batch.end_row(0, &mut self.appender)
    }

    /// Ends the table.
    ///
    /// # Errors
    ///
    /// When the engine cannot write the last rows.
    pub fn finish(mut self) -> Result<Prints<'a>, EngineError> {
        self.batch.write(&mut self.appender)?;
        self.appender.flush()?;
        drop(self.appender);
        Ok(Prints {
            work: self.work,
            name: self.name,
            rows: self.rows,
        })
    }
}

/// A number that has the same order without a sign.
const fn ordered(number: i64) -> u64 {
    number.cast_unsigned() ^ (1 << 63)
}

/// The number that [`ordered`] had.
const fn signed(number: u64) -> i64 {
    (number ^ (1 << 63)).cast_signed()
}

/// The prints of all rows of a table.
#[derive(Clone)]
pub struct Prints<'a> {
    work: &'a Work,
    name: String,
    rows: u64,
}

impl<'a> Prints<'a> {
    /// The number of rows.
    #[must_use]
    pub const fn rows(&self) -> u64 {
        self.rows
    }

    /// The highest number that a row has.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn highest(&self) -> Result<Option<i64>, EngineError> {
        let sql = format!("SELECT max({NUMBER}) FROM {}", quote::name(&self.name));
        let highest = self
            .work
            .connection()
            .query_row(&sql, [], |row| row.get::<_, Option<u64>>(0))?;
        Ok(highest.map(signed))
    }

    /// Gives each row the number that an equal row of a database has. Of several equal rows, the first one gets the
    /// lowest number. All other rows get new numbers from `first` on, in their order. `None` when the database has a
    /// number two times, so its numbers name nothing.
    ///
    /// # Errors
    ///
    /// When the engine fails or the work was stopped.
    pub fn numbers(&self, database: &Self, first: i64) -> Result<Option<Numbers>, EngineError> {
        let connection = self.work.connection();
        let there = quote::name(&database.name);
        let sql = format!("SELECT count(DISTINCT {NUMBER}) FROM {there}");
        if connection.query_row(&sql, [], |row| row.get::<_, u64>(0))? != database.rows {
            return Ok(None);
        }
        let name = format!("{}_numbers", self.name);
        self.work.remove(&name)?;
        let time = |by: &str| {
            format!("row_number() OVER (PARTITION BY {HIGH}, {LOW} ORDER BY {by}) AS time")
        };
        connection.execute(
            &format!(
                "CREATE TABLE {} AS
                 SELECT {POSITION}, coalesce(
                    {NUMBER},
                    ? + row_number() OVER (PARTITION BY {NUMBER} IS NULL ORDER BY {POSITION}) - 1
                 ) AS {NUMBER} FROM (
                    SELECT o.{POSITION}, t.{NUMBER} FROM (
                        SELECT {POSITION}, {HIGH}, {LOW}, {} FROM {}
                    ) AS o LEFT JOIN (
                        SELECT {NUMBER}, {HIGH}, {LOW}, {} FROM {there}
                    ) AS t USING ({HIGH}, {LOW}, time)
                 )",
                quote::name(&name),
                time(POSITION),
                quote::name(&self.name),
                time(NUMBER),
            ),
            params![ordered(first)],
        )?;
        self.work.check()?;
        let sql = format!(
            "SELECT count(*) FROM {} WHERE {NUMBER} >= ?",
            quote::name(&name)
        );
        let new = connection.query_row(&sql, params![ordered(first)], |row| row.get(0))?;
        Ok(Some(Numbers {
            work: self.work.helper()?,
            name,
            page: Vec::new(),
            from: 0,
            new,
        }))
    }

    /// Finds the file of each row.
    ///
    /// `finished` is the finished table with these rows. `stages` and `borders` are the ones that made it, and `files`
    /// has the files of the first stage in the order of their rows: the number of rows, and the place in a list where
    /// the same file can be several times.
    ///
    /// # Errors
    ///
    /// When a row has no file, or the engine fails.
    pub fn by_file(
        self,
        finished: &str,
        stages: &[Rows],
        borders: &[&Border],
        files: &[(u64, usize)],
    ) -> Result<ByFile<'a>, EngineError> {
        let Some((_, before)) = stages.split_last() else {
            return Err(EngineError::Query);
        };
        let all: u64 = files.iter().map(|(rows, _)| rows).sum();
        if before.len() != borders.len() || stages.first().map(Rows::all) != Some(all) {
            return Err(EngineError::Query);
        }
        let mut sql = format!("SELECT {POSITION}, {ORIGIN} FROM {}", quote::name(finished));
        for (rows, border) in before.iter().zip(borders).rev() {
            sql = format!(
                "SELECT r.{POSITION}, l.{ORIGIN} + {} AS {ORIGIN} FROM ({sql}) AS r JOIN {} AS l ON l.{} = r.{ORIGIN}",
                start(rows),
                quote::name(&border.lineage),
                border.made,
            );
        }
        let mut from = 0;
        let mut starts = Vec::new();
        let mut places = Vec::new();
        // An empty file would start at the same row as the next one.
        for (rows, place) in files.iter().filter(|(rows, _)| *rows > 0) {
            starts.push(from.to_string());
            places.push(place.to_string());
            from += rows;
        }
        let name = format!("{}_files", self.name);
        let table = quote::name(&name);
        let work = self.work;
        work.remove(&name)?;
        work.connection().execute_batch(&format!(
            "CREATE TABLE {table} AS
             SELECT p.{POSITION}, f.{FILE}, p.{HIGH}, p.{LOW} FROM ({sql}) AS r
             ASOF JOIN (
                SELECT unnest(CAST([{}] AS UBIGINT[])) AS start, unnest(CAST([{}] AS UBIGINT[])) AS {FILE}
             ) AS f ON r.{ORIGIN} >= f.start
             JOIN {} AS p ON p.{POSITION} = r.{POSITION}",
            starts.join(", "),
            places.join(", "),
            quote::name(&self.name),
        ))?;
        work.check()?;
        let sql = format!("SELECT count(*), count(DISTINCT {POSITION}) FROM {table}");
        let found: (u64, u64) = work
            .connection()
            .query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)))?;
        if found != (self.rows, self.rows) {
            return Err(EngineError::Query);
        }
        let files = files.iter().map(|(_, place)| place + 1).max();
        Ok(ByFile {
            work,
            name,
            files: files.unwrap_or_default(),
            rows: self.rows,
        })
    }
}

/// The number of each row of a table.
pub struct Numbers {
    /// Its own connection, because the rows of the table are read at the same time.
    work: Work,
    name: String,
    page: Vec<i64>,
    /// The position of the first number of the page.
    from: u64,
    new: u64,
}

impl Numbers {
    /// How many rows got a new number.
    #[must_use]
    pub const fn new_rows(&self) -> u64 {
        self.new
    }

    /// The number of the row at this position. It is fast for rows in their order.
    ///
    /// # Errors
    ///
    /// When there is no such row, the engine fails or the work was stopped.
    pub fn at(&mut self, position: u64) -> Result<i64, EngineError> {
        let place = |from: u64| usize::try_from(position.checked_sub(from)?).ok();
        if let Some(number) = place(self.from).and_then(|place| self.page.get(place)) {
            return Ok(*number);
        }
        self.work.check()?;
        self.from = position - position % NUMBERS;
        let sql = format!(
            "SELECT {NUMBER} FROM {} WHERE {POSITION} >= ? AND {POSITION} < ? ORDER BY {POSITION}",
            quote::name(&self.name)
        );
        let mut read = self.work.connection().prepare_cached(&sql)?;
        let end = self.from.saturating_add(NUMBERS);
        let numbers = read.query_map(params![self.from, end], |row| row.get(0))?;
        self.page = numbers
            .map(|number| Ok(signed(number?)))
            .collect::<Result<_, EngineError>>()?;
        let number = place(self.from).and_then(|place| self.page.get(place));
        number.copied().ok_or(EngineError::Query)
    }
}

/// The first row of the part of a lineage, among all rows of its stage.
fn start(rows: &Rows) -> String {
    let mut from = 0;
    let mut sql = format!("CASE l.{PART}");
    for (part, (_, rows)) in rows.parts.iter().enumerate() {
        sql.push_str(&format!(" WHEN {part} THEN {from}"));
        from += rows;
    }
    format!("CAST({sql} END AS UBIGINT)")
}

/// The prints of the rows of a table, with the file of each one.
pub struct ByFile<'a> {
    work: &'a Work,
    name: String,
    files: usize,
    rows: u64,
}

impl ByFile<'_> {
    /// The summary of each file of the list.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn summaries(&self) -> Result<Vec<Summary>, EngineError> {
        let half = |name: &str| format!("CAST(sum({name}) % 18446744073709551616 AS UBIGINT)");
        let sql = format!(
            "SELECT {FILE}, count(*), {}, {} FROM {} GROUP BY 1",
            half(HIGH),
            half(LOW),
            quote::name(&self.name)
        );
        self.of_files(&sql, |row| {
            Ok(Summary {
                rows: row.get(1)?,
                high: row.get(2)?,
                low: row.get(3)?,
            })
        })
    }

    /// How many rows of each file a database has already. A row that is there one time only counts one time.
    ///
    /// # Errors
    ///
    /// When the engine fails.
    pub fn there(&self, database: &Prints<'_>) -> Result<Vec<u64>, EngineError> {
        let sql = format!(
            "SELECT o.{FILE}, CAST(sum(least(o.times, t.times)) AS UBIGINT)
             FROM (SELECT {FILE}, {HIGH}, {LOW}, count(*) AS times FROM {} GROUP BY 1, 2, 3) AS o
             JOIN (SELECT {HIGH}, {LOW}, count(*) AS times FROM {} GROUP BY 1, 2) AS t USING ({HIGH}, {LOW})
             GROUP BY 1",
            quote::name(&self.name),
            quote::name(&database.name)
        );
        self.of_files(&sql, |row| row.get(1))
    }

    /// Chooses the rows of the files in `all`, and of the ones in `new` only the rows that the database does not have,
    /// or does not have as many times.
    ///
    /// # Errors
    ///
    /// When the engine fails or the work was stopped.
    pub fn choose(
        &self,
        database: &Prints<'_>,
        all: &[usize],
        new: &[usize],
    ) -> Result<Chosen, EngineError> {
        let name = format!("{}_chosen", self.name);
        let table = quote::name(&name);
        self.work.remove(&name)?;
        self.work.connection().execute_batch(&format!(
            "CREATE TABLE {table} AS
             SELECT {POSITION} FROM {own} WHERE {}
             UNION ALL
             SELECT o.{POSITION} FROM (
                SELECT {POSITION}, {HIGH}, {LOW},
                    row_number() OVER (PARTITION BY {FILE}, {HIGH}, {LOW} ORDER BY {POSITION}) AS time
                FROM {own} WHERE {}
             ) AS o LEFT JOIN (
                SELECT {HIGH}, {LOW}, count(*) AS times FROM {} GROUP BY 1, 2
             ) AS t USING ({HIGH}, {LOW}) WHERE o.time > coalesce(t.times, 0)",
            is_one_of(all),
            is_one_of(new),
            quote::name(&database.name),
            own = quote::name(&self.name),
        ))?;
        self.work.check()?;
        let mut chosen = Chosen::none(self.rows)?;
        let sql =
            format!("SELECT {POSITION} FROM {table} WHERE {POSITION} >= ? AND {POSITION} < ?");
        let mut read = self.work.connection().prepare(&sql)?;
        for from in (0..self.rows).step_by(usize::try_from(RANGE).unwrap_or(usize::MAX)) {
            let rows =
                read.query_map(params![from, from.saturating_add(RANGE)], |row| row.get(0))?;
            for row in rows {
                chosen.add(row?)?;
            }
            self.work.check()?;
        }
        self.work.remove(&name)?;
        Ok(chosen)
    }

    /// A value for each file. A file without rows has the empty one.
    fn of_files<T: Clone + Default>(
        &self,
        sql: &str,
        value: impl Fn(&duckdb::Row<'_>) -> duckdb::Result<T>,
    ) -> Result<Vec<T>, EngineError> {
        let mut read = self.work.connection().prepare(sql)?;
        let found = read.query_map([], |row| Ok((row.get::<_, u64>(0)?, value(row)?)))?;
        let mut all = vec![T::default(); self.files];
        for found in found {
            let (file, value) = found?;
            let place = usize::try_from(file).map_err(|_| EngineError::Query)?;
            *all.get_mut(place).ok_or(EngineError::Query)? = value;
        }
        self.work.check()?;
        Ok(all)
    }
}

/// The condition that a row is of one of the files.
fn is_one_of(files: &[usize]) -> String {
    if files.is_empty() {
        return "false".to_owned();
    }
    let files: Vec<String> = files.iter().map(ToString::to_string).collect();
    format!("{FILE} IN ({})", files.join(", "))
}

/// Some rows of a table, with one bit for each row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    bits: Vec<u64>,
    rows: u64,
}

impl Chosen {
    fn none(rows: u64) -> Result<Self, EngineError> {
        let words = usize::try_from(rows.div_ceil(64)).map_err(|_| EngineError::Resources)?;
        Ok(Self {
            bits: vec![0; words],
            rows: 0,
        })
    }

    fn add(&mut self, row: u64) -> Result<(), EngineError> {
        let word = usize::try_from(row / 64).ok();
        let word = word.and_then(|word| self.bits.get_mut(word));
        *word.ok_or(EngineError::Query)? |= 1 << (row % 64);
        self.rows += 1;
        Ok(())
    }

    /// True when the row at this place was chosen.
    #[must_use]
    pub fn has(&self, row: u64) -> bool {
        let word = usize::try_from(row / 64).ok();
        let word = word.and_then(|word| self.bits.get(word));
        word.is_some_and(|word| word & (1 << (row % 64)) != 0)
    }

    /// How many rows were chosen.
    #[must_use]
    pub const fn rows(&self) -> u64 {
        self.rows
    }
}

/// Removes all prints.
///
/// # Errors
///
/// When the engine fails.
pub fn remove(work: &Work) -> Result<(), EngineError> {
    let prefix = format!("{PRINTS}_");
    for table in work.tables()? {
        if table.starts_with(&prefix) {
            work.remove(&table)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Prints, Summary, Writer, ordered, remove, signed};
    use crate::EngineError;
    use crate::borders::Border;
    use crate::rows::Rows;
    use crate::work::Work;
    use crate::work::tests::Temporary;

    fn prints<'a>(work: &'a Work, name: &str, rows: &[&str]) -> Prints<'a> {
        let mut writer = Writer::new(work, name).unwrap();
        for (number, row) in (5..).zip(rows) {
            writer.add(Some(number), row.as_bytes()).unwrap();
        }
        writer.finish().unwrap()
    }

    /// The fates of the rows of a stage. Only their number matters here.
    fn stage(parts: &[u64]) -> Rows {
        Rows {
            parts: parts.iter().map(|rows| (String::new(), *rows)).collect(),
            reasons: Vec::new(),
            kept: parts.iter().sum(),
        }
    }

    /// A finished table whose rows come from these ones of the last stage.
    fn finished(work: &Work, origins: &[u64]) {
        let rows = origins.iter().enumerate();
        let rows = rows.map(|(place, origin)| format!("({place}::UBIGINT, {origin}::UBIGINT)"));
        let sql = format!(
            "CREATE OR REPLACE TABLE t_one AS SELECT * FROM (VALUES {}) AS t(position, origin)",
            rows.collect::<Vec<_>>().join(", ")
        );
        work.connection().execute_batch(&sql).unwrap();
    }

    #[test]
    fn numbers_keep_their_order() {
        let numbers = [i64::MIN, -5, 0, 7, i64::MAX];
        assert!(numbers.map(ordered).is_sorted());
        assert_eq!(numbers.map(|number| signed(ordered(number))), numbers);
        let own = Temporary::new();
        let mut empty = Writer::new(own.get(), "none").unwrap();
        empty.add(None, b"a").unwrap();
        assert_eq!(empty.finish().unwrap().highest(), Ok(None));
        assert_eq!(
            prints(own.get(), "some", &["a", "b"]).highest(),
            Ok(Some(6))
        );
    }

    #[test]
    fn an_equal_row_keeps_its_number() {
        let own = Temporary::new();
        let work = own.get();
        // They have the numbers 5 to 8.
        let there = prints(work, "there", &["a", "b", "a", "c"]);
        let rows = prints(work, "own", &["new", "a", "c", "a", "a", "other"]);
        let mut numbers = rows.numbers(&there, 20).unwrap().unwrap();
        assert_eq!(numbers.new_rows(), 3);
        let all: Vec<i64> = (0..6).map(|row| numbers.at(row).unwrap()).collect();
        assert_eq!(all, [20, 5, 8, 7, 21, 22]);
        assert_eq!(numbers.at(6), Err(EngineError::Query));
        assert_eq!(numbers.at(1), Ok(5));

        let mut twice = Writer::new(work, "twice").unwrap();
        twice.add(Some(1), b"a").unwrap();
        twice.add(Some(1), b"b").unwrap();
        let twice = twice.finish().unwrap();
        assert!(rows.numbers(&twice, 20).unwrap().is_none());
    }

    #[test]
    fn each_row_belongs_to_its_file() {
        let own = Temporary::new();
        let work = own.get();
        // The first file has the rows 0 to 2, an empty one follows, and the last rows are the first file again.
        let files = [(3, 0), (0, 1), (2, 2), (1, 0)];
        finished(work, &[0, 2, 3, 4, 5]);
        let own = prints(work, "own", &["a", "b", "a", "c", "b"]);
        let own = own
            .by_file("t_one", &[stage(&[5, 1])], &[], &files)
            .unwrap();
        let found = own.summaries().unwrap();
        assert_eq!(
            found.iter().map(|file| file.rows).collect::<Vec<_>>(),
            [3, 0, 2]
        );
        assert_eq!(found[1], Summary::default());
        // The database has "b" one time and "a" three times.
        let there = prints(work, "there", &["a", "b", "x", "a", "a"]);
        assert_eq!(own.there(&there), Ok(vec![2, 0, 1]));
        let chosen = own.choose(&there, &[2], &[0]).unwrap();
        let rows: Vec<u64> = (0..5).filter(|row| chosen.has(*row)).collect();
        assert_eq!((rows, chosen.rows()), (vec![2, 3, 4], 3));
        assert_eq!(own.choose(&there, &[], &[]).unwrap().rows(), 0);
        remove(work).unwrap();
        assert_eq!(work.tables().unwrap(), ["t_one"]);
    }

    #[test]
    fn the_order_of_the_rows_does_not_change_a_file() {
        let own = Temporary::new();
        let work = own.get();
        finished(work, &[0, 1, 2]);
        let of = |rows: &[&str]| {
            let own = prints(work, "own", rows);
            let own = own.by_file("t_one", &[stage(&[3])], &[], &[(3, 0)]);
            own.unwrap().summaries().unwrap()
        };
        assert_eq!(of(&["a", "b", "b"]), of(&["b", "a", "b"]));
        assert_ne!(of(&["a", "b", "b"]), of(&["a", "a", "b"]));
    }

    #[test]
    fn rows_that_a_step_made_belong_to_the_file_of_their_row() {
        let own = Temporary::new();
        let work = own.get();
        // The second table of files has the rows 2 and 3. Each row became two, and the last one was removed after it.
        work.connection()
            .execute_batch(
                "CREATE TABLE l_one AS SELECT * FROM (VALUES
                    (0::UINTEGER, 0::UBIGINT, 0::UBIGINT), (0, 0, 1), (0, 1, 2), (0, 1, 3),
                    (1, 0, 4), (1, 0, 5), (1, 1, 6), (1, 1, 7)
                 ) AS t(part, origin, made)",
            )
            .unwrap();
        let border = Border {
            base: String::new(),
            lineage: "l_one".to_owned(),
            made: "made",
            columns: Vec::new(),
            with_stored: false,
        };
        finished(work, &[0, 1, 2, 3, 4, 5, 6]);
        let stages = [stage(&[2, 2]), stage(&[8])];
        let files = [(1, 0), (1, 1), (2, 2)];
        let own = prints(work, "own", &["a", "b", "c", "d", "e", "f", "g"]);
        let own = own.by_file("t_one", &stages, &[&border], &files).unwrap();
        let rows: Vec<u64> = own
            .summaries()
            .unwrap()
            .iter()
            .map(|file| file.rows)
            .collect();
        assert_eq!(rows, [2, 2, 3]);
        // A number of rows that does not match is an error, and never a wrong file.
        let own = prints(work, "own", &["a"]);
        let found = own.by_file("t_one", &stages, &[&border], &files[..2]);
        assert!(matches!(found, Err(EngineError::Query)));
    }
}
