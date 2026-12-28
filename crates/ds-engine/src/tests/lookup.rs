//! Columns that come from the row of another table.

use super::*;
use crate::filter::sql_type;
use crate::lookup::alone;
use crate::pages::column;
use crate::preview::cell;
use ds_recipe::about::About;
use ds_recipe::cells::holds;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::recipe::{Clean, Existing, Match, NewColumn, Taken};

pub(super) const OTHER: TableId = TableId(2);
/// The first column of the other table, and the first one that comes from there.
pub(super) const THERE: u32 = 600;
const HERE: u32 = 40;
/// The first step that the tests give. The one before it gives the amount its type.
pub(super) const LOOKUP: StepId = StepId(301);

pub(super) fn text() -> TypeChoice {
    TypeChoice::Text {}
}

pub(super) fn integer() -> TypeChoice {
    TypeChoice::Integer {
        mark: Mark::Comma,
        unit: None,
    }
}

fn decimal(scale: u8) -> TypeChoice {
    TypeChoice::Decimal {
        mark: Mark::Comma,
        scale,
        unit: None,
    }
}

/// Finds the partner with pairs of an own column and a place there, and brings the columns of some places.
fn lookup(pairs: &[(ColumnId, u32)], take: &[(u32, u32)]) -> Action {
    Action::Lookup {
        table: OTHER,
        pairs: pairs
            .iter()
            .map(|(own, other)| Match {
                own: *own,
                other: ColumnId(THERE + other),
            })
            .collect(),
        take: take
            .iter()
            .map(|(from, to)| Taken {
                from: ColumnId(THERE + from),
                to: NewColumn {
                    id: ColumnId(HERE + to),
                    name: format!("taken {to}"),
                },
            })
            .collect(),
    }
}

/// A test with one more table that is finished. The amount has two decimals before the given steps.
pub(super) fn with_other(
    files: &[Cells<'_>],
    kinds: &[TypeChoice],
    there: &[&[Option<&str>]],
    steps: Vec<Action>,
) -> Test {
    let mut test = Test::new(files, vec![amounts(Misfits::Empty)], Vec::new());
    let places = || (0..).zip(kinds);
    test.recipe.sources.push(Source {
        id: SourceId(90),
        name: "Other".to_owned(),
        format: FileFormat::Book {},
        folder: false,
        areas: vec![Area {
            id: AreaId(190),
            sheet: None,
            header_rows: 1,
            columns: places()
                .map(|(place, _)| AreaColumn::new(ColumnId(650 + place), format!("h{place}")))
                .collect(),
            rows: test.recipe.sources[0].areas[0].rows,
            file: None,
            open: Vec::new(),
            ignored: Vec::new(),
            positions: Vec::new(),
        }],
    });
    test.recipe.tables.push(Table {
        id: OTHER,
        name: "Other".to_owned(),
        input: Input::Areas {
            areas: vec![AreaId(190)],
            columns: places()
                .map(|(place, _)| InputColumn {
                    id: ColumnId(THERE + place),
                    name: format!("c{place}"),
                    from: vec![ColumnId(650 + place)],
                })
                .collect(),
        },
        steps: places()
            .map(|(place, to)| Step {
                id: StepId(700 + place),
                off: false,
                open: false,
                action: Action::SetType {
                    column: ColumnId(THERE + place),
                    to: to.clone(),
                    misfits: Misfits::SetAside,
                },
            })
            .collect(),
        key: None,
        required: Vec::new(),
        notes: Vec::new(),
        refused: Vec::new(),
        existing: Existing::default(),
        about: About::default(),
    });
    let steps = (LOOKUP.0..).zip(steps).map(|(id, action)| Step {
        id: StepId(id),
        off: false,
        open: false,
        action,
    });
    test.recipe.tables[0].steps.extend(steps);
    test.checked = check(&test.recipe).unwrap();
    assert!(test.checked.broken.is_empty(), "{:?}", test.checked.broken);

    let columns = test.checked.tables[&OTHER].last.clone();
    let kinds: Vec<String> = columns.iter().map(|known| sql_type(known.kind)).collect();
    let fields = (0..)
        .zip(&kinds)
        .map(|(place, kind)| format!(", {} {kind}", column(place)));
    let connection = test.data.get().connection();
    let fields: String = fields.collect();
    connection
        .execute_batch(&format!("CREATE TABLE t_other (position UBIGINT{fields})"))
        .unwrap();
    for (position, row) in there.iter().enumerate() {
        let marks: String = kinds
            .iter()
            .map(|kind| format!(", CAST(? AS {kind})"))
            .collect();
        connection
            .execute(
                &format!("INSERT INTO t_other SELECT {position}{marks}"),
                duckdb::params_from_iter(row.iter()),
            )
            .unwrap();
    }
    test.others.insert(
        OTHER,
        Finished {
            table: "t_other".to_owned(),
            columns,
        },
    );
    test
}

const ORDERS: Cells<'static> = &[
    (DATA, false, "Lima", "1", Stored::Text),
    (DATA, false, "Cusco", "2,5", Stored::Text),
    (DATA, false, "", "3", Stored::Text),
    (DATA, false, "lima", "4", Stored::Text),
    (DATA, false, HOSTILE, "doce", Stored::Text),
    (DATA, true, "Lima", "6", Stored::Text),
    (DATA, false, "Lima", "7", Stored::Text),
];

pub(super) const CITIES: &[&[Option<&str>]] = &[
    &[Some("Cusco"), Some("400")],
    &[None, Some("1")],
    &[Some("Lima"), Some("9000")],
    &[None, Some("2")],
    &[Some(HOSTILE), None],
];

pub(super) fn cities() -> Action {
    lookup(&[(NAME, 0)], &[(1, 0)])
}

#[test]
fn a_row_gets_the_values_of_the_row_with_the_same_text() {
    let test = with_other(&[ORDERS], &[text(), integer()], CITIES, vec![cities()]);
    let hostile = format!("{HOSTILE}|-|-");
    let expected = [
        "Lima|9000|1.00",
        "Cusco|400|2.50",
        "-|-|3.00",
        "lima|-|4.00",
        &hostile,
        "Lima|9000|7.00",
    ];
    assert_eq!(test.result(), expected);
}

#[test]
fn rows_without_a_value_and_without_a_partner_are_counted_apart_and_can_be_opened() {
    let test = with_other(&[ORDERS], &[text(), integer()], CITIES, vec![cities()]);
    let (plan, rows) = (test.plan(), test.rows());
    let found = alone(test.data.get(), &plan, &rows, LOOKUP).unwrap();
    // The hostile name has a partner, and only its number is missing there.
    assert_eq!((found.without_value, found.without_partner), (1, 1));
    let page = page(test.data.get(), &plan, &found.order, 2, 0..10, &[NAME]).unwrap();
    let names: Vec<_> = page
        .iter()
        .map(|row| row.cells[0].text.as_deref())
        .collect();
    assert_eq!(names, [None, Some("lima")]);
}

#[test]
fn rows_that_a_step_before_took_do_not_count_as_alone() {
    let keep = filter(false, Condition::Empty { column: NAME });
    let steps = vec![keep, cities()];
    let test = with_other(&[ORDERS], &[text(), integer()], CITIES, steps);
    let found = alone(test.data.get(), &test.plan(), &test.rows(), StepId(302)).unwrap();
    assert_eq!((found.without_value, found.without_partner), (0, 1));
}

#[test]
fn a_repeated_key_in_the_other_table_is_never_chosen() {
    let mut there = CITIES.to_vec();
    there.push(&[Some("Lima"), Some("9000")]);
    let test = with_other(&[ORDERS], &[text(), integer()], &there, vec![cities()]);
    let is_refused = |problem: &Problem| matches!(problem, Problem::NotUnique(LOOKUP, 2));
    assert!(test.try_rows().is_err_and(|problem| is_refused(&problem)));
    // The rows before the step can still be read, and its new cells wait.
    let (work, plan) = (test.data.get(), test.plan());
    let before = rows(work, &plan, 1).unwrap();
    let order = order(work, &plan, &before, 1).unwrap();
    let shown = page(work, &plan, &order, 1, 0..10, &[NAME]).unwrap();
    assert_eq!(shown.len(), 6);
    let shown = page(work, &plan, &order, 2, 0..10, &[ColumnId(HERE)]).unwrap();
    assert!(shown.iter().all(|row| row.cells[0].state.is_none()));
    let alone = alone(work, &plan, &before, LOOKUP);
    assert!(alone.is_err_and(|problem| is_refused(&problem)));
}

#[test]
fn two_pairs_must_both_say_the_same() {
    let there: &[&[Option<&str>]] = &[
        &[Some("Lima"), Some("1"), Some("a")],
        &[Some("Lima"), Some("7"), Some("b")],
        &[Some("Cusco"), Some("1"), Some("c")],
        &[Some("Lima"), None, Some("d")],
        &[Some("Lima"), None, Some("e")],
    ];
    // The amount is a decimal and the number there is an integer.
    let step = lookup(&[(NAME, 0), (AMOUNT, 1)], &[(2, 0), (1, 1)]);
    let test = with_other(&[ORDERS], &[text(), integer(), text()], there, vec![step]);
    let expected = ["a|1", "-|-", "-|-", "-|-", "-|-", "b|7"];
    let found = test.result();
    let ends: Vec<_> = found
        .iter()
        .map(|row| row.splitn(3, '|').last().unwrap())
        .collect();
    assert_eq!(ends, expected);
    let alone = alone(test.data.get(), &test.plan(), &test.rows(), LOOKUP).unwrap();
    // The row with "doce" has no amount, so it has no complete key.
    assert_eq!((alone.without_value, alone.without_partner), (2, 2));
}

#[test]
fn a_value_of_each_type_comes_as_the_text_that_a_recipe_uses() {
    let formats = || vec![DateFormat::YearFirst];
    let kinds = [
        text(),
        integer(),
        decimal(3),
        decimal(1),
        TypeChoice::Date {
            formats: formats(),
            short_years: None,
        },
        TypeChoice::DateTime {
            formats: formats(),
            short_years: None,
        },
        TypeChoice::Time {},
        TypeChoice::Boolean { words: None },
    ];
    let cases: &[[&str; 8]] = &[
        [
            " ñ|\"; ",
            "-9223372036854775808",
            "-0.500",
            "100.5",
            "1999-12-31",
            "2024-02-29 23:59:59",
            "00:00:00",
            "true",
        ],
        [
            "2",
            "0",
            "12345678901234567890123456789012345.120",
            "0",
            "0001-01-01",
            "2024-01-01 00:00:00.5",
            "23:59:59.25",
            "false",
        ],
        [
            "3",
            "10",
            "10.000",
            "-7",
            "2026-12-25",
            "1970-01-01 10:00:00",
            "10:05:00",
            "true",
        ],
    ];
    let names: Vec<_> = cases.iter().map(|case| case[0]).collect();
    let files: Vec<_> = names
        .iter()
        .map(|name| (DATA, false, *name, "1", Stored::Text))
        .collect();
    let there: Vec<Vec<_>> = cases
        .iter()
        .map(|case| case.iter().map(|text| Some(*text)).collect())
        .collect();
    let there: Vec<&[_]> = there.iter().map(Vec::as_slice).collect();
    let take: Vec<_> = (1..8).map(|place| (place, place)).collect();
    let test = with_other(&[&files], &kinds, &there, vec![lookup(&[(NAME, 0)], &take)]);
    let (plan, rows) = (test.plan(), test.rows());
    let order = order(test.data.get(), &plan, &rows, 2).unwrap();
    for (row, case) in (0..).zip(cases) {
        for (place, there) in (1..).zip(&case[1..]) {
            let id = ColumnId(HERE + place);
            let (found, _) = cell(test.data.get(), &plan, &order, 2, row, id).unwrap();
            let found = found.unwrap();
            let known = plan.states.last.iter().find(|known| known.id == id);
            let kind = known.unwrap().kind;
            assert!(holds(kind, &found), "{kind:?} {found}");
            let plain = match kind {
                ColumnType::Decimal { scale: 3 } => {
                    there.trim_end_matches('0').trim_end_matches('.').to_owned()
                }
                _ => there.replace(' ', "T"),
            };
            assert_eq!(found, plain, "{kind:?}");
        }
    }
    // And the final table has the same values with their types again.
    let table = finish(test.data.get(), &plan, &rows).unwrap();
    let mut differences = String::new();
    for place in 1..8 {
        let name = column(place);
        differences.push_str(&format!(" OR f.{name} IS DISTINCT FROM t.{name}"));
    }
    let sql = format!(
        "SELECT count(*) FROM {table} AS f JOIN t_other AS t USING (position) WHERE false{differences}"
    );
    let count = |sql: &str| -> u64 {
        let connection = test.data.get().connection();
        connection.query_row(sql, [], |row| row.get(0)).unwrap()
    };
    assert_eq!(count(&sql), 0);
    assert_eq!(count(&format!("SELECT count(*) FROM {table}")), 3);
}

#[test]
fn a_file_without_the_column_of_the_key_gets_nothing() {
    let second: Cells<'_> = &[(DATA, false, "", "8", Stored::Text)];
    let kinds = [text(), integer()];
    let test = with_other(&[ORDERS, second], &kinds, CITIES, vec![cities()]);
    assert_eq!(test.result().last().unwrap(), "-|-|8.00");
    let found = alone(test.data.get(), &test.plan(), &test.rows(), LOOKUP).unwrap();
    assert_eq!((found.without_value, found.without_partner), (2, 1));
}

#[test]
fn later_steps_work_with_the_columns_that_came() {
    let there: &[&[Option<&str>]] = &[
        &[Some("Lima"), Some(" sur  1 "), Some("Cusco")],
        &[Some("Cusco"), Some("norte"), Some("lima")],
    ];
    let steps = vec![
        lookup(&[(NAME, 0)], &[(1, 0), (2, 1)]),
        Action::Clean {
            columns: vec![ColumnId(HERE)],
            how: Clean {
                spaces: true,
                ..Clean::default()
            },
        },
        // The key of the second search came from the first one.
        lookup(&[(ColumnId(HERE + 1), 0)], &[(1, 2)]),
        filter(
            false,
            Condition::Empty {
                column: ColumnId(HERE),
            },
        ),
    ];
    let test = with_other(&[ORDERS], &[text(), text(), text()], there, steps);
    let expected = [
        "Lima|sur 1|Cusco|norte|1.00",
        "Cusco|norte|lima|-|2.50",
        "Lima|sur 1|Cusco|norte|7.00",
    ];
    assert_eq!(test.result(), expected);
}

#[test]
fn a_table_that_is_not_finished_makes_only_its_cells_wait() {
    let mut test = with_other(&[ORDERS], &[text(), integer()], CITIES, vec![cities()]);
    test.others.clear();
    assert!(matches!(test.try_rows(), Err(Problem::Waits)));
    let plan = test.plan();
    let read = rows(test.data.get(), &plan, 0).unwrap();
    let order = order(test.data.get(), &plan, &read, 0).unwrap();
    let columns = [NAME, ColumnId(HERE)];
    let page = page(test.data.get(), &plan, &order, 2, 0..1, &columns).unwrap();
    assert_eq!(page[0].cells[0].text.as_deref(), Some("Lima"));
    assert_eq!(page[0].cells[1].state, None);
}
