//! Rows that become columns.

use super::{Test, amounts, figure, filter, group, new, not_empty};
use crate::borders::Ends;
use crate::rows::{Problem, Reason, rows};
use crate::tests::{AMOUNT, Cells, DATA, NAME, TABLE};
use crate::values::{Common, Values, common, values};
use ds_recipe::ids::{ColumnId, StepId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::reading::Stored;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::recipe::{Action, Misfits, Separator, Side, Summary, TypeChoice};
use ds_recipe::rows::RowKind;

/// The person and the month of a name such as `Ana/Jan`.
const PERSON: ColumnId = ColumnId(35);
const MONTH: ColumnId = ColumnId(36);

const SALES: Cells<'static> = &[
    (DATA, false, "Ana/Jan", "1,50", Stored::Text),
    (DATA, false, "Eva/Feb", "2", Stored::Text),
    (DATA, false, "Ana/Feb", "-4", Stored::Text),
    (RowKind::Total, false, "Total", "9", Stored::Number),
    (DATA, false, "Ana/Mar", "8", Stored::Text),
    (DATA, false, "Luis/Jan", "", Stored::Text),
    (DATA, false, "Olga", "3", Stored::Text),
];

fn cut() -> Action {
    Action::Cut {
        column: NAME,
        at: Separator::Slash,
        from: Side::Start,
        to: vec![new(PERSON, "person"), new(MONTH, "month")],
    }
}

/// One column for each label, with ids from 60.
fn pivot(labels: usize, several: Option<Summary>) -> Action {
    let ids = (60..).take(labels);
    Action::Pivot {
        columns: vec![PERSON],
        label: MONTH,
        value: AMOUNT,
        to: ids
            .map(|id| new(ColumnId(id), &format!("new {id}")))
            .collect(),
        labels: ValueId(1),
        several,
    }
}

fn labels(texts: &[&str]) -> Vec<Value> {
    vec![Value::Texts(
        texts.iter().map(|&text| text.into()).collect(),
    )]
}

#[test]
fn each_value_becomes_a_column() {
    let test = Test::new(
        &[SALES],
        vec![amounts(Misfits::SetAside), cut(), pivot(2, None)],
        labels(&["Feb", "Jan"]),
    );
    let chain = test.chain().unwrap();
    // The people are in the order of the file, and the columns in the order of the step.
    assert_eq!(chain.result, ["Ana|-4.00|1.50", "Eva|2.00|-", "Luis|-|-"]);
    // A month without a column and a row without a month wait for a person.
    let waiting = (Reason::NoColumn(StepId(302)), 2);
    assert!(chain.rows[0].reasons.contains(&waiting));
    assert!(waiting.0.waits());
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 4,
            waiting: 2,
            removed: 1
        }
    );
    assert_eq!(
        test.lineage(&chain.borders[0]),
        [(0, 0), (0, 1), (0, 2), (0, 5)]
    );
    assert_eq!(test.chain().unwrap().borders, chain.borders);
}

#[test]
fn several_values_for_one_cell_are_a_question_until_there_is_a_rule() {
    let sales: Cells<'_> = &[
        (DATA, false, "Ana/Jan", "1,50", Stored::Text),
        (DATA, false, "Ana/Jan", "1,50", Stored::Text),
        (DATA, false, "Ana/Jan", "", Stored::Text),
        (DATA, false, "Eva/Jan", "7", Stored::Text),
        (DATA, false, "Eva/Feb", "2", Stored::Text),
        (DATA, false, "Eva/Feb", "-0,25", Stored::Text),
    ];
    let made = |several| {
        let actions = vec![amounts(Misfits::SetAside), cut(), pivot(2, several)];
        Test::new(&[sales], actions, labels(&["Jan", "Feb"]))
    };
    let all = [
        (Summary::Count, ["Ana|2|0", "Eva|1|2"]),
        (Summary::Sum, ["Ana|3.00|-", "Eva|7.00|1.75"]),
        (
            Summary::Average,
            ["Ana|1.500000|-", "Eva|7.000000|0.875000"],
        ),
        (Summary::Smallest, ["Ana|1.50|-", "Eva|7.00|-0.25"]),
        (Summary::Largest, ["Ana|1.50|-", "Eva|7.00|2.00"]),
        (Summary::First, ["Ana|1.50|-", "Eva|7.00|2.00"]),
        (Summary::Last, ["Ana|1.50|-", "Eva|7.00|-0.25"]),
    ];
    let mut test = made(None);
    // Two equal values are two values, because their sum can be the right one.
    let question = Problem::Several(StepId(302), 4);
    assert_eq!(test.chain().err(), Some(question));
    for (what, expected) in all {
        let with_rule = made(Some(what));
        test = Test {
            data: test.data,
            ..with_rule
        };
        assert_eq!(test.chain().unwrap().result, expected, "{what:?}");
    }
    // The tables of the rules are there, and they do not answer the question.
    test = Test {
        data: test.data,
        ..made(None)
    };
    assert_eq!(test.chain().err(), Some(question));
    assert_eq!(test.chain().err(), Some(question));
}

#[test]
fn labels_have_the_type_of_their_column() {
    let sales: Cells<'_> = &[
        (DATA, false, "Ana/2026-02-01", "1", Stored::Text),
        (DATA, false, "Ana/2026-01-01", "2", Stored::Text),
        (DATA, false, "Eva/01.02.2026", "3", Stored::Text),
        (DATA, false, "Eva/pronto", "4", Stored::Text),
    ];
    let to = TypeChoice::Date {
        formats: vec![DateFormat::YearFirst, DateFormat::DayFirst],
        short_years: None,
    };
    let days = Action::SetType {
        column: MONTH,
        to,
        misfits: Misfits::SetAside,
    };
    // The second file has no column with names.
    let more: Cells<'_> = &[(DATA, false, "nobody", "5", Stored::Text)];
    let test = Test::new(
        &[sales, more],
        vec![amounts(Misfits::SetAside), cut(), days, pivot(2, None)],
        labels(&["2026-01-01", "2026-02-01"]),
    );
    let chain = test.chain().unwrap();
    assert_eq!(chain.result, ["Ana|2.00|1.00", "Eva|-|3.00"]);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 3,
            waiting: 2,
            removed: 0
        }
    );
}

#[test]
fn a_label_in_another_writing_still_finds_its_values() {
    let sales: Cells<'_> = &[
        (DATA, false, "Ana/1", "1", Stored::Text),
        (DATA, false, "Ana/2", "2", Stored::Text),
    ];
    let numbers = Action::SetType {
        column: MONTH,
        to: TypeChoice::Integer {
            mark: ds_recipe::reading::number::Mark::Point,
            unit: None,
        },
        misfits: Misfits::SetAside,
    };
    let test = Test::new(
        &[sales],
        vec![amounts(Misfits::SetAside), cut(), numbers, pivot(2, None)],
        labels(&["01", "2"]),
    );
    assert_eq!(test.chain().unwrap().result, ["Ana|1.00|2.00"]);
}

#[test]
fn steps_after_new_columns_work_as_always() {
    let test = Test::new(
        &[SALES],
        vec![
            amounts(Misfits::SetAside),
            cut(),
            pivot(3, None),
            filter(true, not_empty(ColumnId(61))),
            group(
                &[ColumnId(60)],
                vec![figure(Summary::Sum, Some(ColumnId(61)), 70)],
            ),
        ],
        labels(&["Mar", "Feb", "Jan"]),
    );
    let chain = test.chain().unwrap();
    assert_eq!(chain.result, ["8.00|-4.00", "-|2.00"]);
    assert_eq!(
        test.ends(&chain),
        Ends {
            there: 4,
            waiting: 1,
            removed: 2
        }
    );
}

#[test]
fn the_most_common_values_come_first() {
    let test = Test::new(&[SALES], vec![amounts(Misfits::SetAside), cut()], vec![]);
    let plan = test.plan();
    let rows = rows(test.data.get(), &plan, 2).unwrap();
    let found = |column, most| common(test.data.get(), &plan, &rows, 2, column, most).unwrap();
    let list = |values: &[(&str, u64)], more| Common {
        values: values.iter().map(|&(text, n)| (text.into(), n)).collect(),
        more,
    };
    // The total is not data. Values with the same number of cells stay in the order of the file.
    let people = [("Ana", 3), ("Eva", 1), ("Luis", 1), ("Olga", 1)];
    assert_eq!(found(PERSON, 4), list(&people, false));
    assert_eq!(found(PERSON, 2), list(&people[..2], true));
}

#[test]
fn the_different_values_are_those_of_the_rows_that_reach_the_step() {
    let work = |test: &Test, steps: usize, column, most| {
        let plan = test.stage(0, None);
        let rows = rows(test.data.get(), &plan, plan.table.steps.len()).unwrap();
        values(test.data.get(), &plan, &rows, steps, column, most).unwrap()
    };
    let found = |values: &[&str], more| Values {
        values: values.iter().map(|&value| value.into()).collect(),
        more,
    };
    let test = Test::new(
        &[SALES],
        vec![
            amounts(Misfits::SetAside),
            cut(),
            filter(true, not_empty(AMOUNT)),
            pivot(1, None),
        ],
        labels(&["Feb"]),
    );
    // The step takes rows, but its own values are the ones before it.
    assert_eq!(
        work(&test, 3, MONTH, 9),
        found(&["Jan", "Feb", "Mar"], false)
    );
    assert_eq!(work(&test, 3, MONTH, 2), found(&["Jan", "Feb"], true));
    assert_eq!(
        work(&test, 3, PERSON, 9),
        found(&["Ana", "Eva", "Olga"], false)
    );
    assert_eq!(
        work(&test, 2, PERSON, 9),
        found(&["Ana", "Eva", "Luis", "Olga"], false)
    );
    // Numbers are in their own order, not in the one of their texts.
    assert_eq!(
        work(&test, 3, AMOUNT, 9),
        found(&["-4", "1.5", "2", "3", "8"], false)
    );
    assert_eq!(test.checked.stages(TABLE).len(), 2);
}

/// A row as a person reads it: the person, the month, and the amount in cents.
#[derive(Clone, Debug)]
struct Sale {
    person: &'static str,
    month: &'static str,
    amount: Result<Option<i64>, ()>,
}

/// Numbers in an order that nobody expects, and always the same ones.
struct Mixed(u64);

impl Mixed {
    fn pick<T: Clone>(&mut self, of: &[T]) -> T {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let place = (self.0 >> 33) % of.len() as u64;
        of[usize::try_from(place).unwrap()].clone()
    }

    fn sales(&mut self, rows: usize) -> Vec<Sale> {
        let mut amounts = vec![Err(()), Ok(None)];
        amounts.extend([-1250, -5, 0, 5, 10, 150, 99_999].map(|cents| Ok(Some(cents))));
        let mut sale = || Sale {
            person: self.pick(&["Ana", "Eva", "ana", "Luis", ""]),
            month: self.pick(&["Jan", "Feb", "Mar", "Apr", ""]),
            amount: self.pick(&amounts),
        };
        (0..rows).map(|_| sale()).collect()
    }
}

fn decimal(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.abs();
    format!("{sign}{}.{:02}", cents / 100, cents % 100)
}

/// What a cell says about some amounts, written another time in the simplest way.
fn said(what: Summary, of: &[i64]) -> String {
    let count = i64::try_from(of.len()).unwrap();
    let found = match what {
        Summary::Count => return count.to_string(),
        Summary::Average if count > 0 => {
            // Millionths, rounded half away from zero.
            let sum = of.iter().sum::<i64>() * 10_000;
            let (half, sign) = (count / 2, if sum < 0 { "-" } else { "" });
            let all = if count % 2 == 0 {
                (sum.abs() + half) / count
            } else {
                (2 * sum.abs() + count) / (2 * count)
            };
            let sign = if all == 0 { "" } else { sign };
            return format!("{sign}{}.{:06}", all / 1_000_000, all % 1_000_000);
        }
        Summary::Sum if count > 0 => Some(of.iter().sum()),
        Summary::Sum | Summary::Average => None,
        Summary::Smallest => of.iter().min().copied(),
        Summary::Largest => of.iter().max().copied(),
        Summary::First => of.first().copied(),
        Summary::Last => of.last().copied(),
    };
    found.map_or_else(|| "-".into(), decimal)
}

const RULES: [Summary; 7] = [
    Summary::Count,
    Summary::Sum,
    Summary::Average,
    Summary::Smallest,
    Summary::Largest,
    Summary::First,
    Summary::Last,
];

#[test]
fn groups_and_columns_say_the_same_as_a_simple_calculation() {
    const MONTHS: [&str; 3] = ["Mar", "Jan", "Feb"];
    let mut mixed = Mixed(20_261_225);
    for round in 0..12 {
        let sales = mixed.sales(3 + round * 4);
        let names: Vec<(String, String)> = sales
            .iter()
            .map(|sale| {
                let amount = match sale.amount {
                    Ok(Some(cents)) => decimal(cents).replace('.', ","),
                    Ok(None) => String::new(),
                    Err(()) => "tres".into(),
                };
                (format!("{}/{}", sale.person, sale.month), amount)
            })
            .collect();
        let cells: Vec<_> = names
            .iter()
            .map(|(name, amount)| (DATA, false, name.as_str(), amount.as_str(), Stored::Text))
            .collect();
        let what = mixed.pick(&RULES);
        for is_group in [true, false] {
            let step = if is_group {
                group(&[PERSON], vec![figure(what, Some(AMOUNT), 60)])
            } else {
                pivot(3, Some(what))
            };
            let test = Test::new(
                &[&cells],
                vec![amounts(Misfits::SetAside), cut(), step],
                labels(&MONTHS),
            );
            let chain = test.chain().unwrap();

            let stays =
                |sale: &Sale| sale.amount.is_ok() && (is_group || MONTHS.contains(&sale.month));
            let kept: Vec<(usize, &Sale)> = sales
                .iter()
                .enumerate()
                .filter(|(_, sale)| stays(sale))
                .collect();
            let mut people: Vec<&str> = Vec::new();
            for (_, sale) in &kept {
                if !people.contains(&sale.person) {
                    people.push(sale.person);
                }
            }
            let row = |person: &&str| {
                let cell = |month: Option<&str>| {
                    let of = kept.iter().map(|(_, sale)| sale).filter(|sale| {
                        sale.person == *person && month.is_none_or(|month| sale.month == month)
                    });
                    let of: Vec<i64> = of.filter_map(|sale| sale.amount.ok().flatten()).collect();
                    said(what, &of)
                };
                let name = if person.is_empty() { "-" } else { person };
                let mut all = vec![name.to_owned()];
                if is_group {
                    all.push(cell(None));
                } else {
                    all.extend(MONTHS.map(|month| cell(Some(month))));
                }
                all.join("|")
            };
            let expected: Vec<String> = people.iter().map(row).collect();
            assert_eq!(chain.result, expected, "{what:?} in {sales:?}");
            let origins: Vec<(u32, u64)> = kept
                .iter()
                .map(|(place, _)| (0, u64::try_from(*place).unwrap()))
                .collect();
            assert_eq!(test.lineage(&chain.borders[0]), origins);
            let ends = Ends {
                there: kept.len() as u64,
                waiting: (sales.len() - kept.len()) as u64,
                removed: 0,
            };
            assert_eq!(test.ends(&chain), ends);
        }
    }
}

#[test]
fn a_value_of_each_type_goes_through_a_group_and_a_column() {
    let formats = vec![DateFormat::YearFirst];
    let kinds = [
        (
            TypeChoice::DateTime {
                formats: formats.clone(),
                short_years: None,
            },
            "2026-03-01 08:30",
        ),
        (
            TypeChoice::Date {
                formats,
                short_years: None,
            },
            "2026-03-01",
        ),
        (TypeChoice::Time {}, "08:30"),
        (TypeChoice::Text {}, "Ünï 'a' \"b\""),
        (
            TypeChoice::Integer {
                mark: ds_recipe::reading::number::Mark::Point,
                unit: None,
            },
            "-9223372036854775808",
        ),
    ];
    for (to, text) in kinds {
        let cells: Cells<'_> = &[(DATA, false, "Ana/Jan", text, Stored::Text)];
        let typed = Action::SetType {
            column: AMOUNT,
            to: to.clone(),
            misfits: Misfits::SetAside,
        };
        let first = figure(Summary::First, Some(AMOUNT), 70);
        let simple = Test::new(&[cells], vec![typed.clone()], vec![]);
        let expected = simple.result();
        let expected = expected[0].rsplit_once('|').unwrap().1.to_owned();
        assert!(expected.contains(&text[..5]), "{expected}");
        let grouped = Test::new(
            &[cells],
            vec![typed.clone(), group(&[NAME], vec![first])],
            vec![],
        );
        let result = grouped.chain().unwrap().result;
        assert_eq!(result, [format!("Ana/Jan|{expected}")], "{to:?}");
        let actions = vec![typed, cut(), pivot(1, None)];
        let turned = Test::new(&[cells], actions, labels(&["Jan"]));
        let result = turned.chain().unwrap().result;
        assert_eq!(result, [format!("Ana|{expected}")], "{to:?}");
    }
}
