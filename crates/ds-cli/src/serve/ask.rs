//! Reads the address of a request: which thing it asks for, and with which conditions, order and page. Every name
//! must be one that the last run saved, and every value must have the form of its column.

use super::problem::Problem;
use ds_output::served::{Ask, Compare, Shown, Test, Unfit, fitted};
use ds_output::sqlite::is_text_number;

/// The rows of a page, when the request does not say it.
pub const USUAL_SIZE: u32 = 100;
/// The most rows of a page.
pub const MOST_SIZE: u32 = 1_000;
/// The most rows before a page. After that a database reads slowly, and a condition on the key is the better way.
pub const MOST_SKIP: u64 = 1_000_000;
/// The most conditions of one request.
const MOST_TESTS: usize = 20;
/// The longest conditions of one request, in bytes.
const LONGEST_QUERY: usize = 8 * 1024;

/// What a request asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// The tables.
    Tables,
    /// Rows of a table.
    Table(String),
    /// One row of a table, by the parts of its key.
    Row(String, Vec<String>),
    /// Start a run.
    NewRun,
    /// How a run goes.
    Run(u64),
    /// The description of the API.
    Describe,
}

/// The addresses, as the description of the API names them.
pub const ROUTES: [(&str, &str); 6] = [
    ("get", "/tables"),
    ("get", "/tables/{table}"),
    ("get", "/tables/{table}/{key}"),
    ("post", "/runs"),
    ("get", "/runs/{id}"),
    ("get", "/openapi.json"),
];

fn six(sign: u8) -> Option<u8> {
    match sign {
        b'0'..=b'9' => Some(sign - b'0'),
        b'a'..=b'f' => Some(sign - b'a' + 10),
        b'A'..=b'F' => Some(sign - b'A' + 10),
        _ => None,
    }
}

/// A part of an address as the person meant it. A part that is not a text has no meaning.
fn decoded(raw: &str, is_query: bool) -> Option<String> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut rest = raw.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => six(rest.next()?)? * 16 + six(rest.next()?)?,
            b'+' if is_query => b' ',
            other => other,
        });
    }
    String::from_utf8(bytes).ok()
}

/// Finds what an address asks for.
///
/// # Errors
///
/// When nothing is at the address, or the address does not take the method.
pub fn route(method: &str, path: &str) -> Result<Route, Problem> {
    let parts: Vec<&str> = path.strip_prefix('/').unwrap_or(path).split('/').collect();
    let part = |raw: &str| {
        let text = decoded(raw, false).filter(|text| !text.is_empty());
        text.ok_or(Problem::NotFound)
    };
    let (takes, route) = match parts.as_slice() {
        ["tables"] => ("GET", Route::Tables),
        ["tables", table] => ("GET", Route::Table(part(table)?)),
        ["tables", table, key] => {
            // A comma between the parts of a key is written as it is, and a comma inside a value is `%2C`.
            let key = key.split(',').map(|raw| decoded(raw, false));
            let key = key.collect::<Option<Vec<String>>>();
            (
                "GET",
                Route::Row(part(table)?, key.ok_or(Problem::NotFound)?),
            )
        }
        ["runs"] => ("POST", Route::NewRun),
        ["runs", id] => ("GET", Route::Run(id.parse().map_err(|_| Problem::NoRun)?)),
        ["openapi.json"] => ("GET", Route::Describe),
        _ => return Err(Problem::NotFound),
    };
    if method == takes {
        Ok(route)
    } else {
        Err(Problem::Method)
    }
}

/// The names and values after the question mark.
///
/// # Errors
///
/// When they are too long or are not texts.
pub fn pairs(query: Option<&str>) -> Result<Vec<(String, String)>, Problem> {
    let query = query.unwrap_or_default();
    if query.len() > LONGEST_QUERY {
        return Err(Problem::BadFilter);
    }
    let parts = query.split('&').filter(|part| !part.is_empty());
    let pairs = parts.map(|part| {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        Some((decoded(name, true)?, decoded(value, true)?))
    });
    pairs.collect::<Option<_>>().ok_or(Problem::BadFilter)
}

/// A question about a table, and the page that it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paged<'a> {
    /// The question.
    pub ask: Ask<'a>,
    /// The number of the page, from 1.
    pub page: u64,
}

fn place(table: &Shown, name: &str) -> Option<usize> {
    table.columns.iter().position(|column| column.name == name)
}

fn compare(word: &str) -> Option<Compare> {
    Some(match word {
        "eq" => Compare::Same,
        "ne" => Compare::Other,
        "gt" => Compare::Above,
        "gte" => Compare::AboveOrSame,
        "lt" => Compare::Below,
        "lte" => Compare::BelowOrSame,
        "contains" => Compare::Contains,
        _ => return None,
    })
}

/// One condition on a column. `is_file` says that the database is a file of SQLite, where long exact numbers
/// have no order.
fn test(
    table: &Shown,
    column: usize,
    word: &str,
    value: &str,
    is_file: bool,
) -> Result<Test, Problem> {
    let kept = table.columns.get(column).ok_or(Problem::NoColumn)?;
    if word == "empty" {
        let is_empty = match value {
            "true" => true,
            "false" => false,
            _ => return Err(Problem::BadValue),
        };
        return Ok(Test::Empty { column, is_empty });
    }
    let how = compare(word).ok_or(Problem::BadFilter)?;
    if is_file && how.needs_order() && is_text_number(kept) {
        return Err(Problem::NoOrder);
    }
    let value = fitted(kept.kind, how, value).map_err(|unfit| match unfit {
        Unfit::NotText => Problem::BadFilter,
        Unfit::Form | Unfit::Long => Problem::BadValue,
    })?;
    Ok(Test::Value { column, how, value })
}

fn order(table: &Shown, value: &str, is_file: bool) -> Result<Vec<(usize, bool)>, Problem> {
    let mut order = Vec::new();
    for name in value.split(',') {
        let (name, is_descending) = match name.strip_prefix('-') {
            Some(name) if place(table, name).is_some() => (name, true),
            _ => (name, false),
        };
        let column = place(table, name).ok_or(Problem::NoColumn)?;
        let has_no_order = table.columns.get(column).is_some_and(is_text_number);
        if is_file && has_no_order {
            return Err(Problem::NoOrder);
        }
        if order.iter().any(|(known, _)| *known == column) {
            return Err(Problem::BadFilter);
        }
        order.push((column, is_descending));
    }
    Ok(order)
}

/// Reads the conditions, the order and the page of a request for rows.
///
/// # Errors
///
/// When a name is not a column of the table, a value does not fit, or the page cannot be used.
pub fn paged<'a>(
    table: &'a Shown,
    query: Option<&str>,
    is_file: bool,
) -> Result<Paged<'a>, Problem> {
    let mut tests = Vec::new();
    let (mut ordered, mut page, mut size) = (None, None, None);
    for (name, value) in pairs(query)? {
        // A column with the name of a word of the API is asked with its comparison, for example `page.eq`.
        let once = |kept: &mut Option<u64>| {
            let number = value.parse::<u64>().map_err(|_| Problem::BadPage)?;
            kept.replace(number)
                .map_or(Ok(()), |_| Err(Problem::BadPage))
        };
        match name.as_str() {
            "page" => once(&mut page)?,
            "size" => once(&mut size)?,
            "order" if ordered.is_some() => return Err(Problem::BadFilter),
            "order" => ordered = Some(order(table, &value, is_file)?),
            name => {
                let (column, word) = match (place(table, name), name.rsplit_once('.')) {
                    (Some(column), _) => (column, "eq"),
                    (None, Some((name, word))) => {
                        (place(table, name).ok_or(Problem::NoColumn)?, word)
                    }
                    (None, None) => return Err(Problem::NoColumn),
                };
                tests.push(test(table, column, word, &value, is_file)?);
            }
        }
        if tests.len() > MOST_TESTS {
            return Err(Problem::BadFilter);
        }
    }
    let page = page.unwrap_or(1);
    let size = size.unwrap_or_else(|| u64::from(USUAL_SIZE));
    let most = u32::try_from(size)
        .ok()
        .filter(|size| (1..=MOST_SIZE).contains(size));
    let most = most.ok_or(Problem::BadPage)?;
    let skip = page.checked_sub(1).ok_or(Problem::BadPage)?;
    let skip = skip.checked_mul(size).filter(|skip| *skip <= MOST_SKIP);
    Ok(Paged {
        ask: Ask {
            table,
            tests,
            order: ordered.unwrap_or_default(),
            skip: skip.ok_or(Problem::TooFar)?,
            most,
        },
        page,
    })
}

/// The question for one row, from the parts of its key.
///
/// # Errors
///
/// When the table has no key, or the parts are not the ones of its key.
pub fn one<'a>(table: &'a Shown, key: &[String]) -> Result<Ask<'a>, Problem> {
    if table.key.is_empty() {
        return Err(Problem::NoKey);
    }
    if table.key.len() != key.len() {
        return Err(Problem::BadKey);
    }
    let mut tests = Vec::new();
    for (column, value) in table.key.iter().zip(key) {
        let kept = table.columns.get(*column).ok_or(Problem::BadKey)?;
        let value = fitted(kept.kind, Compare::Same, value).map_err(|_| Problem::BadKey)?;
        tests.push(Test::Value {
            column: *column,
            how: Compare::Same,
            value,
        });
    }
    Ok(Ask {
        table,
        tests,
        order: Vec::new(),
        skip: 0,
        most: 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds_output::served::ShownColumn;
    use ds_recipe::check::ColumnType;

    fn table() -> Shown {
        let column = |name: &str, kind, stored: &str| ShownColumn {
            name: name.to_owned(),
            kind,
            stored: stored.to_owned(),
        };
        Shown {
            name: "sales".to_owned(),
            columns: vec![
                column("shop", ColumnType::Text, "TEXT"),
                column("day", ColumnType::Date, "DATE"),
                column("page", ColumnType::Integer, "INTEGER"),
                column("a.b", ColumnType::Text, "TEXT"),
                column("long", ColumnType::Decimal { scale: 2 }, "TEXT"),
            ],
            key: vec![0, 1],
        }
    }

    #[test]
    fn an_address_is_one_of_the_things_of_the_api() {
        assert_eq!(route("GET", "/tables"), Ok(Route::Tables));
        assert_eq!(
            route("GET", "/tables/my%20sales"),
            Ok(Route::Table("my sales".to_owned()))
        );
        let row = Route::Row("t".to_owned(), vec!["a,b".to_owned(), "2".to_owned()]);
        assert_eq!(route("GET", "/tables/t/a%2Cb,2"), Ok(row));
        assert_eq!(route("POST", "/runs"), Ok(Route::NewRun));
        assert_eq!(route("GET", "/runs/7"), Ok(Route::Run(7)));
        assert_eq!(route("GET", "/openapi.json"), Ok(Route::Describe));
        assert_eq!(route("GET", "/runs"), Err(Problem::Method));
        assert_eq!(route("DELETE", "/tables/t"), Err(Problem::Method));
        assert_eq!(route("GET", "/runs/x"), Err(Problem::NoRun));
        for nothing in [
            "/",
            "/sql",
            "/tables/",
            "/tables/t/1/2",
            "/tables/%ff",
            "/tables/%4",
        ] {
            assert_eq!(route("GET", nothing), Err(Problem::NotFound), "{nothing}");
        }
    }

    #[test]
    fn conditions_order_and_page_are_read_from_the_address() {
        let table = table();
        let query = "shop=a+b&day.gte=2026-01-05&page.eq=3&a.b.contains=%26&shop.empty=false&order=-day,shop&page=2&size=10";
        let paged = paged(&table, Some(query), true).unwrap();
        let value = |column, how, value: &str| Test::Value {
            column,
            how,
            value: value.to_owned(),
        };
        let tests = vec![
            value(0, Compare::Same, "a b"),
            value(1, Compare::AboveOrSame, "2026-01-05"),
            value(2, Compare::Same, "3"),
            value(3, Compare::Contains, "&"),
            Test::Empty {
                column: 0,
                is_empty: false,
            },
        ];
        assert_eq!(paged.ask.tests, tests);
        assert_eq!(paged.ask.order, [(1, true), (0, false)]);
        assert_eq!((paged.page, paged.ask.skip, paged.ask.most), (2, 10, 10));
        let usual = super::paged(&table, None, true).unwrap();
        assert_eq!(
            (usual.page, usual.ask.skip, usual.ask.most),
            (1, 0, USUAL_SIZE)
        );
    }

    #[test]
    fn a_request_that_cannot_be_answered_says_why() {
        let table = table();
        let why = |query: &str| paged(&table, Some(query), true).unwrap_err();
        assert_eq!(why("other=1"), Problem::NoColumn);
        assert_eq!(why("other.gt=1"), Problem::NoColumn);
        assert_eq!(why("shop.like=1"), Problem::BadFilter);
        assert_eq!(why("day=yesterday"), Problem::BadValue);
        assert_eq!(why("day.contains=2026"), Problem::BadFilter);
        assert_eq!(why("shop.empty=maybe"), Problem::BadValue);
        assert_eq!(why("order=nothing"), Problem::NoColumn);
        assert_eq!(why("order=shop,shop"), Problem::BadFilter);
        assert_eq!(why("order=shop&order=day"), Problem::BadFilter);
        assert_eq!(why("long.gt=1"), Problem::NoOrder);
        assert_eq!(why("order=long"), Problem::NoOrder);
        assert_eq!(why("page=0"), Problem::BadPage);
        assert_eq!(why("page=x"), Problem::BadPage);
        assert_eq!(why("size=0"), Problem::BadPage);
        assert_eq!(why("size=1001"), Problem::BadPage);
        assert_eq!(why("page=10002"), Problem::TooFar);
        assert_eq!(why("page=18446744073709551615&size=1000"), Problem::TooFar);
        assert_eq!(why("shop=%ff"), Problem::BadFilter);
        assert_eq!(why(&"shop=a&".repeat(MOST_TESTS + 1)), Problem::BadFilter);
        assert_eq!(
            why(&format!("shop={}", "a".repeat(LONGEST_QUERY))),
            Problem::BadFilter
        );
        // On a server, a long exact number is a number.
        assert!(paged(&table, Some("long.gt=1&order=long"), false).is_ok());
        assert!(paged(&table, Some("long=1.5&long.ne=2"), true).is_ok());
    }

    #[test]
    fn one_row_is_asked_by_all_parts_of_its_key() {
        let table = table();
        let parts = ["a".to_owned(), "2026-01-05".to_owned()];
        let ask = one(&table, &parts).unwrap();
        assert_eq!((ask.tests.len(), ask.most), (2, 1));
        assert_eq!(one(&table, &parts[..1]).unwrap_err(), Problem::BadKey);
        let wrong = ["a".to_owned(), "soon".to_owned()];
        assert_eq!(one(&table, &wrong).unwrap_err(), Problem::BadKey);
        let mut without = table.clone();
        without.key.clear();
        assert_eq!(one(&without, &parts).unwrap_err(), Problem::NoKey);
    }
}
