//! Makes the tables of a run again in a database that also has things of other people: tables, views, indexes and
//! triggers.
//!
//! A new file would lose them, so all of it happens in one transaction in the database that is there. SQLite says little
//! about what does not fit anymore. It takes a quoted name that it does not know as a text, it does not read the body of
//! a new trigger, and it keeps a view that has no table. So each thing is tried before the change and after it.

use super::inside::{Inside, Staged};
use super::place::{resolve, shared};
use super::prints::Before;
use super::rows::{Open, add};
use super::schema::{create, index_on, indexes, quoted};

use crate::OutputError;
use crate::compared::{Kind, Other};
use crate::table::Table;
use ds_recipe::ids::{ColumnId, TableId};
use sqlx::Row;
use sqlx::sqlite::SqliteArguments;
use std::collections::BTreeMap;
use std::path::Path;

/// A table as the last run left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Old {
    /// The table of the recipe.
    pub id: TableId,
    /// Its name in the database.
    pub name: String,
    /// The names of its columns. The generated one is no column of the recipe.
    pub columns: Vec<(Option<ColumnId>, String)>,
    /// The names of the columns of each reference.
    pub references: Vec<Vec<String>>,
}

/// Something that the schema of a database has.
struct Object {
    kind: Kind,
    name: String,
    /// The table of an index or a trigger, and the own name of the others.
    host: String,
    sql: String,
}

/// How well a thing works.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Health {
    /// Whether rows can be added, changed and removed. Each one can start its own triggers. A thing that is not about
    /// rows has the same answer three times.
    takes: [bool; 3],
    /// The references to nothing.
    alone: u64,
}

impl Health {
    const FAILS: Self = Self::of(false);

    const fn of(works: bool) -> Self {
        Self {
            takes: [works; 3],
            alone: 0,
        }
    }

    /// True when the change of the tables did this.
    fn is_worse(self, before: Self) -> bool {
        let mut takes = before.takes.iter().zip(self.takes);
        takes.any(|(before, now)| *before && !now) || (self.works() && self.alone > before.alone)
    }

    /// True when a part of it works.
    fn works(self) -> bool {
        self.takes.contains(&true)
    }
}

/// Compares two names as SQLite does.
const fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

/// The tables of the last run that are still there, and the things of other people.
fn objects(open: &mut Open, old: &[Old]) -> Result<(Vec<String>, Vec<Object>), OutputError> {
    // SQLite makes the names that start like this, and the indexes without a text.
    let sql = "SELECT type, name, tbl_name, sql FROM main.sqlite_schema \
               WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY rowid";
    let (mut own, mut others) = (Vec::new(), Vec::new());
    for row in open.rows(sql.to_owned(), SqliteArguments::default())? {
        let kind: &str = row.try_get(0)?;
        let kind = match kind {
            "table" => Kind::Table,
            "view" => Kind::View,
            "index" => Kind::Index,
            "trigger" => Kind::Trigger,
            _ => return Err(OutputError::Changed),
        };
        let object = Object {
            kind,
            name: row.try_get(1)?,
            host: row.try_get(2)?,
            sql: row.try_get(3)?,
        };
        let table = old.iter().find(|table| same(&table.name, &object.host));
        let is_own = table.is_some_and(|table| match kind {
            Kind::Table => true,
            Kind::Index => {
                let mut references = table.references.iter();
                references.any(|columns| {
                    index_on(&object.name, &table.name, columns.iter()) == object.sql
                })
            }
            Kind::View | Kind::Trigger | Kind::Policy | Kind::Other => false,
        });
        match (is_own, kind) {
            (true, Kind::Table) => own.push(object.name),
            (true, _) => {}
            (false, _) => others.push(object),
        }
    }
    Ok((own, others))
}

/// True when a database has something that the last run did not make.
///
/// # Errors
///
/// When the database cannot be read, or another program works with it.
pub fn has_others(place: &Path, old: &[Old]) -> Result<bool, OutputError> {
    let mut open = Open::new(&shared(&resolve(place)?))?;
    let (_, others) = objects(&mut open, old)?;
    Ok(!others.is_empty())
}

/// A name that means nothing now, or something else.
struct Gone<'a> {
    table: &'a str,
    name: &'a str,
}

fn gone<'a>(old: &'a [Old], tables: &[Table]) -> Vec<Gone<'a>> {
    let mut all = Vec::new();
    for before in old {
        let table = before.name.as_str();
        let now = tables.iter().find(|now| now.id == before.id);
        if !now.is_some_and(|now| same(&now.name, table)) {
            all.push(Gone { table, name: table });
        }
        let Some(now) = now else { continue };
        for (_, name) in &before.columns {
            let mut columns = now.columns.iter();
            let is_there = match columns.find(|column| same(&column.name, name)) {
                // Two columns can change their names with each other.
                Some(column) => !before
                    .columns
                    .iter()
                    .any(|(id, other)| *id == Some(column.id) && !same(other, name)),
                None => now.generated.as_ref().is_some_and(|now| same(now, name)),
            };
            if !is_there {
                all.push(Gone { table, name });
            }
        }
    }
    all
}

/// True when a text of SQL has a name as a complete word. This also finds it in a comment, and then a person is asked
/// one time too often.
fn mentions(sql: &str, name: &str) -> bool {
    let (sql, name) = (sql.to_ascii_lowercase(), name.to_ascii_lowercase());
    let is_inside = |letter: char| letter.is_alphanumeric() || letter == '_';
    !name.is_empty()
        && sql.match_indices(&name).any(|(start, _)| {
            let (before, rest) = sql.split_at(start);
            let after = rest.strip_prefix(&name).unwrap_or_default();
            !before.ends_with(is_inside) && !after.starts_with(is_inside)
        })
}

/// True when SQLite understands a statement. It does not run.
fn compiles(open: &mut Open, sql: &str) -> Result<bool, OutputError> {
    open.accepts(&format!("EXPLAIN {sql}"))
}

/// Whether rows can be added, changed and removed, with the triggers that this starts.
fn takes_rows(open: &mut Open, name: &str) -> Result<Health, OutputError> {
    let mut table = SqliteArguments::default();
    add(&mut table, name.to_owned())?;
    let sql = "SELECT name FROM pragma_table_xinfo(?, 'main') WHERE hidden = 0 ORDER BY cid";
    let columns = open.texts(sql.to_owned(), table)?;
    let columns = columns.iter().map(|column| quoted(column));
    let columns: Vec<String> = columns.map(|name| format!("{name} = {name}")).collect();
    if columns.is_empty() {
        return Ok(Health::FAILS);
    }
    let name = quoted(name);
    let change = format!("UPDATE main.{name} SET {}", columns.join(", "));
    Ok(Health {
        takes: [
            compiles(open, &format!("INSERT INTO main.{name} DEFAULT VALUES"))?,
            compiles(open, &change)?,
            compiles(open, &format!("DELETE FROM main.{name}"))?,
        ],
        alone: 0,
    })
}

/// The references to nothing of a table. SQLite has an error for one whose other table lost its key. A reference to a
/// table that is not there counts too, because it refuses each new row.
fn alone(open: &mut Open, name: &str) -> Result<Health, OutputError> {
    // As a text and not as an argument, because only `accepts` tells the errors apart.
    let name = name.replace('\'', "''");
    let sql = format!("SELECT count(*) FROM pragma_foreign_key_check('{name}', 'main')");
    if !open.accepts(&sql)? {
        return Ok(Health::FAILS);
    }
    let [rows] = open.numbers(sql, SqliteArguments::default())?;
    let sql = format!(
        "SELECT count(*) FROM pragma_foreign_key_list('{name}', 'main') AS f WHERE NOT EXISTS (SELECT 1 FROM \
         main.sqlite_schema AS s WHERE s.type = 'table' AND s.name = f.\"table\" COLLATE NOCASE)"
    );
    let [tables] = open.numbers(sql, SqliteArguments::default())?;
    Ok(Health {
        alone: rows.saturating_add(tables),
        ..Health::of(true)
    })
}

/// Tries each thing. The order of the answers is the one of the things.
fn health(open: &mut Open, objects: &[Object]) -> Result<Vec<Health>, OutputError> {
    let mut hosts = BTreeMap::new();
    let mut all = Vec::with_capacity(objects.len());
    for object in objects {
        all.push(match object.kind {
            Kind::Index | Kind::Policy | Kind::Other => Health::of(true),
            Kind::View => {
                let sql = format!("SELECT * FROM main.{}", quoted(&object.name));
                Health::of(compiles(open, &sql)?)
            }
            Kind::Trigger => {
                let host = object.host.to_ascii_lowercase();
                match hosts.get(&host) {
                    Some(works) => *works,
                    None => {
                        let works = takes_rows(open, &object.host)?;
                        hosts.insert(host, works);
                        works
                    }
                }
            }
            Kind::Table => alone(open, &object.name)?,
        });
    }
    Ok(all)
}

/// A transaction that makes the tables of a run again, and leaves everything else. Without [`Self::commit`], nothing
/// changes.
pub struct Again {
    inside: Inside,
    old: Vec<Old>,
    /// The tables of the last run that are there.
    own: Vec<String>,
    others: Vec<Object>,
    before: Vec<Health>,
}

impl Staged {
    /// Starts the transaction in a database that a run left. Other programs can read it until the end, but not change
    /// it. `old` has its tables as that run left them.
    ///
    /// # Errors
    ///
    /// [`OutputError::InUse`] when another program changed it after the first look, or works with it now, and others
    /// when it cannot be read.
    pub fn again(self, before: Before, old: Vec<Old>) -> Result<Again, OutputError> {
        let mut inside = self.lock(before)?;
        let (own, others) = objects(&mut inside.open, &old)?;
        let before = health(&mut inside.open, &others)?;
        Ok(Again {
            inside,
            old,
            own,
            others,
            before,
        })
    }
}

impl Again {
    /// The number that the database gets with the transaction. See [`Inside::number`].
    #[must_use]
    pub const fn number(&self) -> u32 {
        self.inside.number()
    }

    /// A name that a new table or index needs, and that a thing of other people has.
    #[must_use]
    pub fn taken(&self) -> Option<&str> {
        let tables = self.inside.tables.iter();
        let mut names = tables.flat_map(|table| {
            let indexes = table.references.iter().filter_map(|one| one.index.as_ref());
            std::iter::once(&table.name).chain(indexes)
        });
        names.find_map(|name| {
            // Triggers have names of their own.
            let mut others = self.others.iter().filter(|one| one.kind != Kind::Trigger);
            let other = others.find(|other| same(&other.name, name))?;
            Some(other.name.as_str())
        })
    }

    /// Makes the tables again with their rows, and gives the things of other people that do not fit them. Call it only
    /// without a [`Self::taken`] name. `go_on` can stop the work.
    ///
    /// # Errors
    ///
    /// When the database refuses a row, the disk is full, or `go_on` stops.
    pub fn make<E: From<OutputError>>(
        &mut self,
        mut go_on: impl FnMut() -> Result<(), E>,
    ) -> Result<Vec<Other>, E> {
        for name in &self.own {
            let sql = format!("DROP TABLE main.{}", quoted(name));
            self.inside.open.say(&sql)?;
        }
        for table in &self.inside.tables {
            self.inside.open.say(&create(table))?;
        }
        self.inside.starts_empty();
        for table in 0..self.inside.tables.len() {
            self.inside.insert(table, &mut go_on)?;
        }
        for table in &self.inside.tables {
            for index in indexes(table) {
                go_on()?;
                self.inside.open.say(&index)?;
            }
        }
        let gone = gone(&self.old, &self.inside.tables);
        // An index first: a trigger can have a statement that needs the unique one.
        let mut lost = vec![false; self.others.len()];
        for kind in [Kind::Index, Kind::Trigger] {
            for (place, object) in self.others.iter().enumerate() {
                let is_on_own = self.own.iter().any(|own| same(own, &object.host));
                if object.kind != kind || !is_on_own {
                    continue;
                }
                go_on()?;
                let before = self.before.get(place).copied().unwrap_or(Health::of(true));
                let is_back = put_back(&mut self.inside.open, object, before, &gone)?;
                if let Some(lost) = lost.get_mut(place) {
                    *lost = !is_back;
                }
            }
        }
        go_on()?;
        let now = health(&mut self.inside.open, &self.others)?;
        let found = self.others.iter().zip(&lost);
        let found = found.zip(self.before.iter().zip(now));
        let found = found.filter_map(|((object, is_lost), (before, now))| {
            // A name of a table is often also a name in another one, and its references say enough.
            let is_other = object.kind != Kind::Table
                && before.works()
                && gone.iter().any(|gone| mentions(&object.sql, gone.name));
            (*is_lost || is_other || now.is_worse(*before)).then(|| Other {
                kind: object.kind,
                name: object.name.clone(),
                is_lost: *is_lost,
            })
        });
        Ok(found.collect())
    }

    /// Checks the tables and makes the changes final. See [`Inside::commit`].
    ///
    /// # Errors
    ///
    /// As [`Inside::commit`].
    pub fn commit(self, after: &[u64]) -> Result<(), OutputError> {
        self.inside.commit(after)
    }
}

/// Creates an index or a trigger of other people again. False when it does not fit the new table. One that did not work
/// before comes back as it was.
fn put_back(
    open: &mut Open,
    object: &Object,
    before: Health,
    gone: &[Gone<'_>],
) -> Result<bool, OutputError> {
    if object.kind == Kind::Index {
        // SQLite would make an index of a text that is the same in all rows.
        let mut gone = gone.iter().filter(|gone| same(gone.table, &object.host));
        return Ok(!gone.any(|gone| mentions(&object.sql, gone.name)) && open.accepts(&object.sql)?);
    }
    if !open.accepts(&object.sql)? {
        return Ok(false);
    }
    if takes_rows(open, &object.host)?.is_worse(before) {
        // It would refuse changes of the table from now on.
        open.say(&format!("DROP TRIGGER main.{}", quoted(&object.name)))?;
        return Ok(false);
    }
    Ok(true)
}
