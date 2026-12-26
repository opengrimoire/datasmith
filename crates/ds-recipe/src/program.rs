//! What the steps of a table do to give the cells of one column.
//!
//! Most columns are one cell of the file and a list of changes. A column that a step makes from others is a small graph:
//! each part of it is calculated one time for each row, also when several later parts use it.

use crate::cells::{Change, Outcome, State, refused};
use crate::check::{Found, limits};
use crate::formula::run::Calculation;
use crate::ids::{ColumnId, StepId};
use crate::private::Private;
use crate::reading::{Reading, Stored};
use crate::recipe::{Action, Misfits, Rule, Separator, Side, Step};
use crate::words::{is_blank, plain};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Debug, Formatter};

/// A step whose values are not in the private part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeedsValues(pub StepId);

/// The steps that give one column, with their values.
///
/// As data it only has the calculation and the numbers of its inputs. Two columns of two files with the same
/// calculation are equal there, so a caller adds what its inputs are.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Program {
    #[serde(skip)]
    inputs: Vec<Input>,
    /// Each one only uses the ones before it. The last one is the result.
    nodes: Vec<Node>,
}

/// It says how large it is, and never its values.
impl Debug for Program {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let changes: usize = self.nodes.iter().map(|node| node.changes.len()).sum();
        write!(
            formatter,
            "Program({} inputs, {changes} changes)",
            self.inputs.len()
        )
    }
}

/// What a program reads in each row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A cell of the file.
    File(ColumnId),
    /// The result of a program, where each empty cell got the value of the last row above it that has one. It needs the
    /// rows in their order, so somebody makes it before this program runs.
    Filled(Box<Program>),
    /// The cell of the partner in another table, for a column that a step brings from there. Somebody finds the partners
    /// before this program runs.
    Found(ColumnId),
    /// For a rule about another table, the text `true` when a row there has the value of this column, and `false` when
    /// none has it. Somebody looks before this program runs.
    Known(StepId),
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct Node {
    origin: Origin,
    changes: Vec<Change>,
}

/// Where the cell of a node comes from, before its changes.
#[derive(Clone, PartialEq, Eq, Serialize)]
enum Origin {
    /// An input.
    Input(usize),
    /// Another node.
    Node(usize),
    /// Several nodes with something between them.
    Join {
        nodes: Vec<usize>,
        between: Separator,
    },
    /// The result of a formula. The nodes are its columns.
    Formula {
        nodes: Vec<usize>,
        calculation: Box<Calculation>,
    },
    /// A node, but its value is refused when an input says no.
    Checked { node: usize, by: usize, empty: bool },
    /// One of the parts of a node.
    Part {
        node: usize,
        at: Separator,
        from: Side,
        place: usize,
        of: usize,
    },
}

/// An input in one row.
#[derive(Clone, Copy)]
pub struct Cell<'a> {
    /// Its text. An empty cell has an empty one.
    pub text: &'a str,
    /// How it was stored.
    pub stored: Stored,
    /// What it is.
    pub state: State,
}

impl<'a> Cell<'a> {
    /// The cell of a column that the file does not have.
    ///
    /// Nobody could write anything there, so it is not the same as an empty cell: it never means no.
    pub const ABSENT: Cell<'static> = Cell {
        text: "",
        stored: Stored::Text,
        state: State::Emptied,
    };

    /// A cell of a file.
    #[must_use]
    pub fn of(text: &'a str, stored: Stored) -> Self {
        let state = if is_blank(text) {
            State::Blank
        } else {
            State::Value
        };
        Self {
            text,
            stored,
            state,
        }
    }
}

/// Collects the nodes of a program while it goes over the steps.
#[derive(Default)]
struct Builder {
    inputs: Vec<Input>,
    nodes: Vec<Node>,
    /// The part of each column that is not a node yet.
    open: HashMap<ColumnId, Node>,
}

/// The number of an input. The same one is there one time.
fn number_of(inputs: &mut Vec<Input>, input: Input) -> usize {
    let known = inputs.iter().position(|known| *known == input);
    known.unwrap_or_else(|| {
        inputs.push(input);
        inputs.len() - 1
    })
}

fn input(inputs: &mut Vec<Input>, input: Input) -> Origin {
    Origin::Input(number_of(inputs, input))
}

impl Builder {
    /// The part of a column that is still open. A column that no step made is in the file.
    fn open(&mut self, column: ColumnId) -> &mut Node {
        let inputs = &mut self.inputs;
        self.open.entry(column).or_insert_with(|| Node {
            origin: input(inputs, Input::File(column)),
            changes: Vec::new(),
        })
    }

    /// The node of a column as it is now. Later changes of the column start from it.
    fn node(&mut self, column: ColumnId) -> usize {
        let node = self.open(column);
        if let (Origin::Node(place), true) = (&node.origin, node.changes.is_empty()) {
            return *place;
        }
        let node = node.clone();
        self.nodes.push(node);
        let place = self.nodes.len() - 1;
        self.start(column, Origin::Node(place));
        place
    }

    fn start(&mut self, column: ColumnId, origin: Origin) {
        let changes = Vec::new();
        self.open.insert(column, Node { origin, changes });
    }
}

/// The steps that a column needs, in order. A step over several columns comes with the ones that count.
fn needed(steps: &[Step], column: ColumnId) -> Vec<(usize, Vec<ColumnId>)> {
    let mut columns = HashSet::from([column]);
    let mut found = Vec::new();
    for (place, step) in steps.iter().enumerate().rev() {
        if step.off || columns.is_empty() {
            continue;
        }
        let mut counts = Vec::new();
        let needs = match &step.action {
            Action::Clean { columns: used, .. } => {
                counts.extend(used.iter().filter(|used| columns.contains(used)));
                !counts.is_empty()
            }
            Action::Missing { column, .. }
            | Action::Replace { column, .. }
            | Action::SetType { column, .. } => columns.contains(column),
            Action::Rule { rule, .. } => rule
                .value_column()
                .is_some_and(|column| columns.contains(&column)),
            Action::Copy { column, to } => {
                let needs = columns.remove(&to.id);
                if needs {
                    columns.insert(*column);
                }
                needs
            }
            Action::Join {
                columns: used, to, ..
            } => {
                let needs = columns.remove(&to.id);
                if needs {
                    columns.extend(used);
                }
                needs
            }
            Action::Formula { formula, to } => {
                let needs = columns.remove(&to.id);
                if needs {
                    columns.extend(formula.columns());
                }
                needs
            }
            Action::Cut { column, to, .. } => {
                let before = columns.len();
                columns.retain(|known| to.iter().all(|new| new.id != *known));
                let needs = columns.len() < before;
                if needs {
                    columns.insert(*column);
                }
                needs
            }
            // The other table gives it, so no step before counts.
            Action::Lookup { take, .. } => {
                let new = take.iter().map(|taken| taken.to.id);
                counts.extend(new.filter(|new| columns.remove(new)));
                !counts.is_empty()
            }
            // The steps before it belong to its own program.
            Action::Fill { columns: used } => {
                counts.extend(used.iter().filter(|used| columns.remove(used)));
                !counts.is_empty()
            }
            Action::Rename { .. }
            | Action::Remove { .. }
            | Action::Filter { .. }
            | Action::Duplicates { .. }
            | Action::Unpivot { .. }
            | Action::Group { .. }
            | Action::Pivot { .. }
            | Action::Split { .. } => false,
        };
        if needs {
            found.push((place, counts));
        }
    }
    found.reverse();
    found
}

impl Program {
    /// Collects what some steps do to give a column. A formula needs the types that the check found.
    ///
    /// # Errors
    ///
    /// When the values of a step are not there. A step never does nothing in silence.
    pub fn of(
        steps: &[Step],
        column: ColumnId,
        found: &Found,
        private: &Private,
    ) -> Result<Self, NeedsValues> {
        let mut builder = Builder::default();
        for (place, counts) in needed(steps, column) {
            let Some(step) = steps.get(place) else {
                continue;
            };
            match &step.action {
                Action::Clean { .. } => {
                    for column in counts {
                        if let Some(change) = Change::of(step, found, private)? {
                            builder.open(column).changes.push(change);
                        }
                    }
                }
                Action::Missing { column, .. }
                | Action::Replace { column, .. }
                | Action::SetType { column, .. } => {
                    if let Some(change) = Change::of(step, found, private)? {
                        builder.open(*column).changes.push(change);
                    }
                }
                Action::Rule {
                    rule: Rule::Exists { column, .. },
                    otherwise,
                } => {
                    let node = builder.node(*column);
                    let by = number_of(&mut builder.inputs, Input::Known(step.id));
                    let empty = *otherwise == Misfits::Empty;
                    builder.start(*column, Origin::Checked { node, by, empty });
                }
                Action::Rule { rule, .. } => {
                    let change = Change::of(step, found, private)?;
                    if let Some((column, change)) = rule.value_column().zip(change) {
                        builder.open(column).changes.push(change);
                    }
                }
                Action::Copy { column, to } => {
                    let from = builder.open(*column);
                    let origin = if from.changes.is_empty() {
                        from.origin.clone()
                    } else {
                        Origin::Node(builder.node(*column))
                    };
                    builder.start(to.id, origin);
                }
                Action::Join {
                    columns,
                    between,
                    to,
                } => {
                    let nodes = columns.iter().map(|column| builder.node(*column)).collect();
                    let between = *between;
                    builder.start(to.id, Origin::Join { nodes, between });
                }
                Action::Formula { formula, to } => {
                    let kind = |column| found.get(&column).copied();
                    let calculation = Calculation::new(formula, &kind, private);
                    let calculation = Box::new(calculation.map_err(|_| NeedsValues(step.id))?);
                    let columns = formula.columns().into_iter();
                    let nodes = columns.map(|column| builder.node(column)).collect();
                    builder.start(to.id, Origin::Formula { nodes, calculation });
                }
                Action::Cut {
                    column,
                    at,
                    from,
                    to,
                } => {
                    let node = builder.node(*column);
                    for (place, new) in to.iter().enumerate() {
                        let origin = Origin::Part {
                            node,
                            at: *at,
                            from: *from,
                            place,
                            of: to.len(),
                        };
                        builder.start(new.id, origin);
                    }
                }
                Action::Lookup { .. } => {
                    for column in counts {
                        let origin = input(&mut builder.inputs, Input::Found(column));
                        builder.start(column, origin);
                    }
                }
                Action::Fill { .. } => {
                    let before = steps.get(..place).unwrap_or_default();
                    for column in counts {
                        let program = Box::new(Self::of(before, column, found, private)?);
                        let origin = input(&mut builder.inputs, Input::Filled(program));
                        builder.start(column, origin);
                    }
                }
                Action::Rename { .. }
                | Action::Remove { .. }
                | Action::Filter { .. }
                | Action::Duplicates { .. }
                | Action::Unpivot { .. }
                | Action::Group { .. }
                | Action::Pivot { .. }
                | Action::Split { .. } => {}
            }
        }
        // Nothing after it uses the column, so its node is the last one.
        builder.node(column);
        Ok(Self {
            inputs: builder.inputs,
            nodes: builder.nodes,
        })
    }

    /// The same steps, and then the question if the text has a part. Case and accents do not count.
    #[must_use]
    pub fn contains(mut self, part: &str) -> Self {
        if let Some(last) = self.nodes.last_mut() {
            last.changes.push(Change::Contains(plain(part)));
        }
        self
    }

    /// What it reads in each row. [`Program::run`] wants the cells in this order.
    #[must_use]
    pub fn inputs(&self) -> &[Input] {
        &self.inputs
    }

    /// True when it gives the text of its only input as it is, so the column does not need a pass.
    ///
    /// It is only right for a source table that already has nothing in the blank cells, by the rule of
    /// [`is_blank`]. An error of a formula does not fit any type. Only a text file has none, so the caller says it.
    #[must_use]
    pub fn keeps_all(&self, only_text: bool) -> bool {
        let [node] = self.nodes.as_slice() else {
            return false;
        };
        matches!(
            (&node.origin, self.inputs.as_slice()),
            (Origin::Input(_), [Input::File(_)])
        ) && node.changes.iter().all(|change| {
            let text = matches!(change, Change::Type { reading, .. } if *reading == Reading::Text);
            text && only_text
        })
    }

    /// True when a step can fail for a row: together, several cells can have more text than a cell can have, and a
    /// formula can have no result.
    #[must_use]
    pub fn can_fail(&self) -> bool {
        let fails =
            |origin: &Origin| matches!(origin, Origin::Join { .. } | Origin::Formula { .. });
        let mut inputs = self.inputs.iter();
        self.nodes.iter().any(|node| fails(&node.origin))
            || inputs.any(|input| matches!(input, Input::Filled(program) if program.can_fail()))
    }

    /// True when the result is its only input.
    #[must_use]
    pub fn changes_nothing(&self) -> bool {
        matches!(self.nodes.as_slice(), [node] if node.changes.is_empty()) && self.inputs.len() == 1
    }

    /// Runs the steps over the cells of one row, one for each input. A cell that is not given is absent.
    #[must_use]
    pub fn run<'a>(&self, cells: &[Cell<'a>]) -> Outcome<'a> {
        self.run_over(|place| {
            let cell = cells.get(place).copied().unwrap_or(Cell::ABSENT);
            Outcome {
                text: Some(Cow::Borrowed(cell.text)),
                stored: cell.stored,
                state: cell.state,
            }
        })
    }

    fn run_over<'a>(&self, input: impl Fn(usize) -> Outcome<'a>) -> Outcome<'a> {
        // Nearly every column is like this, and it needs no list.
        if let [node] = self.nodes.as_slice()
            && let Origin::Input(place) = node.origin
        {
            return Change::run(&node.changes, input(place));
        }
        let mut done: Vec<Outcome<'a>> = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let start = match &node.origin {
                Origin::Input(place) => Some(input(*place)),
                Origin::Node(place) => done.get(*place).cloned(),
                Origin::Join { nodes, between } => {
                    let parts = nodes.iter().filter_map(|&place| done.get(place));
                    Some(join(parts, *between))
                }
                Origin::Formula { nodes, calculation } => {
                    let parts = nodes.iter().map(|&place| done.get(place));
                    Some(calculate(parts, calculation))
                }
                Origin::Checked { node, by, empty } => done.get(*node).map(|cell| {
                    let known = input(*by);
                    // Without an answer, nobody can say that it is wrong.
                    let is_no =
                        known.state == State::Value && known.text.as_deref() == Some("false");
                    let mut cell = cell.clone();
                    if is_no && cell.state == State::Value {
                        cell.state = refused(*empty);
                        cell.text = cell.text.filter(|_| !empty);
                    }
                    cell
                }),
                Origin::Part {
                    node,
                    at,
                    from,
                    place,
                    of,
                } => done
                    .get(*node)
                    .map(|whole| part(whole, *at, *from, *place, *of)),
            };
            let start = start.unwrap_or_else(|| absent(State::Emptied));
            done.push(Change::run(&node.changes, start));
        }
        done.pop().unwrap_or_else(|| absent(State::Emptied))
    }

    /// The columns of the file that it reads, also for the inputs that a step fills.
    #[must_use]
    pub fn files(&self) -> Vec<ColumnId> {
        let mut files = Vec::new();
        for input in &self.inputs {
            match input {
                Input::File(column) => files.push(*column),
                Input::Filled(program) => files.extend(program.files()),
                Input::Found(_) | Input::Known(_) => {}
            }
        }
        files
    }

    /// Runs the steps over the cells of one row, as if the rows above and other tables had no values to give.
    #[must_use]
    pub fn run_alone<'a>(&self, cell: &impl Fn(ColumnId) -> Cell<'a>) -> Outcome<'a> {
        let input = |input: &Input| match input {
            Input::File(column) => {
                let cell = cell(*column);
                Outcome {
                    text: Some(Cow::Borrowed(cell.text)),
                    stored: cell.stored,
                    state: cell.state,
                }
            }
            Input::Filled(program) => program.run_alone(cell),
            Input::Found(_) | Input::Known(_) => absent(State::Emptied),
        };
        let inputs: Vec<Outcome<'a>> = self.inputs.iter().map(input).collect();
        self.run_over(|place| {
            let known = inputs.get(place).cloned();
            known.unwrap_or_else(|| absent(State::Emptied))
        })
    }

    /// Runs the steps over a cell of a file, for a program with one input.
    #[must_use]
    pub fn run_one<'a>(&self, text: &'a str, stored: Stored) -> Outcome<'a> {
        self.run(&[Cell::of(text, stored)])
    }

    /// The text that a person can change in a cell.
    ///
    /// A person writes text in the form of the column, but a spreadsheet stores a number or a day in its own form. A
    /// stored `1.255` is `1,255` in a column with a decimal comma, because there `1.255` means another number.
    #[must_use]
    pub fn write<'a>(&self, text: &'a str, stored: Stored) -> Cow<'a, str> {
        let same = Cow::Borrowed(text);
        if stored == Stored::Text {
            return same;
        }
        let changes = self.nodes.iter().flat_map(|node| &node.changes);
        let mut readings = changes.filter_map(|change| match change {
            Change::Type { reading, .. } => Some(reading),
            _ => None,
        });
        let written = readings.next().and_then(|reading| {
            let value = reading.convert(text, stored).ok()?;
            reading.write(&value)
        });
        let result = |text, stored| {
            let outcome = self.run_one(text, stored);
            (outcome.state, outcome.text.map(Cow::into_owned))
        };
        match written {
            Some(written) if result(&written, Stored::Text) == result(text, stored) => {
                Cow::Owned(written)
            }
            _ => same,
        }
    }
}

const fn absent(state: State) -> Outcome<'static> {
    Outcome {
        text: None,
        stored: Stored::Text,
        state,
    }
}

/// Puts values together. A value that does not fit makes the result not fit, and so does a text over the limit.
fn join<'a, 'b>(parts: impl Iterator<Item = &'b Outcome<'a>>, between: Separator) -> Outcome<'a>
where
    'a: 'b,
{
    let mut text = String::new();
    let mut state = State::Blank;
    for part in parts {
        match part.state {
            State::Blank => continue,
            State::Emptied | State::MisfitEmptied => {
                if state == State::Blank {
                    state = State::Emptied;
                }
                continue;
            }
            State::Misfit => state = State::Misfit,
            State::Value => {
                if state != State::Misfit {
                    state = State::Value;
                }
            }
        }
        if !text.is_empty() {
            text.push_str(between.text());
        }
        text.push_str(part.text.as_deref().unwrap_or_default());
        if text.len() > limits::CELL {
            text.truncate(text.floor_char_boundary(limits::CELL));
            state = State::Misfit;
            break;
        }
    }
    Outcome {
        text: Some(Cow::Owned(text)),
        stored: Stored::Text,
        state,
    }
}

/// The result of a formula. Without a value that fits, or without a result, it does not fit.
fn calculate<'a, 'b>(
    parts: impl Iterator<Item = Option<&'b Outcome<'a>>>,
    calculation: &Calculation,
) -> Outcome<'a>
where
    'a: 'b,
{
    let mut row = Vec::new();
    for part in parts {
        let Some(part) = part else {
            return absent(State::Misfit);
        };
        row.push(match part.state {
            State::Value => part.text.as_deref(),
            State::Blank | State::Emptied | State::MisfitEmptied => None,
            State::Misfit => return absent(State::Misfit),
        });
    }
    match calculation.run(&row) {
        Ok(Some(text)) => Outcome {
            text: Some(Cow::Owned(text)),
            stored: Stored::Text,
            state: State::Value,
        },
        Ok(None) => absent(State::Emptied),
        Err(_) => absent(State::Misfit),
    }
}

/// One of the parts of a cell.
fn part<'a>(
    whole: &Outcome<'a>,
    at: Separator,
    from: Side,
    place: usize,
    of: usize,
) -> Outcome<'a> {
    if whole.state != State::Value {
        let state = match whole.state {
            State::MisfitEmptied => State::Emptied,
            state => state,
        };
        return Outcome {
            state,
            ..whole.clone()
        };
    }
    // The parts before it, seen from the side where the count starts, and if it takes everything that is left.
    let (before, rest) = match from {
        Side::Start => (place, place + 1 == of),
        Side::End => (of.saturating_sub(place + 1), place == 0),
    };
    // A number or a day of a spreadsheet has no parts that a person wrote.
    if whole.stored != Stored::Text {
        return if rest {
            whole.clone()
        } else {
            absent(State::Emptied)
        };
    }
    let found = match &whole.text {
        Some(Cow::Borrowed(text)) => piece(text, at, from, before, rest).map(Cow::Borrowed),
        Some(Cow::Owned(text)) => {
            piece(text, at, from, before, rest).map(|text| Cow::Owned(text.to_owned()))
        }
        None => None,
    };
    match found {
        Some(text) if !is_blank(&text) => Outcome {
            text: Some(text),
            stored: Stored::Text,
            state: State::Value,
        },
        _ => absent(State::Emptied),
    }
}

/// The text after some cuts. Without `rest` it ends at the next cut.
fn piece(text: &str, at: Separator, from: Side, before: usize, rest: bool) -> Option<&str> {
    let mut left = text.trim();
    for _ in 0..before {
        left = at.cut(left, from)?.1;
    }
    if rest {
        return Some(left);
    }
    Some(at.cut(left, from).map_or(left, |(first, _)| first))
}

impl Separator {
    /// The text between two values.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Nothing => "",
            Self::Space => " ",
            Self::Comma => ", ",
            Self::Semicolon => "; ",
            Self::Dash => "-",
            Self::Slash => "/",
            Self::Point => ".",
            Self::Colon => ":",
            Self::Underscore => "_",
            Self::Bar => " | ",
            Self::Line => "\n",
        }
    }

    /// True for a letter where it cuts.
    fn is(self, letter: char) -> bool {
        match self {
            Self::Nothing => false,
            Self::Space => letter.is_whitespace(),
            Self::Comma => letter == ',',
            Self::Semicolon => letter == ';',
            Self::Dash => matches!(letter, '-' | '\u{2010}'..='\u{2015}' | '\u{2212}'),
            Self::Slash => letter == '/',
            Self::Point => letter == '.',
            Self::Colon => letter == ':',
            Self::Underscore => letter == '_',
            Self::Bar => letter == '|',
            Self::Line => matches!(letter, '\n' | '\r'),
        }
    }

    /// The part at a side of a text, and what is left. Spaces around a cut do not count.
    fn cut(self, text: &str, from: Side) -> Option<(&str, &str)> {
        // A dash without anything before it, or after another dash, is the minus sign of what follows.
        let cuts = |place: usize| {
            let before = text[..place].trim_end();
            self != Self::Dash || !(before.is_empty() || before.ends_with(|last| self.is(last)))
        };
        let mut found = text
            .char_indices()
            .filter(|&(place, letter)| self.is(letter) && cuts(place));
        let (place, letter) = match from {
            Side::Start => found.next(),
            Side::End => found.next_back(),
        }?;
        let first = text[..place].trim();
        let second = text[place + letter.len_utf8()..].trim();
        Some(match from {
            Side::Start => (first, second),
            Side::End => (second, first),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, Input, Program};
    use crate::cells::State;
    use crate::check::{ColumnType, Found, limits};
    use crate::formula::run::Calculation;
    use crate::formula::{Formula, Function, Literal};
    use crate::ids::{ColumnId, StepId, ValueId};
    use crate::private::{Private, Value};
    use crate::reading::Stored;
    use crate::reading::number::Mark;
    use crate::recipe::{Action, Misfits, NewColumn, Rule, Separator, Side, Step, TypeChoice};

    fn new(id: u32) -> NewColumn {
        NewColumn {
            id: ColumnId(id),
            name: format!("column {id}"),
        }
    }

    fn join(columns: &[u32], between: Separator, to: u32) -> Action {
        Action::Join {
            columns: columns.iter().copied().map(ColumnId).collect(),
            between,
            to: new(to),
        }
    }

    fn cut(column: u32, at: Separator, from: Side, to: &[u32]) -> Action {
        Action::Cut {
            column: ColumnId(column),
            at,
            from,
            to: to.iter().copied().map(new).collect(),
        }
    }

    fn whole(column: u32, misfits: Misfits) -> Action {
        Action::SetType {
            column: ColumnId(column),
            to: TypeChoice::Integer {
                mark: Mark::Point,
                unit: None,
            },
            misfits,
        }
    }

    fn missing(column: u32) -> Action {
        Action::Missing {
            column: ColumnId(column),
            words: ValueId(1),
        }
    }

    fn program(actions: &[Action], column: u32) -> Program {
        let step = |(id, action): (u32, &Action)| Step {
            id: StepId(id),
            off: false,
            open: false,
            action: action.clone(),
        };
        let steps: Vec<Step> = (10..).zip(actions).map(step).collect();
        let mut private = Private::default();
        let words = Value::Texts(vec!["-".to_owned()]);
        private.values.insert(ValueId(1), words);
        Program::of(&steps, ColumnId(column), &Found::new(), &private).unwrap()
    }

    fn see(program: &Program, cells: &[&str]) -> (Option<String>, State) {
        let cells: Vec<Cell<'_>> = cells
            .iter()
            .map(|text| Cell::of(text, Stored::Text))
            .collect();
        let outcome = program.run(&cells);
        (outcome.text.map(|text| text.into_owned()), outcome.state)
    }

    fn value(text: &str) -> (Option<String>, State) {
        (Some(text.to_owned()), State::Value)
    }

    fn files(program: &Program) -> Vec<Input> {
        program.inputs().to_vec()
    }

    #[test]
    fn joined_columns_leave_out_what_is_missing() {
        let actions = [
            missing(2),
            join(&[1, 2, 3], Separator::Space, 4),
            whole(1, Misfits::SetAside),
        ];
        let name = program(&actions, 4);
        let file = |id| Input::File(ColumnId(id));
        assert_eq!(files(&name), [file(2), file(1), file(3)]);
        assert_eq!(see(&name, &["de", "Ana", "la O"]), value("Ana de la O"));
        assert_eq!(see(&name, &["", "Ana", "la O"]), value("Ana la O"));
        assert_eq!(see(&name, &["-", "", ""]), (None, State::Emptied));
        assert_eq!(see(&name, &["", " ", ""]), (None, State::Blank));
        // The type of a column after the join says nothing about the join.
        assert_eq!(see(&program(&actions, 1), &["Ana"]).1, State::Misfit);
    }

    #[test]
    fn a_part_that_does_not_fit_makes_the_joined_value_not_fit() {
        let actions = |misfits| {
            [
                whole(1, misfits),
                join(&[1, 2], Separator::Dash, 3),
                Action::Copy {
                    column: ColumnId(3),
                    to: new(4),
                },
            ]
        };
        let aside = program(&actions(Misfits::SetAside), 4);
        assert_eq!(see(&aside, &["1", "a"]), value("1-a"));
        assert_eq!(see(&aside, &["x", "a"]).1, State::Misfit);
        let empty = program(&actions(Misfits::Empty), 4);
        assert_eq!(see(&empty, &["x", "a"]), value("a"));
        let long = "a".repeat(limits::CELL);
        assert_eq!(see(&aside, &["1", &long]).1, State::Misfit);
    }

    fn ruled(actions: &[Action], values: Vec<Value>, column: u32) -> Program {
        let step = |(id, action): (u32, &Action)| Step {
            id: StepId(id),
            off: false,
            open: false,
            action: action.clone(),
        };
        let steps: Vec<Step> = (10..).zip(actions).map(step).collect();
        let mut private = Private::default();
        private.values.extend((1..).map(ValueId).zip(values));
        let kinds = [(1, ColumnType::Integer), (2, ColumnType::Text)];
        let found: Found = kinds.map(|(id, kind)| (ColumnId(id), kind)).into();
        Program::of(&steps, ColumnId(column), &found, &private).unwrap()
    }

    fn at_most(value: u64, otherwise: Misfits) -> Action {
        let rule = Rule::Range {
            column: ColumnId(1),
            least: None,
            most: Some(ValueId(value)),
        };
        Action::Rule { rule, otherwise }
    }

    fn nine() -> Vec<Value> {
        vec![Value::Text("9".to_owned())]
    }

    #[test]
    fn a_rule_refuses_a_value_and_lets_a_missing_one_pass() {
        let empty = |state| (None, state);
        for (otherwise, refused) in [
            (Misfits::SetAside, (Some("10".to_owned()), State::Misfit)),
            (Misfits::Stop, (Some("10".to_owned()), State::Misfit)),
            (Misfits::Empty, empty(State::MisfitEmptied)),
        ] {
            let actions = [whole(1, Misfits::SetAside), at_most(1, otherwise)];
            let program = ruled(&actions, nine(), 1);
            // As texts, "10" comes before "9".
            assert_eq!(see(&program, &["9"]), value("9"));
            assert_eq!(see(&program, &["10"]).1, refused.1);
            assert_eq!(see(&program, &[""]), empty(State::Blank));
            // The type decided about this one, not the rule.
            assert_eq!(see(&program, &["x"]).1, State::Misfit);
        }
    }

    #[test]
    fn a_rule_holds_for_what_comes_after_it() {
        let copy = |to| Action::Copy {
            column: ColumnId(1),
            to: new(to),
        };
        let actions = [
            whole(1, Misfits::SetAside),
            copy(3),
            at_most(1, Misfits::Empty),
            copy(4),
        ];
        assert_eq!(see(&ruled(&actions, nine(), 3), &["10"]), value("10"));
        assert_eq!(see(&ruled(&actions, nine(), 4), &["10"]).0, None);
    }

    #[test]
    fn a_rule_about_another_table_asks_for_its_answer() {
        let program = |otherwise| {
            let rule = Rule::Exists {
                column: ColumnId(2),
                table: crate::ids::TableId(7),
                there: ColumnId(8),
            };
            ruled(&[Action::Rule { rule, otherwise }], Vec::new(), 2)
        };
        let aside = program(Misfits::SetAside);
        let inputs = [Input::File(ColumnId(2)), Input::Known(StepId(10))];
        assert_eq!(files(&aside), inputs);
        assert_eq!(see(&aside, &["Lima", "true"]), value("Lima"));
        assert_eq!(see(&aside, &["Lima", "false"]).1, State::Misfit);
        assert_eq!(see(&aside, &["", "false"]), (None, State::Blank));
        // Without an answer nothing is wrong.
        let alone = [Cell::of("Lima", Stored::Text), Cell::ABSENT];
        assert_eq!(aside.run(&alone).state, State::Value);
        let empty = program(Misfits::Empty);
        assert_eq!(
            see(&empty, &["Lima", "false"]),
            (None, State::MisfitEmptied)
        );
    }

    #[test]
    fn a_text_is_cut_from_both_sides() {
        let parts = |at, from, text: &str| {
            let actions = [cut(1, at, from, &[2, 3])];
            [2, 3].map(|column| see(&program(&actions, column), &[text]).0)
        };
        let two = |first: &str, second: &str| [Some(first.to_owned()), Some(second.to_owned())];
        let comma = Separator::Comma;
        for (at, from, text, found) in [
            (
                comma,
                Side::Start,
                " López , Ana, María",
                two("López", "Ana, María"),
            ),
            (
                comma,
                Side::End,
                "López, Ana, María",
                two("López, Ana", "María"),
            ),
            (
                Separator::Space,
                Side::Start,
                "Ana   María",
                two("Ana", "María"),
            ),
            // A dash before a value is its minus sign.
            (Separator::Dash, Side::Start, "-5 - -3", two("-5", "-3")),
            (Separator::Dash, Side::End, "-5--3", two("-5", "-3")),
            (
                comma,
                Side::Start,
                "López",
                [Some("López".to_owned()), None],
            ),
            (comma, Side::End, "Ana", [None, Some("Ana".to_owned())]),
        ] {
            assert_eq!(parts(at, from, text), found, "{text}");
        }
        assert_eq!(
            see(&program(&[cut(1, comma, Side::Start, &[2, 3])], 3), &["a"]).1,
            State::Emptied
        );
        assert_eq!(
            see(&program(&[cut(1, comma, Side::Start, &[2, 3])], 3), &[""]).1,
            State::Blank
        );
    }

    #[test]
    fn a_number_of_a_spreadsheet_is_not_cut() {
        for (from, full, empty) in [(Side::Start, 3, 2), (Side::End, 2, 3)] {
            let actions = [cut(1, Separator::Point, from, &[2, 3])];
            let run = |column| {
                let outcome = program(&actions, column).run_one("1.5", Stored::Number);
                (outcome.stored, outcome.state)
            };
            assert_eq!(run(full), (Stored::Number, State::Value));
            assert_eq!(run(empty).1, State::Emptied);
        }
    }

    #[test]
    fn a_copy_has_the_steps_before_it_and_not_the_ones_after() {
        let copy = Action::Copy {
            column: ColumnId(1),
            to: new(2),
        };
        let actions = [missing(1), copy, whole(1, Misfits::SetAside)];
        let copied = program(&actions, 2);
        assert_eq!(see(&copied, &["abc"]), value("abc"));
        assert_eq!(see(&copied, &["-"]).1, State::Emptied);
        assert_eq!(see(&program(&actions, 1), &["abc"]).1, State::Misfit);
        // Without a step between them, the copy is the same calculation.
        let copy = Action::Copy {
            column: ColumnId(1),
            to: new(2),
        };
        let plain = program(std::slice::from_ref(&copy), 2);
        assert_eq!(plain, program(&[], 1));
        assert!(plain.keeps_all(true));
    }

    #[test]
    fn a_filled_column_brings_its_own_program() {
        let fill = Action::Fill {
            columns: vec![ColumnId(1), ColumnId(2)],
        };
        let actions = [
            missing(1),
            fill,
            whole(1, Misfits::SetAside),
            join(&[1, 3], Separator::Space, 4),
        ];
        let filled = program(&actions, 4);
        let before = program(&actions[..1], 1);
        assert_eq!(
            files(&filled),
            [Input::Filled(Box::new(before)), Input::File(ColumnId(3))]
        );
        assert_eq!(see(&filled, &["7", "a"]), value("7 a"));
        assert!(!program(&actions[..2], 2).keeps_all(true));
    }

    #[test]
    fn a_step_about_another_column_changes_nothing() {
        let actions = [
            missing(1),
            whole(1, Misfits::SetAside),
            join(&[1, 2], Separator::Space, 3),
            missing(5),
            cut(5, Separator::Comma, Side::Start, &[6, 7]),
        ];
        for (column, last) in [(1, 2), (3, 3), (5, 4)] {
            assert_eq!(program(&actions, column), program(&actions[..last], column));
        }
    }

    #[test]
    fn a_program_never_shows_its_values() {
        let found = program(&[missing(1)], 1);
        assert_eq!(format!("{found:?}"), "Program(1 inputs, 1 changes)");
        let secret = "PLANTED-7";
        let (formula, private) = above(1, secret);
        let calculation =
            Calculation::new(&formula, &|_| Some(ColumnType::Text), &private).unwrap();
        assert!(!format!("{calculation:?} {:?}", Some(&calculation)).contains(secret));
    }

    /// Text and a private text after it.
    fn above(column: u32, text: &str) -> (Formula, Private) {
        let mut private = Private::default();
        private
            .values
            .insert(ValueId(9), Value::Text(text.to_owned()));
        let of = vec![
            Formula::Column {
                column: ColumnId(column),
            },
            Formula::Value {
                value: ValueId(9),
                kind: Literal::Text,
                scale: 0,
            },
        ];
        let function = Function::Join;
        (Formula::Call { function, of }, private)
    }

    fn calculated(function: Function, columns: &[u32], to: u32) -> Action {
        let of = columns.iter().map(|&column| Formula::Column {
            column: ColumnId(column),
        });
        let of = of.collect();
        Action::Formula {
            formula: Formula::Call { function, of },
            to: new(to),
        }
    }

    fn step(action: Action) -> Step {
        Step {
            id: StepId(10),
            off: false,
            open: false,
            action,
        }
    }

    fn with_formulas(actions: &[Action], column: u32) -> Program {
        let steps: Vec<Step> = actions.iter().map(|action| step(action.clone())).collect();
        let found = (1..9)
            .map(|id| (ColumnId(id), ColumnType::Integer))
            .collect();
        let private = Private::default();
        Program::of(&steps, ColumnId(column), &found, &private).unwrap()
    }

    #[test]
    fn a_formula_needs_values_that_fit() {
        let actions = [
            whole(1, Misfits::SetAside),
            whole(2, Misfits::Empty),
            calculated(Function::Divide, &[1, 2], 3),
        ];
        let program = with_formulas(&actions, 3);
        assert!(program.can_fail());
        assert_eq!(see(&program, &["6", "3"]), value("2"));
        for (cells, state) in [
            (["6", ""], State::Emptied),
            (["6", "x"], State::Emptied),
            (["x", "3"], State::Misfit),
            (["6", "0"], State::Misfit),
        ] {
            assert_eq!(see(&program, &cells).1, state, "{cells:?}");
        }
    }

    #[test]
    fn a_formula_can_use_the_result_of_another_one() {
        let actions = [
            whole(1, Misfits::SetAside),
            calculated(Function::Multiply, &[1, 1], 2),
            calculated(Function::Add, &[1, 2], 3),
        ];
        assert_eq!(see(&with_formulas(&actions, 3), &["4"]), value("20"));
        // The second formula says nothing about the first one.
        assert_eq!(with_formulas(&actions, 2), with_formulas(&actions[..2], 2));
    }

    #[test]
    fn another_private_value_makes_another_program() {
        let made = |text: &str| {
            let (formula, private) = above(1, text);
            let steps = [step(Action::Formula {
                formula,
                to: new(2),
            })];
            let found = Found::from([(ColumnId(1), ColumnType::Text)]);
            let program = Program::of(&steps, ColumnId(2), &found, &private).unwrap();
            serde_json::to_string(&program).unwrap()
        };
        assert_eq!(made("a"), made("a"));
        assert_ne!(made("a"), made("b"));
    }
}
