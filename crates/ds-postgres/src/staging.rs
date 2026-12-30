//! The rows of the files, in temporary tables of the server. They go away with the transaction.

use crate::before::Home;
use crate::error::PostgresError;
use crate::inside::Inside;
use crate::schema::{MOST_COLUMNS, columns, stored};
use crate::session::{Copy, Session};
use ds_output::table::Table;
use ds_recipe::ids::ColumnId;

/// How many bytes go to the server at one time.
const PART: usize = 256 * 1024;

/// What the rows of the files are for the tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// All that the tables will have. A row that is not among them goes away.
    All,
    /// Rows that come to the ones that are there. No row goes away.
    More,
}

/// Takes the rows of the files, while others can still read and write the tables.
pub struct Staging {
    session: Session,
    home: Home,
    mark: Option<String>,
    aim: Aim,
    /// The tables that have all their rows here, in the order in which they came.
    tables: Vec<Table>,
}

impl Staging {
    pub(crate) fn new(session: Session, home: Home, mark: Option<String>, aim: Aim) -> Self {
        Self {
            session,
            home,
            mark,
            aim,
            tables: Vec::new(),
        }
    }

    /// Starts the next table.
    ///
    /// # Errors
    ///
    /// [`PostgresError::TooLarge`] when it has too many columns, and others when the user cannot make temporary
    /// tables or the connection ended.
    pub fn table(&mut self, table: &Table) -> Result<TableWriter<'_>, PostgresError> {
        if columns(table).len() > MOST_COLUMNS {
            return Err(PostgresError::TooLarge);
        }
        let name = staged(self.tables.len());
        let own = table.columns.iter().enumerate();
        let own: Vec<String> = own
            .map(|(place, column)| format!(", c{place} {}", stored(column.kind)))
            .collect();
        let sql = format!(
            "CREATE TEMPORARY TABLE {name} (p bigint, n bigint{}, unsaid text) ON COMMIT DROP",
            own.concat()
        );
        self.session.run(&sql)?;
        self.tables.push(table.clone());
        Ok(TableWriter {
            copy: self.session.copy(&format!("COPY {name} FROM STDIN"))?,
            columns: table.columns.iter().map(|column| column.id).collect(),
            is_numbered: table.generated.is_some(),
            is_all: self.aim == Aim::All,
            line: Vec::with_capacity(PART),
            rows: 0,
        })
    }

    /// Waits until nobody else writes to the tables, and holds them until the end. Others can still read them.
    ///
    /// # Errors
    ///
    /// [`PostgresError::InUse`] when somebody else writes for a long time, or changed the tables since the first
    /// look. Others when the user cannot write to the tables, or the connection ended.
    pub fn lock(mut self) -> Result<Inside, PostgresError> {
        for place in 0..self.tables.len() {
            self.session.run(&format!("ANALYZE {}", staged(place)))?;
        }
        Inside::new(self.session, self.home, (self.mark, self.aim), self.tables)
    }

    /// Ends without a change.
    pub fn leave(self) {
        leave(self.session);
    }
}

/// Ends a transaction and the connection. If the server does not answer, it takes nothing either.
pub(crate) fn leave(mut session: Session) {
    if session.roll_back().is_ok() {
        session.close();
    }
}

/// The name of the temporary table at a place.
pub(crate) fn staged(place: usize) -> String {
    format!("pg_temp.s{place}")
}

/// Sends the rows of one table to the server.
pub struct TableWriter<'a> {
    copy: Copy<'a>,
    columns: Vec<ColumnId>,
    is_numbered: bool,
    /// True when an empty cell is always empty, also when the file does not have its column.
    is_all: bool,
    line: Vec<u8>,
    rows: u64,
}

impl TableWriter<'_> {
    /// Adds a row of a table without a generated number. The cells are exact texts, and `unsaid` has the places of
    /// the columns that the file does not have, such as `,3,7,`.
    ///
    /// # Errors
    ///
    /// [`PostgresError::Zero`] for a text that Postgres cannot keep, and others when the connection ended.
    pub fn row(
        &mut self,
        cells: &[Option<&str>],
        unsaid: Option<&str>,
    ) -> Result<(), PostgresError> {
        if self.is_numbered {
            return Err(PostgresError::Value);
        }
        self.add(None, cells, unsaid)
    }

    /// Adds a row with its generated number.
    ///
    /// # Errors
    ///
    /// See [`Self::row`].
    pub fn numbered(
        &mut self,
        number: i64,
        cells: &[Option<&str>],
        unsaid: Option<&str>,
    ) -> Result<(), PostgresError> {
        if !self.is_numbered {
            return Err(PostgresError::Value);
        }
        self.add(Some(number), cells, unsaid)
    }

    fn add(
        &mut self,
        number: Option<i64>,
        cells: &[Option<&str>],
        unsaid: Option<&str>,
    ) -> Result<(), PostgresError> {
        if cells.len() != self.columns.len() {
            return Err(PostgresError::Value);
        }
        self.rows += 1;
        self.line
            .extend_from_slice(self.rows.to_string().as_bytes());
        self.line.push(b'\t');
        match number {
            Some(number) => self.line.extend_from_slice(number.to_string().as_bytes()),
            None => self.line.extend_from_slice(b"\\N"),
        }
        let unsaid = unsaid.filter(|_| !self.is_all);
        for (place, cell) in cells.iter().chain([&unsaid]).enumerate() {
            self.line.push(b'\t');
            let Some(text) = cell else {
                self.line.extend_from_slice(b"\\N");
                continue;
            };
            if !escaped(&mut self.line, text) {
                let column = self.columns.get(place).copied();
                return Err(column.map_or(PostgresError::Value, PostgresError::Zero));
            }
        }
        self.line.push(b'\n');
        if self.line.len() >= PART {
            self.copy.send(&self.line)?;
            self.line.clear();
        }
        Ok(())
    }

    /// Ends the table, and says how many rows it has.
    ///
    /// # Errors
    ///
    /// [`PostgresError::Value`] when a value does not fit its column, and others when the connection ended.
    pub fn finish(mut self) -> Result<u64, PostgresError> {
        self.copy.send(&self.line)?;
        let there = self.copy.finish()?;
        if there == self.rows {
            Ok(there)
        } else {
            Err(PostgresError::Other(None))
        }
    }
}

/// Adds a text in the way that `COPY` reads it. It is false when the text has a zero byte.
fn escaped(line: &mut Vec<u8>, text: &str) -> bool {
    for byte in text.bytes() {
        match byte {
            0 => return false,
            b'\\' => line.extend_from_slice(b"\\\\"),
            b'\t' => line.extend_from_slice(b"\\t"),
            b'\n' => line.extend_from_slice(b"\\n"),
            b'\r' => line.extend_from_slice(b"\\r"),
            _ => line.push(byte),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::escaped;

    #[test]
    fn a_text_stays_the_same_for_the_server() {
        let mut line = Vec::new();
        assert!(escaped(&mut line, "a\\N\tb\r\nñ"));
        assert_eq!(line, "a\\\\N\\tb\\r\\nñ".as_bytes());
        assert!(!escaped(&mut line, "a\0b"));
    }
}
