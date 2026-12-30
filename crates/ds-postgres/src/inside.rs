//! The change of the tables, in one transaction. Nobody sees a part of it, and an error leaves all as it was.

use crate::before::Home;
use crate::catalog::{self, Grant, grants};
use crate::error::PostgresError;
use crate::schema::{at, connect, create, in_order, note, notes, quoted, text};
use crate::session::Session;
use crate::staging::{Aim, leave, staged};
use crate::state::{self, RECORDS, Records, State};
use ds_output::compared::{Compared, Difference, Other};
use ds_output::table::Table;
use ds_recipe::ids::TableId;
use ds_recipe::recipe::Blanks;
use sqlx::Row;
use sqlx::postgres::PgRow;
use std::collections::BTreeSet;

/// How many letters of a value a question shows.
const LONGEST_SHOWN: u8 = 120;

/// Rows of a table of others that refer to rows that would go away or change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocked {
    /// The table of others.
    pub table: String,
    /// How many rows refer to them, or nothing when the user cannot read the table.
    pub rows: Option<u64>,
}

/// What a new table takes from the one that it replaces.
struct Old {
    id: TableId,
    owner: String,
    /// The rights, with the name that the column has in the new table.
    grants: Vec<(Grant, Option<String>)>,
}

/// The tables of a project while nobody else can write to them.
pub struct Inside {
    session: Session,
    home: Home,
    aim: Aim,
    tables: Vec<Table>,
    state: State,
    mark: Option<String>,
    number: u32,
    /// True after [`Self::make_again`], and then the references come at the end.
    is_made: bool,
    old: Vec<Old>,
}

impl Inside {
    pub(crate) fn new(
        mut session: Session,
        home: Home,
        (mark, aim): (Option<String>, Aim),
        tables: Vec<Table>,
    ) -> Result<Self, PostgresError> {
        let Home { schema, project } = &home;
        let state = State::read(&mut session, schema, project)?;
        let own = state.known.iter().filter(|known| known.table.is_some());
        let mut names: Vec<String> = own.map(|known| at(schema, &known.name)).collect();
        if state.records == Records::Own {
            names.push(at(schema, RECORDS));
        }
        if !names.is_empty() {
            let names = names.join(", ");
            session.run(&format!("LOCK TABLE {names} IN EXCLUSIVE MODE"))?;
        }
        // Somebody can have changed them until now.
        let state = State::read(&mut session, schema, project)?;
        if state.mark(&mut session, schema)? != mark {
            return Err(PostgresError::InUse);
        }
        let before = state.number();
        let number = loop {
            let number = getrandom::u32().map_err(|_| PostgresError::Other(None))? >> 1;
            if number > 0 && Some(number) != before {
                break number;
            }
        };
        Ok(Self {
            session,
            home,
            aim,
            tables,
            state,
            mark,
            number,
            is_made: false,
            old: Vec::new(),
        })
    }

    /// The same text as [`crate::Before::mark`].
    #[must_use]
    pub fn mark(&self) -> Option<&str> {
        self.mark.as_deref()
    }

    /// The number that the tables get with this change, to know later if the server has it.
    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    /// Whether the tables are there as the recipe wants them, and no other table of the project.
    #[must_use]
    pub fn fits(&self) -> bool {
        let schema = &self.home.schema;
        let mut wanted = self.tables.iter();
        wanted.all(|table| state::fits(&self.state, table, schema)) && !self.leaves()
    }

    /// Whether the project has tables here that the recipe does not have anymore.
    #[must_use]
    pub fn leaves(&self) -> bool {
        let is_wanted = |name: &str| self.tables.iter().any(|table| table.name == name);
        let mut known = self.state.known.iter();
        known.any(|known| known.table.is_some() && !is_wanted(&known.name))
    }

    /// A name that the recipe wants and that something of others has.
    ///
    /// # Errors
    ///
    /// When the connection ended.
    pub fn taken(&mut self) -> Result<Option<String>, PostgresError> {
        if self.state.records == Records::Strange {
            return Ok(Some(RECORDS.to_owned()));
        }
        let names = self.tables.iter().map(|table| table.name.clone());
        let names: Vec<String> = names.collect();
        let there = catalog::there(&mut self.session, &self.home.schema, &names)?;
        let mut names = there.into_iter().map(|(name, _)| name);
        Ok(names.find(|name| self.state.of(name).is_none()))
    }

    /// The things of others that would go away if the tables were made again.
    ///
    /// # Errors
    ///
    /// When the connection ended.
    pub fn others(&mut self) -> Result<Vec<Other>, PostgresError> {
        let known = self.state.known.iter();
        let tables: Vec<u32> = known.clone().filter_map(|known| known.table).collect();
        let own: BTreeSet<String> = known.flat_map(|known| known.lines.clone()).collect();
        if tables.is_empty() {
            return Ok(Vec::new());
        }
        catalog::others(&mut self.session, &tables, &own)
    }

    /// Takes away all tables of the project and makes the ones of the recipe, without rows. The rights of others and
    /// the owners stay.
    ///
    /// # Errors
    ///
    /// [`PostgresError::Needed`] when something of others would go away too, [`PostgresError::Denied`] when the user
    /// does not own the tables, and others when a name is taken or the connection ended.
    pub fn make_again(&mut self) -> Result<(), PostgresError> {
        if !self.others()?.is_empty() {
            return Err(PostgresError::Needed);
        }
        if self.taken()?.is_some() {
            return Err(PostgresError::Changed);
        }
        self.remember()?;
        let known = self
            .state
            .known
            .iter()
            .filter(|known| known.table.is_some());
        let schema = &self.home.schema;
        let names: Vec<String> = known.map(|known| at(schema, &known.name)).collect();
        if !names.is_empty() {
            self.session
                .run(&format!("DROP TABLE {}", names.join(", ")))?;
        }
        for table in &self.tables {
            self.session.run(&create(schema, table))?;
        }
        self.is_made = true;
        Ok(())
    }

    /// Keeps the owner and the rights of the tables that will be replaced.
    fn remember(&mut self) -> Result<(), PostgresError> {
        for known in &self.state.known {
            let Some(oid) = known.table else { continue };
            let Some(table) = self.tables.iter().find(|table| table.id == known.id) else {
                continue;
            };
            let generated = known.structure.first();
            let now = |name: &String| {
                let mut columns = known.columns.iter();
                match columns.find(|(_, own)| own == name) {
                    Some((id, _)) => {
                        let mut columns = table.columns.iter();
                        columns
                            .find(|column| column.id == *id)
                            .map(|column| column.name.clone())
                    }
                    None => table.generated.clone().filter(|_| generated == Some(name)),
                }
            };
            let mut kept = Vec::new();
            for grant in grants(&mut self.session, oid)? {
                let column = grant.column.as_ref().map(now);
                // The right to a column that is gone goes too.
                if column != Some(None) {
                    kept.push((grant, column.flatten()));
                }
            }
            self.old.push(Old {
                id: known.id,
                owner: catalog::owner(&mut self.session, oid)?.0,
                grants: kept,
            });
        }
        Ok(())
    }

    /// The rows of others that refer to rows that this change takes away, or to values that it changes. A server
    /// would refuse it, or change the rows of others too.
    ///
    /// # Errors
    ///
    /// When the server cannot read it.
    pub fn blocked(&mut self) -> Result<Vec<Blocked>, PostgresError> {
        let mut all = Vec::new();
        for (place, table) in self.tables.iter().enumerate() {
            let Some((oid, _)) = self.state.of(&table.name) else {
                continue;
            };
            let own: Vec<u32> = self
                .state
                .known
                .iter()
                .filter_map(|known| known.table)
                .collect();
            let names = Names::of(table, place, self.aim, &self.home.schema);
            for reference in catalog::from_others(&mut self.session, oid, &own)? {
                if !reference.can_read {
                    all.push(Blocked {
                        table: reference.table,
                        rows: None,
                    });
                    continue;
                }
                let pairs = reference.columns.iter().zip(&reference.key);
                let refers: Vec<String> = pairs
                    .map(|(own, key)| format!("c.{} = m.{}", quoted(own), quoted(key)))
                    .collect();
                let changes = reference.key.iter().filter_map(|name| {
                    let place = table
                        .columns
                        .iter()
                        .position(|column| column.name == *name)?;
                    let name = quoted(name);
                    Some(format!("m.{name} IS DISTINCT FROM s.c{place}"))
                });
                let changes: Vec<String> = changes.collect();
                let changes = any(&changes);
                let (same, staged) = (names.same_key(), &names.staged);
                let mut goes = Vec::new();
                if !names.key.is_empty() {
                    goes.push(format!(
                        "EXISTS (SELECT 1 FROM {staged} AS s WHERE {same} AND {changes})"
                    ));
                }
                if self.aim == Aim::All {
                    let stays = if names.key.is_empty() { "false" } else { &same };
                    goes.push(format!(
                        "NOT EXISTS (SELECT 1 FROM {staged} AS s WHERE {stays})"
                    ));
                }
                let sql = format!(
                    "SELECT count(*) FROM {} AS c JOIN {} AS m ON {} WHERE {}",
                    reference.table,
                    names.main,
                    refers.join(" AND "),
                    any(&goes)
                );
                let [rows] = numbers(&mut self.session, &sql)?;
                if rows > 0 {
                    all.push(Blocked {
                        table: reference.table,
                        rows: Some(rows),
                    });
                }
            }
        }
        Ok(all)
    }

    /// Counts the rows of the files next to the ones of the database. A row of a table without a key is always new.
    ///
    /// # Errors
    ///
    /// When the server cannot read it.
    pub fn compare(&mut self, table: usize) -> Result<Compared, PostgresError> {
        let names = self.names(table)?;
        let Names { main, staged, .. } = &names;
        let [before] = numbers(&mut self.session, &format!("SELECT count(*) FROM {main}"))?;
        let Some((first, _)) = names.key.first() else {
            let [rows] = numbers(&mut self.session, &format!("SELECT count(*) FROM {staged}"))?;
            return Ok(Compared {
                before,
                rows,
                new: rows,
                ..Compared::default()
            });
        };
        let [other, blank, unsaid] = names.conditions();
        let sql = format!(
            "SELECT count(*), count(*) FILTER (WHERE NOT there), count(*) FILTER (WHERE there AND other), \
             count(*) FILTER (WHERE there AND blank), count(*) FILTER (WHERE there AND (other OR blank)), \
             count(*) FILTER (WHERE there AND unsaid) \
             FROM (SELECT m.{first} IS NOT NULL AS there, {other} AS other, {blank} AS blank, {unsaid} AS unsaid \
               FROM {staged} AS s LEFT JOIN {main} AS m ON {}) AS answers",
            names.same_key()
        );
        let [rows, new, others, blanks, changed, unsaid] = numbers(&mut self.session, &sql)?;
        Ok(Compared {
            before,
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
    /// When the server cannot read it.
    pub fn differences(
        &mut self,
        table: usize,
        only_blank: bool,
        most: u8,
    ) -> Result<Vec<Difference>, PostgresError> {
        let names = self.names(table)?;
        let own = self.table(table)?.clone();
        if names.key.is_empty() {
            return Ok(Vec::new());
        }
        let which = |[other, blank, _]: [String; 3]| {
            if only_blank {
                blank
            } else {
                format!("({other} OR {blank})")
            }
        };
        let is_key = |place: usize| names.key.iter().any(|(_, own)| *own == format!("c{place}"));
        let rest = (0..own.columns.len()).filter(|place| !is_key(*place));
        let first = rest.filter_map(|place| {
            let name = names.columns.get(place)?;
            Some(format!("WHEN {} THEN {place}", which(differs(place, name))))
        });
        let first: Vec<String> = first.collect();
        if first.is_empty() {
            return Ok(Vec::new());
        }
        let pairs = format!(
            "{} AS s JOIN {} AS m ON {}",
            names.staged,
            names.main,
            names.same_key()
        );
        let sql = format!(
            "SELECT s.p::text, (CASE {} END)::text FROM {pairs} WHERE {} ORDER BY s.p LIMIT {most}",
            first.join(" "),
            which(names.conditions())
        );
        let mut found = Vec::new();
        for row in self.session.rows(&sql, &[])? {
            let place: usize = parsed(&row, 1)?;
            let (column, name) = own
                .columns
                .get(place)
                .zip(names.columns.get(place))
                .ok_or(CHANGED)?;
            let mut values = vec![
                shown(&format!("m.{name}"), column.kind),
                shown(&format!("s.c{place}"), column.kind),
            ];
            values.extend(own.key.iter().filter_map(|place| {
                let column = own.columns.get(*place)?;
                Some(shown(&format!("s.c{place}"), column.kind))
            }));
            let sql = format!(
                "SELECT {} FROM {pairs} WHERE s.p = $1::text::bigint",
                values.join(", ")
            );
            let rows = self.session.rows(&sql, &[row.try_get(0)?])?;
            let row = rows.first().ok_or(CHANGED)?;
            let mut key = Vec::with_capacity(own.key.len());
            for (cell, place) in (2..).zip(&own.key) {
                let id = own.columns.get(*place).ok_or(CHANGED)?.id;
                key.push((
                    id,
                    row.try_get::<Option<String>, _>(cell)?.unwrap_or_default(),
                ));
            }
            found.push(Difference {
                key,
                column: column.id,
                database: row.try_get(0)?,
                files: row.try_get(1)?,
            });
        }
        Ok(found)
    }

    /// Adds the rows that the database does not have, and says how many. The tables that others refer to come first,
    /// see [`Self::order`].
    ///
    /// # Errors
    ///
    /// When the server refuses a row, or the connection ended.
    pub fn insert(&mut self, table: usize) -> Result<u64, PostgresError> {
        let names = self.names(table)?;
        let own = self.table(table)?;
        let number = own
            .generated
            .as_ref()
            .map(|name| (quoted(name), "s.n".to_owned()));
        let cells = names.columns.iter().enumerate();
        let cells = cells.map(|(place, name)| (name.clone(), format!("s.c{place}")));
        let (to, from): (Vec<_>, Vec<_>) = number.into_iter().chain(cells).unzip();
        let mut sql = format!(
            "INSERT INTO {} ({}) SELECT {} FROM {} AS s",
            names.main,
            to.join(", "),
            from.join(", "),
            names.staged
        );
        if !names.key.is_empty() {
            let (main, same) = (&names.main, names.same_key());
            sql.push_str(&format!(
                " WHERE NOT EXISTS (SELECT 1 FROM {main} AS m WHERE {same})"
            ));
        }
        self.count(&format!("{sql} ORDER BY s.p"))
    }

    /// Writes the values of the files into the rows that are there, and says how many rows changed.
    ///
    /// # Errors
    ///
    /// See [`Self::insert`].
    pub fn update(&mut self, table: usize, blanks: Blanks) -> Result<u64, PostgresError> {
        let names = self.names(table)?;
        if names.key.is_empty() {
            return Ok(0);
        }
        let is_key = |name: &String| names.key.iter().any(|(own, _)| own == name);
        let columns = names.columns.iter().enumerate();
        let columns = columns.filter(|(_, name)| !is_key(name));
        let values: Vec<String> = columns
            .map(|(n, name)| match blanks {
                Blanks::Keep => format!("{name} = coalesce(s.c{n}, m.{name})"),
                Blanks::Empty => format!(
                    "{name} = CASE WHEN s.c{n} IS NULL AND {} THEN m.{name} ELSE s.c{n} END",
                    unsaid(n)
                ),
            })
            .collect();
        if values.is_empty() {
            return Ok(0);
        }
        let [other, blank, _] = names.conditions();
        let changes = match blanks {
            Blanks::Keep => other,
            Blanks::Empty => format!("({other} OR {blank})"),
        };
        let sql = format!(
            "UPDATE {} AS m SET {} FROM {} AS s WHERE {} AND {changes}",
            names.main,
            values.join(", "),
            names.staged,
            names.same_key()
        );
        self.count(&sql)
    }

    /// Takes away the rows that the files do not have, and says how many. It does nothing with [`Aim::More`]. The
    /// tables that refer to others come first, so this goes against [`Self::order`].
    ///
    /// # Errors
    ///
    /// See [`Self::insert`].
    pub fn remove(&mut self, table: usize) -> Result<u64, PostgresError> {
        if self.aim == Aim::More {
            return Ok(0);
        }
        let names = self.names(table)?;
        let main = &names.main;
        if names.key.is_empty() {
            // Nothing tells its rows apart, so only the ones that this run wrote stay.
            let sql = format!("DELETE FROM {main} WHERE xmin <> pg_current_xact_id()::xid");
            return self.count(&sql);
        }
        let sql = format!(
            "DELETE FROM {main} AS m WHERE NOT EXISTS (SELECT 1 FROM {} AS s WHERE {})",
            names.staged,
            names.same_key()
        );
        self.count(&sql)
    }

    /// The places of the tables, first the ones that others refer to.
    #[must_use]
    pub fn order(&self) -> Vec<usize> {
        in_order(&self.tables)
    }

    /// Completes the change, but does not make it final. `after` has the number of rows that each table must have.
    ///
    /// # Errors
    ///
    /// [`PostgresError::Changed`] when a table has another number of rows, and others when a row refers to nothing,
    /// the user cannot write to the table of records, or the connection ended.
    pub fn finish(mut self, after: &[u64]) -> Result<Finished, PostgresError> {
        let schema = &self.home.schema;
        if after.len() != self.tables.len() {
            return Err(CHANGED);
        }
        for (table, after) in self.tables.iter().zip(after) {
            let sql = format!("SELECT count(*) FROM {}", at(schema, &table.name));
            let [rows] = numbers(&mut self.session, &sql)?;
            if rows != *after {
                return Err(CHANGED);
            }
            if self.is_made {
                for sql in connect(schema, table) {
                    self.session.run(&sql)?;
                }
            }
        }
        if self.state.records == Records::Nothing {
            state::make(&mut self.session, schema)?;
        }
        let run = (self.home.project.as_str(), self.number);
        state::write(&mut self.session, schema, run, &self.tables)?;
        self.explain()?;
        self.give_back()?;
        let schema = &self.home.schema;
        let state = State::read(&mut self.session, schema, &self.home.project)?;
        let is_there = |table: &Table| state::fits(&state, table, schema);
        if !self.tables.iter().all(is_there) {
            return Err(CHANGED);
        }
        let mark = state.mark(&mut self.session, schema)?.ok_or(CHANGED)?;
        Ok(Finished {
            session: self.session,
            mark,
            number: self.number,
        })
    }

    /// Writes what each table and column means, where it is not there yet. Only the owner can do it.
    fn explain(&mut self) -> Result<(), PostgresError> {
        let schema = &self.home.schema;
        for table in &self.tables {
            let names = std::slice::from_ref(&table.name);
            let there = catalog::there(&mut self.session, schema, names)?;
            let Some((_, Some(oid))) = there.first() else {
                return Err(CHANGED);
            };
            if !catalog::owner(&mut self.session, *oid)?.1 {
                continue;
            }
            let known = catalog::comments(&mut self.session, *oid)?;
            for (column, text) in notes(table) {
                if known.get(&column) != text.as_ref() {
                    let sql = note(&at(schema, &table.name), column.as_deref(), text.as_deref());
                    self.session.run(&sql)?;
                }
            }
        }
        Ok(())
    }

    /// Gives the owners and the rights of the old tables to the new ones. The server can give rights to new tables by
    /// itself, and nobody must see more than before.
    fn give_back(&mut self) -> Result<(), PostgresError> {
        for old in &self.old {
            let Some(table) = self.tables.iter().find(|table| table.id == old.id) else {
                continue;
            };
            let names = std::slice::from_ref(&table.name);
            let name = at(&self.home.schema, &table.name);
            let there = catalog::there(&mut self.session, &self.home.schema, names)?;
            let Some((_, Some(oid))) = there.first() else {
                return Err(CHANGED);
            };
            let takes: BTreeSet<String> = grants(&mut self.session, *oid)?
                .iter()
                .map(|grant| grant.take(&name))
                .collect();
            for sql in takes {
                self.session.run(&sql)?;
            }
            for (grant, column) in &old.grants {
                self.session.run(&grant.give(&name, column.as_deref()))?;
            }
            if catalog::owner(&mut self.session, *oid)?.0 != old.owner {
                let owner = quoted(&old.owner);
                self.session
                    .run(&format!("ALTER TABLE {name} OWNER TO {owner}"))?;
            }
        }
        Ok(())
    }

    /// Ends without a change.
    pub fn leave(self) {
        leave(self.session);
    }

    fn table(&self, table: usize) -> Result<&Table, PostgresError> {
        self.tables.get(table).ok_or(CHANGED)
    }

    fn names(&self, table: usize) -> Result<Names, PostgresError> {
        let own = self.table(table)?;
        Ok(Names::of(own, table, self.aim, &self.home.schema))
    }

    /// Runs a statement that changes rows, and says how many.
    fn count(&mut self, sql: &str) -> Result<u64, PostgresError> {
        self.session.change(sql)
    }
}

/// The complete change, which nobody else sees yet.
pub struct Finished {
    session: Session,
    mark: String,
    number: u32,
}

impl Finished {
    /// See [`Inside::number`].
    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    /// The mark that the tables have after [`Finished::commit`].
    #[must_use]
    pub fn mark(&self) -> &str {
        &self.mark
    }

    /// Makes the change final.
    ///
    /// # Errors
    ///
    /// When the server refuses it, and then nothing changed. After [`PostgresError::Lost`] and
    /// [`PostgresError::Stopped`], [`crate::was_saved`] can tell if it changed.
    pub fn commit(mut self) -> Result<(), PostgresError> {
        self.session.commit()?;
        self.session.close();
        Ok(())
    }

    /// Ends without a change.
    pub fn leave(self) {
        leave(self.session);
    }
}

const CHANGED: PostgresError = PostgresError::Changed;

/// The names of a table and of its rows from the files, for a statement.
struct Names {
    main: String,
    staged: String,
    /// The names of the columns.
    columns: Vec<String>,
    /// The columns that say which rows are the same, in the table and in the rows of the files.
    key: Vec<(String, String)>,
}

impl Names {
    fn of(table: &Table, place: usize, aim: Aim, schema: &str) -> Self {
        let columns: Vec<String> = table
            .columns
            .iter()
            .map(|column| quoted(&column.name))
            .collect();
        let key = match (&table.generated, aim) {
            // The number of a row that was there is known only when the files say all rows.
            (Some(name), Aim::All) => vec![(quoted(name), "n".to_owned())],
            (Some(_), Aim::More) => Vec::new(),
            (None, _) => {
                let own = table.key.iter();
                let own = own
                    .filter_map(|place| Some((columns.get(*place)?.clone(), format!("c{place}"))));
                own.collect()
            }
        };
        Self {
            main: at(schema, &table.name),
            staged: staged(place),
            columns,
            key,
        }
    }

    fn same_key(&self) -> String {
        let pairs = self
            .key
            .iter()
            .map(|(main, staged)| format!("m.{main} = s.{staged}"));
        let pairs: Vec<String> = pairs.collect();
        if pairs.is_empty() {
            "false".to_owned()
        } else {
            pairs.join(" AND ")
        }
    }

    /// Whether a value is another one, went away in the files, or is of a column that the file does not have.
    fn conditions(&self) -> [String; 3] {
        let is_key = |name: &String| self.key.iter().any(|(own, _)| own == name);
        let columns = self.columns.iter().enumerate();
        let all: Vec<[String; 3]> = columns
            .filter(|(_, name)| !is_key(name))
            .map(|(place, name)| differs(place, name))
            .collect();
        let of = |which: usize| {
            let parts: Vec<String> = all
                .iter()
                .filter_map(|parts| parts.get(which).cloned())
                .collect();
            any(&parts)
        };
        [of(0), of(1), of(2)]
    }
}

/// The three conditions of [`Names::conditions`] for one column.
fn differs(place: usize, name: &str) -> [String; 3] {
    let is_blank = format!("s.c{place} IS NULL AND m.{name} IS NOT NULL");
    let unsaid = unsaid(place);
    [
        format!("(s.c{place} IS NOT NULL AND m.{name} IS DISTINCT FROM s.c{place})"),
        format!("({is_blank} AND NOT {unsaid})"),
        format!("({is_blank} AND {unsaid})"),
    ]
}

/// Whether the file of a row does not have a column.
fn unsaid(place: usize) -> String {
    format!("coalesce(strpos(s.unsaid, ',{place},') > 0, false)")
}

fn any(conditions: &[String]) -> String {
    if conditions.is_empty() {
        "false".to_owned()
    } else {
        format!("({})", conditions.join(" OR "))
    }
}

/// The start of a value, as the app shows it.
fn shown(value: &str, kind: ds_recipe::check::ColumnType) -> String {
    format!("left({}, {LONGEST_SHOWN})", text(value, kind))
}

fn parsed<T: std::str::FromStr>(row: &PgRow, place: usize) -> Result<T, PostgresError> {
    let text: String = row.try_get(place)?;
    text.parse().map_err(|_| PostgresError::Other(None))
}

/// The counts of an answer with one row.
fn numbers<const N: usize>(session: &mut Session, sql: &str) -> Result<[u64; N], PostgresError> {
    let rows = session.rows(sql, &[])?;
    let row = rows.first().ok_or(PostgresError::Other(None))?;
    let mut all = [0; N];
    for (place, number) in all.iter_mut().enumerate() {
        let count: i64 = row.try_get(place)?;
        *number = u64::try_from(count).map_err(|_| PostgresError::Other(None))?;
    }
    Ok(all)
}
