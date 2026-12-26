//! One column of a table after its steps.
//!
//! A program only looks at one row, so its inputs are read in the order of the file, changed by a few threads, and
//! written in the same order. Two columns with the same inputs and the same program share one table.

use crate::inputs::{Always, Made, Place, Role, Roles};
use crate::pages::{POSITION, column, count};
use crate::rows::read as read_rows;
use crate::source::{KIND, Shape, stored};
use crate::work::{Work, unfinished};
use crate::{EngineError, quote};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::ids::ColumnId;
use ds_recipe::program::{Cell, Program};
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{RowChoice, RowChoices};
use duckdb::arrow::array::{Array, ArrayRef, StringArray, StringBuilder, UInt8Array, UInt64Array};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::params_from_iter;
use std::sync::Arc;

/// The value of a cell after the steps, or the text that does not fit.
pub const VALUE: &str = "value";
/// What the cell is, as the number of a [`ds_recipe::cells::State`].
pub const STATE: &str = "state";
/// How the value is stored, as the number of a [`Stored`]. Only a program that reads the column needs it.
pub(crate) const STORED: &str = "stored";

/// Positions that one query reads. It is the size of a row group of the engine, so a query reads whole groups.
const RANGE: u64 = 122_880;

/// Batches that wait in memory for each thread.
const BATCHES: usize = 4;

/// A column of a source table.
#[derive(Clone, Copy, Debug)]
pub struct SourceColumn<'a> {
    /// The source table.
    pub table: &'a str,
    /// How the table looks.
    pub shape: Shape,
    /// The column.
    pub index: usize,
}

impl SourceColumn<'_> {
    /// How the file stored the cell, in SQL.
    fn kind(&self) -> String {
        if self.shape.with_stored {
            quote::name(&stored(self.index))
        } else {
            format!("CAST({} AS UTINYINT)", Stored::Text.number())
        }
    }
}

/// Runs a program over a column and writes the result with a name. The work gets the number of finished cells.
///
/// # Errors
///
/// When the work was stopped, or the engine fails. Then no table has the name.
pub fn convert(work: &Work, made: &Made) -> Result<(), EngineError> {
    let connection = work.connection();
    let rows = count(connection, &made.source)?;
    let new = unfinished(&made.table);
    let name = quote::name(&new);
    connection.execute_batch(&format!(
        "DROP TABLE IF EXISTS {name};
         CREATE TABLE {name} ({POSITION} UBIGINT, {VALUE} VARCHAR, {STATE} UTINYINT, {STORED} UTINYINT)"
    ))?;
    let (sql, ranges) = query(made);
    let mut read = connection.prepare(&sql)?;
    let mut last = Last {
        file: None,
        above: Above::Nothing,
    };
    let mut appender = connection.appender(&new)?;
    let mut start = 0;
    while start < rows {
        work.check()?;
        let end = start.saturating_add(RANGE);
        let range = [start, end].into_iter().cycle().take(ranges * 2);
        let mut batches = read.query_arrow(params_from_iter(range))?;
        loop {
            let some: Vec<RecordBatch> = batches.by_ref().take(work.threads() * BATCHES).collect();
            if some.is_empty() {
                break;
            }
            let converted = convert_batches(&some, made, work.threads())?;
            for (batch, mut converted) in some.iter().zip(converted) {
                if let Some(roles) = &made.fill {
                    converted = fill((batch, made.file), &converted, roles, &mut last)?;
                }
                appender.append_record_batch(converted)?;
            }
        }
        work.advance(end.min(rows) - start);
        start = end;
    }
    appender.flush()?;
    drop(appender);
    work.keep(&made.table, rows)
}

/// The query for the inputs of a range of rows, and how many times it needs the range.
///
/// After the position there are two columns for an input of the file, three for one of a table, and the kind of the row
/// for a fill, with the name of its file when there are several.
fn query(made: &Made) -> (String, usize) {
    let mut wanted = format!("s.{POSITION}");
    let mut from = format!("{} AS s", quote::name(&made.source));
    let mut within = format!("s.{POSITION} >= ? AND s.{POSITION} < ?");
    let mut ranges = 1;
    for (place, input) in made.places.iter().enumerate() {
        match input {
            Place::Always(_) => {}
            Place::Column(index) => {
                let source = SourceColumn {
                    table: &made.source,
                    shape: made.shape,
                    index: *index,
                };
                let name = quote::name(&column(*index));
                wanted.push_str(&format!(", s.{name}, {}", source.kind()));
            }
            Place::Table(table) => {
                wanted.push_str(&format!(
                    ", v{place}.{VALUE}, v{place}.{STORED}, v{place}.{STATE}"
                ));
                from.push_str(&format!(
                    " JOIN {} AS v{place} ON v{place}.{POSITION} = s.{POSITION}",
                    quote::name(table)
                ));
                // The engine only skips the rest of each table when it knows the range of each one.
                within.push_str(&format!(
                    " AND v{place}.{POSITION} >= ? AND v{place}.{POSITION} < ?"
                ));
                ranges += 1;
            }
        }
    }
    if made.fill.is_some() {
        wanted.push_str(&format!(", s.{KIND}"));
        if let Some(file) = made.file {
            wanted.push_str(&format!(", s.{}", quote::name(&column(file))));
        }
    }
    // The engine reads with several threads, so only this order is the order of the file.
    let sql = format!("SELECT {wanted} FROM {from} WHERE {within} ORDER BY s.{POSITION}");
    (sql, ranges)
}

/// Converts batches with some threads and keeps their order.
fn convert_batches(
    batches: &[RecordBatch],
    made: &Made,
    threads: usize,
) -> Result<Vec<RecordBatch>, EngineError> {
    let part = batches.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let threads: Vec<_> = batches
            .chunks(part)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|batch| convert_batch(batch, &made.places, &made.program))
                        .collect::<Result<Vec<_>, _>>()
                })
            })
            .collect();
        let mut done = Vec::with_capacity(batches.len());
        for thread in threads {
            done.extend(thread.join().map_err(|_| EngineError::Query)??);
        }
        Ok(done)
    })
}

/// The cells of an input in a batch.
enum Cells<'a> {
    Always(&'a Always),
    File {
        texts: &'a StringArray,
        stored: &'a UInt8Array,
    },
    Table {
        texts: &'a StringArray,
        stored: &'a UInt8Array,
        states: &'a UInt8Array,
    },
}

impl<'a> Cells<'a> {
    /// Finds the columns of each input in a batch of [`query`].
    fn of(batch: &'a RecordBatch, places: &'a [Place]) -> Result<Vec<Self>, EngineError> {
        let mut next = 1;
        let mut found = Vec::with_capacity(places.len());
        for place in places {
            found.push(match place {
                Place::Always(always) => Self::Always(always),
                Place::Column(_) => Self::File {
                    texts: array(batch, next)?,
                    stored: array(batch, next + 1)?,
                },
                Place::Table(_) => Self::Table {
                    texts: array(batch, next)?,
                    stored: array(batch, next + 1)?,
                    states: array(batch, next + 2)?,
                },
            });
            next += match place {
                Place::Always(_) => 0,
                Place::Column(_) => 2,
                Place::Table(_) => 3,
            };
        }
        Ok(found)
    }

    fn cell(&self, row: usize) -> Result<Cell<'a>, EngineError> {
        let text = |texts: &'a StringArray| {
            if texts.is_null(row) {
                ""
            } else {
                texts.value(row)
            }
        };
        let known =
            |stored: &UInt8Array| Stored::of_number(stored.value(row)).ok_or(EngineError::Storage);
        Ok(match self {
            Self::Always(always) => always.cell(),
            Self::File { texts, stored } => Cell::of(text(texts), known(stored)?),
            Self::Table {
                texts,
                stored,
                states,
            } => Cell {
                text: text(texts),
                stored: known(stored)?,
                state: State::of_number(states.value(row)).ok_or(EngineError::Storage)?,
            },
        })
    }

    /// The size of its texts, as a guess for the size of the result.
    fn size(&self) -> usize {
        match self {
            Self::Always(_) => 0,
            Self::File { texts, .. } | Self::Table { texts, .. } => texts.value_data().len(),
        }
    }
}

fn convert_batch(
    batch: &RecordBatch,
    places: &[Place],
    program: &Program,
) -> Result<RecordBatch, EngineError> {
    let positions: &UInt64Array = array(batch, 0)?;
    let inputs = Cells::of(batch, places)?;
    let size = inputs.iter().map(Cells::size).sum();
    let mut result = Converted::new(positions.len(), size);
    let mut cells = Vec::with_capacity(inputs.len());
    for row in 0..positions.len() {
        cells.clear();
        for input in &inputs {
            cells.push(input.cell(row)?);
        }
        let outcome = program.run(&cells);
        result.add(outcome.text.as_deref(), outcome.state, outcome.stored);
    }
    result.finish(positions)
}

/// The rows of a batch of a result.
struct Converted {
    values: StringBuilder,
    states: Vec<u8>,
    stored: Vec<u8>,
}

impl Converted {
    fn new(rows: usize, size: usize) -> Self {
        Self {
            values: StringBuilder::with_capacity(rows, size),
            states: Vec::with_capacity(rows),
            stored: Vec::with_capacity(rows),
        }
    }

    fn add(&mut self, text: Option<&str>, state: State, stored: Stored) {
        self.values.append_option(text);
        self.states.push(state.number());
        self.stored.push(stored.number());
    }

    fn finish(mut self, positions: &UInt64Array) -> Result<RecordBatch, EngineError> {
        let columns: [(&str, ArrayRef); 4] = [
            (POSITION, Arc::new(positions.clone())),
            (VALUE, Arc::new(self.values.finish())),
            (STATE, Arc::new(UInt8Array::from(self.states))),
            (STORED, Arc::new(UInt8Array::from(self.stored))),
        ];
        RecordBatch::try_from_iter(columns).map_err(|_| EngineError::Query)
    }
}

/// Where the last row was.
struct Last {
    file: Option<String>,
    above: Above,
}

/// What the empty cells of the next rows get.
enum Above {
    Nothing,
    Value {
        text: Option<String>,
        state: State,
        stored: Stored,
    },
}

/// Gives the empty cells of a converted batch the last value above them in their file. The batches come in the order of
/// the rows.
fn fill(
    (batch, file): (&RecordBatch, Option<usize>),
    converted: &RecordBatch,
    roles: &Roles,
    last: &mut Last,
) -> Result<RecordBatch, EngineError> {
    let place = |from_end: usize| batch.num_columns().saturating_sub(from_end);
    let has_file = file.is_some();
    let kinds: &UInt8Array = array(batch, place(1 + usize::from(has_file)))?;
    let files: Option<&StringArray> = has_file.then(|| array(batch, place(1))).transpose()?;
    let positions: &UInt64Array = array(converted, 0)?;
    let own = Cells::Table {
        texts: array(converted, 1)?,
        states: array(converted, 2)?,
        stored: array(converted, 3)?,
    };
    let mut result = Converted::new(positions.len(), own.size());
    let Last { file, above } = last;
    for row in 0..positions.len() {
        if let Some(files) = files
            && file.as_deref() != Some(files.value(row))
        {
            *file = Some(files.value(row).to_owned());
            *above = Above::Nothing;
        }
        let cell = own.cell(row)?;
        let role = roles.get(usize::from(kinds.value(row)));
        let role = *role.ok_or(EngineError::Storage)?;
        let has_text = matches!(cell.state, State::Value | State::Misfit);
        let text = has_text.then_some(cell.text);
        if cell.state == State::Blank {
            match above {
                Above::Value {
                    text,
                    state,
                    stored,
                } if role == Role::Data => result.add(text.as_deref(), *state, *stored),
                _ => result.add(None, State::Blank, cell.stored),
            }
            continue;
        }
        result.add(text, cell.state, cell.stored);
        match role {
            Role::Data => {
                *above = Above::Value {
                    text: text.map(str::to_owned),
                    state: cell.state,
                    stored: cell.stored,
                }
            }
            Role::Stops => *above = Above::Nothing,
            Role::Nothing => {}
        }
    }
    result.finish(positions)
}

/// A column of a batch with the type that the query promised.
pub(crate) fn array<T: 'static>(batch: &RecordBatch, place: usize) -> Result<&T, EngineError> {
    let found = batch.columns().get(place);
    found
        .and_then(|array| array.as_any().downcast_ref())
        .ok_or(EngineError::Query)
}

/// Gives each different cell of a column with its number of rows, for the profile. Only the rows that the decisions about
/// the table keep are counted. The order is not fixed.
///
/// # Errors
///
/// When the work was stopped, or the engine fails.
pub fn different(
    work: &Work,
    source: SourceColumn<'_>,
    choices: RowChoices,
    mut see: impl FnMut(&str, Stored, u64),
) -> Result<(), EngineError> {
    let kind = source.kind();
    let mut read = work.connection().prepare(&format!(
        "SELECT {}, {kind}, CAST(count(*) AS UBIGINT) FROM {} AS s WHERE {} GROUP BY 1, 2",
        quote::name(&column(source.index)),
        quote::name(source.table),
        read_rows(choices, RowChoice::Keep),
    ))?;
    for batch in read.stream_arrow([])? {
        work.check()?;
        let batch = batch?;
        let texts: &StringArray = array(&batch, 0)?;
        let kinds: &UInt8Array = array(&batch, 1)?;
        let counts: &UInt64Array = array(&batch, 2)?;
        for ((text, kind), count) in texts.iter().zip(kinds.iter()).zip(counts.iter()) {
            let kind = Stored::of_number(kind.unwrap_or_default()).ok_or(EngineError::Storage)?;
            see(text.unwrap_or_default(), kind, count.unwrap_or_default());
        }
    }
    Ok(())
}

/// Gives the results of some programs for the different cells that they read, with the number of rows. Only the rows
/// that the decisions about the table keep are counted. `place` says where a column of the file is.
///
/// An empty cell stays empty here, also when a step gives it the value from above, because no new value comes from it.
/// Without a column of the file there is nothing to see.
///
/// # Errors
///
/// When the work was stopped, or the engine fails.
pub fn results(
    work: &Work,
    table: &str,
    shape: Shape,
    choices: RowChoices,
    programs: &[&Program],
    place: impl Fn(ColumnId) -> Option<usize>,
    mut see: impl FnMut(&[Outcome<'_>], u64),
) -> Result<(), EngineError> {
    let mut files: Vec<ColumnId> = Vec::new();
    for column in programs.iter().flat_map(|program| program.files()) {
        if !files.contains(&column) && place(column).is_some() {
            files.push(column);
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let mut wanted = String::new();
    for index in files.iter().filter_map(|column| place(*column)) {
        let source = SourceColumn {
            table,
            shape,
            index,
        };
        let name = quote::name(&column(index));
        wanted.push_str(&format!("{name}, {}, ", source.kind()));
    }
    let width = files.len() * 2;
    let groups: Vec<String> = (1..=width).map(|place| place.to_string()).collect();
    let mut read = work.connection().prepare(&format!(
        "SELECT {wanted}CAST(count(*) AS UBIGINT) FROM {} AS s WHERE {} GROUP BY {}",
        quote::name(table),
        read_rows(choices, RowChoice::Keep),
        groups.join(", "),
    ))?;
    for batch in read.stream_arrow([])? {
        work.check()?;
        let batch = batch?;
        let counts: &UInt64Array = array(&batch, width)?;
        let columns = (0..files.len())
            .map(|place| {
                Ok(Cells::File {
                    texts: array(&batch, place * 2)?,
                    stored: array(&batch, place * 2 + 1)?,
                })
            })
            .collect::<Result<Vec<_>, EngineError>>()?;
        for row in 0..counts.len() {
            let cells = columns
                .iter()
                .map(|column| column.cell(row))
                .collect::<Result<Vec<_>, _>>()?;
            let cell = |column: ColumnId| {
                let place = files.iter().position(|known| *known == column);
                let cell = place.and_then(|place| cells.get(place).copied());
                cell.unwrap_or(Cell::ABSENT)
            };
            let outcomes: Vec<Outcome<'_>> = programs
                .iter()
                .map(|program| program.run_alone(&cell))
                .collect();
            see(&outcomes, counts.value(row));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{RANGE, SourceColumn, convert, different};
    use crate::EngineError;
    use crate::inputs::Made;
    use crate::source::{Shape, SourceRow, SourceWriter};
    use crate::work::tests::Temporary;
    use ds_recipe::ids::{ColumnId, StepId, ValueId};
    use ds_recipe::private::{Private, Value};
    use ds_recipe::program::Program;
    use ds_recipe::reading::Stored;
    use ds_recipe::reading::number::Mark;
    use ds_recipe::recipe::{Action, Misfits, RowChoice, RowChoices, Step, TypeChoice};
    use ds_recipe::rows::RowKind;

    const SHAPE: Shape = Shape {
        columns: 1,
        with_stored: true,
    };

    /// Words for a missing value, and then exact numbers with a decimal comma.
    fn numbers() -> Program {
        let column = ColumnId(1);
        let words = ValueId(1);
        let actions = [
            Action::Missing { column, words },
            Action::SetType {
                column,
                to: TypeChoice::Decimal {
                    mark: Mark::Comma,
                    scale: 2,
                    unit: None,
                },
                misfits: Misfits::SetAside,
            },
        ];
        let steps: Vec<Step> = (1..)
            .zip(actions)
            .map(|(id, action)| Step {
                id: StepId(id),
                off: false,
                open: false,
                action,
            })
            .collect();
        let mut private = Private::default();
        private
            .values
            .insert(words, Value::Texts(vec!["s/d".to_owned()]));
        Program::of(&steps, column, &Default::default(), &private).unwrap()
    }

    fn write(
        data: &Temporary,
        cells: impl Iterator<Item = (String, Stored)>,
    ) -> SourceColumn<'static> {
        let mut writer = SourceWriter::new(data.get(), "s_1", SHAPE).unwrap();
        for (line, (text, stored)) in (1..).zip(cells) {
            let row = SourceRow {
                line,
                kind: RowKind::Data,
                hidden: false,
                extra: None,
            };
            writer.add(row, [(text.as_str(), stored)]).unwrap();
        }
        writer.finish().unwrap();
        SourceColumn {
            table: "s_1",
            shape: SHAPE,
            index: 0,
        }
    }

    fn cells(data: &Temporary, order: &str) -> Vec<(u64, Option<String>, u8)> {
        let sql = format!("SELECT position, value, state FROM v_1 {order} LIMIT 5");
        let mut read = data.get().connection().prepare(&sql).unwrap();
        let rows = read
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn a_number_of_the_spreadsheet_and_a_text_beside_it_get_their_own_meaning() {
        let data = Temporary::new();
        let source = write(
            &data,
            [
                ("1.234", Stored::Number),
                ("1.234", Stored::Text),
                (" ", Stored::Text),
                ("s/d", Stored::Text),
                ("doce", Stored::Text),
            ]
            .map(|(text, stored)| (text.to_owned(), stored))
            .into_iter(),
        );
        convert(data.get(), &Made::of_column(source, numbers(), "v_1")).unwrap();
        let text = |text: &str| Some(text.to_owned());
        // 1.234 as a number has three decimals, which the column does not hold.
        assert_eq!(
            cells(&data, "ORDER BY position"),
            [
                (0, text("1.234"), 3),
                (1, text("1234"), 2),
                (2, None, 0),
                (3, None, 1),
                (4, text("doce"), 3)
            ]
        );
    }

    #[test]
    fn a_long_column_keeps_its_order_and_says_how_far_it_is() {
        let data = Temporary::new();
        let rows = RANGE + 5000;
        let source = write(&data, (0..rows).map(|row| (row.to_string(), Stored::Text)));
        let watched = data.get().stopper();
        data.get().expect(rows);
        assert_eq!(watched.progress(), (0, rows));
        convert(data.get(), &Made::of_column(source, numbers(), "v_1")).unwrap();
        assert_eq!(watched.progress(), (rows, rows));
        // The order on the disk is the one of the file, because columns are put side by side without a search.
        let wrong: u64 = data
            .get()
            .connection()
            .query_row(
                "SELECT count(*) FROM s_1 POSITIONAL JOIN v_1
                 WHERE s_1.position IS DISTINCT FROM v_1.position OR s_1.c0 IS DISTINCT FROM v_1.value",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(wrong, 0);
    }

    #[test]
    fn stopped_work_leaves_no_table() {
        let data = Temporary::new();
        let source = write(
            &data,
            (0..RANGE * 6).map(|row| (row.to_string(), Stored::Text)),
        );
        let job = data.get().another().unwrap();
        job.expect(RANGE * 6);
        let stopper = job.stopper();
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                while stopper.progress().0 == 0 {
                    std::thread::yield_now();
                }
                stopper.stop();
            });
            convert(&job, &Made::of_column(source, numbers(), "v_1"))
        });
        assert_eq!(result, Err(EngineError::Interrupted));
        assert!(!data.get().has("v_1").unwrap());
        convert(data.get(), &Made::of_column(source, numbers(), "v_1")).unwrap();
        assert!(data.get().has("v_1").unwrap());
    }

    #[test]
    fn a_profile_gets_each_different_cell_of_the_rows_that_are_data() {
        let data = Temporary::new();
        let mut writer = SourceWriter::new(data.get(), "s_1", SHAPE).unwrap();
        let rows = [
            ("1", Stored::Text, RowKind::Data, false),
            ("1", Stored::Number, RowKind::Data, false),
            ("", Stored::Text, RowKind::Data, false),
            ("1", Stored::Text, RowKind::Data, false),
            ("1", Stored::Text, RowKind::Data, true),
            ("Total", Stored::Text, RowKind::Total, false),
        ];
        for (line, (text, stored, kind, hidden)) in (1..).zip(rows) {
            let row = SourceRow {
                line,
                kind,
                hidden,
                extra: None,
            };
            writer.add(row, [(text, stored)]).unwrap();
        }
        writer.finish().unwrap();
        let source = SourceColumn {
            table: "s_1",
            shape: SHAPE,
            index: 0,
        };
        let choices = RowChoices {
            hidden_rows: RowChoice::Remove,
            ..RowChoices::PROPOSED
        };
        let mut seen = Vec::new();
        different(data.get(), source, choices, |text, stored, count| {
            seen.push((text.to_owned(), stored.number(), count));
        })
        .unwrap();
        seen.sort();
        let expected = [("", 0, 1), ("1", 0, 2), ("1", 1, 1)];
        assert_eq!(
            seen,
            expected.map(|(text, kind, count)| (text.to_owned(), kind, count))
        );
    }
}
