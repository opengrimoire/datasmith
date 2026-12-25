//! One column of a table after its steps.
//!
//! A program changes each cell alone, so a column is read in the order of the file, changed by a few threads, and
//! written in the same order. Two columns with the same source and the same program share one table.

use crate::pages::{POSITION, column, count};
use crate::rows::read as read_rows;
use crate::source::{Shape, stored};
use crate::work::{Work, unfinished};
use crate::{EngineError, quote};
use ds_recipe::cells::Program;
use ds_recipe::reading::Stored;
use ds_recipe::recipe::{Area, RowChoice};
use duckdb::arrow::array::{Array, ArrayRef, StringArray, StringBuilder, UInt8Array, UInt64Array};
use duckdb::arrow::record_batch::RecordBatch;
use duckdb::params;
use std::sync::Arc;

/// The value of a cell after the steps, or the text that does not fit.
pub const VALUE: &str = "value";
/// What the cell is, as the number of a [`ds_recipe::cells::State`].
pub const STATE: &str = "state";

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

/// Runs a program over a column and writes the result with a name. `progress` gets the finished rows.
///
/// # Errors
///
/// When the work was stopped, or the engine fails. Then no table has the name.
pub fn convert(
    work: &Work,
    source: SourceColumn<'_>,
    program: &Program,
    table: &str,
    mut progress: impl FnMut(u64),
) -> Result<(), EngineError> {
    let connection = work.connection();
    let rows = count(connection, source.table)?;
    let new = unfinished(table);
    let name = quote::name(&new);
    connection.execute_batch(&format!(
        "DROP TABLE IF EXISTS {name};
         CREATE TABLE {name} ({POSITION} UBIGINT, {VALUE} VARCHAR, {STATE} UTINYINT)"
    ))?;
    let kind = source.kind();
    // The engine reads with several threads, so only this order is the order of the file.
    let mut read = connection.prepare(&format!(
        "SELECT {POSITION}, {}, {kind} FROM {} WHERE {POSITION} >= ? AND {POSITION} < ? ORDER BY {POSITION}",
        quote::name(&column(source.index)),
        quote::name(source.table),
    ))?;
    let mut appender = connection.appender(&new)?;
    let mut start = 0;
    while start < rows {
        work.check()?;
        let end = start.saturating_add(RANGE);
        let mut batches = read.query_arrow(params![start, end])?;
        loop {
            let some: Vec<RecordBatch> = batches.by_ref().take(work.threads() * BATCHES).collect();
            if some.is_empty() {
                break;
            }
            for batch in convert_batches(&some, program, work.threads())? {
                appender.append_record_batch(batch)?;
            }
        }
        start = end;
        progress(start.min(rows));
    }
    appender.flush()?;
    drop(appender);
    work.keep(table, rows)
}

/// Converts batches with some threads and keeps their order.
fn convert_batches(
    batches: &[RecordBatch],
    program: &Program,
    threads: usize,
) -> Result<Vec<RecordBatch>, EngineError> {
    let part = batches.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let threads: Vec<_> = batches
            .chunks(part)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|batch| convert_batch(batch, program))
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

fn convert_batch(batch: &RecordBatch, program: &Program) -> Result<RecordBatch, EngineError> {
    let texts: &StringArray = array(batch, 1)?;
    let kinds: &UInt8Array = array(batch, 2)?;
    let positions: &UInt64Array = array(batch, 0)?;
    let mut values = StringBuilder::with_capacity(texts.len(), texts.value_data().len());
    let mut states = Vec::with_capacity(texts.len());
    for (text, kind) in texts.iter().zip(kinds.iter()) {
        let kind = Stored::of_number(kind.unwrap_or_default()).ok_or(EngineError::Storage)?;
        let outcome = program.run(text.unwrap_or_default(), kind);
        values.append_option(outcome.text.as_deref());
        states.push(outcome.state.number());
    }
    let columns: [(&str, ArrayRef); 3] = [
        (POSITION, Arc::new(positions.clone())),
        (VALUE, Arc::new(values.finish())),
        (STATE, Arc::new(UInt8Array::from(states))),
    ];
    RecordBatch::try_from_iter(columns).map_err(|_| EngineError::Query)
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
    area: &Area,
    mut see: impl FnMut(&str, Stored, u64),
) -> Result<(), EngineError> {
    let kind = source.kind();
    let mut read = work.connection().prepare(&format!(
        "SELECT {}, {kind}, CAST(count(*) AS UBIGINT) FROM {} AS s WHERE {} GROUP BY 1, 2",
        quote::name(&column(source.index)),
        quote::name(source.table),
        read_rows(area, RowChoice::Keep),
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

#[cfg(test)]
mod tests {
    use super::{RANGE, SourceColumn, convert, different};
    use crate::EngineError;
    use crate::source::{Shape, SourceRow, SourceWriter};
    use crate::work::tests::Temporary;
    use ds_recipe::cells::Program;
    use ds_recipe::ids::{AreaId, ColumnId, StepId, ValueId};
    use ds_recipe::private::{Private, Value};
    use ds_recipe::reading::Stored;
    use ds_recipe::reading::number::Mark;
    use ds_recipe::recipe::{Action, Area, Misfits, RowChoice, Step, TypeChoice};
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
        Program::of(&steps, column, &private).unwrap()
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
        convert(data.get(), source, &numbers(), "v_1", |_| {}).unwrap();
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
        let mut seen = Vec::new();
        convert(data.get(), source, &numbers(), "v_1", |rows| {
            seen.push(rows)
        })
        .unwrap();
        assert_eq!(seen, [RANGE, rows]);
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
            (0..RANGE * 2).map(|row| (row.to_string(), Stored::Text)),
        );
        let stopper = data.get().stopper();
        let result = convert(data.get(), source, &numbers(), "v_1", |_| stopper.stop());
        assert_eq!(result, Err(EngineError::Interrupted));
        assert!(!data.get().has("v_1").unwrap());
        data.get().resume();
        convert(data.get(), source, &numbers(), "v_1", |_| {}).unwrap();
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
        let area = Area {
            id: AreaId(1),
            sheet: None,
            header_rows: 1,
            columns: Vec::new(),
            hidden_rows: RowChoice::Remove,
            doubtful_totals: RowChoice::Remove,
            single_cells: RowChoice::Keep,
            open: Vec::new(),
        };
        let mut seen = Vec::new();
        different(data.get(), source, &area, |text, stored, count| {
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
