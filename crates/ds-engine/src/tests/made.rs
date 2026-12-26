//! Steps that make a column from others, or give an empty cell the value from above.

use super::{AMOUNT, Cells, DATA, HOSTILE, NAME, PEOPLE, Test, amounts, filter};
use crate::EngineError;
use crate::column::results;
use crate::export::texts;
use crate::fit::changed;
use crate::preview::{cell, page, whole};
use crate::rows::{Problem, Reason, finish, order, rows};
use crate::source::Shape;
use ds_recipe::check::limits;
use ds_recipe::ids::{ColumnId, StepId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::program::Program;
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{
    Action, Clean, Condition, Misfits, NewColumn, RowChoice, RowChoices, Separator, Side,
    TypeChoice,
};
use ds_recipe::rows::RowKind;

const FIRST: ColumnId = ColumnId(40);
const SECOND: ColumnId = ColumnId(41);

fn new(id: ColumnId) -> NewColumn {
    NewColumn {
        id,
        name: format!("new {}", id.0),
    }
}

fn text(column: ColumnId) -> Action {
    Action::SetType {
        column,
        to: TypeChoice::Text {},
        misfits: Misfits::SetAside,
    }
}

pub(super) fn fill() -> Action {
    Action::Fill {
        columns: vec![NAME],
    }
}

impl Test {
    /// The final table, with `-` for an empty cell.
    pub(super) fn result(&self) -> Vec<String> {
        let (plan, rows) = (self.plan(), self.rows());
        let table = finish(self.data.get(), &plan, &rows).unwrap();
        let kinds: Vec<_> = plan.states.last.iter().map(|column| column.kind).collect();
        let mut found = Vec::new();
        texts::<EngineError>(self.data.get(), &table, &kinds, |row| {
            let row: Vec<&str> = row.iter().map(|text| text.unwrap_or("-")).collect();
            found.push(row.join("|"));
            Ok(())
        })
        .unwrap();
        found
    }
}

/// Groups where only the first row has the name.
const GROUPS: Cells<'static> = &[
    (DATA, false, "North", "1", Stored::Text),
    (DATA, false, "", "2", Stored::Text),
    (DATA, false, "South", "doce", Stored::Text),
    (DATA, false, "", "4", Stored::Text),
    (DATA, false, "West", "600", Stored::Text),
    (DATA, false, "", "7", Stored::Text),
    (RowKind::Total, false, "Total", "9", Stored::Text),
    (DATA, false, "", "8", Stored::Text),
    (DATA, true, "East", "1", Stored::Text),
    (DATA, false, "", "3", Stored::Text),
    (RowKind::DoubtfulTotal, false, "Sum", "5", Stored::Text),
    (DATA, false, "", "6", Stored::Text),
];

#[test]
fn a_group_keeps_its_name_when_its_first_row_is_not_in_the_result() {
    let large = Condition::AtLeast {
        column: AMOUNT,
        limit: ValueId(1),
    };
    let steps = vec![fill(), amounts(Misfits::SetAside), filter(false, large)];
    let second: Cells<'_> = &[(DATA, false, "", "9", Stored::Text)];
    let test = Test::new(
        &[GROUPS, second],
        steps,
        vec![Value::Text("100".to_owned())],
    );
    // A value never passes a row that is perhaps a total, and never goes to the next file.
    let expected = [
        "North|1.00",
        "North|2.00",
        "South|4.00",
        "West|7.00",
        "West|8.00",
        "East|3.00",
        "-|6.00",
        "-|9.00",
    ];
    assert_eq!(test.result(), expected);
}

#[test]
fn a_row_that_a_person_keeps_as_data_gives_its_value() {
    let mut test = Test::new(&[GROUPS], vec![fill()], Vec::new());
    let before = test.names(1);
    assert_eq!(before.last().map(String::as_str), Some("-"));
    test.recipe.sources[0].areas[0].rows = RowChoices {
        doubtful_totals: RowChoice::Keep,
        ..test.recipe.sources[0].areas[0].rows
    };
    let names = test.names(1);
    assert_eq!(names[names.len() - 2..], ["Sum", "Sum"]);
}

#[test]
fn a_filled_column_waits_in_a_page_until_it_is_ready() {
    let test = Test::new(&[GROUPS], vec![fill()], Vec::new());
    let (work, plan) = (test.data.get(), test.plan());
    let early = rows(work, &plan, 0).unwrap();
    let early = order(work, &plan, &early, 0).unwrap();
    let look = || page(work, &plan, &early, 1, 1..2, &[NAME, AMOUNT]).unwrap();
    let waits = look();
    assert_eq!(
        (waits[0].cells[0].state, &waits[0].cells[0].text),
        (None, &None)
    );
    assert_eq!(waits[0].cells[1].text.as_deref(), Some("2"));
    let problem = cell(work, &plan, &early, 1, 1, NAME).unwrap_err();
    assert_eq!(problem, Problem::Waits);
    let problem = whole(work, &plan, &early, 1, 1..2, &[NAME]).unwrap_err();
    assert_eq!(problem, Problem::Waits);
    test.rows();
    assert_eq!(look()[0].cells[0].text.as_deref(), Some("North"));
    let read = cell(work, &plan, &early, 1, 1, NAME).unwrap();
    assert_eq!(read.0.as_deref(), Some("North"));
}

#[test]
fn new_columns_come_from_the_columns_that_the_person_sees() {
    let copy = Action::Copy {
        column: AMOUNT,
        to: new(FIRST),
    };
    let join = Action::Join {
        columns: vec![NAME, FIRST],
        between: Separator::Dash,
        to: new(SECOND),
    };
    let steps = vec![
        copy,
        amounts(Misfits::Empty),
        text(NAME),
        text(FIRST),
        join,
        text(SECOND),
    ];
    let test = Test::new(
        &[PEOPLE, &[(DATA, false, "", "5", Stored::Text)]],
        steps,
        Vec::new(),
    );
    let found = test.result();
    // The copy has the text of the file, and the type of the first column does not touch it.
    assert!(found[0].contains("1.234,50") && found[0].contains("1234.50"));
    let last = |row: &str| row.rsplit('|').next().map(str::to_owned);
    assert_eq!(last(&found[0]).as_deref(), Some("Ana-1.234,50"));
    // A part without a value leaves no mark behind.
    assert_eq!(last(&found[2]).as_deref(), Some("7"));
    assert_eq!(last(&found[3]).as_deref(), Some("Eva"));
    assert!(
        found
            .iter()
            .any(|row| row.contains(&format!("{HOSTILE}-10,01")))
    );
}

#[test]
fn a_text_becomes_several_columns() {
    let names: Cells<'_> = &[
        (DATA, false, "Ana López Ruiz", "1", Stored::Text),
        (DATA, false, "Luis", "2", Stored::Text),
        (DATA, false, "", "3", Stored::Text),
    ];
    let cut = |from| Action::Cut {
        column: NAME,
        at: Separator::Space,
        from,
        to: vec![new(FIRST), new(SECOND)],
    };
    let result = |from| Test::new(&[names], vec![cut(from)], Vec::new()).result();
    let expected = [
        "Ana López Ruiz|Ana|López Ruiz|1",
        "Luis|Luis|-|2",
        "-|-|-|3",
    ];
    assert_eq!(result(Side::Start), expected);
    let expected = [
        "Ana López Ruiz|Ana López|Ruiz|1",
        "Luis|-|Luis|2",
        "-|-|-|3",
    ];
    assert_eq!(result(Side::End), expected);
}

#[test]
fn a_text_that_is_too_long_together_waits() {
    let long = "x".repeat(limits::CELL - 2);
    let cells: Cells<'_> = &[
        (DATA, false, &long, "doce", Stored::Text),
        (DATA, false, "Ana", "1", Stored::Text),
    ];
    let join = Action::Join {
        columns: vec![NAME, AMOUNT],
        between: Separator::Space,
        to: new(FIRST),
    };
    let steps = vec![text(NAME), text(AMOUNT), join];
    let test = Test::new(&[cells], steps, Vec::new());
    let rows = test.rows();
    let misfit = Reason::Misfit(StepId(302), Misfits::SetAside);
    assert_eq!((rows.reasons.last(), rows.kept), (Some(&(misfit, 1)), 1));
    assert_eq!(test.result(), ["Ana|1|Ana 1"]);
}

#[test]
fn a_step_says_which_cells_it_changes() {
    let large = Condition::AtLeast {
        column: AMOUNT,
        limit: ValueId(1),
    };
    let missing = Action::Missing {
        column: AMOUNT,
        words: ValueId(2),
    };
    let steps = vec![
        missing,
        amounts(Misfits::Empty),
        filter(false, large),
        fill(),
    ];
    let values = vec![
        Value::Text("100".to_owned()),
        Value::Texts(vec!["doce".to_owned()]),
    ];
    let test = Test::new(&[GROUPS], steps, values);
    let (work, plan, rows) = (test.data.get(), test.plan(), test.rows());
    let step = |place| changed(work, &plan, &rows, place, &[NAME, AMOUNT]).unwrap();
    let (cells, words) = step(0);
    assert_eq!((cells, words.rows), (vec![(NAME, 0), (AMOUNT, 1)], 1));
    // The total, the hidden row and the row that the filter took before are not there any more. The value of the hidden
    // one still counts.
    let (cells, names) = step(3);
    assert_eq!((cells, names.rows), (vec![(NAME, 5), (AMOUNT, 0)], 5));
    let page = page(work, &plan, &names, 4, 0..10, &[NAME]).unwrap();
    let names: Vec<_> = page
        .iter()
        .filter_map(|row| row.cells[0].text.as_deref())
        .collect();
    assert_eq!(names, ["North", "South", "West", "West", "East"]);
}

#[test]
fn a_filled_column_can_be_changed_joined_and_filtered() {
    let upper = Action::Clean {
        columns: vec![NAME],
        how: Clean {
            case: Some(ds_recipe::recipe::Case::Upper),
            ..Clean::default()
        },
    };
    let join = Action::Join {
        columns: vec![NAME, AMOUNT],
        between: Separator::Nothing,
        to: new(FIRST),
    };
    let north = Condition::Contains {
        column: NAME,
        text: ValueId(1),
    };
    let steps = vec![
        fill(),
        upper,
        text(NAME),
        text(AMOUNT),
        join,
        filter(true, north),
    ];
    let test = Test::new(&[GROUPS], steps, vec![Value::Text("north".to_owned())]);
    assert_eq!(test.result(), ["NORTH|1|NORTH1", "NORTH|2|NORTH2"]);
}

#[test]
fn the_different_results_of_a_new_column_are_counted_without_its_rows() {
    let join = Action::Join {
        columns: vec![NAME, AMOUNT],
        between: Separator::Space,
        to: new(FIRST),
    };
    let steps = vec![fill(), text(NAME), text(AMOUNT), join];
    let cells: Cells<'_> = &[
        (DATA, false, "Ana", "1", Stored::Text),
        (DATA, false, "Ana", "1", Stored::Text),
        (DATA, false, "", "2", Stored::Text),
        (DATA, true, "Hidden", "3", Stored::Text),
    ];
    let test = Test::new(&[cells], steps, Vec::new());
    let table = &test.recipe.tables[0];
    let program = Program::of(&table.steps, FIRST, &Default::default(), &test.private).unwrap();
    let place = |column| [NAME, AMOUNT].iter().position(|known| *known == column);
    let shape = Shape {
        columns: 2,
        with_stored: true,
    };
    let choices = test.recipe.sources[0].areas[0].rows;
    let mut found = Vec::new();
    results(
        test.data.get(),
        "s_0",
        shape,
        choices,
        &[&program],
        place,
        |outcomes, rows| {
            let text = outcomes[0].text.as_deref();
            found.push((text.unwrap_or("-").to_owned(), rows));
        },
    )
    .unwrap();
    found.sort();
    // The value from above is not known here, so only the own values of a row are.
    assert_eq!(found, [("2".to_owned(), 1), ("Ana 1".to_owned(), 2)]);
}
