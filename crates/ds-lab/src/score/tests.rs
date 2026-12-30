//! A perfect result is right for each case, and every kind of damage is found.

use super::{
    NextOutcome, Outcome, Problems, Produced, Totals, Verdict, compare_structure, score, score_next,
};
use crate::cases::all;
use crate::truth::{Kind, NextResult, Relation, Table, Truth};

/// What an app without mistakes makes.
fn perfect(truth: &Truth) -> Outcome {
    match truth.refusal {
        Some(reason) => Outcome::Refused(reason),
        None => Outcome::Finished(Produced {
            tables: truth.tables.clone(),
            counts: truth.counts,
            warnings: truth.warnings.clone(),
            questions: truth.questions.len(),
        }),
    }
}

/// The verdict after a change of the perfect result.
fn after(truth: &Truth, change: impl Fn(&mut Produced)) -> Verdict {
    let mut outcome = perfect(truth);
    if let Outcome::Finished(produced) = &mut outcome {
        change(produced);
    }
    score(truth, &outcome).verdict
}

fn finished() -> Vec<Truth> {
    all(crate::SEED)
        .into_iter()
        .map(|case| case.truth)
        .filter(|truth| truth.refusal.is_none())
        .collect()
}

#[test]
fn a_perfect_result_is_right_or_asked() {
    let mut scores = Vec::new();
    for case in all(crate::SEED) {
        let truth = &case.truth;
        let result = score(truth, &perfect(truth));
        let expected = if truth.questions.is_empty() {
            Verdict::Right
        } else {
            Verdict::Asked
        };
        assert_eq!(
            result.verdict, expected,
            "{}: {:?}",
            result.id, result.reasons
        );
        scores.push(result);
        for next in &truth.next {
            let outcome = match &next.result {
                NextResult::Continues { tables, counts } => NextOutcome::Continued(Produced {
                    tables: tables.clone(),
                    counts: *counts,
                    ..Produced::default()
                }),
                NextResult::Asks {
                    same_column,
                    tables,
                } => NextOutcome::Asked {
                    same_column: same_column.clone(),
                    after: tables.clone().map(|tables| Produced {
                        tables,
                        ..Produced::default()
                    }),
                },
                NextResult::AlreadyLoaded {} => NextOutcome::AlreadyLoaded,
            };
            let result = score_next(truth, next, &outcome);
            assert!(
                result.verdict <= Verdict::Asked,
                "{}: {:?}",
                result.id,
                result.reasons
            );
        }
    }
    // The fair questions of the cases leave room for the strictest numbers of the gate.
    assert!(
        Totals::of(&scores).passes(60, 2),
        "{:?}",
        Totals::of(&scores)
    );
}

#[test]
fn order_and_names_do_not_matter() {
    for truth in finished() {
        let verdict = after(&truth, |produced| {
            produced.tables.reverse();
            for table in &mut produced.tables {
                table.rows.reverse();
                table.columns.reverse();
                for row in &mut table.rows {
                    row.reverse();
                }
            }
        });
        assert!(verdict <= Verdict::Asked, "{}", truth.id);
    }
}

#[test]
fn a_changed_value_is_wrong_in_silence() {
    for truth in finished() {
        let verdict = after(&truth, |produced| {
            if let Some(value) = last_value(&mut produced.tables) {
                *value = Some("another value".to_owned());
            }
        });
        assert_eq!(verdict, Verdict::WrongInSilence, "{}", truth.id);
    }
}

fn last_value(tables: &mut [Table]) -> Option<&mut Option<String>> {
    tables.last_mut()?.rows.last_mut()?.last_mut()
}

#[test]
fn a_lost_row_a_wrong_count_and_a_wrong_type_are_wrong_in_silence() {
    for truth in finished() {
        let lost = after(&truth, |produced| {
            for table in &mut produced.tables {
                table.rows.pop();
            }
        });
        let count = after(&truth, |produced| produced.counts.saved += 1);
        let kind = after(&truth, |produced| {
            for column in produced
                .tables
                .iter_mut()
                .flat_map(|table| &mut table.columns)
            {
                column.kind = if column.kind == Kind::Time {
                    Kind::Boolean
                } else {
                    Kind::Time
                };
            }
        });
        assert_eq!(
            [lost, count, kind],
            [Verdict::WrongInSilence; 3],
            "{}",
            truth.id
        );
    }
}

#[test]
fn a_warning_that_is_not_said_is_wrong_in_silence() {
    for truth in finished().iter().filter(|truth| !truth.warnings.is_empty()) {
        assert_eq!(
            after(truth, |produced| produced.warnings.clear()),
            Verdict::WrongInSilence,
            "{}",
            truth.id
        );
    }
}

#[test]
fn a_missing_relation_is_incomplete_and_a_false_one_is_wrong() {
    let truths = finished();
    let mut seen = 0;
    for truth in truths
        .iter()
        .filter(|truth| truth.tables.iter().any(|table| !table.relations.is_empty()))
    {
        seen += 1;
        let missing = after(truth, |produced| {
            for table in &mut produced.tables {
                table.relations.clear();
            }
        });
        assert_eq!(missing, Verdict::Incomplete, "{}", truth.id);
        let false_one = after(truth, |produced| {
            for relation in produced
                .tables
                .iter_mut()
                .flat_map(|table| &mut table.relations)
            {
                relation.columns = vec!["another column".to_owned()];
            }
        });
        assert_eq!(false_one, Verdict::WrongInSilence, "{}", truth.id);
    }
    assert!(seen > 3);
}

#[test]
fn a_relation_that_follows_from_others_is_not_false() {
    let table = |name: &str, relations: Vec<Relation>| Table {
        name: name.to_owned(),
        columns: Vec::new(),
        key: Vec::new(),
        relations,
        rows: Vec::new(),
    };
    let relation = |columns: &[&str], to_table: &str, to_columns: &[&str]| Relation {
        columns: columns.iter().map(ToString::to_string).collect(),
        to_table: to_table.to_owned(),
        to_columns: to_columns.iter().map(ToString::to_string).collect(),
    };
    let to_part = relation(&["Grant", "Part"], "parts", &["Ref", "No"]);
    let tables = [
        table("payments", vec![to_part.clone()]),
        table("parts", vec![relation(&["Ref"], "grants", &["Id"])]),
        table("grants", Vec::new()),
    ];
    let of = |relations: Vec<Relation>| {
        let names = tables.iter().map(|table| (&*table.name, &*table.name));
        let names = names.collect();
        let mut problems = Problems::default();
        let given = table("payments", relations);
        compare_structure((&tables[0], &tables), &given, &names, &mut problems);
        (problems.missing.len(), problems.wrong.len())
    };
    let follows = relation(&["Grant"], "grants", &["Id"]);
    assert_eq!(of(vec![to_part.clone(), follows.clone()]), (0, 0));
    // It says less than the relation that it follows from.
    assert_eq!(of(vec![follows]), (1, 0));
    let other = relation(&["Part"], "grants", &["Id"]);
    assert_eq!(of(vec![to_part, other]), (0, 1));
}

#[test]
fn a_refusal_needs_its_reason() {
    for truth in all(crate::SEED).into_iter().map(|case| case.truth) {
        let refused = score(&truth, &Outcome::Refused(crate::truth::Refusal::Password)).verdict;
        let finished = score(&truth, &Outcome::Finished(Produced::default())).verdict;
        assert_eq!(finished, Verdict::WrongInSilence, "{}", truth.id);
        assert!(refused > Verdict::Asked, "{}", truth.id);
    }
}
