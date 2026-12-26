//! Steps that give a table other rows.

use super::{AMOUNT, Cells, DATA, HOSTILE, NAME, TABLE, Test, amounts, filter, made::fill};
use crate::EngineError;
use crate::borders::{Border, Ends, border, ends};
use crate::export::texts;
use crate::rows::{Problem, Reason, Rows, finish, rows};
use crate::table::Plan;
use ds_recipe::ids::{ColumnId, StepId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Action, Condition, Misfits, NewColumn, NoValue, TypeChoice};
use ds_recipe::rows::RowKind;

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
struct Chain {
    rows: Vec<Rows>,
    borders: Vec<Border>,
    /// The final table.
    result: Vec<String>,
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

    fn chain(&self) -> Result<Chain, Problem> {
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
