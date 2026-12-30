//! Columns that a formula calculates.

use super::{AMOUNT, Cells, DATA, NAME, Test, amounts, filter};
use crate::rows::{Reason, gone_after};
use ds_recipe::check::{Column, ColumnType};
use ds_recipe::formula::Language;
use ds_recipe::formula::parse::parse;
use ds_recipe::ids::{ColumnId, StepId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{
    Action, Condition, Figure, Misfits, NewColumn, Separator, Side, Summary, TypeChoice,
};

const FIRST: ColumnId = ColumnId(40);
const SECOND: ColumnId = ColumnId(41);
const MONEY: ColumnType = ColumnType::Decimal { scale: 2 };

const ROWS: Cells<'static> = &[
    (DATA, false, "Ana", "4", Stored::Text),
    (DATA, false, "Luis", "0", Stored::Text),
    (DATA, false, "Eva", "", Stored::Text),
    (DATA, false, "", "doce", Stored::Text),
    (DATA, false, "Olga", "0,5", Stored::Text),
];

fn new(id: ColumnId) -> NewColumn {
    NewColumn {
        id,
        name: format!("new {}", id.0),
    }
}

/// The step of a formula with the columns `name` and `amount`, and some more. Its texts go after the other values.
fn formula(
    text: &str,
    more: &[(ColumnId, ColumnType)],
    to: ColumnId,
    values: &mut Vec<Value>,
) -> Action {
    let column = |id, name: &str, kind| Column {
        id,
        name: name.to_owned(),
        kind,
    };
    let mut columns = vec![
        column(NAME, "name", ColumnType::Text),
        column(AMOUNT, "amount", MONEY),
    ];
    columns.extend(
        more.iter()
            .map(|(id, kind)| column(*id, &new(*id).name, *kind)),
    );
    let formula = parse(text, &columns, Language::English, &mut |text: String| {
        values.push(Value::Text(text));
        ValueId(values.len() as u64)
    });
    Action::Formula {
        formula: formula.unwrap(),
        to: new(to),
    }
}

fn names() -> Action {
    Action::SetType {
        column: NAME,
        to: TypeChoice::Text {},
        misfits: Misfits::SetAside,
    }
}

/// The result of the formula in each row that stays, and how many rows each reason takes.
fn calculated(cells: Cells<'_>, text: &str) -> (Vec<String>, Vec<(Reason, u64)>) {
    let mut values = Vec::new();
    let steps = vec![
        names(),
        amounts(Misfits::SetAside),
        formula(text, &[], FIRST, &mut values),
    ];
    let test = Test::new(&[cells], steps, values);
    let rows = test.rows();
    let all = rows.all();
    assert_eq!(
        rows.kept + rows.reasons.iter().map(|(_, rows)| rows).sum::<u64>(),
        all
    );
    (test.result(), taking(&rows.reasons))
}

/// The reasons that take at least one row.
fn taking(reasons: &[(Reason, u64)]) -> Vec<(Reason, u64)> {
    let reasons = reasons.iter().filter(|(_, rows)| *rows > 0);
    reasons.copied().collect()
}

const fn aside(step: u32) -> Reason {
    Reason::Misfit(StepId(step), Misfits::SetAside)
}

#[test]
fn a_row_without_a_result_waits_and_a_missing_value_stays_missing() {
    let (found, reasons) = calculated(ROWS, "10 / [amount]");
    // The cell with a word already takes its row at the step of the type.
    assert_eq!(
        found,
        ["Ana|4.00|2.500000", "Eva|-|-", "Olga|0.50|20.000000"]
    );
    assert_eq!(reasons, [(aside(301), 1), (aside(302), 1)]);
    let (found, reasons) = calculated(ROWS, "IF([amount] = 0, 0, 10 / [amount])");
    assert_eq!(found[1], "Luis|0.00|0.000000");
    assert_eq!(reasons, [(aside(301), 1)]);
}

#[test]
fn a_formula_without_columns_gives_the_same_in_each_row() {
    let (found, reasons) = calculated(ROWS, "\"a\" & 1 + 1");
    assert_eq!(found[0], "Ana|4.00|a2");
    assert_eq!((found.len(), reasons.len()), (4, 1));
    let (found, reasons) = calculated(ROWS, "1 / 0");
    assert_eq!(
        (found.len(), reasons),
        (0, vec![(aside(301), 1), (aside(302), 4)])
    );
}

#[test]
fn a_result_that_the_database_cannot_hold_waits() {
    let nines = "9".repeat(17);
    let cells: Cells<'_> = &[
        (DATA, false, &nines, &nines, Stored::Text),
        (DATA, false, "1", "2", Stored::Text),
    ];
    // Whole numbers have 19 digits at most, and numbers with decimals have 38 with their decimals.
    for (text, last) in [
        ("ROUND([amount] * 1000, 0)", "1|2.00|2000"),
        ("[amount] * [amount] * [amount]", "1|2.00|8.000000"),
    ] {
        let (found, reasons) = calculated(cells, text);
        assert_eq!(
            (found, reasons),
            (vec![last.to_owned()], vec![(aside(302), 1)]),
            "{text}"
        );
    }
}

#[test]
fn a_filter_before_the_formula_takes_its_rows_first() {
    let zero = Condition::AtMost {
        column: AMOUNT,
        limit: ValueId(1),
    };
    let mut values = vec![Value::Text("0".to_owned())];
    let steps = vec![
        names(),
        amounts(Misfits::SetAside),
        filter(false, zero),
        formula("10 / [amount]", &[], FIRST, &mut values),
    ];
    let test = Test::new(&[ROWS], steps, values);
    let rows = test.rows();
    assert_eq!(
        taking(&rows.reasons),
        [(aside(301), 1), (Reason::Filter(StepId(302)), 1)]
    );
    assert_eq!(rows.kept, 3);
}

#[test]
fn a_failure_counts_also_when_its_column_leaves() {
    let copy = Action::Copy {
        column: FIRST,
        to: new(SECOND),
    };
    let remove = Action::Remove {
        columns: vec![FIRST],
    };
    let mut values = Vec::new();
    let steps = vec![
        names(),
        amounts(Misfits::SetAside),
        formula("10 / [amount]", &[], FIRST, &mut values),
        copy,
        remove,
    ];
    let test = Test::new(&[ROWS], steps, values);
    let rows = test.rows();
    assert_eq!(taking(&rows.reasons), [(aside(301), 1), (aside(302), 1)]);
    // All reasons up to the formula take their rows before the last step.
    assert_eq!(gone_after(&test.plan(), &rows, 5), rows.reasons.len());
    assert_eq!(test.result().len(), 3);
}

#[test]
fn a_formula_can_use_another_one() {
    let mut values = Vec::new();
    let steps = vec![
        names(),
        amounts(Misfits::SetAside),
        formula("10 / [amount]", &[], FIRST, &mut values),
        formula(
            "[new 40] * 2 & \"!\"",
            &[(FIRST, ColumnType::Decimal { scale: 6 })],
            SECOND,
            &mut values,
        ),
    ];
    let test = Test::new(&[ROWS], steps, values);
    // The second formula does not fail by itself: the row left before it.
    let reasons = test.rows().reasons;
    assert_eq!(taking(&reasons), [(aside(301), 1), (aside(302), 1)]);
    let found = test.result();
    assert!(found[0].contains("5!"), "{found:?}");
    assert!(found[2].contains("40!"), "{found:?}");
}

#[test]
fn a_failure_does_not_get_the_value_from_above() {
    let mut values = Vec::new();
    let cut = Action::Cut {
        column: FIRST,
        at: Separator::Space,
        from: Side::Start,
        to: vec![new(SECOND), new(ColumnId(42))],
    };
    let steps = vec![
        names(),
        amounts(Misfits::SetAside),
        formula("\"n \" & 10 / [amount]", &[], FIRST, &mut values),
        cut,
        Action::Fill {
            columns: vec![SECOND],
        },
    ];
    let test = Test::new(&[ROWS], steps, values);
    let reasons = test.rows().reasons;
    assert_eq!(taking(&reasons), [(aside(301), 1), (aside(302), 1)]);
    let found = test.result();
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|row| row.contains("|n")), "{found:?}");
}

#[test]
fn the_sum_of_a_group_is_a_number_and_a_text() {
    let cells: Cells<'_> = &[
        (DATA, false, "Ana", "1,25", Stored::Text),
        (DATA, false, "Ana", "1,25", Stored::Text),
        (DATA, false, "Luis", "0", Stored::Text),
    ];
    let sum = Figure {
        what: Summary::Sum,
        column: Some(AMOUNT),
        to: new(FIRST),
    };
    let group = Action::Group {
        columns: vec![NAME],
        figures: vec![sum],
    };
    let mut values = Vec::new();
    let more = [(FIRST, MONEY), (SECOND, ColumnType::Decimal { scale: 6 })];
    let steps = vec![
        names(),
        amounts(Misfits::SetAside),
        group,
        formula("10 / [new 40]", &more, SECOND, &mut values),
        formula(
            "[new 40] & \" \" & [new 41]",
            &more,
            ColumnId(42),
            &mut values,
        ),
    ];
    let test = Test::new(&[cells], steps, values);
    let chain = test.chain().unwrap();
    assert_eq!(chain.result, ["Ana|2.50|4.000000|2.5 4"]);
    let last = chain.rows.last().unwrap();
    assert_eq!(taking(&last.reasons), [(aside(303), 1)]);
}

#[test]
fn another_text_in_the_formula_makes_another_column() {
    let result = |word: &str| {
        let mut values = Vec::new();
        let steps = vec![
            names(),
            formula(&format!("[name] & \"{word}\""), &[], FIRST, &mut values),
        ];
        (steps, values)
    };
    let (steps, values) = result("a");
    let mut test = Test::new(&[ROWS], steps, values);
    assert!(test.result()[0].contains("Anaa"));
    let before = test.data.get().tables().unwrap().len();
    test.private
        .values
        .insert(ValueId(1), Value::Text("b".to_owned()));
    assert!(test.result()[0].contains("Anab"));
    assert!(test.data.get().tables().unwrap().len() > before);
}
