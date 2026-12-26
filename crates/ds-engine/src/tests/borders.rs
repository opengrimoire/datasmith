//! Steps that give a table other rows.

use super::{AMOUNT, Cells, DATA, HOSTILE, NAME, TABLE, Test, amounts, filter, made::fill};
use crate::EngineError;
use crate::borders::{Border, Ends, beginning, border, ends};
use crate::export::texts;
use crate::rows::{Problem, Reason, Rows, finish, rows};
use crate::table::Plan;
use ds_recipe::formula::number::Number;
use ds_recipe::ids::{ColumnId, StepId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{
    Action, Condition, Figure, Misfits, NewColumn, NoValue, Summary, TypeChoice,
};
use ds_recipe::rows::RowKind;

mod pivots;

const SALES: Cells<'static> = &[
    (DATA, false, "Ana", "1,50", Stored::Text),
    (DATA, false, "", "2", Stored::Text),
    (DATA, false, "Eva", "", Stored::Text),
    (RowKind::Total, false, "Total", "9", Stored::Number),
    (DATA, false, HOSTILE, HOSTILE, Stored::Text),
];

const COPY: ColumnId = ColumnId(30);
const LABEL: ColumnId = ColumnId(31);
const VALUE: ColumnId = ColumnId(32);

/// All stages of a table.
pub(super) struct Chain {
    pub(super) rows: Vec<Rows>,
    borders: Vec<Border>,
    /// The final table.
    pub(super) result: Vec<String>,
}

impl Test {
    /// The plan of a stage, from the table of the step before it.
    fn stage<'a>(&'a self, stage: usize, border: Option<&Border>) -> Plan<'a> {
        let known = &self.checked.stages(TABLE)[stage];
        let first = self.plan();
        let parts = match border {
            None => first.parts,
            Some(border) => vec![border.part(known.area.as_ref().unwrap())],
        };
        Plan {
            table: &known.table,
            states: &known.states,
            private: &self.private,
            parts,
            others: self.others.clone(),
        }
    }

    pub(super) fn chain(&self) -> Result<Chain, Problem> {
        let work = self.data.get();
        let stages = self.checked.stages(TABLE);
        let (mut all, mut borders) = (Vec::new(), Vec::<Border>::new());
        for (place, stage) in stages.iter().enumerate() {
            let plan = self.stage(place, borders.last());
            let rows = rows(work, &plan, stage.table.steps.len())?;
            if let Some(next) = stages.get(place + 1) {
                borders.push(border(work, &plan, &rows, &next.states.start)?);
            }
            all.push(rows);
        }
        let last = self.stage(stages.len() - 1, borders.last());
        let table = finish(work, &last, all.last().unwrap())?;
        let kinds: Vec<_> = last.states.last.iter().map(|column| column.kind).collect();
        let mut result = Vec::new();
        texts::<EngineError>(work, &table, &kinds, |row| {
            let row: Vec<&str> = row.iter().map(|text| text.unwrap_or("-")).collect();
            result.push(row.join("|"));
            Ok(())
        })?;
        Ok(Chain {
            rows: all,
            borders,
            result,
        })
    }

    fn ends(&self, chain: &Chain) -> Ends {
        let borders: Vec<&Border> = chain.borders.iter().collect();
        ends(self.data.get(), &chain.rows, &borders).unwrap()
    }

    /// The part and the row of the files for each row of a table that a step made.
    fn lineage(&self, border: &Border) -> Vec<(u32, u64)> {
        let sql = format!(
            "SELECT part, origin FROM \"{}\" ORDER BY position",
            border.lineage
        );
        let mut read = self.data.get().connection().prepare(&sql).unwrap();
        let rows = read.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        rows.unwrap().map(Result::unwrap).collect()
    }
}

fn new(id: ColumnId, name: &str) -> NewColumn {
    NewColumn {
        id,
        name: name.to_owned(),
    }
}

fn copy() -> Action {
    Action::Copy {
        column: AMOUNT,
        to: new(COPY, "again"),
    }
}

fn unpivot(columns: &[ColumnId], (label, value): (ColumnId, ColumnId), missing: NoValue) -> Action {
    Action::Unpivot {
        columns: columns.to_vec(),
        label: new(label, "month"),
        value: new(value, "sales"),
        missing,
    }
}

fn not_empty(column: ColumnId) -> Condition {
    Condition::NotEmpty { column }
}

#[test]
fn each_column_becomes_a_row_in_the_order_of_the_table() {
    let test = Test::new(
        &[SALES],
        vec![
            copy(),
            unpivot(&[AMOUNT, COPY], (LABEL, VALUE), NoValue::Keep),
        ],
        vec![],
    );
    let chain = test.chain().unwrap();
    assert_eq!(
        chain.result,
        [
            "Ana|amount|1,50",
            "Ana|again|1,50",
            "-|amount|2",
            "-|again|2",
            "Eva|amount|-",
            "Eva|again|-",
            &format!("{HOSTILE}|amount|{HOSTILE}"),
            &format!("{HOSTILE}|again|{HOSTILE}"),
        ]
    );
    assert_eq!(
        test.lineage(&chain.borders[0]),
        [0, 0, 1, 1, 2, 2, 4, 4].map(|row| (0, row))
    );
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 4,
            waiting: 0,
            removed: 1
        }
    );
}

#[test]
fn a_row_without_any_value_can_be_left_out_and_is_counted() {
    let test = Test::new(
        &[SALES],
        vec![
            copy(),
            unpivot(&[AMOUNT, COPY], (LABEL, VALUE), NoValue::LeaveOut),
        ],
        vec![],
    );
    let chain = test.chain().unwrap();
    assert_eq!(chain.result.len(), 6);
    let reason = (Reason::NoValue(StepId(301)), 1);
    assert!(chain.rows[0].reasons.contains(&reason));
    assert_eq!(chain.rows[0].kept, 3);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 3,
            waiting: 0,
            removed: 2
        }
    );
}

#[test]
fn the_first_new_rows_are_the_ones_of_the_complete_table() {
    let more: Cells<'_> = &[(DATA, false, "nobody", "5,10", Stored::Text)];
    for missing in [NoValue::Keep, NoValue::LeaveOut] {
        let actions = vec![copy(), unpivot(&[AMOUNT, COPY], (LABEL, VALUE), missing)];
        let test = Test::new(&[SALES, more], actions, vec![]);
        let chain = test.chain().unwrap();
        let columns = &test.checked.stages(TABLE)[1].states.start;
        let plan = test.stage(0, None);
        let some = |most| {
            let first = beginning(test.data.get(), &plan, &chain.rows[0], columns, most);
            test.lineage(&first.unwrap().unwrap())
        };
        let all = test.lineage(&chain.borders[0]);
        assert_eq!(some(5), all[..5]);
        assert_eq!(some(1_000), all);
    }
}

#[test]
fn several_files_and_steps_give_each_row_one_place() {
    let more: Cells<'_> = &[
        (DATA, false, "nobody", "5,10", Stored::Text),
        (DATA, true, "nobody", "6", Stored::Text),
    ];
    let test = Test::new(
        &[SALES, more],
        vec![
            amounts(Misfits::SetAside),
            copy(),
            unpivot(&[AMOUNT, COPY], (LABEL, VALUE), NoValue::Keep),
            // Only one of the two rows of each one stays.
            filter(
                true,
                Condition::OneOf {
                    column: LABEL,
                    values: ValueId(1),
                },
            ),
            Action::Unpivot {
                columns: vec![LABEL, NAME],
                label: new(ColumnId(33), "what"),
                value: new(ColumnId(34), "text"),
                missing: NoValue::Keep,
            },
            filter(true, not_empty(VALUE)),
        ],
        vec![Value::Texts(vec!["again".to_owned()])],
    );
    let chain = test.chain().unwrap();
    assert_eq!(
        chain.result,
        [
            "name|Ana|1.50",
            "month|again|1.50",
            "name|-|2.00",
            "month|again|2.00",
            "name|-|5.10",
            "month|again|5.10",
        ]
    );
    assert_eq!(
        test.lineage(&chain.borders[0]),
        [
            (0, 0),
            (0, 0),
            (0, 1),
            (0, 1),
            (0, 2),
            (0, 2),
            (1, 0),
            (1, 0)
        ]
    );
    // The number that does not fit and the hidden row wait. The total and the row without a number are removed.
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 3,
            waiting: 2,
            removed: 2
        }
    );
    let read: u64 = chain.rows[0].all();
    assert_eq!(read, 7);
}

#[test]
fn a_typed_column_keeps_its_type_and_a_text_of_a_file_can_get_one_later() {
    let test = Test::new(
        &[&[
            (DATA, false, "2", "1,50", Stored::Text),
            (DATA, false, "dos", "7,00", Stored::Text),
        ]],
        vec![
            amounts(Misfits::SetAside),
            copy(),
            unpivot(&[COPY], (LABEL, VALUE), NoValue::Keep),
            filter(
                true,
                Condition::OneOf {
                    column: AMOUNT,
                    values: ValueId(1),
                },
            ),
        ],
        vec![Value::Texts(vec!["1.5".to_owned()])],
    );
    assert_eq!(test.chain().unwrap().result, ["2|1.50|again|1.50"]);
}

/// Amounts with a decimal comma, for a column that a step made.
fn with_comma(column: ColumnId) -> Action {
    Action::SetType {
        column,
        to: TypeChoice::Decimal {
            mark: ds_recipe::reading::number::Mark::Comma,
            scale: 3,
            unit: None,
        },
        misfits: Misfits::Empty,
    }
}

/// The same characters are a stored number, a text with a mark for thousands, and an error of the program.
const STORED: Cells<'static> = &[
    (DATA, false, "Ana", "1.234", Stored::Number),
    (DATA, false, "Eva", "1.234", Stored::Text),
    (DATA, false, "Luis", "#N/A", Stored::Error),
];

#[test]
fn a_cell_keeps_how_the_file_stored_it_until_it_has_a_type() {
    let columns = unpivot(&[AMOUNT], (LABEL, VALUE), NoValue::Keep);
    let test = Test::new(&[STORED], vec![columns.clone(), with_comma(VALUE)], vec![]);
    assert_eq!(
        test.chain().unwrap().result,
        ["Ana|amount|1.234", "Eva|amount|1234.000", "Luis|amount|-"]
    );

    // An error of the program is not a text.
    let text = Action::SetType {
        column: VALUE,
        to: TypeChoice::Text {},
        misfits: Misfits::Empty,
    };
    let test = Test::new(&[STORED], vec![columns, text], vec![]);
    assert_eq!(
        test.chain().unwrap().result,
        ["Ana|amount|1.234", "Eva|amount|1.234", "Luis|amount|-"]
    );

    let last = figure(Summary::Last, Some(AMOUNT), 32);
    let steps = vec![group(&[NAME], vec![last]), with_comma(VALUE)];
    let test = Test::new(&[STORED], steps, vec![]);
    assert_eq!(
        test.chain().unwrap().result,
        ["Ana|1.234", "Eva|1234.000", "Luis|-"]
    );
}

#[test]
fn a_type_after_the_step_sets_aside_only_its_own_row() {
    let number = TypeChoice::Integer {
        mark: ds_recipe::reading::number::Mark::Point,
        unit: None,
    };
    let test = Test::new(
        &[&[
            (DATA, false, "2", "3", Stored::Text),
            (DATA, false, "dos", "4", Stored::Text),
            (DATA, false, "dos", "tres", Stored::Text),
        ]],
        vec![
            unpivot(&[NAME, AMOUNT], (LABEL, VALUE), NoValue::Keep),
            Action::SetType {
                column: VALUE,
                to: number,
                misfits: Misfits::SetAside,
            },
        ],
        vec![],
    );
    let chain = test.chain().unwrap();
    assert_eq!(chain.result, ["name|2", "amount|3", "amount|4"]);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 2,
            waiting: 1,
            removed: 0
        }
    );
}

#[test]
fn a_filled_column_goes_to_the_next_table() {
    let test = Test::new(
        &[SALES],
        vec![fill(), unpivot(&[AMOUNT], (LABEL, VALUE), NoValue::Keep)],
        vec![],
    );
    let result = test.chain().unwrap().result;
    assert_eq!(result[1], "Ana|amount|2");
}

#[test]
fn the_same_decisions_make_the_same_table() {
    let steps = || {
        vec![
            copy(),
            unpivot(&[AMOUNT, COPY], (LABEL, VALUE), NoValue::Keep),
        ]
    };
    let test = Test::new(&[SALES], steps(), vec![]);
    let one = test.chain().unwrap().borders;
    assert_eq!(test.chain().unwrap().borders, one);
}

fn figure(what: Summary, column: Option<ColumnId>, id: u32) -> Figure {
    Figure {
        what,
        column,
        to: new(ColumnId(id), &format!("figure {id}")),
    }
}

fn group(columns: &[ColumnId], figures: Vec<Figure>) -> Action {
    Action::Group {
        columns: columns.to_vec(),
        figures,
    }
}

/// All figures of a column, with ids from 40.
fn all_of(column: ColumnId) -> Vec<Figure> {
    let what = [
        Summary::Count,
        Summary::Sum,
        Summary::Average,
        Summary::Smallest,
        Summary::Largest,
        Summary::First,
        Summary::Last,
    ];
    let figures = (40..).zip(what);
    figures
        .map(|(id, what)| figure(what, Some(column), id))
        .collect()
}

#[test]
fn rows_that_say_the_same_become_one() {
    let more: Cells<'_> = &[
        (DATA, false, "nobody", "-0,01", Stored::Text),
        (DATA, true, "nobody", "6", Stored::Text),
        (DATA, false, "nobody", "", Stored::Text),
    ];
    let mut figures = vec![figure(Summary::Count, None, 39)];
    figures.extend(all_of(AMOUNT));
    let sales: Cells<'_> = &[
        (DATA, false, "Ana", "1,50", Stored::Text),
        (DATA, false, "", "2", Stored::Text),
        (DATA, false, "Eva", "", Stored::Text),
        (DATA, false, "Ana", "tres", Stored::Text),
        (RowKind::Total, false, "Total", "9", Stored::Number),
        (DATA, false, "Ana", "-4", Stored::Text),
        (DATA, false, "ana", "7", Stored::Text),
        (DATA, false, "Ana", "0,25", Stored::Text),
    ];
    // The second file has no names, so its rows are in the group without a name.
    let test = Test::new(
        &[sales, more],
        vec![amounts(Misfits::SetAside), group(&[NAME], figures)],
        vec![],
    );
    let chain = test.chain().unwrap();
    assert_eq!(
        chain.result,
        [
            "Ana|3|3|-2.25|-0.750000|-4.00|1.50|1.50|0.25",
            "-|3|2|1.99|0.995000|-0.01|2.00|2.00|-0.01",
            "Eva|1|0|-|-|-|-|-|-",
            "ana|1|1|7.00|7.000000|7.00|7.00|7.00|7.00",
        ]
    );
    let border = &chain.borders[0];
    let sql = format!(
        "SELECT made, part, origin FROM \"{}\" ORDER BY position",
        border.lineage
    );
    let mut read = test.data.get().connection().prepare(&sql).unwrap();
    let rows = read.query_map([], |row| {
        Ok((row.get::<_, u64>(0)?, row.get::<_, u32>(1)?, row.get(2)?))
    });
    let lineage: Vec<(u64, u32, u64)> = rows.unwrap().map(Result::unwrap).collect();
    let expected = [
        (0, 0, 0),
        (1, 0, 1),
        (2, 0, 2),
        (0, 0, 5),
        (3, 0, 6),
        (0, 0, 7),
        (1, 1, 0),
        (1, 1, 2),
    ];
    assert_eq!(lineage, expected);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 8,
            waiting: 2,
            removed: 1
        }
    );
    // A number has one text, so later steps can compare it.
    let sql = format!(
        "SELECT string_agg(c3, '|' ORDER BY position) || '|' || string_agg(c4, '|' ORDER BY position) FROM \"{}\"",
        border.base
    );
    let connection = test.data.get().connection();
    let texts: String = connection.query_row(&sql, [], |row| row.get(0)).unwrap();
    assert_eq!(texts, "-2.25|1.99|7|-0.75|0.995|7");
    // Only the lineage and the new rows stay in the working data.
    let made = test.data.get().tables().unwrap();
    let made = made.iter().filter(|name| name.starts_with("b_"));
    assert_eq!(made.count(), 2);
    assert_eq!(test.chain().unwrap().borders, chain.borders);
}

#[test]
fn a_group_after_other_new_rows_counts_each_row_of_the_file_one_time() {
    let test = Test::new(
        &[SALES],
        vec![
            amounts(Misfits::SetAside),
            copy(),
            unpivot(&[AMOUNT, COPY], (LABEL, VALUE), NoValue::Keep),
            group(&[LABEL], vec![figure(Summary::Sum, Some(VALUE), 40)]),
            // The key was only a name of a column, and the sum is a number like any other one.
            filter(true, not_empty(ColumnId(40))),
        ],
        vec![],
    );
    let chain = test.chain().unwrap();
    assert_eq!(chain.result, ["amount|3.50", "again|3.50"]);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 3,
            waiting: 1,
            removed: 1
        }
    );
}

#[test]
fn the_rows_of_a_removed_group_are_removed() {
    let test = Test::new(
        &[SALES],
        vec![
            amounts(Misfits::SetAside),
            group(&[NAME], vec![figure(Summary::Average, Some(AMOUNT), 40)]),
            filter(true, not_empty(ColumnId(40))),
        ],
        vec![],
    );
    let chain = test.chain().unwrap();
    assert_eq!(chain.result, ["Ana|1.500000", "-|2.000000"]);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 2,
            waiting: 1,
            removed: 2
        }
    );
}

#[test]
fn a_table_without_rows_has_no_groups() {
    let test = Test::new(
        &[&[(DATA, false, "Ana", "x", Stored::Text)]],
        vec![amounts(Misfits::SetAside), group(&[NAME], all_of(AMOUNT))],
        vec![],
    );
    assert!(test.chain().unwrap().result.is_empty());
}

#[test]
fn a_sum_that_is_too_large_is_never_a_wrong_one() {
    let largest = i64::MAX.to_string();
    let half = (i64::MAX / 2).to_string();
    let whole = Action::SetType {
        column: AMOUNT,
        to: TypeChoice::Integer {
            mark: ds_recipe::reading::number::Mark::Point,
            unit: None,
        },
        misfits: Misfits::Stop,
    };
    let sums = |numbers: [&str; 2]| {
        let cells = numbers.map(|number| (DATA, false, "Ana", number, Stored::Number));
        let figures = vec![
            figure(Summary::Sum, Some(AMOUNT), 40),
            figure(Summary::Average, Some(AMOUNT), 41),
        ];
        let test = Test::new(
            &[&cells],
            vec![whole.clone(), group(&[NAME], figures)],
            vec![],
        );
        test.chain().map(|chain| chain.result)
    };
    let good = sums([&half, &half]).unwrap();
    assert_eq!(good, [format!("Ana|{}|{half}.000000", i64::MAX - 1)]);
    assert_eq!(
        sums([&largest, "1"]).err(),
        Some(Problem::TooLarge(StepId(301)))
    );
}

/// The average is the same as the one of a formula, also at the border between two digits.
#[test]
fn an_average_is_exact() {
    let mut seed = 7_u64;
    let mut next = |most: u64| {
        // A small generator that gives the same numbers on every computer.
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % most
    };
    let cells: Vec<(String, i64)> = (0..600)
        .map(|_| {
            let number = i64::try_from(next(2_000_001)).unwrap() - 1_000_000;
            (format!("group {}", next(90)), number)
        })
        .collect();
    let text = |number: i64| {
        let sign = if number < 0 { "-" } else { "" };
        format!("{sign}{},{:02}", number.abs() / 100, number.abs() % 100)
    };
    let written: Vec<(String, String)> = cells
        .iter()
        .map(|(name, number)| (name.clone(), text(*number)))
        .collect();
    let rows: Vec<_> = written
        .iter()
        .map(|(name, number)| (DATA, false, name.as_str(), number.as_str(), Stored::Text))
        .collect();
    let test = Test::new(
        &[&rows],
        vec![
            amounts(Misfits::Stop),
            group(&[NAME], vec![figure(Summary::Average, Some(AMOUNT), 40)]),
        ],
        vec![],
    );
    let mut expected: Vec<(String, i128, i128)> = Vec::new();
    for (name, number) in &cells {
        let found = expected.iter().position(|(known, ..)| known == name);
        let place = found.unwrap_or_else(|| {
            expected.push((name.clone(), 0, 0));
            expected.len() - 1
        });
        expected[place].1 += i128::from(*number);
        expected[place].2 += 1;
    }
    let expected: Vec<String> = expected
        .into_iter()
        .map(|(name, sum, count)| {
            let average = Number::whole(sum).over(Number::whole(count * 100)).unwrap();
            format!("{name}|{}", average.text(6).unwrap())
        })
        .collect();
    assert_eq!(test.chain().unwrap().result, expected);
}

#[test]
fn a_column_that_a_file_does_not_have_gives_no_rows() {
    // The second file has no names.
    let more: Cells<'_> = &[(DATA, false, "nobody", "5,10", Stored::Text)];
    let both = unpivot(&[NAME, AMOUNT], (LABEL, VALUE), NoValue::Keep);
    let only_name = unpivot(&[NAME], (LABEL, VALUE), NoValue::Keep);
    let labels = |action: Action| {
        let test = Test::new(&[SALES, more], vec![action], vec![]);
        let chain = test.chain().unwrap();
        // Each row that stays is in the result.
        assert_eq!(test.ends(&chain).there, chain.rows[0].kept);
        let places = test.lineage(&chain.borders[0]);
        places.iter().filter(|(part, _)| *part == 1).count()
    };
    assert_eq!(labels(both), 1);
    // Without any of the columns, a row would be lost in silence.
    assert_eq!(labels(only_name), 1);
}
