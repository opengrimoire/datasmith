//! Puts rows into a database that keeps the ones it has.
//!
//! The rows wait in a file of the project first, so the database is only locked while it is compared and changed. All
//! of it is one transaction. A new file in its place would be simpler, but a program that has the old one open would go
//! on writing to a file that nobody sees anymore.

use super::place::{resolve, shared};
use super::prints::{Before, version};
use super::rows::{Open, TableWriter, add};
use super::schema::{create, quoted, stored};
use super::writer::alone;
use crate::OutputError;
use crate::table::Table;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::ColumnId;
use ds_recipe::recipe::Blanks;
use sqlx::Row;
use sqlx::sqlite::{SqliteArguments, SqliteConnectOptions};
use std::fs::{self, File};
use std::io;
use std::path::Path;
use tempfile::TempPath;

/// Rows that one statement changes. SQLite keeps them in memory in the meantime, and a stop waits for them.
const STEP: u64 = 20_000;

/// Letters of a value that a question shows.
const LONGEST_SHOWN: u8 = 120;

/// Takes the rows of all tables into a file of the project.
pub struct Staging {
    // The order matters: the connection closes before the file is removed.
    open: Open,
    file: TempPath,
    tables: Vec<Table>,
    written: Vec<(String, u64)>,
}

impl Staging {
    /// Starts with an empty file. What a crash left with this name goes away.
    ///
    /// # Errors
    ///
    /// When the system does not allow to write there.
    pub fn new(file: &Path) -> Result<Self, OutputError> {
        match fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        }
        File::options().write(true).create_new(true).open(file)?;
        let file = TempPath::try_from_path(file)?;
        let mut open = Open::new(&alone(&file))?;
        open.say("BEGIN")?;
        Ok(Self {
            open,
            file,
            tables: Vec::new(),
            written: Vec::new(),
        })
    }

    /// Takes the rows of a table. Its columns have the types of the database, so equal values are equal here too.
    ///
    /// Nothing says which row of the database is the same as one of a table without a key of its own, so all the rows
    /// that such a table gets here are new ones, with the numbers that they will have.
    ///
    /// # Errors
    ///
    /// When the disk is full.
    pub fn table(&mut self, table: &Table) -> Result<TableWriter<'_>, OutputError> {
        let name = staged(self.tables.len());
        let number = table.generated.as_ref().map_or("", |_| "n INTEGER, ");
        let columns = table.columns.iter().enumerate().map(|(place, column)| {
            let kind = stored(column.kind, column.digits);
            format!("c{place} {kind}, ")
        });
        let columns: String = columns.collect();
        self.open.say(&format!(
            "CREATE TABLE {name} ({number}{columns}unsaid TEXT)"
        ))?;
        self.tables.push(table.clone());
        TableWriter::new(&mut self.open, &mut self.written, table, Some(name))
    }

    /// Completes the file.
    ///
    /// # Errors
    ///
    /// When the disk is full, or a table did not get all its rows.
    pub fn finish(mut self) -> Result<Staged, OutputError> {
        if self.written.len() != self.tables.len() {
            return Err(OutputError::Write);
        }
        self.open.say("COMMIT")?;
        self.open.close()?;
        Ok(Staged {
            file: self.file,
            tables: self.tables,
        })
    }
}

/// The name of a table in the file of the project.
fn staged(place: usize) -> String {
    format!("s{place}")
}

/// The rows of all tables, which wait for a database.
pub struct Staged {
    file: TempPath,
    tables: Vec<Table>,
}

impl Staged {
    /// Starts the transaction in a database whose rows were read before. Other programs can read it until the end, but
    /// not change it.
    ///
    /// # Errors
    ///
    /// [`OutputError::Changed`] when the database does not have these tables with exactly this structure,
    /// [`OutputError::InUse`] when another program changed it after the first look, or works with it now, and others
    /// when it cannot be read.
    pub fn begin(self, before: Before) -> Result<Inside, OutputError> {
        let mut inside = self.lock(before)?;
        if !has_structure(&mut inside.open, &inside.tables)? {
            return Err(OutputError::Changed);
        }
        inside.alone = inside.lost()?;
        Ok(inside)
    }

    /// Starts the transaction, and only looks if another program changed the database after the first look.
    pub(super) fn lock(self, before: Before) -> Result<Inside, OutputError> {
        let Self { file, tables } = self;
        let Before {
            mut open,
            version: seen,
        } = before;
        let mut name = SqliteArguments::default();
        let path = file.to_str().ok_or(OutputError::Write)?;
        add(&mut name, path.to_owned())?;
        open.run("ATTACH ? AS staged".to_owned(), name)?;
        open.say("BEGIN IMMEDIATE")?;
        if version(&mut open)? != seen {
            return Err(OutputError::InUse);
        }
        let [old] = open.numbers(
            "SELECT user_version & 0x7fffffff FROM pragma_user_version".to_owned(),
            SqliteArguments::default(),
        )?;
        let random = getrandom::u32().map_err(|_| OutputError::Write)? >> 1;
        // The number says that this run saved something, so it has to be another one.
        let number = if u64::from(random) == old {
            random ^ 1
        } else {
            random
        };
        Ok(Inside {
            open,
            _file: file,
            tables,
            number,
            alone: Vec::new(),
            is_empty: false,
        })
    }
}

/// What the rows of a table are for the database, before anything changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    /// Rows that the database has.
    pub before: u64,
    /// Rows that come from the files.
    pub rows: u64,
    /// Rows whose key is not in the database.
    pub new: u64,
    /// Rows whose key is there, and the files have another value for it.
    pub others: u64,
    /// Rows whose key is there, and a cell is blank in the files and has a value in the database.
    pub blanks: u64,
    /// Rows whose key is there and that are one of these two, or both.
    pub changed: u64,
    /// Rows where the database has a value and the files say nothing about it. The value stays.
    pub unsaid: u64,
}

/// A cell that is not the same in the database and in the files, to show it to a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The columns that name the row, with their values.
    pub key: Vec<(ColumnId, String)>,
    /// The column of the cell.
    pub column: ColumnId,
    /// Its value in the database, if it has one.
    pub database: Option<String>,
    /// Its value in the files, if they have one.
    pub files: Option<String>,
}

/// A transaction in the database of a person. Without [`Self::commit`], nothing changes.
pub struct Inside {
    // The order matters: the connection closes before the file is removed.
    pub(super) open: Open,
    _file: TempPath,
    pub(super) tables: Vec<Table>,
    number: u32,
    /// The references to nothing that each table had before.
    alone: Vec<u64>,
    /// True when the tables are new, so no row can be there already.
    is_empty: bool,
}

impl Inside {
    /// The number that the database gets with the transaction. A record with it can say after a crash if the run saved.
    #[must_use]
    pub const fn number(&self) -> u32 {
        self.number
    }

    /// Says that the tables are new. All their references have to be right then.
    pub(super) fn starts_empty(&mut self) {
        self.is_empty = true;
        self.alone = vec![0; self.tables.len()];
    }

    /// Compares the rows of a table with the ones of the database. `table` is its place in the order of [`Staging`].
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn compare(&mut self, table: usize) -> Result<Compared, OutputError> {
        let own = self.table(table)?;
        let names = Names::of(own, table);
        if !own.has_own_key() {
            let sql = format!("SELECT count(*) FROM staged.{}", names.staged);
            let [rows] = self.open.numbers(sql, SqliteArguments::default())?;
            return Ok(Compared {
                before: self.count(table)?,
                rows,
                new: rows,
                ..Compared::default()
            });
        }
        let [other, blank, unsaid] = names.conditions();
        let Names { main, staged, .. } = &names;
        let is_there = format!("m.{} IS NOT NULL", names.first_key()?);
        // A sum can only refer to 2,000 columns, so the sums are over the answers. The limit keeps SQLite from making
        // one query of the two.
        let answers = format!(
            "SELECT {is_there} AS there, {other} AS other, {blank} AS blank, {unsaid} AS unsaid \
             FROM staged.{staged} AS s LEFT JOIN main.{main} AS m ON {} LIMIT -1",
            names.same_key(),
        );
        let sums = ["NOT there", "there AND other", "there AND blank"]
            .into_iter()
            .chain(["there AND (other OR blank)", "there AND unsaid"])
            .map(|sum| format!("CAST(total({sum}) AS INTEGER)"));
        let sql = format!(
            "SELECT count(*), {} FROM ({answers})",
            sums.collect::<Vec<_>>().join(", ")
        );
        let [rows, new, others, blanks, changed, unsaid] =
            self.open.numbers(sql, SqliteArguments::default())?;
        Ok(Compared {
            before: self.count(table)?,
            rows,
            new,
            others,
            blanks,
            changed,
            unsaid,
        })
    }

    /// Gives the first cells that are not the same, at most `most` and one of each row. With `only_blank`, these are
    /// the ones that are blank in the files and have a value in the database.
    ///
    /// # Errors
    ///
    /// When the database cannot be read.
    pub fn differences(
        &mut self,
        table: usize,
        only_blank: bool,
        most: u8,
    ) -> Result<Vec<Difference>, OutputError> {
        let own = self.table(table)?.clone();
        let names = Names::of(&own, table);
        let pairs = format!(
            "staged.{} AS s JOIN main.{} AS m ON {}",
            names.staged,
            names.main,
            names.same_key()
        );
        let which = |[other, blank, _]: &[String; 3]| {
            if only_blank {
                blank.clone()
            } else {
                format!("({other} OR {blank})")
            }
        };
        let sql = format!(
            "SELECT CAST(s.rowid AS TEXT) FROM {pairs} WHERE {} ORDER BY s.rowid LIMIT {most}",
            which(&names.conditions())
        );
        let rows = self.open.texts(sql, SqliteArguments::default())?;
        let mut found = Vec::with_capacity(rows.len());
        for row in rows {
            let row: i64 = row.parse().map_err(|_| OutputError::Write)?;
            let mut key = Vec::with_capacity(names.key.len());
            for place in &names.key {
                let column = own.columns.get(*place).ok_or(OutputError::Write)?;
                let value = shown(&format!("s.c{place}"), column.kind);
                let sql = format!("SELECT {value}, NULL FROM {pairs} WHERE s.rowid = ?");
                let (value, _) = self.two(sql, row)?.ok_or(OutputError::Write)?;
                key.push((column.id, value.unwrap_or_default()));
            }
            for (place, column) in own.columns.iter().enumerate() {
                let Some(name) = names.columns.get(place) else {
                    return Err(OutputError::Write);
                };
                if names.key.contains(&place) {
                    continue;
                }
                let sql = format!(
                    "SELECT {}, {} FROM {pairs} WHERE s.rowid = ? AND {}",
                    shown(&format!("m.{name}"), column.kind),
                    shown(&format!("s.c{place}"), column.kind),
                    which(&differs(place, name)),
                );
                if let Some((database, files)) = self.two(sql, row)? {
                    found.push(Difference {
                        key,
                        column: column.id,
                        database,
                        files,
                    });
                    break;
                }
            }
        }
        Ok(found)
    }

    /// The two texts of the first row, if there is one. Other programs can write bytes that are no text.
    fn two(&mut self, sql: String, row: i64) -> Result<Option<Two>, OutputError> {
        let mut arguments = SqliteArguments::default();
        add(&mut arguments, row)?;
        let rows = self.open.rows(sql, arguments)?;
        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let text = |place: usize| -> Result<Option<String>, OutputError> {
            let bytes: Option<Vec<u8>> = first.try_get(place)?;
            Ok(bytes.map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
        };
        Ok(Some((text(0)?, text(1)?)))
    }

    /// Adds the rows whose key is not in the database, and gives their number. Of a table without a key of its own, it
    /// adds all. `go_on` can stop the work.
    ///
    /// # Errors
    ///
    /// When the database refuses a row, the disk is full, or `go_on` stops.
    pub fn insert<E: From<OutputError>>(
        &mut self,
        table: usize,
        go_on: impl FnMut() -> Result<(), E>,
    ) -> Result<u64, E> {
        let own = self.table(table)?;
        let names = Names::of(own, table);
        let Names { main, staged, .. } = &names;
        let columns = names.columns.iter().enumerate();
        let mut columns: Vec<(String, String)> = columns
            .map(|(place, name)| (name.clone(), format!("s.c{place}")))
            .collect();
        if let Some(name) = &own.generated {
            columns.push((quoted(name), "s.n".to_owned()));
        }
        let (to, from): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
        let which = if own.has_own_key() && !self.is_empty {
            let same = names.same_key();
            format!(" AND NOT EXISTS (SELECT 1 FROM main.{main} AS m WHERE {same})")
        } else {
            String::new()
        };
        let sql = format!(
            "INSERT INTO main.{main} ({}) SELECT {} FROM staged.{staged} AS s WHERE s.rowid > ? AND s.rowid <= ?{which} \
             ORDER BY s.rowid",
            to.join(", "),
            from.join(", "),
        );
        self.in_steps(table, &sql, go_on)
    }

    /// Gives the values of the files to the rows that the database has, and says how many rows changed.
    ///
    /// # Errors
    ///
    /// As [`Self::insert`].
    pub fn update<E: From<OutputError>>(
        &mut self,
        table: usize,
        blanks: Blanks,
        go_on: impl FnMut() -> Result<(), E>,
    ) -> Result<u64, E> {
        let own = self.table(table)?;
        if !own.has_own_key() {
            return Ok(0);
        }
        let names = Names::of(own, table);
        let [other, blank, _] = names.conditions();
        let Names { main, staged, .. } = &names;
        let changes: Vec<String> = (0..own.columns.len())
            .filter(|place| !own.key.contains(place))
            .filter_map(|place| {
                let name = names.columns.get(place)?;
                let value = match blanks {
                    Blanks::Keep => format!("ifnull(s.c{place}, m.{name})"),
                    Blanks::Empty => format!(
                        "CASE WHEN s.c{place} IS NULL AND {} THEN m.{name} ELSE s.c{place} END",
                        unsaid(place)
                    ),
                };
                Some(format!("{name} = {value}"))
            })
            .collect();
        if changes.is_empty() {
            return Ok(0);
        }
        let which = match blanks {
            Blanks::Keep => other,
            Blanks::Empty => format!("({other} OR {blank})"),
        };
        let sql = format!(
            "UPDATE main.{main} AS m SET {} FROM staged.{staged} AS s WHERE s.rowid > ? AND s.rowid <= ? AND {} AND {which}",
            changes.join(", "),
            names.same_key(),
        );
        self.in_steps(table, &sql, go_on)
    }

    /// Checks the tables and makes the changes final. `after` has the number of rows that each table must have now.
    ///
    /// # Errors
    ///
    /// When the database is not what it should be, or another program does not let go of it. Nothing changed then.
    pub fn commit(mut self, after: &[u64]) -> Result<(), OutputError> {
        if after.len() != self.tables.len() {
            return Err(OutputError::Write);
        }
        for (table, rows) in after.iter().enumerate() {
            if self.count(table)? != *rows {
                return Err(OutputError::Write);
            }
        }
        let lost = self.lost()?;
        if lost
            .iter()
            .zip(&self.alone)
            .any(|(now, before)| now > before)
        {
            return Err(OutputError::Write);
        }
        self.open
            .say(&format!("PRAGMA main.user_version = {}", self.number))?;
        self.open.say("COMMIT")?;
        // The rows are there now. A connection that does not close well does not change that.
        let _ = self.open.close();
        Ok(())
    }

    fn table(&self, place: usize) -> Result<&Table, OutputError> {
        self.tables.get(place).ok_or(OutputError::Write)
    }

    fn count(&mut self, table: usize) -> Result<u64, OutputError> {
        let name = quoted(&self.table(table)?.name);
        let sql = format!("SELECT count(*) FROM main.{name}");
        let [rows] = self.open.numbers(sql, SqliteArguments::default())?;
        Ok(rows)
    }

    /// The references to nothing of each table.
    fn lost(&mut self) -> Result<Vec<u64>, OutputError> {
        let mut found = Vec::with_capacity(self.tables.len());
        for table in &self.tables {
            let sql = "SELECT count(*) FROM pragma_foreign_key_check(?, 'main')";
            let [rows] = self.open.numbers(sql.to_owned(), named(table)?)?;
            found.push(rows);
        }
        Ok(found)
    }

    /// Runs a statement for some rows at a time.
    fn in_steps<E: From<OutputError>>(
        &mut self,
        table: usize,
        sql: &str,
        mut go_on: impl FnMut() -> Result<(), E>,
    ) -> Result<u64, E> {
        let last = format!("SELECT ifnull(max(rowid), 0) FROM staged.{}", staged(table));
        let [last] = self.open.numbers(last, SqliteArguments::default())?;
        let mut changed = 0;
        let mut from = 0;
        while from < last {
            go_on()?;
            let to = from.saturating_add(STEP);
            let mut range = SqliteArguments::default();
            for row in [from, to] {
                add(
                    &mut range,
                    i64::try_from(row).map_err(|_| OutputError::Write)?,
                )?;
            }
            changed += self.open.run(sql.to_owned(), range)?;
            from = to;
        }
        Ok(changed)
    }
}

/// The two texts of a row. They can be missing.
type Two = (Option<String>, Option<String>);

/// The names of a table in both files.
struct Names {
    main: String,
    staged: String,
    columns: Vec<String>,
    key: Vec<usize>,
}

impl Names {
    fn of(table: &Table, place: usize) -> Self {
        Self {
            main: quoted(&table.name),
            staged: staged(place),
            columns: table.columns.iter().map(|one| quoted(&one.name)).collect(),
            key: table.key.clone(),
        }
    }

    fn first_key(&self) -> Result<&str, OutputError> {
        let name = self.key.first().and_then(|place| self.columns.get(*place));
        name.map(String::as_str).ok_or(OutputError::Write)
    }

    /// The condition that a row of the database `m` and one of the files `s` have the same key.
    fn same_key(&self) -> String {
        let pairs = self.key.iter().filter_map(|place| {
            let name = self.columns.get(*place)?;
            Some(format!("m.{name} = s.c{place}"))
        });
        pairs.collect::<Vec<_>>().join(" AND ")
    }

    /// The conditions that a row has another value, a blank cell where the database has a value, and an empty cell
    /// about which the files say nothing where the database has a value.
    fn conditions(&self) -> [String; 3] {
        let columns = self.columns.iter().enumerate();
        let own: Vec<(usize, &String)> = columns
            .filter(|(place, _)| !self.key.contains(place))
            .collect();
        let mut parts: [Vec<String>; 3] = Default::default();
        for (place, name) in own {
            for (all, one) in parts.iter_mut().zip(differs(place, name)) {
                all.push(one);
            }
        }
        parts.map(|parts| any(&parts))
    }
}

/// The three conditions of [`Names::conditions`] for one column.
fn differs(n: usize, name: &str) -> [String; 3] {
    let is_blank = format!("s.c{n} IS NULL AND m.{name} IS NOT NULL");
    let unsaid = unsaid(n);
    [
        format!("(s.c{n} IS NOT NULL AND m.{name} IS NOT s.c{n})"),
        format!("({is_blank} AND NOT {unsaid})"),
        format!("({is_blank} AND {unsaid})"),
    ]
}

/// The start of a value, as the app shows it. The bytes of its text, because another program can write anything.
fn shown(value: &str, kind: ColumnType) -> String {
    let text = match kind {
        ColumnType::Boolean => {
            format!("CASE {value} WHEN 1 THEN 'true' WHEN 0 THEN 'false' ELSE {value} END")
        }
        ColumnType::Decimal { scale } => format!(
            "CASE WHEN typeof({value}) IN ('real', 'integer') THEN printf('%.{scale}f', {value}) ELSE {value} END"
        ),
        _ => value.to_owned(),
    };
    format!("CAST(substr(CAST({text} AS TEXT), 1, {LONGEST_SHOWN}) AS BLOB)")
}

/// The condition that the files say nothing about an empty cell.
fn unsaid(place: usize) -> String {
    format!("(ifnull(instr(s.unsaid, ',{place},'), 0) > 0)")
}

/// One of the conditions. SQLite only accepts 1,000 levels, so a long list becomes a tree.
fn any(conditions: &[String]) -> String {
    match conditions {
        [] => "0".to_owned(),
        [one] => one.clone(),
        _ => {
            let (left, right) = conditions.split_at(conditions.len() / 2);
            format!("({} OR {})", any(left), any(right))
        }
    }
}

fn named(table: &Table) -> Result<SqliteArguments, OutputError> {
    let mut name = SqliteArguments::default();
    add(&mut name, table.name.clone())?;
    Ok(name)
}

/// True when a database has these tables with exactly the structure that they would get in a new one. Comments,
/// indexes, triggers and the other tables do not matter.
///
/// # Errors
///
/// When the database cannot be read, or another program works with it.
pub fn has_tables(place: &Path, tables: &[Table]) -> Result<bool, OutputError> {
    let mut open = Open::new(&shared(&resolve(place)?))?;
    has_structure(&mut open, tables)
}

fn has_structure(open: &mut Open, tables: &[Table]) -> Result<bool, OutputError> {
    let mut wanted = Open::new(&SqliteConnectOptions::new().filename(":memory:"))?;
    for table in tables {
        wanted.say(&create(table))?;
    }
    for table in tables {
        if structure(open, table)? != structure(&mut wanted, table)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The columns and the references of a table, as SQLite understood them.
fn structure(open: &mut Open, table: &Table) -> Result<Vec<String>, OutputError> {
    let parts = [
        "SELECT json_array(type, name) FROM main.sqlite_schema WHERE type IN ('table', 'view') AND name = ?",
        "SELECT json_array(name, type, \"notnull\", dflt_value, pk, hidden) FROM pragma_table_xinfo(?, 'main') \
         ORDER BY cid",
        "SELECT json_group_array(json_array(\"table\", \"from\", \"to\", on_update, on_delete) ORDER BY seq) AS one \
         FROM pragma_foreign_key_list(?, 'main') GROUP BY id ORDER BY one",
    ];
    let mut found = Vec::new();
    for part in parts {
        found.extend(open.texts(part.to_owned(), named(table)?)?);
    }
    Ok(found)
}
