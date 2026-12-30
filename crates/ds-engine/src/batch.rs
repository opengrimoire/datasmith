//! Rows that go into a working table in batches.

use crate::EngineError;
use duckdb::Appender;
use duckdb::arrow::array::{ArrayRef, BooleanBuilder, StringBuilder, UInt8Builder, UInt64Builder};
use duckdb::arrow::record_batch::RecordBatch;
use std::sync::Arc;

/// Rows of one batch. It is the size of a vector of the engine, so a batch is never cut.
pub(crate) const ROWS: usize = 2048;

/// Bytes of text after which a batch is written, also when it has few rows. A cell can be a complete document.
const BYTES: usize = 8 * 1024 * 1024;

/// One column of a batch.
pub(crate) enum Builder {
    /// Text, or nothing.
    Text(StringBuilder),
    /// A small number, for a kind or a state.
    Small(UInt8Builder),
    /// A position.
    Large(UInt64Builder),
    /// Yes or no.
    Truth(BooleanBuilder),
}

impl Builder {
    fn finish(&mut self) -> ArrayRef {
        match self {
            Self::Text(builder) => Arc::new(builder.finish()),
            Self::Small(builder) => Arc::new(builder.finish()),
            Self::Large(builder) => Arc::new(builder.finish()),
            Self::Truth(builder) => Arc::new(builder.finish()),
        }
    }
}

/// Collects rows and writes them when there are enough.
pub(crate) struct Batch {
    names: Vec<String>,
    pub(crate) columns: Vec<Builder>,
    rows: usize,
    bytes: usize,
}

impl Batch {
    pub(crate) fn new(columns: Vec<(String, Builder)>) -> Self {
        let (names, columns) = columns.into_iter().unzip();
        Self {
            names,
            columns,
            rows: 0,
            bytes: 0,
        }
    }

    /// Ends a row whose texts have this many bytes.
    pub(crate) fn end_row(
        &mut self,
        bytes: usize,
        appender: &mut Appender<'_>,
    ) -> Result<(), EngineError> {
        self.rows += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        if self.rows >= ROWS || self.bytes >= BYTES {
            self.write(appender)?;
        }
        Ok(())
    }

    /// Writes the rows that wait.
    pub(crate) fn write(&mut self, appender: &mut Appender<'_>) -> Result<(), EngineError> {
        if self.rows == 0 {
            return Ok(());
        }
        let arrays = self.columns.iter_mut().map(Builder::finish);
        // Every column can be empty in a later batch, so all of them say that they can hold nothing.
        let columns = self.names.iter().map(String::as_str).zip(arrays);
        let batch = RecordBatch::try_from_iter_with_nullable(
            columns.map(|(name, array)| (name, array, true)),
        )
        .map_err(|_| EngineError::Query)?;
        appender.append_record_batch(batch)?;
        self.rows = 0;
        self.bytes = 0;
        Ok(())
    }
}
