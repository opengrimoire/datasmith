//! The command for everything that the app knows about one column.

use crate::table::table_of;
use crate::view::{ColumnAsk, ColumnKind, ColumnNotice, Misfits, Reading};
use crate::worker::context;
use crate::{App, Problem, overview};
use ds_model::{ColumnSummary, readings};
use ds_recipe::check::made_by;
use ds_recipe::ids::{ColumnId, StepId, TableId};
use ds_recipe::private::Value;
use ds_recipe::recipe::{Action, Step};
use serde::{Deserialize, Serialize};

/// A column of a table.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ColumnInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
}

/// A column with its type, and with what its values show.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ColumnDetail {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: ColumnId,
    /// Its name.
    pub name: String,
    /// Its type.
    pub kind: ColumnKind,
    /// The table that has the steps below. It is another one when the column moved to a table of its own.
    #[cfg_attr(test, ts(as = "String"))]
    pub home: TableId,
    /// The step that gives the type.
    pub type_step: Option<TypeStep>,
    /// The step that says which words mean that there is no value.
    pub missing_step: Option<MissingStep>,
    /// What the values show, or nothing while the app did not look at them.
    pub shown: Option<Shown>,
}

/// The step that gives a column its type.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct TypeStep {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: StepId,
    /// True while nobody confirmed it.
    pub open: bool,
    /// The type.
    pub to: Reading,
    /// What happens with values that do not fit.
    pub misfits: Misfits,
}

/// The step with the words for a missing value.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct MissingStep {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: StepId,
    /// True while nobody confirmed it.
    pub open: bool,
    /// The words, or nothing when they are not on this computer.
    pub words: Option<Vec<String>>,
}

/// What the values of a column show.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Shown {
    /// What the app proposed.
    pub proposed: Reading,
    /// Why the values are read in this way.
    pub evidence: Option<Evidence>,
    /// The best way to read the column as each type.
    pub choices: Vec<Reading>,
    /// What the app asks.
    pub asks: Vec<ColumnAsk>,
    /// What a person should know.
    pub notices: Vec<ColumnNotice>,
    /// Rows with a value.
    pub values: u64,
    /// Different values, or nothing when there are too many or several files.
    pub different: Option<usize>,
    /// Letters of the longest value.
    pub longest: usize,
    /// The most common values.
    pub common: Vec<CommonValue>,
}

/// A value that many rows have.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct CommonValue {
    /// Its text, cut when it is long.
    pub text: String,
    /// The rows that have it.
    pub rows: u64,
}

/// The values that prove how a column is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Evidence {
    /// Dates that only have sense with the day first.
    DayFirst {
        /// How many.
        rows: u64,
    },
    /// Dates that only have sense with the month first.
    MonthFirst {
        /// How many.
        rows: u64,
    },
    /// Both orders are there.
    BothOrders {
        /// Dates that need the day first.
        day: u64,
        /// Dates that need the month first.
        month: u64,
    },
    /// All dates have sense in both orders.
    TwoWays {
        /// How many.
        rows: u64,
    },
    /// Numbers whose decimal mark can only be the point.
    Point {
        /// How many.
        rows: u64,
    },
    /// Numbers whose decimal mark can only be the comma.
    Comma {
        /// How many.
        rows: u64,
    },
    /// Both decimal marks are there.
    BothMarks {
        /// Numbers that need the point.
        point: u64,
        /// Numbers that need the comma.
        comma: u64,
    },
    /// Numbers such as `1.234`, whose mark can be of decimals or of thousands.
    Groups {
        /// How many.
        rows: u64,
    },
    /// Digits that start with zero, which a number would lose.
    LeadingZeros {
        /// How many.
        rows: u64,
    },
}

/// The evidence that matters for a type.
fn evidence(summary: &ColumnSummary, reading: &Reading) -> Option<Evidence> {
    let (dates, numbers) = (&summary.dates, &summary.numbers);
    match reading {
        Reading::Date { .. } | Reading::DateTime { .. } => {
            match (dates.only_day_first, dates.only_month_first) {
                (0, 0) => (dates.two_ways > 0).then_some(Evidence::TwoWays {
                    rows: dates.two_ways,
                }),
                (rows, 0) => Some(Evidence::DayFirst { rows }),
                (0, rows) => Some(Evidence::MonthFirst { rows }),
                (day, month) => Some(Evidence::BothOrders { day, month }),
            }
        }
        Reading::Integer { .. } | Reading::Decimal { .. } => {
            match (numbers.only_point, numbers.only_comma) {
                (0, 0) => {
                    let rows = numbers.with_point_like_group + numbers.with_comma_like_group;
                    (rows > 0).then_some(Evidence::Groups { rows })
                }
                (rows, 0) => Some(Evidence::Point { rows }),
                (0, rows) => Some(Evidence::Comma { rows }),
                (point, comma) => Some(Evidence::BothMarks { point, comma }),
            }
        }
        Reading::Text {} => (numbers.leading_zero > 0).then_some(Evidence::LeadingZeros {
            rows: numbers.leading_zero,
        }),
        Reading::Time {} | Reading::Boolean { .. } => None,
    }
}

impl App {
    pub(crate) fn column(&self, input: ColumnInput) -> Result<ColumnDetail, Problem> {
        self.with(|session| {
            let state = session.state();
            let table = table_of(&state, input.table)?;
            let states = state.snapshot.checked.tables.get(&table.id);
            let states = states.ok_or(Problem::NotThere)?;
            let find = |column: &&ds_recipe::check::Column| column.id == input.column;
            // A step can take a column away, and a person can still look at it before that step.
            let column = states.last.iter().find(find);
            let column = column.or_else(|| states.start.iter().find(find));
            let mut steps = table.steps.iter();
            let maker = steps.position(|step| {
                made_by(&step.action)
                    .iter()
                    .any(|new| new.id == input.column)
            });
            let made = maker.map(|place| states.after(table, place + 1));
            let made = made.iter().flat_map(|columns| columns.iter());
            let column = column.or_else(|| made.into_iter().find(find));
            let column = column.ok_or(Problem::NotThere)?;
            // The steps that read the values of a moved column are still in the table that has the rows of the file.
            let recipe = &state.snapshot.recipe;
            let home = table_of(&state, recipe.home(table.id, input.column))?;
            let first = state.snapshot.checked.tables.get(&home.id);
            let first = first.ok_or(Problem::NotThere)?;
            let private = &state.snapshot.private;
            let mut type_step = None;
            let mut missing_step = None;
            for Step {
                id, open, action, ..
            } in home.steps.iter().filter(|step| !step.off)
            {
                match action {
                    Action::SetType {
                        column: known,
                        to,
                        misfits,
                    } if *known == column.id => {
                        type_step = Some(TypeStep {
                            id: *id,
                            open: *open,
                            to: Reading::of(to, private),
                            misfits: (*misfits).into(),
                        });
                    }
                    Action::Missing {
                        column: known,
                        words,
                    } if *known == column.id => {
                        missing_step = Some(MissingStep {
                            id: *id,
                            open: *open,
                            words: match private.values.get(words) {
                                Some(Value::Texts(words)) => Some(words.clone()),
                                _ => None,
                            },
                        });
                    }
                    _ => {}
                }
            }
            let studies = overview::studies(&state, home);
            let shown = studies.get(&column.id).map(|study| {
                let (summary, guess) = (&study.summary, &study.guess);
                let now = type_step.as_ref();
                let now = now.map_or(Reading::Text {}, |step| step.to.clone());
                // The first header says best what the column is about.
                let header = first.start.iter().find(find).map_or("", |one| &one.name);
                let choices = readings(header, summary, guess, context().this_year);
                let common = summary.common.iter();
                Shown {
                    proposed: Reading::proposed(&guess.reading),
                    evidence: evidence(summary, &now),
                    choices: choices.iter().map(Reading::proposed).collect(),
                    asks: guess.questions.iter().map(Into::into).collect(),
                    notices: guess.warnings.iter().map(Into::into).collect(),
                    values: summary.values,
                    different: summary.different,
                    longest: summary.longest,
                    common: common
                        .map(|(text, rows)| CommonValue {
                            text: text.clone(),
                            rows: *rows,
                        })
                        .collect(),
                }
            });
            Ok(ColumnDetail {
                id: column.id,
                name: column.name.clone(),
                kind: column.kind.into(),
                home: home.id,
                type_step,
                missing_step,
                shown,
            })
        })
    }
}
