//! Steps over source tables, from the raw cells to the final rows.

mod borders;
mod duplicates;
mod formulas;
mod lookup;
mod made;
mod relations;
mod rules;
mod shares;
mod splits;

use crate::EngineError;
use crate::export::{marked, texts};
use crate::fit::{fit, with_state};
use crate::lookup::Finished;
use crate::preview::page;
use crate::rows::{Problem, Reason, Rows, alike, finish, order, reasons, rows, taken, taken_by};
use crate::source::{Shape, SourceRow, SourceWriter};
use crate::table::{Part, Plan};
use crate::work::tests::Temporary;
use ds_recipe::about::About;
use ds_recipe::cells::State;
use ds_recipe::check::{Checked, ColumnType, check};
use ds_recipe::ids::{AreaId, ColumnId, ProjectId, SourceId, StepId, TableId, ValueId};
use ds_recipe::private::{Private, Value};
use ds_recipe::reading::Stored;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{
    Action, Area, AreaColumn, Condition, Existing, FileFormat, Input, InputColumn, Misfits, Recipe,
    RowChoice, RowChoices, Source, Step, Table, TypeChoice,
};
use ds_recipe::rows::RowKind;
use std::collections::BTreeMap;

const TABLE: TableId = TableId(1);
const NAME: ColumnId = ColumnId(20);
const AMOUNT: ColumnId = ColumnId(21);
const HOSTILE: &str = "x'); DROP TABLE \"s_0\"; --\u{0} ñ";

/// One table with a name and an amount from some files. The second file does not have the name.
struct Test {
    recipe: Recipe,
    private: Private,
    checked: Checked,
    /// The finished tables that a step can read.
    others: BTreeMap<TableId, Finished>,
    data: Temporary,
}

type Cells<'a> = &'a [(RowKind, bool, &'a str, &'a str, Stored)];

impl Test {
    fn new(files: &[Cells<'_>], actions: Vec<Action>, values: Vec<Value>) -> Self {
        let area = |file: u32| Area {
            id: AreaId(100 + file),
            sheet: None,
            header_rows: 1,
            columns: (0..2)
                .map(|column| {
                    AreaColumn::new(ColumnId(200 + file * 10 + column), format!("h{column}"))
                })
                .collect(),
            rows: RowChoices {
                hidden_rows: RowChoice::SetAside,
                doubtful_totals: RowChoice::Remove,
                single_cells: RowChoice::Keep,
            },
            file: None,
            open: Vec::new(),
            ignored: Vec::new(),
            positions: Vec::new(),
        };
        let count = u32::try_from(files.len()).unwrap();
        let mut recipe = Recipe::new(ProjectId(1), "Test".to_owned());
        recipe.next_id = 1000;
        for file in 0..count {
            recipe.sources.push(Source {
                id: SourceId(50 + file),
                name: format!("File {file}"),
                format: FileFormat::Book {},
                folder: false,
                areas: vec![area(file)],
            });
        }
        let input = |id, name: &str, column| InputColumn {
            id,
            name: name.to_owned(),
            from: (0..count)
                .map(|file| ColumnId(200 + file * 10 + column))
                .collect(),
        };
        recipe.tables.push(Table {
            id: TABLE,
            name: "People".to_owned(),
            input: Input::Areas {
                areas: (0..count).map(|file| AreaId(100 + file)).collect(),
                columns: vec![input(NAME, "name", 0), input(AMOUNT, "amount", 1)],
            },
            steps: (300..)
                .zip(actions)
                .map(|(id, action)| Step {
                    id: StepId(id),
                    off: false,
                    open: false,
                    action,
                })
                .collect(),
            key: None,
            required: Vec::new(),
            notes: Vec::new(),
            refused: Vec::new(),
            existing: Existing::default(),
            about: About::default(),
        });
        let private = Private {
            values: (1..).map(ValueId).zip(values).collect(),
            ..Private::default()
        };
        let data = Temporary::new();
        for (file, rows) in files.iter().enumerate() {
            let shape = Shape {
                columns: 2,
                with_stored: true,
            };
            let mut writer = SourceWriter::new(data.get(), &format!("s_{file}"), shape).unwrap();
            for (line, (kind, hidden, name, amount, stored)) in (2..).zip(*rows) {
                let row = SourceRow {
                    line,
                    kind: *kind,
                    hidden: *hidden,
                    extra: None,
                };
                writer
                    .add(row, [(*name, Stored::Text), (*amount, *stored)])
                    .unwrap();
            }
            writer.finish().unwrap();
        }
        Self {
            checked: check(&recipe).unwrap(),
            recipe,
            private,
            others: BTreeMap::new(),
            data,
        }
    }

    fn plan(&self) -> Plan<'_> {
        let files = match &self.recipe.tables[0].input {
            Input::Areas { areas, .. } => areas.len(),
            Input::Split { .. } => 0,
        };
        let sources = self.recipe.sources.iter().take(files);
        let parts = (0..).zip(sources).map(|(file, source)| {
            let name = (file == 0).then_some((ColumnId(200), 0));
            let amount = (ColumnId(201 + file * 10), 1);
            Part {
                source: format!("s_{file}"),
                shape: Shape {
                    columns: 2,
                    with_stored: true,
                },
                area: &source.areas[0],
                places: name.into_iter().chain([amount]).collect::<BTreeMap<_, _>>(),
            }
        });
        Plan {
            table: &self.recipe.tables[0],
            states: &self.checked.tables[&TABLE],
            private: &self.private,
            parts: parts.collect(),
            others: self.others.clone(),
        }
    }

    fn rows(&self) -> Rows {
        self.try_rows().unwrap()
    }

    fn try_rows(&self) -> Result<Rows, Problem> {
        rows(
            self.data.get(),
            &self.plan(),
            self.recipe.tables[0].steps.len(),
        )
    }

    /// The names of the rows after some steps, with `-` for an empty one.
    fn names(&self, steps: usize) -> Vec<String> {
        let (plan, rows) = (self.plan(), self.rows());
        let order = order(self.data.get(), &plan, &rows, steps).unwrap();
        let page = page(self.data.get(), &plan, &order, steps, 0..100, &[NAME]).unwrap();
        assert_eq!(page.len() as u64, order.rows);
        page.into_iter()
            .map(|mut row| row.cells.remove(0).text.unwrap_or_else(|| "-".to_owned()))
            .collect()
    }
}

/// The empty cells of each row about which the files say nothing.
fn marks(work: &crate::Work, table: &str, kinds: &[ColumnType]) -> Vec<String> {
    let mut found = Vec::new();
    marked::<EngineError>(work, table, kinds, |cells, marks| {
        assert_eq!(cells.len(), kinds.len());
        found.push(marks.unwrap_or("-").to_owned());
        Ok(())
    })
    .unwrap();
    found
}

#[test]
fn a_blank_cell_is_not_the_same_as_a_cell_that_nobody_knows() {
    let test = Test::new(
        &[PEOPLE, &[(DATA, false, "", "5", Stored::Text)]],
        vec![amounts(Misfits::Empty)],
        Vec::new(),
    );
    let table = finish(test.data.get(), &test.plan(), &test.rows()).unwrap();
    let kinds = [ColumnType::Text, ColumnType::Decimal { scale: 2 }];
    // The amount of Juan is not a number, and the second file does not have names.
    let expected = ["-", "-", "-", "-", ",1,", "-", ",0,"];
    assert_eq!(marks(test.data.get(), &table, &kinds), expected);
}

const DATA: RowKind = RowKind::Data;

fn filter(keep: bool, condition: Condition) -> Action {
    Action::Filter { keep, condition }
}

fn amounts(misfits: Misfits) -> Action {
    Action::SetType {
        column: AMOUNT,
        to: TypeChoice::Decimal {
            mark: Mark::Comma,
            scale: 2,
            unit: None,
        },
        misfits,
    }
}

const PEOPLE: Cells<'static> = &[
    (DATA, false, "Ana", "1.234,50", Stored::Text),
    (DATA, false, "Luis", "1234.5", Stored::Number),
    (DATA, false, "", "7", Stored::Text),
    (DATA, false, "Eva", "", Stored::Text),
    (DATA, false, "Juan", "doce", Stored::Text),
    (DATA, true, "Hidden", "1", Stored::Text),
    (RowKind::Total, false, "Total", "9", Stored::Number),
    (DATA, false, HOSTILE, "10,01", Stored::Text),
];

#[test]
fn every_row_has_one_fate_and_the_final_table_has_the_others() {
    let test = Test::new(
        &[PEOPLE, &[(DATA, false, "", "5", Stored::Text)]],
        vec![amounts(Misfits::SetAside)],
        Vec::new(),
    );
    let rows = test.rows();
    let misfit = Reason::Misfit(StepId(300), Misfits::SetAside);
    let expected = [
        (Reason::Read(RowChoice::Remove), 1),
        (Reason::Read(RowChoice::SetAside), 1),
        (misfit, 1),
    ];
    assert_eq!(
        (rows.reasons.as_slice(), rows.kept, rows.all()),
        (expected.as_slice(), 6, 9)
    );
    let table = finish(test.data.get(), &test.plan(), &rows).unwrap();
    let mut found: Vec<Vec<Option<String>>> = Vec::new();
    let kinds = [ColumnType::Text, ColumnType::Decimal { scale: 2 }];
    texts::<EngineError>(test.data.get(), &table, &kinds, |row| {
        found.push(row.iter().map(|text| text.map(str::to_owned)).collect());
        Ok(())
    })
    .unwrap();
    let expected: [[Option<&str>; 2]; 6] = [
        [Some("Ana"), Some("1234.50")],
        [Some("Luis"), Some("1234.50")],
        [None, Some("7.00")],
        [Some("Eva"), None],
        [Some(HOSTILE), Some("10.01")],
        [None, Some("5.00")],
    ];
    let expected = expected.map(|row| row.map(|text| text.map(str::to_owned)).to_vec());
    assert_eq!(found, expected);
    // The row that waits can be opened, and shows the text of the file.
    let aside = taken(test.data.get(), &rows, misfit).unwrap();
    let page = page(
        test.data.get(),
        &test.plan(),
        &aside,
        1,
        0..10,
        &[NAME, AMOUNT],
    )
    .unwrap();
    assert_eq!((page.len(), page[0].line), (1, 6));
    assert_eq!(page[0].cells[1].state, Some(State::Misfit));
    assert_eq!(page[0].cells[1].text.as_deref(), Some("doce"));
}

#[test]
fn a_filter_is_true_or_false_also_for_an_empty_cell() {
    let list = || Condition::OneOf {
        column: NAME,
        values: ValueId(1),
    };
    let not = || Condition::NotOneOf {
        column: NAME,
        values: ValueId(1),
    };
    let values = || vec![Value::Texts(vec!["Ana".to_owned(), HOSTILE.to_owned()])];
    let names =
        |keep, condition| Test::new(&[PEOPLE], vec![filter(keep, condition)], values()).names(1);
    let others = ["Luis", "-", "Eva", "Juan"];
    assert_eq!(names(true, list()), ["Ana", HOSTILE]);
    assert_eq!(names(false, list()), others);
    assert_eq!(names(true, not()), others);
    assert_eq!(names(false, not()), ["Ana", HOSTILE]);
    assert_eq!(names(true, Condition::Empty { column: NAME }), ["-"]);
    assert_eq!(names(false, Condition::NotEmpty { column: NAME }), ["-"]);
}

#[test]
fn rows_with_the_same_values_stand_together() {
    const ROWS: Cells<'static> = &[
        (DATA, false, "Ana", "1", Stored::Text),
        (DATA, false, "Luis", "2", Stored::Text),
        (DATA, false, "Eva", "3", Stored::Text),
        (DATA, false, "", "4", Stored::Text),
        (DATA, false, "Luis", "5", Stored::Text),
        (DATA, false, "", "4", Stored::Text),
        (DATA, false, "Ana", "2", Stored::Text),
    ];
    let test = Test::new(&[ROWS], vec![amounts(Misfits::SetAside)], Vec::new());
    let (work, plan, rows) = (test.data.get(), test.plan(), test.rows());
    let finished = finish(work, &plan, &rows).unwrap();
    let same = |columns: &[usize]| {
        let order = alike(work, &rows, &finished, columns).unwrap();
        let page = page(work, &plan, &order, 1, 0..100, &[NAME, AMOUNT]).unwrap();
        assert_eq!(page.len() as u64, order.rows);
        let text = |cell: &Option<String>| cell.clone().unwrap_or_default();
        let line = |row: Vec<Option<String>>| row.iter().map(text).collect::<Vec<_>>().join(" ");
        page.into_iter()
            .map(|row| line(row.cells.into_iter().map(|cell| cell.text).collect()))
            .collect::<Vec<_>>()
    };
    // Rows without a value are not the same thing.
    assert_eq!(same(&[0]), ["Ana 1", "Ana 2", "Luis 2", "Luis 5"]);
    assert_eq!(same(&[1]), ["Luis 2", "Ana 2", " 4", " 4"]);
    assert_eq!(same(&[0, 1]), [""; 0]);
}

#[test]
fn a_limit_compares_numbers_and_a_text_compares_without_accents() {
    let least = Condition::AtLeast {
        column: AMOUNT,
        limit: ValueId(1),
    };
    let contains = Condition::Contains {
        column: NAME,
        text: ValueId(2),
    };
    let condition = Condition::Any {
        of: vec![least, contains],
    };
    let limit = |text: &str| vec![Value::Text(text.to_owned()), Value::Text("ÉV".to_owned())];
    let steps = || vec![amounts(Misfits::Empty), filter(true, condition.clone())];
    let test = Test::new(&[PEOPLE], steps(), limit("10.01"));
    assert_eq!(test.names(2), ["Ana", "Luis", "Eva", HOSTILE]);
    // The state before the filter still has all rows that were read.
    assert_eq!(test.names(1).len(), 6);
    // The engine would round this limit to 10.01 or 10.00 in silence.
    for wrong in ["10.005", "ten", ""] {
        let test = Test::new(&[PEOPLE], steps(), limit(wrong));
        let problem = test.try_rows().unwrap_err();
        assert_eq!(problem, Problem::Value(StepId(301)));
    }
}

#[test]
fn a_step_without_its_values_stops() {
    let missing = Action::Missing {
        column: NAME,
        words: ValueId(1),
    };
    let mut test = Test::new(
        &[PEOPLE],
        vec![missing],
        vec![Value::Texts(vec!["Ana".to_owned()])],
    );
    assert_eq!(test.names(1)[0], "-");
    test.private.values.clear();
    test.recipe.tables[0].required = vec![NAME];
    let problem = test.try_rows().unwrap_err();
    assert_eq!(problem, Problem::NeedsValues(StepId(300)));
}

#[test]
fn a_row_without_a_required_value_waits() {
    let mut test = Test::new(
        &[PEOPLE, &[(DATA, false, "", "5", Stored::Text)]],
        Vec::new(),
        Vec::new(),
    );
    test.recipe.tables[0].required = vec![NAME];
    let rows = test.rows();
    // One name is empty, and the second file has no names.
    assert_eq!(rows.reasons.last(), Some(&(Reason::Required(NAME), 2)));
    assert_eq!(rows.kept, 5);
}

#[test]
fn the_rows_of_a_new_file_are_there_before_any_value_is_converted() {
    let mut test = Test::new(&[PEOPLE], vec![amounts(Misfits::SetAside)], Vec::new());
    test.recipe.tables[0].required = vec![NAME];
    let rows = rows(test.data.get(), &test.plan(), 0).unwrap();
    // Only the decisions about reading count: the total and the hidden row are out.
    assert_eq!((rows.kept, rows.all()), (6, 8));
    let tables = test.data.get().tables().unwrap();
    assert!(!tables.iter().any(|table| table.starts_with("v_")));
}

#[test]
fn the_cells_of_a_column_are_counted_again_only_after_a_change_of_it() {
    let files: [Cells<'_>; 2] = [PEOPLE, &[(DATA, false, "", "5", Stored::Text)]];
    let actions = || vec![amounts(Misfits::Empty)];
    let fits = |test: &Test| fit(test.data.get(), &test.plan(), &test.rows()).unwrap();
    let words = || vec![Value::Texts(vec!["Luis".to_owned()])];
    let mut test = Test::new(&files, actions(), words());
    let first = fits(&test);
    assert_eq!(fits(&test), first);
    let mut both = actions();
    both.push(Action::Missing {
        column: NAME,
        words: ValueId(1),
    });
    let fresh = Test::new(&files, both, words());
    test.recipe = fresh.recipe.clone();
    test.checked = check(&test.recipe).unwrap();
    let second = fits(&test);
    assert_ne!(second, first);
    assert_eq!(second, fits(&fresh));
}

#[test]
fn the_same_decisions_use_the_same_tables() {
    let test = Test::new(&[PEOPLE], vec![amounts(Misfits::SetAside)], Vec::new());
    let first = test.rows();
    let tables = test.data.get().tables().unwrap();
    assert_eq!(test.rows(), first);
    assert_eq!(test.data.get().tables().unwrap(), tables);
}

#[test]
fn each_column_says_what_its_cells_are_and_opens_them() {
    let test = Test::new(
        &[PEOPLE, &[(DATA, false, "", "5", Stored::Text)]],
        vec![
            amounts(Misfits::SetAside),
            filter(
                false,
                Condition::Contains {
                    column: NAME,
                    text: ValueId(1),
                },
            ),
        ],
        vec![Value::Text("luis".to_owned())],
    );
    let (work, plan, rows) = (test.data.get(), test.plan(), test.rows());
    let fits = fit(work, &plan, &rows).unwrap();
    let states = |column| fits.iter().find(|fit| fit.column == column).unwrap().states;
    // Neither the total, the hidden row nor the filtered one counts. The row that waits does.
    // The second file does not have the name, and that is not an empty cell of the file.
    assert_eq!(states(NAME), [1, 1, 4, 0, 0]);
    assert_eq!(states(AMOUNT), [1, 0, 4, 1, 0]);
    let all = order(work, &plan, &rows, 0).unwrap();
    let steps = |range| {
        let ends = reasons(work, &rows, &all, range).unwrap();
        let steps = ends.into_iter().map(|end| end.and_then(Reason::step));
        steps
            .map(|step| step.map(|step| step.0))
            .collect::<Vec<_>>()
    };
    // Ana, Luis, the row without a name, Eva, Juan, the hostile one and the second file.
    let ends = [None, Some(301), None, None, Some(300), None, None];
    assert_eq!(steps(0..100), ends);
    assert_eq!(steps(1..5), ends[1..5]);
    let taken = taken_by(work, &rows, StepId(301)).unwrap();
    assert_eq!(taken.rows, 1);
    let missing = with_state(work, &plan, &rows, NAME, &[State::Blank, State::Emptied]).unwrap();
    let page = page(work, &plan, &missing, 2, 0..10, &[AMOUNT]).unwrap();
    let texts: Vec<_> = page
        .iter()
        .map(|row| row.cells[0].text.as_deref())
        .collect();
    assert_eq!((texts, missing.rows), (vec![Some("7"), Some("5")], 2));
}
