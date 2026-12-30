//! Reads rows of a table for a program that asks. The transaction cannot write.

use crate::PostgresError;
use crate::schema::{at, quoted, text};
use crate::session::{Access, Session};
use ds_output::served::{Answer, Ask, Cell, Compare, Test};
use ds_recipe::check::ColumnType;
use sqlx::Row;

/// How long the server can work for one answer.
const PATIENCE: &str = "SET LOCAL statement_timeout = '30s'; SET LOCAL lock_timeout = '10s'";

/// The type that a value of a question gets. It arrives as a text.
const fn cast(kind: ColumnType) -> &'static str {
    match kind {
        ColumnType::Raw | ColumnType::Text => "text",
        ColumnType::Integer => "bigint",
        ColumnType::Decimal { .. } => "numeric",
        ColumnType::Date => "date",
        ColumnType::DateTime => "timestamp without time zone",
        ColumnType::Time => "time without time zone",
        ColumnType::Boolean => "boolean",
    }
}

/// A column in a comparison. Texts have the order of their bytes, which is the same on every server.
fn compared(name: &str, kind: ColumnType) -> String {
    if kind.is_text() {
        format!("{} COLLATE \"C\"", quoted(name))
    } else {
        quoted(name)
    }
}

/// The conditions of a question. Their values go into `values`, and the statement only has their numbers.
fn conditions<'a>(ask: &'a Ask<'_>, values: &mut Vec<&'a str>) -> Result<String, PostgresError> {
    let mut parts = Vec::new();
    for test in &ask.tests {
        let (Test::Value { column, .. } | Test::Empty { column, .. }) = test;
        let column = ask.table.columns.get(*column);
        let column = column.ok_or(PostgresError::Changed)?;
        let (how, value) = match test {
            Test::Empty { is_empty, .. } => {
                let not = if *is_empty { "" } else { " NOT" };
                parts.push(format!("{} IS{not} NULL", quoted(&column.name)));
                continue;
            }
            Test::Value { how, value, .. } => (*how, value),
        };
        values.push(value);
        let name = compared(&column.name, column.kind);
        let asked = format!("${}::{}", values.len(), cast(column.kind));
        parts.push(match how {
            Compare::Same => format!("{name} = {asked}"),
            // A row without a value also has another value.
            Compare::Other => format!("{name} IS DISTINCT FROM {asked}"),
            Compare::Above => format!("{name} > {asked}"),
            Compare::AboveOrSame => format!("{name} >= {asked}"),
            Compare::Below => format!("{name} < {asked}"),
            Compare::BelowOrSame => format!("{name} <= {asked}"),
            Compare::Contains => format!("strpos({}, {asked}) > 0", quoted(&column.name)),
        });
    }
    if parts.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(" WHERE {}", parts.join(" AND ")))
}

/// The order of an answer. The key comes last, so two answers never have the rows in another order.
fn order(ask: &Ask<'_>) -> Result<String, PostgresError> {
    let table = ask.table;
    let mut parts = Vec::new();
    let mut used = Vec::new();
    for (place, is_descending) in &ask.order {
        let column = table.columns.get(*place).ok_or(PostgresError::Changed)?;
        let way = if *is_descending { "DESC" } else { "ASC" };
        parts.push(format!(
            "{} {way} NULLS LAST",
            compared(&column.name, column.kind)
        ));
        used.push(*place);
    }
    let all: Vec<usize> = (0..table.columns.len()).collect();
    let rest = if table.key.is_empty() {
        &all
    } else {
        &table.key
    };
    for place in rest.iter().filter(|place| !used.contains(place)) {
        let column = table.columns.get(*place).ok_or(PostgresError::Changed)?;
        parts.push(format!(
            "{} ASC NULLS LAST",
            compared(&column.name, column.kind)
        ));
    }
    Ok(parts.join(", "))
}

/// A value, from the text that the server gives for it.
fn cell(value: Option<String>, kind: ColumnType) -> Result<Cell, PostgresError> {
    let Some(value) = value else {
        return Ok(Cell::Empty);
    };
    Ok(match kind {
        ColumnType::Integer => Cell::Integer(value.parse().map_err(|_| PostgresError::Changed)?),
        ColumnType::Boolean => Cell::Truth(value == "true"),
        _ => Cell::Text(value),
    })
}

fn inside(session: &mut Session, schema: &str, ask: &Ask<'_>) -> Result<Answer, PostgresError> {
    session.run(PATIENCE)?;
    let table = at(schema, &ask.table.name);
    let mut values = Vec::new();
    let wanted = conditions(ask, &mut values)?;
    let sql = format!("SELECT count(*)::int8 FROM {table}{wanted}");
    let counted = session.rows(&sql, &values)?;
    let total: i64 = counted.first().ok_or(PostgresError::Changed)?.try_get(0)?;
    let cells = ask.table.columns.iter();
    let cells: Vec<String> = cells
        .map(|column| text(&quoted(&column.name), column.kind))
        .collect();
    let (most, skip) = (ask.most.to_string(), ask.skip.to_string());
    let sql = format!(
        "SELECT {} FROM {table}{wanted} ORDER BY {} LIMIT ${}::int8 OFFSET ${}::int8",
        cells.join(", "),
        order(ask)?,
        values.len() + 1,
        values.len() + 2
    );
    values.extend([most.as_str(), skip.as_str()]);
    let found = session.rows(&sql, &values)?;
    let mut rows = Vec::with_capacity(found.len());
    for row in &found {
        let kinds = ask.table.columns.iter().enumerate();
        let cells = kinds.map(|(place, column)| cell(row.try_get(place)?, column.kind));
        rows.push(cells.collect::<Result<Vec<_>, _>>()?);
    }
    Ok(Answer {
        rows,
        total: u64::try_from(total).map_err(|_| PostgresError::Changed)?,
    })
}

/// Answers a question about the rows of a table in a schema. The count and the rows are from the same moment.
///
/// # Errors
///
/// When the server refuses it, the connection ended, or the table does not have its columns any more. After an
/// error, the session is not good for another question.
pub fn answer(session: &mut Session, schema: &str, ask: &Ask<'_>) -> Result<Answer, PostgresError> {
    session.begin(Access::Read)?;
    let answer = inside(session, schema, ask)?;
    session.roll_back()?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Database;
    use crate::{Purpose, connect, never};
    use ds_output::served::{Shown, ShownColumn};

    const TABLES: &str = "CREATE TABLE public.\"pay ments\" (
            id bigint PRIMARY KEY, who text, amount numeric(20, 2), day date, seen timestamp, paid boolean);
        INSERT INTO public.\"pay ments\" VALUES
            (1, 'ana', 10.5, '2026-01-03', '2026-01-03 10:00:00', true),
            (2, 'Bo', 7, '2026-01-01', '2026-01-01 09:30:00', false),
            (3, NULL, NULL, NULL, NULL, NULL),
            (4, 'x'' OR 1=1 --', 12345678901234567.1, '2026-02-01', '2026-02-01 00:00:00', true)";

    fn table() -> Shown {
        let column = |name: &str, kind, stored: &str| ShownColumn {
            name: name.to_owned(),
            kind,
            stored: stored.to_owned(),
        };
        Shown {
            name: "pay ments".to_owned(),
            columns: vec![
                column("id", ColumnType::Integer, "bigint"),
                column("who", ColumnType::Text, "text"),
                column("amount", ColumnType::Decimal { scale: 2 }, "numeric(20,2)"),
                column("day", ColumnType::Date, "date"),
                column("seen", ColumnType::DateTime, "timestamp without time zone"),
                column("paid", ColumnType::Boolean, "boolean"),
            ],
            key: vec![0],
        }
    }

    fn value(column: usize, how: Compare, value: &str) -> Test {
        Test::Value {
            column,
            how,
            value: value.to_owned(),
        }
    }

    fn ids(answer: &Answer) -> Vec<i64> {
        let ids = answer.rows.iter().map(|row| match row.first() {
            Some(Cell::Integer(id)) => *id,
            _ => 0,
        });
        ids.collect()
    }

    #[test]
    fn a_server_answers_with_rows_in_the_kind_of_their_columns() {
        let Some(database) = Database::new() else {
            return;
        };
        database.run(TABLES);
        let server = &database.server;
        let mut session = connect(server, &database.password, Purpose::Source, never()).unwrap();
        let table = table();
        let mut ask = Ask {
            table: &table,
            tests: Vec::new(),
            order: Vec::new(),
            skip: 0,
            most: 100,
        };
        let all = answer(&mut session, "public", &ask).unwrap();
        let text = |text: &str| Cell::Text(text.to_owned());
        assert_eq!(all.total, 4);
        assert_eq!(
            all.rows[0],
            [
                Cell::Integer(1),
                text("ana"),
                text("10.50"),
                text("2026-01-03"),
                text("2026-01-03T10:00:00"),
                Cell::Truth(true),
            ]
        );
        assert_eq!(all.rows[2][1..], [const { Cell::Empty }; 5]);
        assert_eq!(all.rows[3][2], text("12345678901234567.10"));

        let mut found = |tests: Vec<Test>, order: Vec<(usize, bool)>| {
            ask.tests = tests;
            ask.order = order;
            ids(&answer(&mut session, "public", &ask).unwrap())
        };
        assert_eq!(
            found(vec![value(2, Compare::Above, "7.00")], vec![]),
            [1, 4]
        );
        assert_eq!(
            found(vec![value(2, Compare::Other, "7.00")], vec![]),
            [1, 3, 4]
        );
        assert_eq!(
            found(vec![value(3, Compare::Below, "2026-01-03")], vec![]),
            [2]
        );
        let moment = value(4, Compare::AboveOrSame, "2026-01-03T10:00:00");
        assert_eq!(found(vec![moment], vec![]), [1, 4]);
        assert_eq!(found(vec![value(5, Compare::Same, "false")], vec![]), [2]);
        assert_eq!(found(vec![value(1, Compare::Contains, "n")], vec![]), [1]);
        // The value is only a value.
        assert_eq!(
            found(vec![value(1, Compare::Same, "x' OR 1=1 --")], vec![]),
            [4]
        );
        let drop = value(1, Compare::Same, "'; DROP TABLE \"pay ments\"; --");
        assert_eq!(found(vec![drop], vec![]), [0i64; 0]);
        // A row without a value is the last one in both directions, and texts have the order of their bytes.
        assert_eq!(found(vec![], vec![(3, true)]), [4, 1, 2, 3]);
        assert_eq!(found(vec![], vec![(1, false)]), [2, 1, 4, 3]);
        let empty = Test::Empty {
            column: 1,
            is_empty: true,
        };
        assert_eq!(found(vec![empty], vec![]), [3]);

        ask.tests = Vec::new();
        ask.order = vec![(5, true)];
        ask.most = 2;
        ask.skip = 1;
        let page = answer(&mut session, "public", &ask).unwrap();
        assert_eq!((ids(&page), page.total), (vec![4, 2], 4));
        session.close();
        assert_eq!(
            database.texts("SELECT count(*)::text FROM public.\"pay ments\""),
            ["4"]
        );
    }
}
