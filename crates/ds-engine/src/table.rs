//! A table of the recipe over the source tables that feed it.

use crate::column::convert;
use crate::filter::Sql;
use crate::inputs::{Inputs, Need, Place, always};
use crate::lookup::Finished;
use crate::pages::{column as data_column, count};
use crate::rows::Problem;
use crate::source::{ABSENT, Shape, numbers, stored as data_stored};
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::cells::State;
use ds_recipe::check::{Column, ColumnType, States};
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_recipe::private::Private;
use ds_recipe::program::Program;
use ds_recipe::reading::Stored;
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
    /// The other tables that its steps read. A cell that needs one that is not here waits.
    pub others: BTreeMap<TableId, Finished>,
}

impl Plan<'_> {
    /// The program of a column with the first steps only.
    pub(crate) fn program(&self, column: ColumnId, steps: usize) -> Result<Program, Problem> {
        let steps = self.table.steps.get(..steps).unwrap_or(&self.table.steps);
        Program::of(steps, column, &self.states.found, self.private)
            .map_err(|missing| Problem::NeedsValues(missing.0))
    }

    /// The columns after the first steps.
    #[must_use]
    pub fn columns(&self, steps: usize) -> Cow<'_, [Column]> {
        self.states.after(self.table, steps)
    }

    /// True when the values of some columns need the kind that the file gave them, because they have no type yet.
    pub(crate) fn needs_stored(&self, columns: &[Column]) -> bool {
        self.parts.iter().any(|part| part.shape.with_stored)
            && columns.iter().any(|column| column.kind == ColumnType::Raw)
    }

    /// The place of a column in a source table. `None` when that file does not have it.
    #[must_use]
    pub fn place(&self, part: &Part<'_>, column: ColumnId) -> Option<usize> {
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
    /// How the file stored it. It is text for a column that has a type.
    pub(crate) stored: String,
    /// The type of its column.
    pub(crate) kind: ColumnType,
}

/// The kind of a cell that is only text, in SQL.
pub(crate) fn stored_text() -> String {
    format!("CAST({} AS UTINYINT)", Stored::Text.number())
}

/// Collects the columns that a query over one part needs. It writes them only in [`prepare`], so that the complete work
/// is known before it starts.
pub(crate) struct Maker<'a, 'p> {
    work: &'a Work,
    inputs: Inputs<'a, 'p>,
    /// Steps that count for the next cells.
    pub(crate) steps: usize,
    /// The names of the tables of the columns that the query reads.
    wanted: Vec<String>,
    /// Other tables with one row for each row of the source table.
    others: Vec<String>,
}

impl<'a, 'p> Maker<'a, 'p> {
    pub(crate) const fn new(work: &'a Work, plan: &'a Plan<'p>, part: &'a Part<'p>) -> Self {
        Self::of(Inputs::new(work, plan, part), 0)
    }

    /// Collects more columns, after some that are known.
    pub(crate) const fn of(inputs: Inputs<'a, 'p>, steps: usize) -> Self {
        Self {
            work: inputs.work,
            inputs,
            steps,
            wanted: Vec::new(),
            others: Vec::new(),
        }
    }

    /// Puts a table with one row for each row of the source table in the query, and gives its name there.
    pub(crate) fn beside(&mut self, table: &str) -> String {
        self.others.push(table.to_owned());
        format!("d{}", self.others.len() - 1)
    }

    pub(crate) const fn work(&self) -> &'a Work {
        self.work
    }

    /// The name of the source table.
    pub(crate) fn source(&self) -> &'a str {
        &self.inputs.part.source
    }

    pub(crate) fn inputs(self) -> Inputs<'a, 'p> {
        self.inputs
    }

    /// The name of the table with the partners for the step at a place, which looks in another table.
    pub(crate) fn partners(&mut self, place: usize) -> Result<String, Problem> {
        Ok(self.inputs.partners(place)?.table)
    }

    pub(crate) const fn area(&self) -> &'a Area {
        self.inputs.part.area
    }

    pub(crate) const fn private(&self) -> &'a Private {
        self.inputs.plan.private
    }

    /// The cell of a column after the steps that count now.
    pub(crate) fn cell(&mut self, column: ColumnId) -> Result<Cell, Problem> {
        let program = self.inputs.plan.program(column, self.steps)?;
        self.run(column, &program)
    }

    /// True when a column has no value in any row, because the file does not have what it needs.
    pub(crate) fn is_absent(&mut self, column: ColumnId) -> Result<bool, Problem> {
        let program = self.inputs.plan.program(column, self.steps)?;
        let places = self.inputs.places(&program)?;
        let always = always(&program, &places);
        Ok(always
            .is_some_and(|always| matches!(always.cell().state, State::Blank | State::Emptied)))
    }

    /// A condition for the rows of a folder whose file does not have what a column needs. Nothing for a column that is in
    /// every file, or that needs more than its own row.
    pub(crate) fn absence(&mut self, column: ColumnId) -> Result<Option<Sql>, Problem> {
        if self.area().file.is_none() {
            return Ok(None);
        }
        let program = self.inputs.plan.program(column, self.steps)?;
        let mut needed = Vec::new();
        for place in self.inputs.places(&program)? {
            match place {
                Place::Always(_) => {}
                Place::Column(index) => needed.push(index),
                Place::Table(_) => return Ok(None),
            }
        }
        if needed.is_empty() {
            return Ok(None);
        }
        let needed = numbers(needed.into_iter());
        let mut sql = Sql::from(format!("(list_has_all(s.{ABSENT}, {needed}) AND "));
        sql.add(&self.cell(column)?.value);
        sql.push(" IS NULL)");
        Ok(Some(sql))
    }

    /// A condition for the rows where the cell of a column is empty for another reason than a file that has nothing
    /// there. Only a blank cell of a file says that there is no value. Nothing for a column where this cannot happen.
    pub(crate) fn unsaid(&mut self, column: ColumnId) -> Result<Option<Sql>, Problem> {
        let program = self.inputs.plan.program(column, self.steps)?;
        let places = self.inputs.places(&program)?;
        let cell = self.cell(column)?;
        // A step made these rows, and it does not keep why a cell is empty.
        let is_made =
            matches!(&self.inputs.plan.table.input, Input::Areas { areas, .. } if areas.is_empty());
        let mut needed = Vec::new();
        let mut is_absent = false;
        for place in &places {
            match place {
                Place::Always(_) => is_absent = true,
                Place::Column(index) => needed.push(*index),
                Place::Table(_) => {}
            }
        }
        let mut sql = Sql::from("(".to_owned());
        sql.add(&cell.value);
        sql.push(" IS NULL");
        if !is_made && !is_absent {
            let blank = State::Blank.number();
            let mut other = Vec::new();
            // This column has no state of its own, and an empty cell of it is blank.
            let is_plain = matches!(places.as_slice(), [Place::Column(_)])
                && program.keeps_all(!self.inputs.part.shape.with_stored);
            if !is_plain {
                other.push(format!("{} <> {blank}", cell.state));
            }
            if self.area().file.is_some() && !needed.is_empty() {
                let needed = numbers(needed.into_iter());
                other.push(format!("list_has_any(s.{ABSENT}, {needed})"));
            }
            if other.is_empty() {
                return Ok(None);
            }
            sql.push(&format!(" AND ({})", other.join(" OR ")));
        }
        sql.push(")");
        Ok(Some(sql))
    }

    /// Makes sure that a column which is a table of its own is there, also when no query needs it. Pages read it.
    pub(crate) fn fill(&mut self, column: ColumnId) -> Result<(), Problem> {
        let program = self.inputs.plan.program(column, self.steps)?;
        self.inputs.places(&program).map(|_| ())
    }

    /// The same cell, as the answer if its text has a part.
    pub(crate) fn cell_contains(&mut self, column: ColumnId, part: &str) -> Result<Cell, Problem> {
        let program = self.inputs.plan.program(column, self.steps)?;
        let program = program.contains(part);
        self.run(column, &program)
    }

    fn run(&mut self, column: ColumnId, program: &Program) -> Result<Cell, Problem> {
        let known = self.inputs.plan.columns(self.steps);
        let kind = known.iter().find(|known| known.id == column);
        let kind = kind.map(|known| known.kind).ok_or(EngineError::Query)?;
        let places = self.inputs.places(program)?;
        let with_stored = self.inputs.part.shape.with_stored && kind == ColumnType::Raw;
        let stored = |of: String| if with_stored { of } else { stored_text() };
        if let Some(always) = always(program, &places) {
            let cell = always.cell();
            let is_empty = !matches!(cell.state, State::Value | State::Misfit);
            let value = if is_empty {
                Sql::from("CAST(NULL AS VARCHAR)".to_owned())
            } else {
                Sql {
                    text: "CAST(? AS VARCHAR)".to_owned(),
                    values: vec![cell.text.to_owned()],
                }
            };
            let state = cell.state.number().to_string();
            return Ok(Cell {
                value,
                state,
                stored: stored(format!("CAST({} AS UTINYINT)", cell.stored.number())),
                kind,
            });
        }
        if let [Place::Column(place)] = places.as_slice()
            && program.keeps_all(!self.inputs.part.shape.with_stored)
        {
            let value = format!("s.{}", quote::name(&data_column(*place)));
            let (blank, full) = (State::Blank.number(), State::Value.number());
            let state = format!("(CASE WHEN {value} IS NULL THEN {blank} ELSE {full} END)");
            return Ok(Cell {
                value: value.into(),
                state,
                stored: stored(format!("s.{}", quote::name(&data_stored(*place)))),
                kind,
            });
        }
        let Place::Table(table) = self.inputs.place(program, None)? else {
            return Err(EngineError::Query.into());
        };
        let index = self.wanted.iter().position(|known| *known == table);
        let index = index.unwrap_or_else(|| {
            self.wanted.push(table);
            self.wanted.len() - 1
        });
        Ok(Cell {
            value: format!("v{index}.value").into(),
            state: format!("v{index}.state"),
            stored: stored(format!("v{index}.stored")),
            kind,
        })
    }

    /// The source table and the prepared columns side by side.
    ///
    /// All of them have the position as the place on the disk, which [`Work::keep`] proved, so this needs no search.
    pub(crate) fn from(&self) -> String {
        let mut from = format!("{} AS s", quote::name(&self.inputs.part.source));
        for (letter, tables) in [("v", &self.wanted), ("d", &self.others)] {
            for (index, table) in tables.iter().enumerate() {
                from.push_str(&format!(
                    " POSITIONAL JOIN {} AS {letter}{index}",
                    quote::name(table)
                ));
            }
        }
        from
    }
}

/// Writes the columns that some queries need and that are not there.
pub(crate) fn prepare(work: &Work, makers: &[Maker<'_, '_>]) -> Result<(), Problem> {
    let mut missing: Vec<&Need> = Vec::new();
    let mut cells = 0;
    for need in makers.iter().flat_map(|maker| &maker.inputs.needs) {
        let known = missing.iter().any(|known| known.table() == need.table());
        if !known && !work.has(need.table())? {
            if let Need::Made(made) = need {
                cells += count(work.connection(), &made.source)?;
            }
            missing.push(need);
        }
    }
    work.expect(cells);
    for need in missing {
        match need {
            Need::Made(made) => convert(work, made)?,
            Need::Partners(partners) => partners.make(work)?,
            Need::Taken(taken) => taken.make(work)?,
        }
    }
    Ok(())
}
