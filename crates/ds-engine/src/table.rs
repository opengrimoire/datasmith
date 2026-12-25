//! A table of the recipe over the source tables that feed it.

use crate::column::{SourceColumn, convert};
use crate::filter::Sql;
use crate::pages::{column as data_column, count};
use crate::rows::Problem;
use crate::source::Shape;
use crate::work::Work;
use crate::{EngineError, cache, quote};
use ds_recipe::cells::{Program, State};
use ds_recipe::check::{Column, ColumnType, States};
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::private::Private;
use ds_recipe::recipe::{Area, Input, Table};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// A source table that feeds a table of the recipe.
#[derive(Clone, Debug)]
pub struct Part<'a> {
    /// The name of the source table. It must say its content, because the names of later tables come from it.
    pub source: String,
    /// How it looks.
    pub shape: Shape,
    /// The table of the file in the recipe.
    pub area: &'a Area,
    /// The place in the source table of each column of the area that the file has.
    pub places: BTreeMap<ColumnId, usize>,
}

/// A table of the recipe with everything that decides its rows.
#[derive(Clone, Debug)]
pub struct Plan<'a> {
    /// The table.
    pub table: &'a Table,
    /// Its columns after each step.
    pub states: &'a States,
    /// The values of its steps.
    pub private: &'a Private,
    /// The source tables, in order.
    pub parts: Vec<Part<'a>>,
}

impl Plan<'_> {
    /// The program of a column with the first steps only.
    pub(crate) fn program(&self, column: ColumnId, steps: usize) -> Result<Program, Problem> {
        let steps = self.table.steps.get(..steps).unwrap_or(&self.table.steps);
        Program::of(steps, column, self.private).map_err(|missing| Problem::NeedsValues(missing.0))
    }

    /// The columns after the first steps.
    #[must_use]
    pub fn columns(&self, steps: usize) -> Cow<'_, [Column]> {
        self.states.after(self.table, steps)
    }

    /// The place of a column in a source table. `None` when that file does not have it.
    pub(crate) fn place(&self, part: &Part<'_>, column: ColumnId) -> Option<usize> {
        let Input::Areas { columns, .. } = &self.table.input else {
            return None;
        };
        let input = columns.iter().find(|input| input.id == column)?;
        input
            .from
            .iter()
            .find_map(|from| part.places.get(from).copied())
    }

    /// The number of steps up to a step, with it.
    #[must_use]
    pub fn steps_until(&self, step: StepId) -> Option<usize> {
        let place = self.table.steps.iter().position(|known| known.id == step)?;
        Some(place + 1)
    }
}

/// A cell in SQL.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    /// Its text, or nothing.
    pub(crate) value: Sql,
    /// The number of its [`State`].
    pub(crate) state: String,
    /// The type of its column.
    pub(crate) kind: ColumnType,
}

/// A column that a query needs after a program.
#[derive(Clone)]
struct Wanted<'a> {
    source: SourceColumn<'a>,
    program: Program,
    /// The name of its table, which says its content.
    table: String,
}

/// Collects the columns that a query over one part needs. It writes them only in [`prepare`], so that the complete work
/// is known before it starts.
pub(crate) struct Maker<'a, 'p> {
    work: &'a Work,
    plan: &'a Plan<'p>,
    part: &'a Part<'p>,
    /// Steps that count for the next cells.
    pub(crate) steps: usize,
    wanted: Vec<Wanted<'a>>,
}

impl<'a, 'p> Maker<'a, 'p> {
    pub(crate) const fn new(work: &'a Work, plan: &'a Plan<'p>, part: &'a Part<'p>) -> Self {
        Self {
            work,
            plan,
            part,
            steps: 0,
            wanted: Vec::new(),
        }
    }

    pub(crate) const fn work(&self) -> &'a Work {
        self.work
    }

    pub(crate) const fn area(&self) -> &'a Area {
        self.part.area
    }

    pub(crate) const fn private(&self) -> &'a Private {
        self.plan.private
    }

    /// The cell of a column after the steps that count now.
    pub(crate) fn cell(&mut self, column: ColumnId) -> Result<Cell, Problem> {
        let program = self.plan.program(column, self.steps)?;
        self.run(column, &program)
    }

    /// The same cell, as the answer if its text has a part.
    pub(crate) fn cell_contains(&mut self, column: ColumnId, part: &str) -> Result<Cell, Problem> {
        let program = self.plan.program(column, self.steps)?.contains(part);
        self.run(column, &program)
    }

    fn run(&mut self, column: ColumnId, program: &Program) -> Result<Cell, Problem> {
        let known = self.plan.columns(self.steps);
        let kind = known.iter().find(|known| known.id == column);
        let kind = kind.map(|known| known.kind).ok_or(EngineError::Query)?;
        let Some(place) = self.plan.place(self.part, column) else {
            let outcome = program.absent();
            let value = outcome.text.map_or_else(
                || Sql::from("CAST(NULL AS VARCHAR)".to_owned()),
                |text| Sql {
                    text: "CAST(? AS VARCHAR)".to_owned(),
                    values: vec![text.into_owned()],
                },
            );
            let state = outcome.state.number().to_string();
            return Ok(Cell { value, state, kind });
        };
        if program.keeps_all(!self.part.shape.with_stored) {
            let value = format!("s.{}", quote::name(&data_column(place)));
            let (blank, full) = (State::Blank.number(), State::Value.number());
            let state = format!("(CASE WHEN {value} IS NULL THEN {blank} ELSE {full} END)");
            let value = value.into();
            return Ok(Cell { value, state, kind });
        }
        let source = SourceColumn {
            table: &self.part.source,
            shape: self.part.shape,
            index: place,
        };
        let table = column_table(source, program)?;
        let index = self.wanted.iter().position(|known| known.table == table);
        let index = index.unwrap_or_else(|| {
            self.wanted.push(Wanted {
                source,
                program: program.clone(),
                table,
            });
            self.wanted.len() - 1
        });
        Ok(Cell {
            value: format!("v{index}.value").into(),
            state: format!("v{index}.state"),
            kind,
        })
    }

    /// The source table and the prepared columns side by side.
    ///
    /// All of them have the position as the place on the disk, which [`Work::keep`] proved, so this needs no search.
    pub(crate) fn from(&self) -> String {
        let mut from = format!("{} AS s", quote::name(&self.part.source));
        for (index, wanted) in self.wanted.iter().enumerate() {
            from.push_str(&format!(
                " POSITIONAL JOIN {} AS v{index}",
                quote::name(&wanted.table)
            ));
        }
        from
    }
}

/// The name of the table of a column after a program.
fn column_table(source: SourceColumn<'_>, program: &Program) -> Result<String, Problem> {
    let program = serde_json::to_vec(program).map_err(|_| EngineError::Query)?;
    let index = source.index.to_le_bytes();
    Ok(cache::name(
        "v",
        &[source.table.as_bytes(), &index, &program],
    ))
}

/// Writes the columns that some queries need and that are not there.
pub(crate) fn prepare(work: &Work, makers: &[Maker<'_, '_>]) -> Result<(), Problem> {
    let mut missing: Vec<&Wanted<'_>> = Vec::new();
    let mut cells = 0;
    for wanted in makers.iter().flat_map(|maker| &maker.wanted) {
        let known = missing.iter().any(|known| known.table == wanted.table);
        if !known && !work.has(&wanted.table)? {
            cells += count(work.connection(), wanted.source.table)?;
            missing.push(wanted);
        }
    }
    work.expect(cells);
    for wanted in missing {
        convert(work, wanted.source, &wanted.program, &wanted.table)?;
    }
    Ok(())
}
