//! What a program reads in each row of a source table.
//!
//! Most programs read cells of the file. A program after a step that fills empty cells reads a table that was made
//! before it, because the value of a row comes from the rows above.

use crate::lookup::{self, Partners, Taken};
use crate::rows::Problem;
use crate::source::Shape;
use crate::table::{Maker, Part, Plan};
use crate::work::Work;
use crate::{EngineError, cache};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::ids::{ColumnId, StepId};
use ds_recipe::program::{Cell, Input, Program};
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Action, RowChoice, RowChoices, Rule};
use ds_recipe::rows::RowKind;
use std::collections::BTreeMap;
use std::mem::swap;

/// Where an input is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The same in every row, because the file does not have the column.
    Always(Always),
    /// A column of the source table.
    Column(usize),
    /// A table that [`crate::column::convert`] made.
    Table(String),
}

/// A cell that is the same in every row.
#[derive(Clone, PartialEq, Eq)]
pub struct Always {
    text: Option<String>,
    stored: Stored,
    state: State,
}

/// It says the state, and never the text.
impl std::fmt::Debug for Always {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Always({:?})", self.state)
    }
}

impl Always {
    /// A column that the file does not have.
    const ABSENT: Self = Self {
        text: None,
        stored: Cell::ABSENT.stored,
        state: Cell::ABSENT.state,
    };

    pub(crate) fn cell(&self) -> Cell<'_> {
        Cell {
            text: self.text.as_deref().unwrap_or_default(),
            stored: self.stored,
            state: self.state,
        }
    }
}

impl From<Outcome<'_>> for Always {
    fn from(outcome: Outcome<'_>) -> Self {
        Self {
            text: outcome.text.map(std::borrow::Cow::into_owned),
            stored: outcome.stored,
            state: outcome.state,
        }
    }
}

/// What a kind of row does when the empty cells get the value from above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// It gets values and gives them.
    Data,
    /// It is not there, like a repeated header.
    Nothing,
    /// Nobody knows what it means. A value in it can start another group, so the rows after it get nothing.
    Stops,
}

/// The role of each kind of row, in the order of [`RowKind::STORED`].
pub(crate) type Roles = [Role; RowKind::STORED.len()];

fn roles(choices: RowChoices) -> Roles {
    RowKind::STORED.map(|kind| match kind {
        RowKind::RepeatedHeader | RowKind::Total => Role::Nothing,
        // A hidden row is data like the others, also when it does not stay.
        _ if choices.choice(kind, false) == RowChoice::Keep => Role::Data,
        _ => Role::Stops,
    })
}

/// A table with a column after a program, which can be made.
#[derive(Clone, Debug)]
pub struct Made {
    /// The source table.
    pub(crate) source: String,
    pub(crate) shape: Shape,
    pub(crate) places: Vec<Place>,
    pub(crate) program: Program,
    /// Set when its empty cells get the value from above.
    pub(crate) fill: Option<Roles>,
    /// The column with the name of the file, when several files are below each other. No value goes to the next file.
    pub(crate) file: Option<usize>,
    /// Its name, which says its content.
    pub(crate) table: String,
}

impl Made {
    fn new(
        part: &Part<'_>,
        places: Vec<Place>,
        program: &Program,
        fill: Option<Roles>,
    ) -> Result<Self, Problem> {
        let program_text = serde_json::to_vec(program).map_err(|_| EngineError::Query)?;
        let mut says = vec![part.source.as_bytes().to_vec(), program_text];
        for place in &places {
            says.push(match place {
                Place::Always(always) => {
                    let number = [0, always.state.number(), always.stored.number()];
                    let text = always.text.as_deref().unwrap_or_default();
                    [&number, text.as_bytes()].concat()
                }
                Place::Column(index) => [&[1], index.to_le_bytes().as_slice()].concat(),
                Place::Table(table) => [&[2], table.as_bytes()].concat(),
            });
        }
        let file = part.area.file.filter(|_| fill.is_some());
        let file = file.and_then(|file| part.places.get(&file).copied());
        // It is after the places, and a place is never this long and starts with 3.
        says.extend(fill.map(|roles| {
            let roles = roles.map(|role| role as u8);
            [&[3], roles.as_slice()].concat()
        }));
        says.extend(file.map(|index| [&[4], index.to_le_bytes().as_slice()].concat()));
        let says: Vec<&[u8]> = says.iter().map(Vec::as_slice).collect();
        Ok(Self {
            source: part.source.clone(),
            shape: part.shape,
            places,
            program: program.clone(),
            fill,
            file,
            table: cache::name("v", &says),
        })
    }

    /// A column of a source table after a program that only reads it.
    #[must_use]
    pub fn of_column(
        source: crate::column::SourceColumn<'_>,
        program: Program,
        table: &str,
    ) -> Self {
        Self {
            source: source.table.to_owned(),
            shape: source.shape,
            places: vec![Place::Column(source.index)],
            program,
            fill: None,
            file: None,
            table: table.to_owned(),
        }
    }
}

/// A table that a query needs.
#[derive(Clone, Debug)]
pub(crate) enum Need {
    /// A column after a program.
    Made(Made),
    /// The partner of each row in another table.
    Partners(Partners),
    /// A column of another table.
    Taken(Taken),
}

impl Need {
    /// Its name, which says its content.
    pub(crate) fn table(&self) -> &str {
        match self {
            Self::Made(made) => &made.table,
            Self::Partners(partners) => &partners.table,
            Self::Taken(taken) => &taken.table,
        }
    }
}

/// Finds the inputs of the programs of a part, and collects the tables that must be there first.
pub(crate) struct Inputs<'a, 'p> {
    pub(crate) work: &'a Work,
    pub(crate) plan: &'a Plan<'p>,
    pub(crate) part: &'a Part<'p>,
    /// The tables, in an order in which they can be made.
    pub(crate) needs: Vec<Need>,
    /// The partners of each step that was asked for. A step can need an earlier one many times.
    partners: BTreeMap<usize, Partners>,
}

impl<'a, 'p> Inputs<'a, 'p> {
    pub(crate) const fn new(work: &'a Work, plan: &'a Plan<'p>, part: &'a Part<'p>) -> Self {
        Self {
            work,
            plan,
            part,
            needs: Vec::new(),
            partners: BTreeMap::new(),
        }
    }

    /// The place of each input of a program.
    pub(crate) fn places(&mut self, program: &Program) -> Result<Vec<Place>, Problem> {
        let one = |input: &Input| match input {
            Input::File(column) => Ok(self
                .plan
                .place(self.part, *column)
                .map_or_else(|| Place::Always(Always::ABSENT), Place::Column)),
            Input::Filled(program) => {
                let roles = roles(self.part.area.rows);
                self.place(program, Some(roles))
            }
            Input::Found(column) => self.found(*column),
            Input::Known(step) => self.known(*step),
        };
        program.inputs().iter().map(one).collect()
    }

    fn need(&mut self, need: Need) {
        if !self.needs.iter().any(|known| known.table() == need.table()) {
            self.needs.push(need);
        }
    }

    /// The partners of the rows for the step at a place, which looks in another table.
    pub(crate) fn partners(&mut self, place: usize) -> Result<Partners, Problem> {
        if let Some(known) = self.partners.get(&place) {
            return Ok(known.clone());
        }
        let step = self.plan.table.steps.get(place).ok_or(EngineError::Query)?;
        let Action::Lookup { table, pairs, .. } = &step.action else {
            return Err(EngineError::Query.into());
        };
        let other = self.plan.others.get(table).ok_or(Problem::Waits)?;
        let partners = self.before(place, |maker| {
            lookup::partners(maker, step.id, pairs, other)
        })?;
        self.need(Need::Partners(partners.clone()));
        self.partners.insert(place, partners.clone());
        Ok(partners)
    }

    /// Makes something from the cells before the step at a place, with the same collection of tables.
    fn before<T>(
        &mut self,
        place: usize,
        make: impl FnOnce(&mut Maker<'a, 'p>) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let mut before = Self::new(self.work, self.plan, self.part);
        swap(&mut before.needs, &mut self.needs);
        swap(&mut before.partners, &mut self.partners);
        let mut maker = Maker::of(before, place);
        let made = make(&mut maker);
        let before = maker.inputs();
        self.needs = before.needs;
        self.partners = before.partners;
        made
    }

    /// The place of the answers for a rule about another table.
    fn known(&mut self, step: StepId) -> Result<Place, Problem> {
        let steps = &self.plan.table.steps;
        let place = steps.iter().position(|known| known.id == step);
        let place = place.ok_or(EngineError::Query)?;
        let action = steps.get(place).map(|step| &step.action);
        let Some(Action::Rule {
            rule:
                Rule::Exists {
                    column,
                    table,
                    there,
                },
            ..
        }) = action
        else {
            return Err(EngineError::Query.into());
        };
        let other = self.plan.others.get(table).ok_or(Problem::Waits)?;
        let known = self.before(place, |maker| lookup::known(maker, *column, other, *there))?;
        let table = known.table.clone();
        self.need(Need::Taken(known));
        Ok(Place::Table(table))
    }

    /// The place of a column that a step brings from another table.
    fn found(&mut self, column: ColumnId) -> Result<Place, Problem> {
        let (place, from) = lookup::step_of(self.plan, column).ok_or(EngineError::Query)?;
        let partners = self.partners(place)?;
        let step = self.plan.table.steps.get(place).ok_or(EngineError::Query)?;
        let Action::Lookup { table, .. } = &step.action else {
            return Err(EngineError::Query.into());
        };
        let other = self.plan.others.get(table).ok_or(Problem::Waits)?;
        let taken = lookup::taken(&partners, other, from)?;
        let table = taken.table.clone();
        self.need(Need::Taken(taken));
        Ok(Place::Table(table))
    }

    /// The place of the result of a program.
    pub(crate) fn place(
        &mut self,
        program: &Program,
        fill: Option<Roles>,
    ) -> Result<Place, Problem> {
        let places = self.places(program)?;
        if let Some(always) = always(program, &places) {
            return Ok(Place::Always(always));
        }
        if let ([Place::Table(table)], true) = (places.as_slice(), program.changes_nothing()) {
            return Ok(Place::Table(table.clone()));
        }
        let made = Made::new(self.part, places, program, fill)?;
        let table = made.table.clone();
        self.need(Need::Made(made));
        Ok(Place::Table(table))
    }
}

/// The result of a program that reads the same in every row.
pub(crate) fn always(program: &Program, places: &[Place]) -> Option<Always> {
    let cells = places
        .iter()
        .map(|place| match place {
            Place::Always(always) => Some(always.cell()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(program.run(&cells).into())
}
