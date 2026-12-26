//! Rules, and what happens with a row for which one of them does not hold.

use super::lookup::{OTHER, THERE, integer, text, with_other};
use super::*;
use ds_recipe::private::Pair;
use ds_recipe::recipe::{NewColumn, NoValue, Rule};

const ORDERS: Cells<'static> = &[
    (DATA, false, "Lima", "1", Stored::Text),
    (DATA, false, "Cusco", "2,5", Stored::Text),
    (DATA, false, "", "3", Stored::Text),
    (DATA, false, "Lima", "", Stored::Text),
    (DATA, false, HOSTILE, "doce", Stored::Text),
    (DATA, true, "Lima", "6", Stored::Text),
    (DATA, false, "Quito", "1.000", Stored::Text),
];

fn rule(rule: Rule, otherwise: Misfits) -> Action {
    Action::Rule { rule, otherwise }
}

fn names() -> Action {
    Action::SetType {
        column: NAME,
        to: TypeChoice::Text {},
        misfits: Misfits::SetAside,
    }
}

fn range(column: ColumnId, least: Option<u64>, most: Option<u64>) -> Rule {
    Rule::Range {
        column,
        least: least.map(ValueId),
        most: most.map(ValueId),
    }
}

fn one(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn list(texts: &[&str]) -> Value {
    Value::Texts(texts.iter().map(|text| (*text).to_owned()).collect())
}

/// The final rows, and the reasons that took at least one. Each row has one place.
fn ends(test: &Test) -> (Vec<String>, Vec<(Reason, u64)>) {
    let rows = test.rows();
    let gone: u64 = rows.reasons.iter().map(|(_, rows)| rows).sum();
    assert_eq!(rows.kept + gone, rows.all());
    let reasons = rows.reasons.iter().filter(|(_, rows)| *rows > 0);
    (test.result(), reasons.copied().collect())
}

const HIDDEN: (Reason, u64) = (Reason::Read(RowChoice::SetAside), 1);

const fn by(step: u32, otherwise: Misfits, rows: u64) -> (Reason, u64) {
    (Reason::Rule(StepId(step), otherwise), rows)
}

#[test]
fn a_value_out_of_the_limits_waits_is_empty_or_stops() {
    let test = |otherwise| {
        let steps = vec![
            amounts(Misfits::SetAside),
            rule(range(AMOUNT, Some(1), Some(2)), otherwise),
        ];
        Test::new(&[ORDERS], steps, vec![one("1"), one("3")])
    };
    let good = ["Lima|1.00", "Cusco|2.50", "-|3.00", "Lima|-"];
    let misfit = (Reason::Misfit(StepId(300), Misfits::SetAside), 1);
    for otherwise in [Misfits::SetAside, Misfits::Stop] {
        let (rows, reasons) = ends(&test(otherwise));
        assert_eq!(rows, good);
        assert_eq!(reasons, [HIDDEN, misfit, by(301, otherwise, 1)]);
    }
    let (rows, reasons) = ends(&test(Misfits::Empty));
    assert_eq!(rows[..4], good);
    assert_eq!((rows[4].as_str(), rows.len()), ("Quito|-", 5));
    assert_eq!(reasons, [HIDDEN, misfit]);
}

#[test]
fn a_row_that_fails_two_rules_counts_for_the_first_one() {
    let steps = vec![
        amounts(Misfits::Empty),
        rule(range(AMOUNT, None, Some(1)), Misfits::SetAside),
        rule(range(AMOUNT, None, Some(2)), Misfits::SetAside),
    ];
    let test = Test::new(&[ORDERS], steps, vec![one("100"), one("2")]);
    let (rows, reasons) = ends(&test);
    let hostile = format!("{HOSTILE}|-");
    assert_eq!(rows, ["Lima|1.00", "Lima|-", &hostile]);
    let expected = [
        HIDDEN,
        by(301, Misfits::SetAside, 1),
        by(302, Misfits::SetAside, 2),
    ];
    assert_eq!(reasons, expected);
}

#[test]
fn a_rule_can_look_at_the_values_and_at_how_they_are_written() {
    let test = |rule_of: Rule, value| {
        let steps = vec![names(), rule(rule_of, Misfits::SetAside)];
        let test = Test::new(&[ORDERS], steps, vec![value]);
        test.names(2)
    };
    let values = Rule::List {
        column: NAME,
        values: ValueId(1),
    };
    assert_eq!(
        test(values, list(&[HOSTILE, "Quito"])),
        ["-", HOSTILE, "Quito"]
    );
    let shapes = Rule::Like {
        column: NAME,
        shapes: ValueId(1),
    };
    assert_eq!(test(shapes, list(&["Aaaaa"])), ["Cusco", "-", "Quito"]);
    let emails: Cells<'_> = &[
        (DATA, false, "ana@example.org", "1", Stored::Text),
        (DATA, false, "ana example.org", "1", Stored::Text),
        (DATA, false, "", "1", Stored::Text),
    ];
    let steps = vec![
        names(),
        rule(Rule::Email { column: NAME }, Misfits::SetAside),
    ];
    let test = Test::new(&[emails], steps, Vec::new());
    assert_eq!(test.names(2), ["ana@example.org", "-"]);
}

#[test]
fn a_missing_value_only_fails_the_rule_that_asks_for_one() {
    let steps = vec![
        amounts(Misfits::Empty),
        rule(Rule::NotEmpty { column: AMOUNT }, Misfits::SetAside),
        rule(Rule::NotEmpty { column: NAME }, Misfits::Stop),
    ];
    let (rows, reasons) = ends(&Test::new(&[ORDERS], steps, Vec::new()));
    assert_eq!(rows, ["Lima|1.00", "Cusco|2.50", "Quito|1000.00"]);
    // A value that a type made empty is missing too.
    let expected = [
        HIDDEN,
        by(301, Misfits::SetAside, 2),
        by(302, Misfits::Stop, 1),
    ];
    assert_eq!(reasons, expected);
}

#[test]
fn a_repeated_value_takes_all_its_rows_and_only_living_rows_count() {
    let second: Cells<'_> = &[
        (DATA, false, "", "3", Stored::Text),
        (DATA, false, "", "2,50", Stored::Text),
        (DATA, false, "", "7", Stored::Text),
    ];
    let unique = |columns: &[ColumnId]| Rule::Unique {
        columns: columns.to_vec(),
    };
    let steps = vec![
        amounts(Misfits::Empty),
        rule(unique(&[AMOUNT]), Misfits::SetAside),
    ];
    let (rows, reasons) = ends(&Test::new(&[ORDERS, second], steps, Vec::new()));
    // The rows without an amount do not repeat each other.
    let hostile = format!("{HOSTILE}|-");
    let expected = ["Lima|1.00", "Lima|-", &hostile, "Quito|1000.00", "-|7.00"];
    assert_eq!(rows, expected);
    assert_eq!(reasons, [HIDDEN, by(301, Misfits::SetAside, 4)]);

    // A row that an earlier step removed is no reason to refuse the other one.
    let steps = vec![
        amounts(Misfits::Empty),
        filter(false, Condition::Empty { column: NAME }),
        rule(unique(&[AMOUNT]), Misfits::SetAside),
    ];
    let (rows, reasons) = ends(&Test::new(&[ORDERS, second], steps, Vec::new()));
    assert_eq!((rows.len(), rows[1].as_str()), (5, "Cusco|2.50"));
    assert_eq!(reasons, [HIDDEN, (Reason::Filter(StepId(301)), 4)]);

    // Two columns repeat only together.
    let steps = vec![
        amounts(Misfits::Empty),
        rule(unique(&[NAME, AMOUNT]), Misfits::SetAside),
    ];
    let again: Cells<'_> = &[
        (DATA, false, "Lima", "1", Stored::Text),
        (DATA, false, "Lima", "2", Stored::Text),
        (DATA, false, "Lima", "1,0", Stored::Text),
    ];
    let (rows, _) = ends(&Test::new(&[again], steps, Vec::new()));
    assert_eq!(rows, ["Lima|2.00"]);
}

#[test]
fn a_repair_brings_back_a_row_that_a_rule_took() {
    let repair = |from: &str, stored, to: &str| {
        let cells: Cells<'_> = &[
            (DATA, false, "Ana", from, stored),
            (DATA, false, "Eva", "5", Stored::Text),
        ];
        let replace = Action::Replace {
            column: AMOUNT,
            pairs: ValueId(1),
        };
        let pair = Pair {
            from: from.to_owned(),
            stored,
            to: Some(to.to_owned()),
        };
        let steps = vec![
            replace,
            amounts(Misfits::SetAside),
            rule(range(AMOUNT, None, Some(2)), Misfits::SetAside),
        ];
        let mut test = Test::new(&[cells], steps, vec![Value::Pairs(vec![pair]), one("100")]);
        let repaired = ends(&test);
        test.private
            .values
            .insert(ValueId(1), Value::Pairs(Vec::new()));
        (ends(&test), repaired)
    };
    let failed = (
        vec!["Eva|5.00".to_owned()],
        vec![by(302, Misfits::SetAside, 1)],
    );
    let good = (
        vec!["Ana|12.50".to_owned(), "Eva|5.00".to_owned()],
        Vec::new(),
    );
    let expected = (failed, good);
    assert_eq!(repair("1.234,50", Stored::Text, "12,5"), expected);
    assert_eq!(repair("1234.5", Stored::Number, "12,5"), expected);
}

#[test]
fn a_rule_holds_for_rows_that_a_step_made() {
    let value = ColumnId(36);
    let new = |id, name: &str| NewColumn {
        id,
        name: name.to_owned(),
    };
    let copy = Action::Copy {
        column: AMOUNT,
        to: new(ColumnId(60), "again"),
    };
    let unpivot = Action::Unpivot {
        columns: vec![AMOUNT, ColumnId(60)],
        label: new(ColumnId(35), "what"),
        value: new(value, "value"),
        missing: NoValue::Keep,
    };
    let steps = vec![
        amounts(Misfits::Empty),
        copy,
        unpivot,
        rule(range(value, Some(1), None), Misfits::SetAside),
    ];
    let mut test = Test::new(&[ORDERS], steps, vec![one("2.5")]);
    let chain = test.chain().unwrap();
    let taken: Vec<u64> = chain
        .rows
        .iter()
        .map(|rows| {
            let rules = rows.reasons.iter();
            rules
                .filter(|(reason, _)| matches!(reason, Reason::Rule(..)))
                .map(|(_, rows)| rows)
                .sum()
        })
        .collect();
    // The row of Lima with 1 became two rows, and both fail.
    assert_eq!(taken, [0, 2]);
    assert_eq!(chain.result.len(), 10);
    test.private.values.insert(ValueId(1), one("5000"));
    assert_eq!(test.chain().unwrap().result.len(), 4);
}

/// The names of the rows whose value is in a column of the other table.
fn there(column: ColumnId, place: u32, there: &[&[Option<&str>]]) -> (Test, Vec<String>) {
    let exists = Rule::Exists {
        column,
        table: OTHER,
        there: ColumnId(THERE + place),
    };
    let steps = vec![names(), rule(exists, Misfits::SetAside)];
    let test = with_other(&[ORDERS], &[text(), integer()], there, steps);
    let names = test.names(3);
    (test, names)
}

#[test]
fn a_value_must_be_in_the_other_table() {
    // The other table can have it many times, and a missing one there is not a value.
    let cities: &[&[Option<&str>]] = &[
        &[Some("Lima"), Some("3")],
        &[Some("Lima"), Some("1000")],
        &[None, None],
        &[Some(HOSTILE), Some("3")],
    ];
    let (test, names) = there(NAME, 0, cities);
    assert_eq!(names, ["Lima", "-", "Lima", HOSTILE]);
    assert_eq!(ends(&test).1, [HIDDEN, by(302, Misfits::SetAside, 2)]);
    // Numbers are the same with another scale.
    let (_, names) = there(AMOUNT, 1, cities);
    assert_eq!(names, ["-", "Lima", HOSTILE, "Quito"]);
    // An empty table has nothing.
    let (_, names) = there(NAME, 0, &[]);
    assert_eq!(names, ["-"]);
}

#[test]
fn a_rule_waits_for_the_other_table() {
    let (mut test, _) = there(NAME, 0, &[]);
    test.others.clear();
    assert_eq!(test.try_rows().unwrap_err(), Problem::Waits);
}

#[test]
fn a_rule_without_its_values_stops() {
    let steps = vec![
        amounts(Misfits::Empty),
        rule(range(AMOUNT, Some(1), None), Misfits::SetAside),
    ];
    let mut test = Test::new(&[ORDERS], steps, vec![one("1")]);
    test.private.values.clear();
    assert_eq!(
        test.try_rows().unwrap_err(),
        Problem::NeedsValues(StepId(301))
    );
}
