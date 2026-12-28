//! Cuts the steps of a table at each one that gives it other rows.
//!
//! Most steps look at one row after another, and a row stays the same row. A step that changes the shape of a table ends
//! a stage: the next steps work on a new table, which has the same form as one that comes from a file.

use crate::about::About;
use crate::check::{Column, States, apply};
use crate::ids::AreaId;
use crate::recipe::{Area, AreaColumn, Existing, Input, InputColumn, RowChoices, Step, Table};

/// Steps over the same rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    /// The table with only these steps. The step that ends the stage is the last one. Only the last stage has the key and
    /// the columns that need a value.
    pub table: Table,
    /// The columns after each step. At the end they are those before the step that ends the stage.
    pub states: States,
    /// The table that the step before made, as if a file had it. The first stage of a table of files has none.
    pub area: Option<Area>,
    /// The place of its first step in the complete table.
    pub first: usize,
}

/// True for a step that gives the table other rows.
pub(crate) fn is_border(step: &Step) -> bool {
    !step.off && step.action.changes_shape()
}

/// The stages of a table. A table of files that keeps its rows has none, because it is its own stage. A table that a
/// step of another table made always has one, because its first rows are not in a file.
pub(crate) fn stages(table: &Table, states: &States) -> Vec<Stage> {
    let borders = table.steps.iter().enumerate();
    let borders = borders.filter_map(|(place, step)| is_border(step).then_some(place));
    let ends: Vec<usize> = borders.collect();
    let is_made = matches!(table.input, Input::Split { .. });
    if ends.is_empty() && !is_made {
        return Vec::new();
    }
    let mut stages = Vec::with_capacity(ends.len() + 1);
    let mut columns = states.start.clone();
    let mut first = 0;
    for end in ends.iter().map(|end| end + 1).chain([table.steps.len()]) {
        let is_last = stages.len() == ends.len();
        let steps = table.steps.get(first..end).unwrap_or_default().to_vec();
        let start = columns.clone();
        let mut last = start.clone();
        for (place, step) in steps.iter().enumerate() {
            // The last step of a stage that is not the last one makes the columns of the next stage.
            if place + 1 == steps.len() {
                last.clone_from(&columns);
            }
            if !step.off {
                apply(&step.action, &mut columns, &states.found);
            }
        }
        if is_last {
            last.clone_from(&columns);
        }
        let (input, area) = if first == 0 && !is_made {
            (table.input.clone(), None)
        } else {
            let (input, area) = made(&start);
            (input, Some(area))
        };
        stages.push(Stage {
            table: Table {
                id: table.id,
                name: table.name.clone(),
                input,
                steps,
                key: table.key.clone().filter(|_| is_last),
                required: if is_last {
                    table.required.clone()
                } else {
                    Vec::new()
                },
                notes: Vec::new(),
                refused: Vec::new(),
                existing: Existing::default(),
                about: About::default(),
            },
            states: States {
                start,
                last,
                found: states.found.clone(),
            },
            area,
            first,
        });
        first = end;
    }
    stages
}

/// The table that a step made. Each column has its own id there, and every row is data.
fn made(columns: &[Column]) -> (Input, Area) {
    let input = columns.iter().map(|column| InputColumn {
        id: column.id,
        name: column.name.clone(),
        from: vec![column.id],
    });
    let headers = columns
        .iter()
        .map(|column| AreaColumn::new(column.id, column.name.clone()));
    let input = Input::Areas {
        areas: Vec::new(),
        columns: input.collect(),
    };
    let area = Area {
        id: AreaId(0),
        sheet: None,
        header_rows: 0,
        columns: headers.collect(),
        rows: RowChoices::default(),
        file: None,
        open: Vec::new(),
        ignored: Vec::new(),
        positions: Vec::new(),
    };
    (input, area)
}

#[cfg(test)]
mod tests {
    use super::Stage;
    use crate::check::tests::orders;
    use crate::check::{Checked, Column, ColumnType, Place, Reason, check, check_with};
    use crate::ids::{ColumnId, StepId, TableId, ValueId};
    use crate::private::{Private, Value};
    use crate::reading::number::Mark;
    use crate::recipe::{
        Action, Condition, Figure, Input, Key, Misfits, NewColumn, NoValue, Recipe, Step, Summary,
        TypeChoice,
    };

    /// A table with the columns 11 to 14, all of them without a type.
    const TABLE: TableId = TableId(10);

    fn new(id: u32, name: &str) -> NewColumn {
        NewColumn {
            id: ColumnId(id),
            name: name.to_owned(),
        }
    }

    fn unpivot(columns: &[u32], label: NewColumn, value: NewColumn) -> Action {
        Action::Unpivot {
            columns: columns.iter().copied().map(ColumnId).collect(),
            label,
            value,
            missing: NoValue::Keep,
        }
    }

    fn typed(column: u32, scale: u8) -> Action {
        Action::SetType {
            column: ColumnId(column),
            to: TypeChoice::Decimal {
                mark: Mark::Comma,
                scale,
                unit: None,
            },
            misfits: Misfits::SetAside,
        }
    }

    fn filter(column: u32) -> Action {
        Action::Filter {
            keep: true,
            condition: Condition::NotEmpty {
                column: ColumnId(column),
            },
        }
    }

    /// One table with these steps, from 40.
    fn recipe(actions: Vec<Action>) -> Recipe {
        let mut recipe = orders();
        recipe.relations.clear();
        recipe.tables.retain(|table| table.id == TABLE);
        let steps = (40..).zip(actions).map(|(id, action)| Step {
            id: StepId(id),
            off: false,
            open: false,
            action,
        });
        recipe.tables[0].steps = steps.collect();
        recipe.tables[0].key = None;
        recipe
    }

    fn checked(recipe: &Recipe) -> Checked {
        check(recipe).expect("the recipe has no faults")
    }

    fn line(columns: &[Column]) -> String {
        let parts = columns.iter().map(|column| {
            let kind = match column.kind {
                ColumnType::Raw => "raw".to_owned(),
                ColumnType::Text => "text".to_owned(),
                ColumnType::Decimal { scale } => format!("decimal {scale}"),
                other => format!("{other:?}"),
            };
            format!("{}: {kind}", column.name)
        });
        parts.collect::<Vec<_>>().join(", ")
    }

    /// Two steps that give other rows, with steps before, between and after them. One of the steps is off.
    fn long() -> Recipe {
        let mut recipe = recipe(vec![
            typed(13, 2),
            typed(14, 3),
            filter(11),
            unpivot(&[13, 14], new(50, "what"), new(51, "how much")),
            filter(51),
            Action::Rename {
                column: ColumnId(12),
                name: "client".to_owned(),
            },
            unpivot(&[11, 12], new(52, "field"), new(53, "city")),
            Action::Remove {
                columns: vec![ColumnId(50)],
            },
        ]);
        recipe.tables[0].steps[4].off = true;
        recipe.tables[0].key = Some(Key::Columns {
            columns: vec![ColumnId(52)],
        });
        recipe
    }

    #[test]
    fn a_table_that_keeps_its_rows_is_its_own_stage() {
        let mut recipe = recipe(vec![filter(11)]);
        assert!(checked(&recipe).stages(TABLE).is_empty());
        assert_eq!(checked(&recipe).stage_after(TABLE, 1), (0, 1));
        assert_eq!(checked(&recipe).stage_of(TABLE, 0), (0, 0));
        recipe.tables[0].steps = long().tables[0].steps.clone();
        for step in &mut recipe.tables[0].steps {
            step.off = true;
        }
        assert!(checked(&recipe).stages(TABLE).is_empty());
    }

    #[test]
    fn a_step_that_gives_other_rows_ends_its_stage() {
        let recipe = long();
        let checked = checked(&recipe);
        let stages = checked.stages(TABLE);
        let steps = |stage: &Stage| -> Vec<u32> {
            let steps = stage.table.steps.iter();
            steps.map(|step| step.id.0).collect()
        };
        let places: Vec<_> = stages
            .iter()
            .map(|stage| (stage.first, steps(stage), stage.area.is_some()))
            .collect();
        let expected = [
            (0, vec![40, 41, 42, 43], false),
            (4, vec![44, 45, 46], true),
            (7, vec![47], true),
        ];
        assert_eq!(places, expected);
        let keys: Vec<bool> = stages
            .iter()
            .map(|stage| stage.table.key.is_some())
            .collect();
        assert_eq!(keys, [false, false, true]);
        assert_eq!(checked.last_stage(TABLE), 2);
    }

    #[test]
    fn each_stage_has_the_columns_of_the_complete_table() {
        let recipe = long();
        let checked = checked(&recipe);
        let whole = &checked.tables[&TABLE];
        let table = &recipe.tables[0];
        for steps in 0..=table.steps.len() {
            let (stage, local) = checked.stage_after(TABLE, steps);
            let stage = &checked.stages(TABLE)[stage];
            assert_eq!(stage.first + local, steps);
            assert_eq!(
                line(&stage.states.after(&stage.table, local)),
                line(&whole.after(table, steps)),
                "after {steps} steps"
            );
        }
        let last = &checked.stages(TABLE)[2].states.last;
        assert_eq!(*last, whole.last);
        assert_eq!(line(last), "field: raw, city: text, how much: decimal 3");
    }

    #[test]
    fn the_step_that_ends_a_stage_belongs_to_the_stage_before() {
        let recipe = long();
        let checked = checked(&recipe);
        let places: Vec<_> = (0..8).map(|step| checked.stage_of(TABLE, step)).collect();
        let expected = [
            (0, 0),
            (0, 1),
            (0, 2),
            (0, 3),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, 0),
        ];
        assert_eq!(places, expected);
        assert_eq!(checked.stage_after(TABLE, 4), (1, 0));
    }

    #[test]
    fn a_broken_step_ends_no_stage() {
        let recipe = recipe(vec![
            Action::Remove {
                columns: vec![ColumnId(13)],
            },
            unpivot(&[13, 14], new(50, "what"), new(51, "how much")),
        ]);
        let checked = checked(&recipe);
        assert_eq!(checked.broken[0].place, Place::Step(StepId(41)));
        assert!(checked.stages(TABLE).is_empty());
    }

    #[test]
    fn cells_become_one_column_only_when_they_can_be_read_together() {
        let ends = |actions: Vec<Action>| {
            let recipe = recipe(actions);
            let checked = checked(&recipe);
            let broken: Vec<Reason> = checked.broken.iter().map(|fault| fault.reason).collect();
            (line(&checked.tables[&TABLE].last), broken)
        };
        let both = |label: &str| unpivot(&[13, 14], new(50, label), new(51, "value"));
        let text = |column| Action::SetType {
            column: ColumnId(column),
            to: TypeChoice::Text {},
            misfits: Misfits::SetAside,
        };
        assert_eq!(
            ends(vec![both("month")]).0,
            "order: text, customer: text, month: raw, value: raw"
        );
        assert_eq!(
            ends(vec![typed(13, 1), typed(14, 4), both("month")]).0,
            "order: text, customer: text, month: raw, value: decimal 4"
        );
        assert_eq!(
            ends(vec![typed(13, 1), text(14), both("month")]).1,
            [Reason::Type]
        );
        // A number in the writing of a file cannot stand below one that was read, but text can.
        assert_eq!(ends(vec![typed(13, 1), both("month")]).1, [Reason::Type]);
        assert_eq!(
            ends(vec![text(14), both("month")]).0,
            "order: text, customer: text, month: raw, value: raw"
        );
        // The name of a column that goes away is free.
        assert!(ends(vec![both("amount")]).1.is_empty());
        assert_eq!(ends(vec![both("Order")]).1, [Reason::SameName]);
        assert_eq!(ends(vec![both("value")]).1, [Reason::SameName]);
    }

    fn figure(what: Summary, column: Option<u32>, id: u32) -> Figure {
        Figure {
            what,
            column: column.map(ColumnId),
            to: new(id, &format!("figure {id}")),
        }
    }

    fn group(columns: &[u32], figures: Vec<Figure>) -> Action {
        Action::Group {
            columns: columns.iter().copied().map(ColumnId).collect(),
            figures,
        }
    }

    #[test]
    fn a_group_keeps_its_columns_and_adds_what_it_says() {
        let figures = vec![
            figure(Summary::Count, None, 50),
            figure(Summary::Count, Some(12), 51),
            figure(Summary::Sum, Some(13), 52),
            figure(Summary::Average, Some(13), 53),
            figure(Summary::Largest, Some(14), 54),
            figure(Summary::Average, Some(14), 55),
            figure(Summary::First, Some(12), 56),
        ];
        let recipe = recipe(vec![typed(13, 2), typed(14, 9), group(&[11], figures)]);
        let checked = checked(&recipe);
        assert!(checked.broken.is_empty());
        assert_eq!(checked.last_stage(TABLE), 1);
        let columns = line(&checked.tables[&TABLE].last);
        let (key, figures) = columns.split_once(", ").unwrap();
        assert!(key.ends_with(": text"), "{key}");
        assert_eq!(
            figures,
            "figure 50: Integer, figure 51: Integer, figure 52: decimal 2, figure 53: decimal 6, \
             figure 54: decimal 9, figure 55: decimal 9, figure 56: raw"
        );
    }

    #[test]
    fn a_group_calculates_only_with_values_that_allow_it() {
        let reason = |figures: Vec<Figure>| {
            let found = check(&recipe(vec![typed(13, 2), group(&[11], figures)]));
            match found {
                Ok(checked) => checked.broken.first().map(|fault| fault.reason),
                Err(faults) => faults.first().map(|fault| fault.reason),
            }
        };
        assert_eq!(reason(vec![figure(Summary::Sum, Some(13), 50)]), None);
        for what in [
            Summary::Sum,
            Summary::Average,
            Summary::Smallest,
            Summary::Largest,
        ] {
            let found = reason(vec![figure(what, Some(12), 50)]);
            assert_eq!(found, Some(Reason::Type), "{what:?}");
            let found = reason(vec![figure(what, None, 50)]);
            assert_eq!(found, Some(Reason::List), "{what:?}");
        }
        assert_eq!(reason(Vec::new()), Some(Reason::List));
        // The names of the columns that go away are free again, and those that stay are not.
        let named = |name: u32| {
            let columns = &recipe(Vec::new()).tables[0].input;
            let Input::Areas { columns, .. } = columns else {
                panic!("the table has a file");
            };
            let known = columns.iter().find(|known| known.id.0 == name).unwrap();
            let mut figure = figure(Summary::Count, None, 50);
            figure.to.name = known.name.to_uppercase();
            vec![figure]
        };
        assert_eq!(reason(named(11)), Some(Reason::SameName));
        assert_eq!(reason(named(12)), None);
    }

    #[test]
    fn a_group_loses_only_what_speaks_about_a_column_that_goes() {
        let mut recipe = recipe(vec![
            Action::Copy {
                column: ColumnId(12),
                to: new(60, "copy"),
            },
            group(
                &[11],
                vec![
                    figure(Summary::Count, None, 50),
                    figure(Summary::First, Some(60), 51),
                ],
            ),
            group(&[11], vec![figure(Summary::Last, Some(51), 52)]),
        ]);
        recipe.remove_step(TABLE, StepId(40)).unwrap();
        assert_eq!(recipe.tables[0].steps.len(), 1);
        // The second group had only the figure that is gone.
        let left = group(&[11], vec![figure(Summary::Count, None, 50)]);
        assert_eq!(recipe.tables[0].steps[0].action, left);
    }

    /// Rows into two columns, where column 12 names them.
    fn pivot(value: u32, several: Option<Summary>) -> Action {
        Action::Pivot {
            columns: vec![ColumnId(11)],
            label: ColumnId(12),
            value: ColumnId(value),
            to: vec![new(50, "north"), new(51, "south")],
            labels: ValueId(1),
            several,
        }
    }

    #[test]
    fn new_columns_have_the_type_of_what_they_say() {
        let columns = |value: u32, several: Option<Summary>| {
            let recipe = recipe(vec![typed(13, 2), typed(14, 9), pivot(value, several)]);
            let checked = checked(&recipe);
            if let Some(fault) = checked.broken.first() {
                return format!("{:?}", fault.reason);
            }
            assert_eq!(checked.last_stage(TABLE), 1);
            let columns = line(&checked.tables[&TABLE].last);
            let (key, new) = columns.split_once(", ").unwrap();
            assert!(key.ends_with(": text"), "{key}");
            new.to_owned()
        };
        let both = |kind: &str| format!("north: {kind}, south: {kind}");
        assert_eq!(columns(13, None), both("decimal 2"));
        assert_eq!(columns(13, Some(Summary::Sum)), both("decimal 2"));
        assert_eq!(columns(13, Some(Summary::Average)), both("decimal 6"));
        assert_eq!(columns(13, Some(Summary::Count)), both("Integer"));
        assert_eq!(columns(14, Some(Summary::Largest)), both("decimal 9"));
    }

    #[test]
    fn new_columns_need_different_columns_and_an_order_only_when_the_rule_does() {
        let reason = |change: &dyn Fn(&mut Action)| {
            let mut action = pivot(13, None);
            change(&mut action);
            match check(&recipe(vec![action])) {
                Ok(checked) => checked.broken.first().map(|fault| fault.reason),
                Err(faults) => faults.first().map(|fault| fault.reason),
            }
        };
        // A text can be a value, but nobody can add texts.
        assert_eq!(reason(&|_| ()), None);
        assert_eq!(reason(&|step| *step = pivot(13, Some(Summary::Last))), None);
        for what in [Summary::Sum, Summary::Average, Summary::Largest] {
            let found = reason(&|step| *step = pivot(13, Some(what)));
            assert_eq!(found, Some(Reason::Type), "{what:?}");
        }
        for value in [11, 12] {
            let found = reason(&|step| *step = pivot(value, None));
            assert_eq!(found, Some(Reason::List));
        }
        let without = |keys: bool| {
            reason(&|step| {
                if let Action::Pivot { columns, to, .. } = step {
                    if keys {
                        columns.clear();
                    } else {
                        to.clear();
                    }
                }
            })
        };
        assert_eq!(without(true), Some(Reason::List));
        assert_eq!(without(false), Some(Reason::List));
    }

    #[test]
    fn each_new_column_has_its_own_value() {
        let days = |texts: Option<&[&str]>| {
            let recipe = recipe(vec![typed(12, 2), pivot(13, None)]);
            let mut private = Private::default();
            if let Some(texts) = texts {
                let texts = texts.iter().map(|&text| text.to_owned()).collect();
                private.values.insert(ValueId(1), Value::Texts(texts));
            }
            let checked = check_with(&recipe, &private).expect("the recipe has no faults");
            checked.broken.first().map(|fault| fault.reason)
        };
        assert_eq!(days(Some(&["1.5", "-2"])), None);
        assert_eq!(days(None), Some(Reason::NoValues));
        let wrong: [&[&str]; 6] = [
            &["1.5"],
            &["1.5", "2", "3"],
            &["2", "2"],
            &["2", "two"],
            // The same number has one text only.
            &["1.50", "2"],
            &["", "2"],
        ];
        for texts in wrong {
            assert_eq!(days(Some(texts)), Some(Reason::Value), "{texts:?}");
        }
    }

    #[test]
    fn new_columns_go_when_one_of_their_columns_goes() {
        let mut recipe = recipe(vec![
            Action::Copy {
                column: ColumnId(13),
                to: new(60, "copy"),
            },
            pivot(60, None),
            filter(50),
        ]);
        recipe.remove_step(TABLE, StepId(40)).unwrap();
        assert!(recipe.tables[0].steps.is_empty());
    }
}
