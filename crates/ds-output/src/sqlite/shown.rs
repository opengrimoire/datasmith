//! Reads rows of a table for a program that asks. The connection cannot write.

use super::place::{resolve, shared};
use super::rows::{Open, add};
use super::schema::quoted;
use crate::OutputError;
use crate::served::{Answer, Ask, Cell, Compare, ShownColumn, Test};
use ds_recipe::check::ColumnType;
use sqlx::sqlite::{SqliteArguments, SqliteRow};
use sqlx::{Row, TypeInfo, ValueRef};
use std::path::Path;

/// True when the exact numbers of a column are texts in the database, because they have more digits than SQLite can
/// keep in a number. The order of these texts is not the order of the numbers.
#[must_use]
pub fn is_text_number(column: &ShownColumn) -> bool {
    matches!(column.kind, ColumnType::Decimal { .. }) && !column.stored.starts_with("DECIMAL")
}

/// The conditions of a question, with their values as arguments.
fn conditions(ask: &Ask<'_>, arguments: &mut SqliteArguments) -> Result<String, OutputError> {
    let mut parts = Vec::new();
    for test in &ask.tests {
        let (Test::Value { column, .. } | Test::Empty { column, .. }) = test;
        let column = ask.table.columns.get(*column);
        let column = column.ok_or(OutputError::Changed)?;
        let name = quoted(&column.name);
        let (how, value) = match test {
            Test::Empty { is_empty, .. } => {
                let not = if *is_empty { "" } else { " NOT" };
                parts.push(format!("{name} IS{not} NULL"));
                continue;
            }
            Test::Value { how, value, .. } => (*how, value),
        };
        if how.needs_order() && is_text_number(column) {
            return Err(OutputError::Value);
        }
        let asked = match column.kind {
            ColumnType::Integer => {
                let number: i64 = value.parse().map_err(|_| OutputError::Value)?;
                add(arguments, number)?;
                "?"
            }
            ColumnType::Boolean => {
                add(arguments, i64::from(value == "true"))?;
                "?"
            }
            ColumnType::Decimal { .. } if !is_text_number(column) => {
                add(arguments, value.clone())?;
                "CAST(? AS NUMERIC)"
            }
            _ => {
                add(arguments, value.clone())?;
                "?"
            }
        };
        parts.push(match how {
            Compare::Same => format!("{name} = {asked}"),
            // A row without a value also has another value.
            Compare::Other => format!("{name} IS NOT {asked}"),
            Compare::Above => format!("{name} > {asked}"),
            Compare::AboveOrSame => format!("{name} >= {asked}"),
            Compare::Below => format!("{name} < {asked}"),
            Compare::BelowOrSame => format!("{name} <= {asked}"),
            Compare::Contains => format!("instr({name}, {asked}) > 0"),
        });
    }
    if parts.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(" WHERE {}", parts.join(" AND ")))
}

/// The order of an answer. The key comes last, so two answers never have the rows in another order.
fn order(ask: &Ask<'_>) -> Result<String, OutputError> {
    let table = ask.table;
    let mut parts = Vec::new();
    let mut used = Vec::new();
    for (place, is_descending) in &ask.order {
        let column = table.columns.get(*place).ok_or(OutputError::Changed)?;
        if is_text_number(column) {
            return Err(OutputError::Value);
        }
        let way = if *is_descending { "DESC" } else { "ASC" };
        parts.push(format!("{} {way} NULLS LAST", quoted(&column.name)));
        used.push(*place);
    }
    let all: Vec<usize> = (0..table.columns.len()).collect();
    let rest = if table.key.is_empty() {
        &all
    } else {
        &table.key
    };
    for place in rest.iter().filter(|place| !used.contains(place)) {
        let column = table.columns.get(*place).ok_or(OutputError::Changed)?;
        parts.push(format!("{} ASC NULLS LAST", quoted(&column.name)));
    }
    Ok(parts.join(", "))
}

/// The digits of an exact number that SQLite keeps as a number.
fn exact(value: f64, scale: u8) -> String {
    format!("{value:.*}", usize::from(scale))
}

/// A value as the database keeps it, which can be another kind than the one of its column.
fn cell(row: &SqliteRow, place: usize, kind: ColumnType) -> Result<Cell, OutputError> {
    let raw = row.try_get_raw(place)?;
    if raw.is_null() {
        return Ok(Cell::Empty);
    }
    let cell = match (raw.type_info().name(), kind) {
        ("INTEGER", ColumnType::Boolean) => {
            Cell::Truth(row.try_get_unchecked::<i64, _>(place)? != 0)
        }
        // SQLite keeps a whole number of an exact column without its decimals.
        ("INTEGER", ColumnType::Decimal { scale }) if scale > 0 => {
            let whole: i64 = row.try_get_unchecked(place)?;
            Cell::Text(format!("{whole}.{:0<1$}", "", usize::from(scale)))
        }
        ("INTEGER", ColumnType::Integer) => Cell::Integer(row.try_get_unchecked(place)?),
        ("INTEGER", _) => Cell::Text(row.try_get_unchecked::<i64, _>(place)?.to_string()),
        ("REAL", ColumnType::Decimal { scale }) => {
            Cell::Text(exact(row.try_get_unchecked(place)?, scale))
        }
        ("REAL", _) => Cell::Text(row.try_get_unchecked::<f64, _>(place)?.to_string()),
        ("TEXT", _) => Cell::Text(row.try_get_unchecked(place)?),
        // A run never writes bytes, so somebody else did.
        _ => return Err(OutputError::Changed),
    };
    Ok(cell)
}

/// Answers a question about the rows of a table in a database file.
///
/// # Errors
///
/// When the database cannot be read, when it does not have the table with its columns any more, or when the question
/// needs the order of a column that has none (see [`is_text_number`]).
pub fn answer(place: &Path, ask: &Ask<'_>) -> Result<Answer, OutputError> {
    let options = shared(&resolve(place)?).read_only(true);
    let mut open = Open::new(&options)?;
    let table = quoted(&ask.table.name);
    let names: Vec<String> = ask
        .table
        .columns
        .iter()
        .map(|column| quoted(&column.name))
        .collect();
    // Both answers are from the same moment.
    open.say("BEGIN")?;
    let mut arguments = SqliteArguments::default();
    let wanted = conditions(ask, &mut arguments)?;
    let sql = format!("SELECT count(*) FROM main.{table}{wanted}");
    let [total] = open.numbers(sql, arguments)?;
    let mut arguments = SqliteArguments::default();
    let wanted = conditions(ask, &mut arguments)?;
    add(&mut arguments, i64::from(ask.most))?;
    add(
        &mut arguments,
        i64::try_from(ask.skip).map_err(|_| OutputError::Value)?,
    )?;
    let sql = format!(
        "SELECT {} FROM main.{table}{wanted} ORDER BY {} LIMIT ? OFFSET ?",
        names.join(", "),
        order(ask)?
    );
    let found = open.rows(sql, arguments)?;
    let mut rows = Vec::with_capacity(found.len());
    for row in &found {
        let kinds = ask.table.columns.iter().enumerate();
        let cells = kinds.map(|(place, column)| cell(row, place, column.kind));
        rows.push(cells.collect::<Result<Vec<_>, _>>()?);
    }
    open.say("ROLLBACK")?;
    open.close()?;
    Ok(Answer { rows, total })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::served::Shown;

    const DATABASE: &str = "CREATE TABLE \"pay ments\" (
            id INTEGER PRIMARY KEY, who TEXT, amount DECIMAL(15, 2), day DATE, paid BOOLEAN, long TEXT);
        INSERT INTO \"pay ments\" VALUES
            (1, 'ana', 10.5, '2026-01-03', 1, '12345678901234567890.10'),
            (2, 'Bo', 7, '2026-01-01', 0, '2.00'),
            (3, NULL, NULL, NULL, NULL, NULL),
            (4, 'x'' OR 1=1 --', 0.1, '2026-02-01', 1, '10.00')";

    fn column(name: &str, kind: ColumnType, stored: &str) -> ShownColumn {
        ShownColumn {
            name: name.to_owned(),
            kind,
            stored: stored.to_owned(),
        }
    }

    fn table() -> Shown {
        Shown {
            name: "pay ments".to_owned(),
            columns: vec![
                column("id", ColumnType::Integer, "INTEGER"),
                column("who", ColumnType::Text, "TEXT"),
                column("amount", ColumnType::Decimal { scale: 2 }, "DECIMAL(15, 2)"),
                column("day", ColumnType::Date, "DATE"),
                column("paid", ColumnType::Boolean, "BOOLEAN"),
                column("long", ColumnType::Decimal { scale: 2 }, "TEXT"),
            ],
            key: vec![0],
        }
    }

    fn database() -> (tempfile::TempDir, std::path::PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("out.sqlite");
        let mut open = Open::new(&shared(&place).create_if_missing(true)).unwrap();
        open.say(DATABASE).unwrap();
        open.close().unwrap();
        (folder, place)
    }

    fn ask(table: &Shown) -> Ask<'_> {
        Ask {
            table,
            tests: Vec::new(),
            order: Vec::new(),
            skip: 0,
            most: 100,
        }
    }

    fn value(column: usize, how: Compare, value: &str) -> Test {
        Test::Value {
            column,
            how,
            value: value.to_owned(),
        }
    }

    /// The numbers of the rows of an answer.
    fn ids(answer: &Answer) -> Vec<i64> {
        let ids = answer.rows.iter().map(|row| match row.first() {
            Some(Cell::Integer(id)) => *id,
            _ => 0,
        });
        ids.collect()
    }

    #[test]
    fn a_row_has_each_value_in_the_kind_of_its_column() {
        let (_folder, place) = database();
        let table = table();
        let answer = answer(&place, &ask(&table)).unwrap();
        assert_eq!(answer.total, 4);
        let text = |text: &str| Cell::Text(text.to_owned());
        assert_eq!(
            answer.rows[..3],
            [
                vec![
                    Cell::Integer(1),
                    text("ana"),
                    text("10.50"),
                    text("2026-01-03"),
                    Cell::Truth(true),
                    text("12345678901234567890.10"),
                ],
                vec![
                    Cell::Integer(2),
                    text("Bo"),
                    text("7.00"),
                    text("2026-01-01"),
                    Cell::Truth(false),
                    text("2.00"),
                ],
                vec![
                    Cell::Integer(3),
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty,
                    Cell::Empty
                ],
            ]
        );
    }

    #[test]
    fn conditions_choose_rows_by_the_kind_of_the_column() {
        let (_folder, place) = database();
        let table = table();
        let found = |tests: Vec<Test>| {
            let mut ask = ask(&table);
            ask.tests = tests;
            ids(&answer(&place, &ask).unwrap())
        };
        assert_eq!(found(vec![value(2, Compare::Above, "7.00")]), [1]);
        assert_eq!(found(vec![value(2, Compare::AboveOrSame, "7.00")]), [1, 2]);
        assert_eq!(found(vec![value(2, Compare::Same, "0.10")]), [4]);
        assert_eq!(found(vec![value(2, Compare::Other, "7.00")]), [1, 3, 4]);
        assert_eq!(found(vec![value(3, Compare::Below, "2026-01-03")]), [2]);
        assert_eq!(found(vec![value(4, Compare::Same, "true")]), [1, 4]);
        assert_eq!(found(vec![value(1, Compare::Contains, "n")]), [1]);
        assert_eq!(found(vec![value(5, Compare::Same, "2.00")]), [2]);
        let empty = Test::Empty {
            column: 1,
            is_empty: true,
        };
        assert_eq!(found(vec![empty]), [3]);
        let both = vec![
            value(4, Compare::Same, "true"),
            value(0, Compare::BelowOrSame, "1"),
        ];
        assert_eq!(found(both), [1]);
    }

    #[test]
    fn a_value_with_sql_inside_is_only_a_value() {
        let (_folder, place) = database();
        let table = table();
        let mut ask = ask(&table);
        ask.tests = vec![value(1, Compare::Same, "x' OR 1=1 --")];
        assert_eq!(ids(&answer(&place, &ask).unwrap()), [4]);
        ask.tests = vec![value(1, Compare::Same, "'; DROP TABLE \"pay ments\"; --")];
        assert_eq!(answer(&place, &ask).unwrap().total, 0);
        ask.tests = Vec::new();
        assert_eq!(answer(&place, &ask).unwrap().total, 4);
    }

    #[test]
    fn the_order_and_the_pages_are_the_same_each_time() {
        let (_folder, place) = database();
        let table = table();
        let mut ask = ask(&table);
        ask.order = vec![(3, true)];
        // A row without a value is the last one in both directions.
        assert_eq!(ids(&answer(&place, &ask).unwrap()), [4, 1, 2, 3]);
        ask.order = vec![(3, false)];
        assert_eq!(ids(&answer(&place, &ask).unwrap()), [2, 1, 4, 3]);
        ask.order = vec![(4, true)];
        ask.most = 2;
        ask.skip = 1;
        let page = answer(&place, &ask).unwrap();
        assert_eq!((ids(&page), page.total), (vec![4, 2], 4));
    }

    #[test]
    fn a_long_exact_number_has_no_order() {
        let (_folder, place) = database();
        let table = table();
        let mut ask = ask(&table);
        ask.tests = vec![value(5, Compare::Above, "2.00")];
        assert_eq!(answer(&place, &ask).unwrap_err(), OutputError::Value);
        ask.tests = Vec::new();
        ask.order = vec![(5, false)];
        assert_eq!(answer(&place, &ask).unwrap_err(), OutputError::Value);
    }

    #[test]
    fn the_reader_cannot_write_and_does_not_make_a_database() {
        let (folder, place) = database();
        let options = shared(&place).read_only(true);
        let mut open = Open::new(&options).unwrap();
        assert!(open.say("DELETE FROM \"pay ments\"").is_err());
        open.close().unwrap();
        let table = table();
        let missing = folder.path().join("other.sqlite");
        assert!(answer(&missing, &ask(&table)).is_err());
        assert!(!missing.exists());
    }
}
