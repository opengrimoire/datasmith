//! The tables of a protected copy while they are measured, and in the order in which they go out.
//!
//! A copied table keeps for each row its place in the original, the person and a secret order. These three exist only in
//! the working data: the measurement needs them, and no writer reads them.

use crate::batch::{Batch, Builder};
use crate::filter::sql_type;
use crate::pages::{POSITION, column};
use crate::rows::UNSAID;
use crate::source::define;
use crate::work::{Work, unfinished};
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;
use duckdb::Appender;
use duckdb::arrow::array::{StringBuilder, UInt64Builder};

/// The person of a row.
pub(crate) const PERSON: &str = "person";
/// The order of a row in the copy.
const TURN: &str = "turn";
/// The two halves of the person on their way in.
const HALVES: [&str; 2] = ["high", "low"];
/// The end of the name of the table where the texts arrive.
const ARRIVED: &str = "_arrived";
/// The end of the name of the table in the order of the copy.
const ORDERED: &str = "_ordered";

/// What the working data knows about a row of a copy.
#[derive(Clone, Copy, Debug)]
pub struct CopiedRow {
    /// A keyed number for the person, so that the same person has the same number in all tables.
    pub person: u128,
    /// A keyed number that decides the place of the row in the copy.
    pub order: u64,
}

/// Takes the rows of a copied table, in the order of the original.
pub struct CopyWriter<'a> {
    work: &'a Work,
    appender: Appender<'a>,
    batch: Batch,
    name: String,
    kinds: Vec<ColumnType>,
    rows: u64,
}

impl<'a> CopyWriter<'a> {
    /// Starts a table. What an earlier attempt left is removed.
    ///
    /// # Errors
    ///
    /// When the engine cannot create the table.
    pub fn new(work: &'a Work, name: &str, kinds: &[ColumnType]) -> Result<Self, EngineError> {
        remove(work, name)?;
        let arrived = unfinished(&format!("{name}{ARRIVED}"));
        let fixed = [POSITION, HALVES[0], HALVES[1], TURN];
        let numbers = fixed
            .iter()
            .map(|name| ((*name).to_owned(), Builder::Large(UInt64Builder::new())));
        let cells = (0..kinds.len()).map(|place| {
            let builder = Builder::Text(StringBuilder::new());
            (column(place), builder)
        });
        let names: Vec<String> = (0..kinds.len()).map(column).collect();
        let types = fixed.iter().map(|name| (*name, "UBIGINT"));
        let types = types.chain(names.iter().map(|name| (name.as_str(), "VARCHAR")));
        define(work, &arrived, types)?;
        Ok(Self {
            work,
            appender: work.connection().appender(&arrived)?,
            batch: Batch::new(numbers.chain(cells).collect()),
            name: name.to_owned(),
            kinds: kinds.to_vec(),
            rows: 0,
        })
    }

    /// Adds a row with exact texts, one for each column.
    ///
    /// # Errors
    ///
    /// When it has another number of cells, or the engine fails.
    pub fn add(&mut self, row: CopiedRow, cells: &[Option<String>]) -> Result<(), EngineError> {
        if cells.len() != self.kinds.len() {
            return Err(EngineError::Query);
        }
        let low = u64::try_from(row.person & u128::from(u64::MAX));
        let high = u64::try_from(row.person >> 64);
        let (Ok(high), Ok(low)) = (high, low) else {
            return Err(EngineError::Query);
        };
        let numbers = [self.rows, high, low, row.order];
        let mut bytes = 0;
        for (place, builder) in self.batch.columns.iter_mut().enumerate() {
            match builder {
                Builder::Large(builder) => {
                    builder.append_option(numbers.get(place).copied());
                }
                Builder::Text(builder) => {
                    let cell = place.checked_sub(numbers.len());
                    let cell = cell.and_then(|place| cells.get(place)?.as_deref());
                    bytes += cell.map_or(0, str::len);
                    builder.append_option(cell);
                }
                Builder::Small(_) | Builder::Truth(_) => return Err(EngineError::Query),
            }
        }
        self.batch.end_row(bytes, &mut self.appender)?;
        self.rows += 1;
        Ok(())
    }

    /// Ends the table, and gives its number of rows.
    ///
    /// # Errors
    ///
    /// When a text does not fit the type of its column, or the engine fails.
    pub fn finish(self) -> Result<u64, EngineError> {
        let Self {
            work,
            mut appender,
            mut batch,
            name,
            kinds,
            rows,
        } = self;
        batch.write(&mut appender)?;
        appender.flush()?;
        drop(appender);
        let arrived = format!("{name}{ARRIVED}");
        work.keep(&arrived, rows)?;
        let cells = kinds.iter().enumerate().map(|(place, kind)| {
            let cell = quote::name(&column(place));
            format!(", CAST({cell} AS {}) AS {cell}", sql_type(*kind))
        });
        let [high, low] = HALVES;
        let sql = format!(
            "CREATE TABLE {} AS SELECT {POSITION}, \
             (CAST({high} AS UHUGEINT) << 64) + CAST({low} AS UHUGEINT) AS {PERSON}, {TURN}{} \
             FROM {} ORDER BY {POSITION}",
            quote::name(&unfinished(&name)),
            cells.collect::<String>(),
            quote::name(&arrived)
        );
        work.connection().execute_batch(&sql)?;
        work.keep(&name, rows)?;
        work.remove(&arrived)?;
        Ok(rows)
    }
}

/// Exchanges the values of a column inside blocks of people with similar values. A value that a person has in many
/// rows goes as one to another person, so their most common value is not their own. `group` is the smallest number of
/// people in a block.
///
/// All values stay. Totals and averages only stay exact when the people of a block have the same number of rows.
/// The order inside a block comes from the secret number of the person, so the copy does not show who gave a value.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn exchange(work: &Work, name: &str, place: usize, group: u32) -> Result<(), EngineError> {
    let (table, cell) = (quote::name(name), quote::name(&column(place)));
    let sql = format!(
        "UPDATE {table} AS t SET {cell} = given.gets FROM (\
           SELECT who, was, coalesce(lead(was) OVER inside, first_value(was) OVER inside) AS gets FROM (\
             SELECT who, was, secret, least(place // {group}, greatest(units // {group}, 1) - 1) AS block FROM (\
               SELECT {PERSON} AS who, {cell} AS was, hash({PERSON}, {place}) AS secret, \
               row_number() OVER (ORDER BY {cell}, hash({PERSON}, {place}), {PERSON}) - 1 AS place, \
               count(*) OVER () AS units \
               FROM {table} WHERE {cell} IS NOT NULL GROUP BY {PERSON}, {cell})) \
           WINDOW inside AS (PARTITION BY block ORDER BY secret, who)) AS given \
         WHERE t.{PERSON} = given.who AND t.{cell} = given.was"
    );
    work.connection().execute_batch(&sql)?;
    Ok(())
}

/// Writes a copied table again in its own order, without the original place and the person, and gives the name.
/// The result can be read like a final table.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn in_order(work: &Work, name: &str, columns: usize, rows: u64) -> Result<String, EngineError> {
    let ordered = format!("{name}{ORDERED}");
    let cells = (0..columns).map(|place| format!("{}, ", quote::name(&column(place))));
    let table = quote::name(&unfinished(&ordered));
    let sql = format!(
        "DROP TABLE IF EXISTS {table}; CREATE TABLE {table} AS \
         SELECT CAST(row_number() OVER () - 1 AS UBIGINT) AS {POSITION}, * FROM \
         (SELECT {}CAST([] AS UINTEGER[]) AS {UNSAID} FROM {} ORDER BY {TURN}, {POSITION})",
        cells.collect::<String>(),
        quote::name(name)
    );
    work.connection().execute_batch(&sql)?;
    work.remove(&ordered)?;
    work.keep(&ordered, rows)?;
    Ok(ordered)
}

/// Removes a copied table with everything that was made from it.
///
/// # Errors
///
/// When the engine fails.
pub fn remove(work: &Work, name: &str) -> Result<(), EngineError> {
    for end in ["", ARRIVED, ORDERED] {
        let table = format!("{name}{end}");
        work.remove(&unfinished(&table))?;
        work.remove(&table)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::texts;
    use crate::work::tests::Temporary;

    const KINDS: [ColumnType; 3] = [
        ColumnType::Text,
        ColumnType::Decimal { scale: 2 },
        ColumnType::DateTime,
    ];

    fn write(work: &Work, orders: &[u64]) -> u64 {
        let mut writer = CopyWriter::new(work, "c_y1_t1", &KINDS).unwrap();
        for (place, order) in orders.iter().enumerate() {
            let row = CopiedRow {
                person: u128::MAX - place as u128 / 2,
                order: *order,
            };
            let cells = [
                (place != 1).then(|| format!("row {place}")),
                Some("12.50".to_owned()),
                Some("2026-01-31T10:00:00".to_owned()),
            ];
            writer.add(row, &cells).unwrap();
        }
        writer.finish().unwrap()
    }

    #[test]
    fn a_copy_goes_out_in_its_own_order_with_exact_values() {
        let data = Temporary::new();
        let work = data.get();
        assert_eq!(write(work, &[9, u64::MAX, 0]), 3);
        let ordered = in_order(work, "c_y1_t1", 3, 3).unwrap();
        let mut seen = Vec::new();
        texts::<EngineError>(work, &ordered, &KINDS, |cells| {
            seen.push(
                cells
                    .iter()
                    .map(|cell| cell.map(String::from))
                    .collect::<Vec<_>>(),
            );
            Ok(())
        })
        .unwrap();
        let first: Vec<Option<&str>> = seen.iter().map(|row| row[0].as_deref()).collect();
        assert_eq!(first, [Some("row 2"), Some("row 0"), None]);
        assert_eq!(seen[0][1].as_deref(), Some("12.50"));
        assert_eq!(seen[0][2].as_deref(), Some("2026-01-31T10:00:00"));
    }

    #[test]
    fn all_bits_of_a_person_stay() {
        let data = Temporary::new();
        let work = data.get();
        write(work, &[1, 2, 3]);
        let sql = "SELECT CAST(person AS VARCHAR) FROM c_y1_t1 ORDER BY position";
        let mut read = work.connection().prepare(sql).unwrap();
        let people = read.query_map([], |row| row.get::<_, String>(0)).unwrap();
        let people: Vec<String> = people.map(Result::unwrap).collect();
        let expected = [u128::MAX, u128::MAX, u128::MAX - 1];
        assert_eq!(people, expected.map(|person| person.to_string()));
    }

    #[test]
    fn an_exchange_keeps_the_values_and_moves_each_one_inside_its_block() {
        let data = Temporary::new();
        let work = data.get();
        let mut writer = CopyWriter::new(work, "c_y1_t1", &[ColumnType::Integer]).unwrap();
        for place in 0..17_u64 {
            let row = CopiedRow {
                person: u128::from(place) * 7,
                order: place.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            };
            let value = (place < 16).then(|| (place * 10).to_string());
            writer.add(row, &[value]).unwrap();
        }
        writer.finish().unwrap();
        exchange(work, "c_y1_t1", 0, 5).unwrap();
        let sql = "SELECT position, c0 FROM c_y1_t1 ORDER BY position";
        let mut read = work.connection().prepare(sql).unwrap();
        let rows = read
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap();
        let mut rows: Vec<(i64, Option<i64>)> = rows.map(Result::unwrap).collect();
        assert_eq!(rows.pop(), Some((16, None)));
        // The last block takes the rest: 0 to 4, 5 to 9, 10 to 15.
        let block = |place: i64| (place / 5).min(2);
        for (place, value) in &rows {
            let from = value.unwrap() / 10;
            assert_ne!(from, *place);
            assert_eq!(block(from), block(*place));
        }
        let mut values: Vec<i64> = rows.into_iter().filter_map(|(_, value)| value).collect();
        values.sort_unstable();
        assert_eq!(values, (0..16).map(|place| place * 10).collect::<Vec<_>>());
    }

    #[test]
    fn a_value_in_many_rows_of_a_person_goes_as_one_to_another_person() {
        let data = Temporary::new();
        let work = data.get();
        let mut writer = CopyWriter::new(work, "c_y1_t1", &[ColumnType::Integer]).unwrap();
        // Ten people with twelve rows each, all with the pay of the person.
        for place in 0..120_u64 {
            let person = place / 12;
            let row = CopiedRow {
                person: u128::from(person) * 7,
                order: place.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            };
            let pay = (1000 + person).to_string();
            writer.add(row, &[Some(pay)]).unwrap();
        }
        writer.finish().unwrap();
        exchange(work, "c_y1_t1", 0, 5).unwrap();
        let sql = "SELECT CAST(person / 7 AS BIGINT), min(c0), max(c0), count(*) FROM c_y1_t1 GROUP BY person";
        let mut read = work.connection().prepare(sql).unwrap();
        let people = read
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .unwrap();
        let people: Vec<(i64, i64, i64, i64)> = people.map(Result::unwrap).collect();
        assert_eq!(people.len(), 10);
        for (person, least, most, rows) in people {
            // One value in all rows, of another person of the same block of five.
            assert_eq!((least, rows), (most, 12));
            assert_ne!(least, 1000 + person);
            assert_eq!((least - 1000) / 5, person / 5);
        }
    }

    #[test]
    fn a_new_attempt_and_the_removal_leave_nothing_behind() {
        let data = Temporary::new();
        let work = data.get();
        write(work, &[1, 2, 3]);
        in_order(work, "c_y1_t1", 3, 3).unwrap();
        assert_eq!(write(work, &[1]), 1);
        remove(work, "c_y1_t1").unwrap();
        assert!(
            work.tables()
                .unwrap()
                .iter()
                .all(|name| !name.contains("c_y1"))
        );
    }

    #[test]
    fn a_text_that_does_not_fit_its_type_is_an_error() {
        let data = Temporary::new();
        let work = data.get();
        let mut writer = CopyWriter::new(work, "c_y1_t1", &[ColumnType::Date]).unwrap();
        let row = CopiedRow {
            person: 1,
            order: 1,
        };
        writer.add(row, &[Some("secret".to_owned())]).unwrap();
        let error = writer.finish().unwrap_err();
        assert!(!format!("{error:?} {error}").contains("secret"));
    }
}
