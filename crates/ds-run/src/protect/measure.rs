//! What somebody can still learn from a copy, and what stops it.

use crate::RunError;
use crate::prepare::Snapshot;
use crate::protect::make::{Copied, Originals};
use crate::protect::plan::{CopiedKey, Plan, Planned};
use ds_engine::Work;
use ds_engine::risk::{Change, Compared, Pair, Risk, Tie, say_an_identifier};
use ds_protect::method::{is_whole, way};
use ds_recipe::about::Class;
use ds_recipe::check::ColumnType;
use ds_recipe::copies::{Accepted, Method, ProtectedCopy};
use ds_recipe::ids::{ColumnId, TableId};
use ds_recipe::place::Place;
use std::collections::BTreeMap;

/// What a copy must not have. Nobody can accept it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// Nobody said who the rows of a table are about.
    NoPerson {
        /// The table.
        table: TableId,
    },
    /// No confirmed column is in the copy.
    NoColumns,
    /// Values of a column still have an identifier, or a part of one, inside.
    Leftover {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
        /// The people that it belongs to.
        people: u64,
    },
    /// A column that identifies a person would leave open, as a part or with the value of another person.
    Open {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
    },
    /// The name of a table, a column, the copy or its file has an identifier inside.
    Name {
        /// The table, when it is the name of a table or of its column.
        table: Option<TableId>,
        /// The column.
        column: Option<ColumnId>,
    },
    /// All values changed in the same way, so one known value gives all others.
    Pattern {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
    },
    /// A column that stayed as it was still says when a moved date was.
    Telling {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
        /// The moved date.
        date: ColumnId,
    },
    /// Two rows got the same key.
    Key {
        /// The table.
        table: TableId,
        /// The rows after the first one.
        rows: u64,
    },
    /// A value that must be unique is there two times.
    Repeated {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
        /// The rows after the first one.
        rows: u64,
    },
    /// Changed values do not keep a rule of the project.
    Rule {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
        /// The rows.
        rows: u64,
    },
    /// The method has no result for some values.
    NoValue {
        /// The table.
        table: TableId,
        /// The column.
        column: ColumnId,
        /// The rows.
        rows: u64,
    },
}

/// What a copy leaves, after everything that can be measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Remains {
    /// The counts.
    pub risk: Risk,
    /// The tables of the counts, by their place.
    pub tables: Vec<TableId>,
    /// What stops the copy.
    pub blocks: Vec<Block>,
    /// The people that the copy leaves out, because their group is too small.
    pub left_out: LeftOut,
}

/// The people that are not in a copy, with their rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// The people.
    pub people: u64,
    /// The rows of all tables, also rows of other people that referred to one of these.
    pub rows: u64,
}

/// The tables of a copy beside their originals, as the engine compares them: the copied tables first, then the ones
/// that stay at home.
pub struct Sides<'a> {
    tables: Vec<(&'a Planned, bool)>,
    names: Vec<(&'a str, &'a str)>,
    columns: Vec<Vec<Compared>>,
}

impl<'a> Sides<'a> {
    /// `class_of` says what a column is, also when nobody confirmed it: a phone in a column that stays at home can be
    /// inside a note of the copy.
    ///
    /// # Errors
    ///
    /// When the snapshot is not whole.
    pub fn new(
        snapshot: &Snapshot,
        (plan, originals): (&'a Plan, &Originals<'a>),
        made: &'a BTreeMap<TableId, Copied>,
        class_of: impl Fn(TableId, ColumnId) -> Class,
    ) -> Result<Self, RunError> {
        let copied = plan.tables.iter().map(|table| (table, true));
        let tables: Vec<_> = copied
            .chain(plan.at_home.iter().map(|table| (table, false)))
            .collect();
        let mut columns = Vec::new();
        let mut names = Vec::new();
        for (table, _) in &tables {
            let states = snapshot.checked.tables.get(&table.id);
            let states = states.ok_or(RunError::Unknown)?;
            let own = states.last.iter().enumerate().map(|(place, column)| {
                let mut copied = table.columns.iter().enumerate();
                let after = copied.find(|(_, copied)| copied.id == column.id);
                Compared {
                    id: column.id,
                    class: class_of(table.id, column.id),
                    before: (place, column.kind),
                    after: after.map(|(place, copied)| {
                        (place, copied.kind, change(&copied.method, copied.from))
                    }),
                }
            });
            columns.push(own.collect::<Vec<_>>());
            names.push((
                originals.get(&table.id).ok_or(RunError::Unknown)?.name,
                made.get(&table.id).ok_or(RunError::Unknown)?.name.as_str(),
            ));
        }
        Ok(Self {
            tables,
            names,
            columns,
        })
    }

    /// The tables for the engine.
    #[must_use]
    pub fn pairs(&self) -> Vec<Pair<'_>> {
        let all = self.tables.iter().zip(&self.names).zip(&self.columns);
        all.map(|(((table, is_copied), (before, after)), columns)| Pair {
            before,
            after,
            has_people: table.person.is_some(),
            is_copied: *is_copied,
            columns,
        })
        .collect()
    }

    /// The tables, by their place.
    #[must_use]
    pub fn tables(&self) -> Vec<TableId> {
        self.tables.iter().map(|(table, _)| table.id).collect()
    }

    /// The relations that the copy keeps, for the engine.
    fn ties(&self, snapshot: &Snapshot) -> Vec<Tie> {
        let recipe = snapshot.checked.usable(&snapshot.recipe);
        let place_of = |id: TableId| self.tables.iter().position(|(table, _)| table.id == id);
        let mut ties = Vec::new();
        for (from, (table, _)) in self.tables.iter().enumerate() {
            for id in &table.relations {
                let relation = recipe.relations.iter().find(|known| known.id == *id);
                let tie = relation.and_then(|relation| {
                    let to = place_of(relation.to)?;
                    let CopiedKey::Columns(key) = &self.tables.get(to)?.0.key else {
                        return None;
                    };
                    let place = |id: &ColumnId| table.columns.iter().position(|own| own.id == *id);
                    let columns: Option<Vec<usize>> = relation.columns.iter().map(place).collect();
                    Some(Tie {
                        from,
                        columns: columns?,
                        to,
                        key: key.clone(),
                    })
                });
                ties.extend(tie);
            }
        }
        ties
    }
}

/// Takes the people of small groups out of a copy in the working data, when the copy asks for it.
///
/// # Errors
///
/// When the engine fails or the work was stopped.
pub fn leave_out(
    work: &Work,
    snapshot: &Snapshot,
    copy: &ProtectedCopy,
    sides: &Sides<'_>,
) -> Result<(LeftOut, Vec<(TableId, u64)>), RunError> {
    if !copy.leaves_out {
        return Ok((LeftOut::default(), Vec::new()));
    }
    let ties = sides.ties(snapshot);
    let left = ds_engine::risk::leave_out(work, &sides.pairs(), copy.group, &ties)?;
    let rows = sides.tables().into_iter().zip(left.rows.iter().copied());
    let all = LeftOut {
        people: left.people,
        rows: left.rows.iter().sum(),
    };
    Ok((all, rows.collect()))
}

/// Compares the finished tables with their copies.
///
/// # Errors
///
/// When the snapshot is not whole, the engine fails or the work was stopped.
pub fn measure(
    work: &Work,
    snapshot: &Snapshot,
    copy: &ProtectedCopy,
    plan: &Plan,
    made: &BTreeMap<TableId, Copied>,
    sides: &Sides<'_>,
) -> Result<Remains, RunError> {
    let recipe = snapshot.checked.usable(&snapshot.recipe);
    let pairs = sides.pairs();
    let mut remains = Remains {
        risk: ds_engine::risk::measure(work, &pairs, copy.group)?,
        tables: sides.tables(),
        blocks: Vec::new(),
        left_out: LeftOut::default(),
    };
    let tables = plan.without_answer.iter();
    let mut blocks: Vec<Block> = tables.map(|&table| Block::NoPerson { table }).collect();
    if plan.tables.is_empty() {
        blocks.push(Block::NoColumns);
    }
    for ((pair, column), people) in &remains.risk.leftovers {
        blocks.push(Block::Leftover {
            table: *remains.tables.get(*pair).ok_or(RunError::Unknown)?,
            column: *column,
            people: *people,
        });
    }
    for (pair, column) in &remains.risk.patterns {
        blocks.push(Block::Pattern {
            table: *remains.tables.get(*pair).ok_or(RunError::Unknown)?,
            column: *column,
        });
    }
    for ((pair, column), date) in &remains.risk.telling {
        blocks.push(Block::Telling {
            table: *remains.tables.get(*pair).ok_or(RunError::Unknown)?,
            column: *column,
            date: *date,
        });
    }
    for planned in &plan.tables {
        let table = planned.id;
        // The screen does not offer such a way, but a recipe of another person can have it.
        let open = planned.columns.iter();
        let open = open.filter(|column| !is_whole(column.class, way(&column.method)));
        blocks.extend(open.map(|column| Block::Open {
            table,
            column: column.id,
        }));
        let faults = &made.get(&table).ok_or(RunError::Unknown)?.faults;
        if faults.key > 0 {
            let rows = faults.key;
            blocks.push(Block::Key { table, rows });
        }
        let repeated = faults.repeated.iter();
        blocks.extend(repeated.map(|&(column, rows)| Block::Repeated {
            table,
            column,
            rows,
        }));
        blocks.extend(faults.rules.iter().map(|&(column, rows)| Block::Rule {
            table,
            column,
            rows,
        }));
        let without = faults.without_value.iter();
        blocks.extend(without.map(|&(column, rows)| Block::NoValue {
            table,
            column,
            rows,
        }));
    }
    // Every name that the copy has, with the place where a person can change it.
    let mut names = vec![(None, None, copy.name.as_str())];
    let place = snapshot.private.copies.get(&copy.id);
    let places = match place {
        Some(Place::File(place)) => vec![place.file_name().and_then(|name| name.to_str())],
        Some(Place::Server(server)) => vec![Some(&*server.database), Some(&*server.schema)],
        None => Vec::new(),
    };
    names.extend(places.into_iter().flatten().map(|name| (None, None, name)));
    for planned in &plan.tables {
        let table = recipe.tables.iter().find(|table| table.id == planned.id);
        let table = table.ok_or(RunError::Unknown)?;
        names.push((Some(table.id), None, table.name.as_str()));
        let states = snapshot.checked.tables.get(&table.id);
        let last = states.map(|states| &states.last).ok_or(RunError::Unknown)?;
        for column in &planned.columns {
            let own = last.iter().find(|known| known.id == column.id);
            let own = own.ok_or(RunError::Unknown)?;
            names.push((Some(table.id), Some(column.id), own.name.as_str()));
        }
    }
    let texts: Vec<&str> = names.iter().map(|(_, _, name)| *name).collect();
    let found = say_an_identifier(work, &pairs, &texts)?;
    let bad = names.iter().zip(found).filter(|(_, is_bad)| *is_bad);
    blocks.extend(bad.map(|((table, column, _), _)| Block::Name {
        table: *table,
        column: *column,
    }));
    remains.blocks = blocks;
    Ok(remains)
}

/// What the measurement needs to know about a method.
const fn change(method: &Method, from: ColumnType) -> Change {
    let is_date = matches!(from, ColumnType::Date | ColumnType::DateTime);
    let is_number = matches!(from, ColumnType::Integer | ColumnType::Decimal { .. });
    match method {
        // Such a column has no values in the copy, and that blocks it.
        Method::MoveDates {} if !is_date => Change::Open,
        Method::ChangeAmounts {} if !is_number => Change::Open,
        Method::Keep {}
        | Method::Remove {}
        | Method::Period { .. }
        | Method::Range { .. }
        | Method::Start { .. }
        | Method::Common {} => Change::Open,
        Method::Token {} | Method::Invented {} => Change::Secret,
        Method::MoveDates {} => Change::Moved,
        Method::ChangeAmounts {} => Change::Scaled,
        Method::Exchange {} => Change::Exchanged,
    }
}

/// A share of the people as a limit, in people of 10,000: the next step above it. A step is a whole percent, and
/// under one percent it has the size of the first digit, so that one person of 100,000 does not let 1,000 pass. Zero
/// stays zero.
fn step_above(count: u64, of: u64) -> u32 {
    let all = u128::from(Accepted::ALL);
    let points = (u128::from(count) * all).div_ceil(u128::from(of.max(1)));
    let step = match points {
        0..10 => 1,
        10..100 => 10,
        _ => 100,
    };
    let limit = (points.div_ceil(step) * step).min(all);
    u32::try_from(limit).unwrap_or(Accepted::ALL)
}

/// The result as a limit for later copies: shares of the people, a little above what the person saw, so that one more
/// row does not stop the next run.
#[must_use]
pub fn limit(remains: &Remains) -> Accepted {
    let risk = &remains.risk;
    let out = remains.left_out.people;
    Accepted {
        alone: step_above(risk.few, risk.people),
        events: risk.found.map(|found| step_above(found, risk.tried)),
        same_secret: step_above(risk.same_secret, risk.people),
        attack: step_above(risk.matched, risk.people),
        left_out: step_above(out, risk.people.saturating_add(out)),
    }
}

/// True when a copy shows more than what the person accepted, or leaves more people out.
#[must_use]
pub fn is_worse(remains: &Remains, accepted: &Accepted) -> bool {
    let is_over = |count: u64, of: u64, limit: u32| {
        let share = u128::from(count) * u128::from(Accepted::ALL);
        share > u128::from(limit) * u128::from(of.max(1))
    };
    let risk = &remains.risk;
    let out = remains.left_out.people;
    let mut events = risk.found.iter().zip(&accepted.events);
    is_over(risk.few, risk.people, accepted.alone)
        || events.any(|(&found, &limit)| is_over(found, risk.tried, limit))
        || is_over(risk.same_secret, risk.people, accepted.same_secret)
        || is_over(risk.matched, risk.people, accepted.attack)
        || is_over(out, risk.people.saturating_add(out), accepted.left_out)
}
