//! The tables of a SQLite file that belongs to somebody else. It is only read.
//!
//! One transaction gives all rows, so every pass sees the same content, also when another program writes. The hash comes
//! from the rows and not from the bytes, because the last rows can be in a second file for some time.

use crate::cell::{Cell, Row, Stored};
use crate::error::ReadError;
use crate::layout::Table;
use crate::limits::Limits;
use crate::sheet::{Sheet, number_text};
use crate::watch::Watch;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{
    AssertSqlSafe, ConnectOptions, Connection, Decode, Row as _, Sqlite, TypeInfo, ValueRef,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::SystemTime;
use tokio::runtime::{Builder, Runtime};

/// The first bytes of each SQLite file.
pub(crate) const SIGNATURE: &[u8] = b"SQLite format 3\0";
/// Bytes that a value can have when it is not text. It is then an identifier, and not a picture or a file.
const LONGEST_CODE: usize = 64;
/// Rows that go from one thread to the other together.
const BATCH: usize = 256;
/// Bytes of the values that go together, when a few rows have more than this.
const BATCH_BYTES: usize = 4 * 1024 * 1024;
/// Batches that wait.
const WAITING: usize = 4;
/// Memory that SQLite can use in this program. A small file can define columns that become very large values.
const MEMORY: usize = 256 * 1024 * 1024;
/// Steps of SQLite between two looks at the wish to stop.
const STEPS: i32 = 10_000;

/// A part of a database that nobody reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    /// The name of the table.
    pub table: String,
    /// The name of the column, or `None` when it is the complete table.
    pub column: Option<String>,
    /// Why nobody reads it.
    pub why: WhyOut,
}

/// Why a part of a database is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WhyOut {
    /// It is a view, which has no rows of its own.
    View,
    /// Another program makes its rows.
    Virtual,
    /// It has no rows.
    Empty,
    /// Its lists have other lists with objects or with many values, so they are no rows of a table.
    Lists,
    /// It has files, pictures, damaged letters or values over the limit.
    Content,
    /// SQLite cannot read it.
    Unreadable,
    /// The user does not have the right to read it.
    Denied,
    /// The server does not show all its rows to the user.
    Hidden,
}

/// What a database says about the key of a table and about other tables. It is not always true for the rows: SQLite
/// does not check references unless a program asks for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Links {
    /// The columns that name a row, or nothing.
    pub key: Vec<String>,
    /// The columns whose values are in other tables.
    pub references: Vec<Link>,
    /// The columns that only say the position of a row in this file, so no other file has their values.
    pub positions: Vec<String>,
}

/// Columns whose values are in another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// The columns.
    pub columns: Vec<String>,
    /// The other table.
    pub table: String,
    /// Its columns, in the same order.
    pub to: Vec<String>,
}

/// A table with its columns, in their order.
struct Known {
    name: String,
    columns: Vec<String>,
    rows: u64,
    links: Links,
}

impl Known {
    /// The name of a column as the table writes it. SQLite does not see if a letter is a capital.
    fn column(&self, name: &str) -> Option<String> {
        let mut columns = self.columns.iter();
        columns
            .find(|column| column.eq_ignore_ascii_case(name))
            .cloned()
    }

    fn all(&self, names: &[String]) -> Option<Vec<String>> {
        names.iter().map(|name| self.column(name)).collect()
    }
}

/// A reference as SQLite gives it.
#[derive(Default)]
struct Declared {
    table: String,
    from: Vec<String>,
    to: Vec<String>,
}

/// A value of a cell.
enum Value {
    Nothing,
    Whole(i64),
    Real(f64),
    Text(String),
    /// A text whose bytes are no letters.
    Damaged(Vec<u8>),
    Bytes(Vec<u8>),
}

/// An open database.
pub struct Database {
    connection: Option<SqliteConnection>,
    runtime: Runtime,
    tables: Vec<Known>,
    left_out: Vec<LeftOut>,
    hash: String,
    /// The file, when SQLite reads it without looking at what other programs do.
    alone: Option<Alone>,
}

/// A database whose rows are all in its first file.
struct Alone {
    path: PathBuf,
    stamp: (u64, Option<SystemTime>),
}

impl Alone {
    /// Gives the file when SQLite would need to write beside it only to read it.
    fn of(path: &Path) -> Result<Option<Self>, ReadError> {
        let mut start = [0_u8; 20];
        let read = File::open(path).and_then(|mut file| file.read_exact(&mut start));
        read.map_err(|error| match error.kind() {
            std::io::ErrorKind::UnexpectedEof => ReadError::Broken,
            _ => ReadError::from(&error),
        })?;
        // The number 2 says that the last rows go to a second file first.
        let has_second = start.ends_with(&[2, 2]);
        Ok(if has_second && beside(path)? == 0 {
            Some(Self {
                path: path.to_owned(),
                stamp: stamp(path)?,
            })
        } else {
            None
        })
    }

    fn check(&self) -> Result<(), ReadError> {
        if stamp(&self.path)? == self.stamp && beside(&self.path)? == 0 {
            Ok(())
        } else {
            Err(ReadError::Changed)
        }
    }
}

fn stamp(path: &Path) -> Result<(u64, Option<SystemTime>), ReadError> {
    let information = std::fs::metadata(path).map_err(|error| ReadError::from(&error))?;
    Ok((information.len(), information.modified().ok()))
}

/// The bytes of the second file, where the last rows wait.
fn beside(path: &Path) -> Result<u64, ReadError> {
    let mut name = path.as_os_str().to_owned();
    name.push("-wal");
    match std::fs::metadata(PathBuf::from(name)) {
        Ok(information) => Ok(information.len()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(ReadError::from(&error)),
    }
}

/// Errors of SQLite can have values and names, so only their number is used.
fn problem(error: &sqlx::Error) -> ReadError {
    match error {
        sqlx::Error::Io(error) => ReadError::from(error),
        error => match code(error) {
            // The last two say that another program stopped in the middle, and that only a writer can repair it.
            Some(5 | 6 | 8 | 10) => ReadError::Locked,
            Some(3 | 14 | 23) => ReadError::Unreadable,
            Some(7 | 18) => ReadError::TooLarge,
            Some(9) => ReadError::Stopped,
            _ => ReadError::Broken,
        },
    }
}

fn code(error: &sqlx::Error) -> Option<i32> {
    let code = error.as_database_error()?.code()?.parse::<i32>().ok()?;
    // The higher bits have details.
    Some(code & 0xff)
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Takes a value as SQLite has it.
fn value(row: &SqliteRow, place: usize) -> Result<Value, sqlx::Error> {
    let found = row.try_get_raw(place)?;
    if found.is_null() {
        return Ok(Value::Nothing);
    }
    let kind = found.type_info().name().to_owned();
    let wrong = sqlx::Error::Decode;
    Ok(match kind.as_str() {
        "INTEGER" => Value::Whole(<i64 as Decode<Sqlite>>::decode(found).map_err(wrong)?),
        "REAL" => Value::Real(<f64 as Decode<Sqlite>>::decode(found).map_err(wrong)?),
        "TEXT" => {
            // A value that was read as text cannot be read as bytes, so the bytes go first.
            let bytes = <Vec<u8> as Decode<Sqlite>>::decode(found).map_err(wrong)?;
            match String::from_utf8(bytes) {
                Ok(text) => Value::Text(text),
                Err(error) => Value::Damaged(error.into_bytes()),
            }
        }
        _ => Value::Bytes(<Vec<u8> as Decode<Sqlite>>::decode(found).map_err(wrong)?),
    })
}

impl Value {
    /// The bytes that it needs beside its own size.
    const fn length(&self) -> usize {
        match self {
            Self::Nothing | Self::Whole(_) | Self::Real(_) => 0,
            Self::Text(text) => text.len(),
            Self::Damaged(bytes) | Self::Bytes(bytes) => bytes.len(),
        }
    }

    /// Adds the value to the hash of its row. The length keeps two neighbors apart.
    fn add_to(&self, hash: &mut Sha256) {
        let mut add = |mark: u8, bytes: &[u8]| {
            hash.update([mark]);
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        match self {
            Self::Nothing => add(0, &[]),
            Self::Whole(number) => add(1, &number.to_le_bytes()),
            Self::Real(number) => add(2, &number.to_bits().to_le_bytes()),
            Self::Text(text) => add(3, text.as_bytes()),
            Self::Damaged(bytes) => add(4, bytes),
            Self::Bytes(bytes) => add(5, bytes),
        }
    }

    fn cell(self) -> Cell {
        match self {
            Self::Nothing => Cell::default(),
            Self::Whole(number) => Cell::new(number.to_string(), Stored::Number),
            Self::Real(number) if number.is_finite() => {
                Cell::new(number_text(number), Stored::Number)
            }
            Self::Real(number) => Cell::text(number.to_string()),
            Self::Text(text) => Cell::text(text),
            // Only columns whose values are all short codes come to this place.
            Self::Damaged(bytes) | Self::Bytes(bytes) => Cell::text(code_text(&bytes)),
        }
    }
}

pub(crate) fn code_text(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a text cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// What the values of a column are.
#[derive(Clone, Copy, Default)]
struct Kinds {
    has_codes: bool,
    has_others: bool,
    is_unfit: bool,
}

impl Kinds {
    fn see(&mut self, value: &Value) {
        match value {
            Value::Nothing => {}
            Value::Damaged(_) => self.is_unfit = true,
            Value::Bytes(bytes) => {
                self.has_codes = true;
                self.is_unfit |= bytes.len() > LONGEST_CODE;
            }
            Value::Whole(_) | Value::Real(_) | Value::Text(_) => self.has_others = true,
        }
    }

    /// Codes beside texts would look like texts.
    const fn is_left_out(self) -> bool {
        self.is_unfit || (self.has_codes && self.has_others)
    }
}

/// A hash of many rows that does not depend on their order. Equal rows count each time.
#[derive(Default)]
pub(crate) struct Sum {
    pub(crate) rows: u64,
    pub(crate) parts: [u128; 2],
}

impl Sum {
    /// Adds the SHA-256 of a row.
    pub(crate) fn add(&mut self, row: &[u8]) {
        for (part, bytes) in self.parts.iter_mut().zip(row.as_chunks::<16>().0) {
            *part = part.wrapping_add(u128::from_le_bytes(*bytes));
        }
        self.rows += 1;
    }
}

impl Database {
    /// Opens a database and looks at all its rows one time.
    ///
    /// # Errors
    ///
    /// When it is damaged, over a limit or without a table, when another program does not let us read it, or when a
    /// person stopped it.
    pub fn open(path: &Path, limits: &Limits, watch: &Arc<Watch>) -> Result<Self, ReadError> {
        // The last rows can wait beside the file itself, and not beside a link to it.
        let path = std::fs::canonicalize(path).map_err(|error| ReadError::from(&error))?;
        if beside(&path)? > limits.file_bytes {
            return Err(ReadError::TooLarge);
        }
        let alone = Alone::of(&path)?;
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .read_only(true)
            .immutable(alone.is_some())
            .disable_statement_logging();
        let runtime = Builder::new_current_thread().enable_time().build();
        let runtime = runtime.map_err(|error| ReadError::from(&error))?;
        let connection = runtime.block_on(options.connect());
        let mut connection = connection.map_err(|error| problem(&error))?;
        let stop = Arc::clone(watch);
        let handle = runtime.block_on(connection.lock_handle());
        let mut handle = handle.map_err(|error| problem(&error))?;
        handle.set_progress_handler(STEPS, move || !stop.is_stopped());
        drop(handle);
        let mut database = Self {
            connection: Some(connection),
            runtime,
            tables: Vec::new(),
            left_out: Vec::new(),
            hash: String::new(),
            alone,
        };
        // The database can say in its own definitions which functions run, and it is not ours.
        let memory = format!("PRAGMA hard_heap_limit = {MEMORY}");
        for statement in [
            "PRAGMA trusted_schema = OFF",
            "PRAGMA query_only = ON",
            "PRAGMA cell_size_check = ON",
            &memory,
            "BEGIN",
        ] {
            database.rows(statement)?;
        }
        database.look(limits, watch)?;
        if database.tables.is_empty() {
            return Err(ReadError::NoTable);
        }
        database.check()?;
        Ok(database)
    }

    /// Its tables with rows, in the order of their names.
    pub(crate) fn sheets(&self) -> Vec<Sheet> {
        let tables = self.tables.iter();
        let sheets = tables.map(|table| Sheet {
            name: table.name.clone(),
            hidden: false,
        });
        sheets.collect()
    }

    /// What nobody reads.
    pub(crate) fn left_out(&self) -> &[LeftOut] {
        &self.left_out
    }

    /// The hash of all rows and names.
    pub(crate) fn hash(&self) -> &str {
        &self.hash
    }

    /// A table as the database says that it is. Its first row has the names.
    pub(crate) fn declared(&self, name: &str) -> Option<Table> {
        let table = self.tables.iter().find(|table| table.name == name)?;
        Some(Table::declared(&table.columns, table.rows))
    }

    /// What the database says about the key and the references of a table.
    pub(crate) fn links(&self, name: &str) -> Option<&Links> {
        let table = self.tables.iter().find(|table| table.name == name)?;
        Some(&table.links)
    }

    /// Fails when another program wrote where nobody could see it.
    pub(crate) fn check(&self) -> Result<(), ReadError> {
        self.alone.as_ref().map_or(Ok(()), Alone::check)
    }

    fn rows(&mut self, sql: &str) -> Result<Vec<SqliteRow>, ReadError> {
        let connection = self.connection.as_mut().ok_or(ReadError::Broken)?;
        let query = sqlx::query(AssertSqlSafe(sql.to_owned()));
        let rows = self.runtime.block_on(query.fetch_all(connection));
        rows.map_err(|error| problem(&error))
    }

    /// Asks what the database says about a table. A file can have a view with the name of the function that says the
    /// same, but not one that takes the place of a `PRAGMA`.
    fn about(&mut self, what: &str, table: &str) -> Result<Vec<SqliteRow>, ReadError> {
        self.rows(&format!("PRAGMA main.{what}({})", quoted(table)))
    }

    /// The columns of a table with their place in its key, which is zero for the others.
    fn columns(&mut self, table: &str) -> Result<Vec<(String, i64)>, ReadError> {
        let mut columns = Vec::new();
        for row in self.about("table_xinfo", table)? {
            let read = || {
                Ok((
                    row.try_get("name")?,
                    row.try_get("pk")?,
                    row.try_get::<i64, _>("hidden")?,
                ))
            };
            let (name, key, hidden) = read().map_err(|_: sqlx::Error| ReadError::Broken)?;
            // The value 1 is a column that a virtual table hides.
            if hidden != 1 {
                columns.push((name, key));
            }
        }
        Ok(columns)
    }

    /// Finds the tables, and reads their rows for the hash.
    fn look(&mut self, limits: &Limits, watch: &Watch) -> Result<(), ReadError> {
        let mut found: Vec<(String, String)> = Vec::new();
        for row in self.rows("PRAGMA main.table_list")? {
            let read = || Ok((row.try_get("name")?, row.try_get("type")?));
            let (name, kind): (String, _) = read().map_err(|_: sqlx::Error| ReadError::Broken)?;
            let start = name.as_bytes().first_chunk::<7>();
            // SQLite keeps this start for its own tables.
            if !start.is_some_and(|start| start.eq_ignore_ascii_case(b"sqlite_")) {
                found.push((name, kind));
            }
        }
        if found.len() > limits.tables {
            return Err(ReadError::TooLarge);
        }
        found.sort_unstable();
        let mut all = Sha256::new();
        for (name, kind) in found {
            let why = match kind.as_str() {
                "table" => self.look_at(&name, limits, watch, &mut all)?,
                "view" => Some(WhyOut::View),
                // The tables where a virtual one keeps its rows.
                "shadow" => None,
                _ => Some(WhyOut::Virtual),
            };
            self.left_out.extend(why.map(|why| LeftOut {
                table: name,
                column: None,
                why,
            }));
        }
        self.look_at_keys()?;
        self.look_at_references()?;
        self.hash = code_text(&all.finalize());
        Ok(())
    }

    /// Finds the declared keys. A key with a column that nobody reads is none.
    fn look_at_keys(&mut self) -> Result<(), ReadError> {
        for place in 0..self.tables.len() {
            let mut columns = self.columns(&self.tables[place].name.clone())?;
            columns.retain(|(_, key)| *key > 0);
            columns.sort_by_key(|(_, key)| *key);
            let names: Vec<String> = columns.into_iter().map(|(name, _)| name).collect();
            let table = &mut self.tables[place];
            table.links.key = table.all(&names).unwrap_or_default();
        }
        Ok(())
    }

    /// Finds the declared references between the tables that somebody reads.
    fn look_at_references(&mut self) -> Result<(), ReadError> {
        for place in 0..self.tables.len() {
            // SQLite gives the columns of one reference in their order.
            let found = self.about("foreign_key_list", &self.tables[place].name.clone())?;
            let mut declared: BTreeMap<i64, Declared> = BTreeMap::new();
            for row in found {
                let read = || -> Result<_, sqlx::Error> {
                    Ok((
                        row.try_get::<i64, _>("id")?,
                        row.try_get::<String, _>("table")?,
                        row.try_get::<String, _>("from")?,
                        row.try_get::<Option<String>, _>("to")?,
                    ))
                };
                let (id, table, from, to) = read().map_err(|_| ReadError::Broken)?;
                let one = declared.entry(id).or_default();
                one.table = table;
                one.from.push(from);
                one.to.extend(to);
            }
            let links = declared.into_values();
            let links = links.filter_map(|one| self.link(&self.tables[place], &one));
            self.tables[place].links.references = links.collect();
        }
        Ok(())
    }

    /// A reference with the names as the tables write them. Without the columns of the other table it means its key.
    fn link(&self, table: &Known, declared: &Declared) -> Option<Link> {
        let mut tables = self.tables.iter();
        let other = tables.find(|other| other.name.eq_ignore_ascii_case(&declared.table))?;
        let to = if declared.to.is_empty() {
            other.links.key.clone()
        } else {
            other.all(&declared.to)?
        };
        let columns = table.all(&declared.from)?;
        (columns.len() == to.len()).then(|| Link {
            columns,
            table: other.name.clone(),
            to,
        })
    }

    /// Looks at one table, and says why nobody reads it.
    fn look_at(
        &mut self,
        name: &str,
        limits: &Limits,
        watch: &Watch,
        all: &mut Sha256,
    ) -> Result<Option<WhyOut>, ReadError> {
        let columns = self.columns(name)?.into_iter();
        let columns: Vec<String> = columns.map(|(name, _)| name).collect();
        if columns.len() > limits.columns {
            return Err(ReadError::TooLarge);
        }
        let mut sum = Sum::default();
        let mut kinds = vec![Kinds::default(); columns.len()];
        watch.begin(0);
        let read = self.scan(name, &columns, limits, |values| {
            watch.row();
            let mut row = Sha256::new();
            values.iter().for_each(|value| value.add_to(&mut row));
            sum.add(&row.finalize());
            for (kinds, value) in kinds.iter_mut().zip(&values) {
                kinds.see(value);
            }
            if watch.is_stopped() || sum.rows > limits.rows {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        });
        if watch.is_stopped() {
            return Err(ReadError::Stopped);
        }
        if sum.rows > limits.rows {
            return Err(ReadError::TooLarge);
        }
        let mut add = |bytes: &[u8]| {
            all.update((bytes.len() as u64).to_le_bytes());
            all.update(bytes);
        };
        add(name.as_bytes());
        columns.iter().for_each(|column| add(column.as_bytes()));
        match read? {
            Reached::End => {}
            Reached::Nothing => return Ok(Some(WhyOut::Unreadable)),
        }
        add(&sum.rows.to_le_bytes());
        sum.parts.iter().for_each(|part| add(&part.to_le_bytes()));
        if sum.rows == 0 {
            return Ok(Some(WhyOut::Empty));
        }
        let (left, kept): (Vec<_>, Vec<_>) = columns
            .into_iter()
            .zip(kinds)
            .partition(|(_, kinds)| kinds.is_left_out());
        if kept.is_empty() {
            return Ok(Some(WhyOut::Content));
        }
        self.left_out
            .extend(left.into_iter().map(|(column, _)| LeftOut {
                table: name.to_owned(),
                column: Some(column),
                why: WhyOut::Content,
            }));
        self.tables.push(Known {
            name: name.to_owned(),
            columns: kept.into_iter().map(|(column, _)| column).collect(),
            rows: sum.rows,
            links: Links::default(),
        });
        Ok(None)
    }

    /// Gives the names of a table as its first row, and then its rows in the order of the database.
    pub(crate) fn read_rows(
        &mut self,
        name: &str,
        limits: &Limits,
        mut sink: impl FnMut(Row) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        let known = self.tables.iter().find(|table| table.name == name);
        let columns = known.ok_or(ReadError::NoTable)?.columns.clone();
        let mut number = 1;
        let row = |number, cells| Row {
            number,
            cells,
            ..Row::default()
        };
        if sink(row(number, columns.iter().map(Cell::text).collect())).is_break() {
            return Ok(());
        }
        let read = self.scan(name, &columns, limits, |values| {
            number += 1;
            sink(row(number, values.into_iter().map(Value::cell).collect()))
        })?;
        match read {
            Reached::End => Ok(()),
            Reached::Nothing => Err(ReadError::Broken),
        }
    }

    /// Reads a table with one thread for SQLite and this one for the rows, so memory only has a few of them.
    fn scan(
        &mut self,
        table: &str,
        columns: &[String],
        limits: &Limits,
        mut see: impl FnMut(Vec<Value>) -> ControlFlow<()>,
    ) -> Result<Reached, ReadError> {
        let longest = limits.cell_bytes;
        let list = columns.iter().map(|column| {
            let column = quoted(column);
            // A value over the limit does not come to memory. It becomes bytes that no code has.
            format!(
                "CASE WHEN octet_length({column}) > {longest} THEN zeroblob({}) ELSE {column} END",
                LONGEST_CODE + 1
            )
        });
        let list: Vec<String> = list.collect();
        // An index can give the rows in another order.
        let sql = format!(
            "SELECT {} FROM main.{} NOT INDEXED",
            list.join(", "),
            quoted(table)
        );
        let connection = self.connection.as_mut().ok_or(ReadError::Broken)?;
        let runtime = &self.runtime;
        let (count, most) = (columns.len(), limits.row_bytes);
        let done = thread::scope(|scope| {
            let (sender, receiver) = sync_channel::<Vec<Vec<Value>>>(WAITING);
            let reader = scope.spawn(move || {
                let (mut batch, mut bytes) = (Vec::with_capacity(BATCH), 0);
                let gone = |_| sqlx::Error::WorkerCrashed;
                let query = sqlx::query(AssertSqlSafe(sql)).try_map(|row: SqliteRow| {
                    let values = (0..count).map(|place| value(&row, place));
                    let values = values.collect::<Result<Vec<_>, _>>()?;
                    let length: usize = values.iter().map(Value::length).sum();
                    if length > most {
                        return Err(sqlx::Error::RowNotFound);
                    }
                    bytes += length;
                    batch.push(values);
                    if batch.len() == BATCH || bytes > BATCH_BYTES {
                        bytes = 0;
                        sender.send(std::mem::take(&mut batch)).map_err(gone)?;
                    }
                    Ok(())
                });
                let read = runtime.block_on(query.fetch_all(connection)).map(drop);
                read.and_then(|()| sender.send(batch).map_err(gone))
            });
            let mut is_stopped = false;
            'rows: for batch in receiver {
                for values in batch {
                    if see(values).is_break() {
                        is_stopped = true;
                        break 'rows;
                    }
                }
            }
            let read = reader
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            if is_stopped { Ok(()) } else { read }
        });
        match done {
            Ok(()) => Ok(Reached::End),
            // A definition that SQLite does not know here, such as a function of another program.
            Err(error) if code(&error) == Some(1) => Ok(Reached::Nothing),
            // The only one that this pass makes itself, for a row over the limit.
            Err(sqlx::Error::RowNotFound) => Err(ReadError::TooLarge),
            Err(error) => Err(problem(&error)),
        }
    }
}

/// How far a pass over a table came.
enum Reached {
    /// Until the end, or until nobody wanted more rows.
    End,
    /// SQLite does not know how to read it.
    Nothing,
}

/// Windows does not let anybody move a file that is still open.
impl Drop for Database {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            // Nothing was written, so there is nothing to lose.
            let _ = self.runtime.block_on(connection.close());
        }
    }
}

#[cfg(test)]
mod tests;
