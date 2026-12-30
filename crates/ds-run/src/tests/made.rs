//! The types of the columns that steps make.

use super::Test;
use crate::RunError;
use crate::made::{propose, settle_like, study};
use crate::propose::ColumnStudy;
use ds_recipe::check::check;
use ds_recipe::ids::{ColumnId, StepId, TableId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::reading::date::DateFormat;
use ds_recipe::recipe::{Action, Misfits, NewColumn, Separator, Side, Step, TypeChoice};

const PIECES: &str = "\
Pieza;Datos
A;31/01/2026 1.234,50 €
B;15/02/2026 7,25 €
C;28/02/2026 12,00 €
";

const FIRST: ColumnId = ColumnId(900);
const REST: ColumnId = ColumnId(901);

fn cut(column: ColumnId, from: Side) -> Action {
    let new = |id, name: &str| NewColumn {
        id,
        name: name.to_owned(),
    };
    Action::Cut {
        column,
        at: Separator::Space,
        from,
        to: vec![new(FIRST, "Fecha"), new(REST, "Precio")],
    }
}

/// A table whose second column is cut into a date and a price.
struct Pieces {
    test: Test,
    table: TableId,
    column: ColumnId,
    step: StepId,
}

impl Pieces {
    fn new() -> Self {
        let mut test = Test::new();
        let table = test.add_file("piezas.csv", PIECES)[0];
        test.recipe.next_id = 1000;
        let column = test.columns()[1].0;
        let step = test.recipe.add_step(table, cut(column, Side::Start));
        Self {
            step: step.unwrap(),
            test,
            table,
            column,
        }
    }

    fn study(&self) -> Vec<(ColumnId, ColumnStudy)> {
        let test = &self.test;
        let checked = check(&test.recipe).unwrap();
        let areas = test.areas(&mut test.open("piezas.csv", PIECES));
        let decisions = (&test.recipe, &checked, &test.private);
        let place = self.steps().iter().position(|step| step.id == self.step);
        let place = (self.table, place.unwrap());
        study(&test.work, decisions, &areas, place, 2026).unwrap()
    }

    /// Writes the types, as the app does after it studied the columns.
    fn propose(&mut self, before: &[(ColumnId, ColumnStudy)], now: &[(ColumnId, ColumnStudy)]) {
        let values = &mut self.test.private.values;
        let mut keep = |value: Value| -> Result<ValueId, RunError> {
            let id = ValueId(values.len() as u64 + 1);
            values.insert(id, value);
            Ok(id)
        };
        for (at, (column, study)) in now.iter().enumerate() {
            let before = before.get(at).map(|(_, study)| &study.guess);
            let recipe = &mut self.test.recipe;
            propose(recipe, &mut keep, self.table, *column, before, &study.guess).unwrap();
        }
        assert!(check(&self.test.recipe).unwrap().broken.is_empty());
    }

    fn steps(&self) -> &[Step] {
        &self.test.recipe.tables[0].steps
    }

    /// The type of a column, and whether it is a question. There is never a second one.
    fn kind(&self, wanted: ColumnId) -> (&TypeChoice, bool) {
        let mut types = self.steps().iter().filter_map(|step| match &step.action {
            Action::SetType { column, to, .. } if *column == wanted => Some((to, step.open)),
            _ => None,
        });
        let kind = types
            .next()
            .unwrap_or_else(|| panic!("{wanted}: {:?}", self.study()));
        assert!(types.next().is_none());
        kind
    }
}

#[test]
fn new_columns_get_the_type_that_their_values_show() {
    let mut pieces = Pieces::new();
    let studied = pieces.study();
    // The second time the answer comes from the working data.
    assert_eq!(pieces.study(), studied);
    pieces.propose(&[], &studied);
    let (date, open) = pieces.kind(FIRST);
    assert!(!open);
    assert!(matches!(date, TypeChoice::Date { formats, .. } if *formats == [DateFormat::DayFirst]));
    let (price, _) = pieces.kind(REST);
    assert!(
        matches!(price, TypeChoice::Decimal { scale: 2, .. }),
        "{price:?}"
    );
    let file = &mut pieces.test.open("piezas.csv", PIECES);
    let (count, rows) = pieces.test.run(pieces.table, file);
    assert_eq!(count.saved, 3);
    let cells: Vec<_> = rows[0].iter().flatten().map(String::as_str).collect();
    assert!(cells.contains(&"2026-01-31"), "{cells:?}");
    assert!(cells.contains(&"1234.50"), "{cells:?}");
}

#[test]
fn a_proposal_follows_the_step_and_a_choice_of_a_person_becomes_a_question() {
    let mut pieces = Pieces::new();
    let before = pieces.study();
    pieces.propose(&[], &before);
    // From the end, the first new column has the date and the number.
    let change = |pieces: &mut Pieces, side| {
        let action = cut(pieces.column, side);
        let recipe = &mut pieces.test.recipe;
        recipe
            .change_step(pieces.table, pieces.step, action)
            .unwrap();
        pieces.study()
    };
    let now = change(&mut pieces, Side::End);
    pieces.propose(&before, &now);
    // A text needs no step.
    let is_type = |step: &Step| matches!(step.action, Action::SetType { column: FIRST, .. });
    assert!(!pieces.steps().iter().any(is_type));

    let back = change(&mut pieces, Side::Start);
    pieces.propose(&now, &back);
    let own = TypeChoice::Date {
        formats: vec![DateFormat::MonthFirst],
        short_years: None,
    };
    let recipe = &mut pieces.test.recipe;
    recipe
        .set_type(pieces.table, FIRST, own.clone(), Misfits::SetAside)
        .unwrap();
    // The same values do not ask again.
    pieces.propose(&back, &back);
    assert_eq!(pieces.kind(FIRST), (&own, false));
    let now = change(&mut pieces, Side::End);
    pieces.propose(&back, &now);
    assert_eq!(pieces.kind(FIRST), (&own, true));
}

#[test]
fn rows_of_another_file_ask_about_the_dates_that_a_step_makes() {
    let mut pieces = Pieces::new();
    let studied = pieces.study();
    pieces.propose(&[], &studied);
    assert!(!pieces.kind(FIRST).1);
    let text = "Pieza;Datos\nD;03/04/2026 5,50 €\nE;05/04/2026 6,75 €\nF;06/04/2026 8,00 €\n";
    pieces.test.join(text, Some(pieces.table), None);
    assert!(pieces.kind(FIRST).1);
    assert!(pieces.kind(REST).1);
}

#[test]
fn a_column_without_values_gets_the_type_of_the_columns_beside_it() {
    let mut test = Test::new();
    let text = "Producto;Enero;Febrero\nSal;1,50;\nPan;4,00;\nMiel;2,25;\n";
    let table = test.add_file("ventas.csv", text)[0];
    let columns: Vec<ColumnId> = test.columns().iter().map(|column| column.0).collect();
    let type_of = |test: &Test, column: ColumnId| {
        let mut steps = test.recipe.tables[0].steps.iter();
        steps.find_map(|step| match &step.action {
            Action::SetType {
                column: own, to, ..
            } if *own == column => Some(to.clone()),
            _ => None,
        })
    };
    assert_eq!(type_of(&test, columns[2]), None);
    // Without a type beside it, nothing changes.
    settle_like(&mut test.recipe, table, &columns[2..], &columns[..1]).unwrap();
    assert_eq!(type_of(&test, columns[2]), None);
    settle_like(&mut test.recipe, table, &columns[2..], &columns[1..]).unwrap();
    assert!(type_of(&test, columns[1]).is_some());
    assert_eq!(type_of(&test, columns[2]), type_of(&test, columns[1]));
    assert_eq!(type_of(&test, columns[0]), None);
}
