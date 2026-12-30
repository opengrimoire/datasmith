//! The tables of a schema as a source. It only reads.

use crate::before::texts;
use crate::catalog::numbers;
use crate::error::PostgresError;
use crate::schema::{at, quoted};
use crate::session::{Access, MOST_BYTES, Session};
use crate::state::{RECORDS, Records, State};
use ds_recipe::reading::Stored;
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};

/// Bytes that a binary value can have to be an identifier, and not a picture or a file.
const LONGEST_CODE: usize = 64;

/// A column of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceColumn {
    /// Its name.
    pub name: String,
    /// What its values are.
    pub kind: Stored,
    /// The decimals that all its numbers have.
    pub decimals: u8,
}

/// Columns whose values are in another table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceReference {
    /// The columns.
    pub columns: Vec<String>,
    /// The other table, which is a source too.
    pub table: String,
    /// Its columns, in the same order.
    pub to: Vec<String>,
}

/// A table with what the server says about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceTable {
    /// Its name.
    pub name: String,
    /// Its columns, in their order.
    pub columns: Vec<SourceColumn>,
    /// The columns of the primary key, or nothing.
    pub key: Vec<String>,
    /// The references to other tables of the source.
    pub references: Vec<SourceReference>,
}

/// Why a table or a column is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// It is a view.
    View,
    /// Another server or an extension makes its rows.
    Foreign,
    /// It has no rows.
    Empty,
    /// The user does not have the right.
    Denied,
    /// The server does not show all its rows to the user.
    Hidden,
    /// It has files, pictures or values over the limit.
    Content,
}

/// A part of what a source gives.
#[derive(Debug)]
pub enum Part<'a> {
    /// Something that is not read. All of these come first.
    Unread {
        /// The table.
        table: &'a str,
        /// The column, or `None` when it is the complete table.
        column: Option<&'a str>,
        /// Why.
        why: Unread,
    },
    /// The start of a table.
    Table(&'a SourceTable),
    /// A row of the last table, with its values as texts.
    Row(&'a [Option<&'a str>]),
}

/// A column with the way to ask for its values.
struct Asked {
    column: SourceColumn,
    value: String,
    is_binary: bool,
}

/// A table that has rows for us.
struct Found {
    id: u32,
    table: SourceTable,
    values: Vec<String>,
    /// The bytes of its longest row.
    widest: usize,
    is_divided: bool,
}

/// Reads all tables of a schema at one moment, also when others change them at the same time. The tables that `project`
/// made there are its results, and no source. No value is longer than `longest` bytes.
///
/// # Errors
///
/// When the server refuses it, the connection ended, a person stopped it, or `see` returns an error.
pub fn read<E: From<PostgresError>>(
    session: &mut Session,
    (schema, project): (&str, &str),
    longest: usize,
    mut see: impl FnMut(Part<'_>) -> Result<(), E>,
) -> Result<(), E> {
    session.begin(Access::Read)?;
    // A table that somebody changes for long is a problem to show, and not a reason to wait without an end.
    session.run("SET LOCAL lock_timeout = '10s'; SET LOCAL synchronize_seqscans = off")?;
    let mut unread = Vec::new();
    let mut tables = tables(session, (schema, project), &mut unread)?;
    let mut found = Vec::new();
    for (id, name, is_divided) in std::mem::take(&mut tables) {
        let asked = columns(session, id, &name, &mut unread)?;
        let place = place(schema, &name, is_divided);
        if let Some((columns, values, widest)) =
            sizes(session, &place, longest, (&name, asked), &mut unread)?
        {
            found.push(Found {
                id,
                table: SourceTable {
                    name,
                    columns,
                    key: Vec::new(),
                    references: Vec::new(),
                },
                values,
                widest,
                is_divided,
            });
        }
    }
    links(session, &mut found)?;
    for (table, column, why) in &unread {
        see(Part::Unread {
            table,
            column: column.as_deref(),
            why: *why,
        })?;
    }
    for one in &found {
        see(Part::Table(&one.table))?;
        let place = place(schema, &one.table.name, one.is_divided);
        let mut sql = format!("SELECT {} FROM {place} AS x", one.values.join(", "));
        if !one.table.key.is_empty() {
            let key = one
                .table
                .key
                .iter()
                .map(|name| format!("x.{}", quoted(name)));
            sql.push_str(" ORDER BY ");
            sql.push_str(&key.collect::<Vec<_>>().join(", "));
        }
        session.each_of(&sql, one.widest, |row| see(Part::Row(&texts(row, 0)?)))?;
    }
    Ok(session.commit()?)
}

/// Something that is not read, with its table and column.
type NotRead = (String, Option<String>, Unread);

/// The name of a table in a question. Tables that only inherit from it are tables of their own, and the parts of a
/// divided one are not.
fn place(schema: &str, name: &str, is_divided: bool) -> String {
    let only = if is_divided { "" } else { "ONLY " };
    format!("{only}{}", at(schema, name))
}

/// The tables that can be read: number, name, and if it is divided in parts. A part whose complete table is in another
/// schema is a table of its own here.
fn tables(
    session: &mut Session,
    (schema, project): (&str, &str),
    unread: &mut Vec<NotRead>,
) -> Result<Vec<(u32, String, bool)>, PostgresError> {
    let rows = session.rows(
        "SELECT c.oid::int8, c.relname::text, c.relkind::text, \
           has_table_privilege(c.oid, 'SELECT') OR has_any_column_privilege(c.oid, 'SELECT'), \
           row_security_active(c.oid), \
           EXISTS (SELECT 1 FROM pg_depend AS d WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid \
             AND d.deptype = 'e') \
         FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace \
         WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'v', 'm', 'f') AND NOT (c.relispartition \
           AND EXISTS (SELECT 1 FROM pg_inherits AS i JOIN pg_class AS w ON w.oid = i.inhparent \
             WHERE i.inhrelid = c.oid AND w.relnamespace = c.relnamespace)) \
         ORDER BY c.relname::text COLLATE \"C\"",
        &[schema],
    )?;
    let mut all = Vec::new();
    let mut can_read_records = false;
    for row in rows {
        let id = u32::try_from(row.try_get::<i64, _>(0)?).map_err(|_| PostgresError::Changed)?;
        let name: String = row.try_get(1)?;
        let kind: String = row.try_get(2)?;
        let can_read: bool = row.try_get(3)?;
        let why = match kind.as_str() {
            "v" | "m" => Some(Unread::View),
            "f" => Some(Unread::Foreign),
            _ if row.try_get(5)? => Some(Unread::Foreign),
            _ if !can_read => Some(Unread::Denied),
            _ if row.try_get(4)? => Some(Unread::Hidden),
            _ => None,
        };
        if name == RECORDS {
            can_read_records = why.is_none();
        }
        all.push((id, name, kind == "p", why));
    }
    let own = if can_read_records {
        State::read(session, schema, project)?
    } else {
        State {
            records: Records::Nothing,
            known: Vec::new(),
        }
    };
    let mut tables = Vec::new();
    for (id, name, is_divided, why) in all {
        let is_own = own.of(&name).is_some()
            || name == RECORDS && (own.records == Records::Own || !can_read_records);
        match why {
            _ if is_own => {}
            Some(why) => unread.push((name, None, why)),
            None => tables.push((id, name, is_divided)),
        }
    }
    Ok(tables)
}

/// The columns that the user can read.
fn columns(
    session: &mut Session,
    table: u32,
    name: &str,
    unread: &mut Vec<NotRead>,
) -> Result<Vec<Asked>, PostgresError> {
    // A domain is another name for a type with rules, so its values are the ones of that type.
    let rows = session.rows(
        "WITH RECURSIVE known AS ( \
           SELECT a.attnum AS place, a.atttypid AS type, a.atttypmod AS form FROM pg_attribute AS a \
           WHERE a.attrelid = $1::text::oid AND a.attnum > 0 AND NOT a.attisdropped \
           UNION ALL SELECT k.place, t.typbasetype, t.typtypmod FROM known AS k \
           JOIN pg_type AS t ON t.oid = k.type WHERE t.typtype = 'd') \
         SELECT a.attname::text, k.type::int8, \
           CASE WHEN k.type = 1700 AND k.form > 3 THEN (((k.form - 4) & 2047) # 1024) - 1024 \
             WHEN k.type = 790 THEN scale('0'::money::numeric) ELSE 0 END::int4, \
           has_column_privilege(a.attrelid, a.attnum, 'SELECT') \
         FROM known AS k JOIN pg_type AS t ON t.oid = k.type \
         JOIN pg_attribute AS a ON a.attrelid = $1::text::oid AND a.attnum = k.place \
         WHERE t.typtype <> 'd' ORDER BY a.attnum",
        &[&table.to_string()],
    )?;
    let mut columns = Vec::new();
    for row in rows {
        let column: String = row.try_get(0)?;
        if !row.try_get::<bool, _>(3)? {
            unread.push((name.to_owned(), Some(column), Unread::Denied));
            continue;
        }
        let place = format!("x.{}", quoted(&column));
        let (kind, value) = match row.try_get::<i64, _>(1)? {
            16 => (Stored::Boolean, format!("{place}::text")),
            17 => (Stored::Text, format!("encode({place}, 'hex')")),
            20 | 21 | 23 | 26 | 700 | 701 | 1700 => (Stored::Number, format!("{place}::text")),
            // Its own text has the sign and the marks of the country of the server.
            790 => (Stored::Number, format!("{place}::numeric::text")),
            1082 => (Stored::Date, format!("{place}::text")),
            1083 => (Stored::Time, format!("{place}::text")),
            1114 => (Stored::DateTime, format!("{place}::text")),
            // The rest says all of its value as a text, such as a moment with its zone.
            _ => (Stored::Text, format!("{place}::text")),
        };
        columns.push(Asked {
            is_binary: value.starts_with("encode("),
            value,
            column: SourceColumn {
                name: column,
                kind,
                decimals: u8::try_from(row.try_get::<i32, _>(2)?).unwrap_or(0),
            },
        });
    }
    Ok(columns)
}

/// Columns, the way to ask for each one, and the bytes of the longest row.
type Sized = (Vec<SourceColumn>, Vec<String>, usize);

/// Looks at the size of all values before the first one arrives, so that no row takes the memory. `None` when there is
/// nothing to read.
fn sizes(
    session: &mut Session,
    place: &str,
    longest: usize,
    (name, asked): (&str, Vec<Asked>),
    unread: &mut Vec<NotRead>,
) -> Result<Option<Sized>, PostgresError> {
    if asked.is_empty() {
        return Ok(None);
    }
    let most = |one: &Asked| {
        if one.is_binary {
            LONGEST_CODE * 2
        } else {
            longest
        }
    };
    let lengths = asked
        .iter()
        .enumerate()
        .map(|(at, one)| format!("coalesce(octet_length({}), 0)::int8 AS n{at}", one.value));
    let longest_of = (0..asked.len()).map(|at| format!("max(s.n{at})"));
    let kept = asked.iter().enumerate().map(|(at, one)| {
        let most = most(one);
        format!("CASE WHEN s.n{at} > {most} THEN 0 ELSE s.n{at} END")
    });
    // Without the `OFFSET` the server can work out each length two times.
    let sql = format!(
        "SELECT count(*), ARRAY[{}], max({}) FROM (SELECT {} FROM {place} AS x OFFSET 0) AS s",
        list_of(longest_of),
        kept.collect::<Vec<_>>().join(" + "),
        list_of(lengths),
    );
    let rows = session.rows(&sql, &[])?;
    let row = rows.first().ok_or(PostgresError::Changed)?;
    if row.try_get::<i64, _>(0)? == 0 {
        unread.push((name.to_owned(), None, Unread::Empty));
        return Ok(None);
    }
    let found: Vec<i64> = row.try_get(1)?;
    let widest = usize::try_from(row.try_get::<i64, _>(2)?).unwrap_or(usize::MAX);
    if widest > MOST_BYTES {
        return Err(PostgresError::TooLarge);
    }
    let mut columns = Vec::new();
    let mut values = Vec::new();
    for (one, bytes) in asked.into_iter().zip(found) {
        if usize::try_from(bytes).is_ok_and(|bytes| bytes <= most(&one)) {
            columns.push(one.column);
            values.push(one.value);
        } else {
            unread.push((name.to_owned(), Some(one.column.name), Unread::Content));
        }
    }
    Ok((!columns.is_empty()).then_some((columns, values, widest)))
}

fn list_of(parts: impl Iterator<Item = String>) -> String {
    parts.collect::<Vec<_>>().join(", ")
}

/// Finds the keys and the references between the tables. One with a column that nobody reads is none.
fn links(session: &mut Session, found: &mut [Found]) -> Result<(), PostgresError> {
    let tables: Vec<u32> = found.iter().map(|one| one.id).collect();
    // The parts of a divided table have constraints that come from another one.
    let rows = session.rows(
        "SELECT c.conrelid::int8, c.contype::text, c.confrelid::int8, \
         ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY AS k(n, o) \
           JOIN pg_attribute AS a ON a.attrelid = c.conrelid AND a.attnum = k.n ORDER BY k.o), \
         ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY AS k(n, o) \
           JOIN pg_attribute AS a ON a.attrelid = c.confrelid AND a.attnum = k.n ORDER BY k.o) \
         FROM pg_constraint AS c WHERE c.conrelid = ANY($1::text::oid[]) AND c.contype IN ('p', 'f') \
         AND c.conparentid = 0 ORDER BY c.conname::text COLLATE \"C\"",
        &[&numbers(&tables)],
    )?;
    let known: BTreeMap<i64, (String, BTreeSet<String>)> = found
        .iter()
        .map(|one| {
            let columns = one.table.columns.iter().map(|column| column.name.clone());
            (
                i64::from(one.id),
                (one.table.name.clone(), columns.collect()),
            )
        })
        .collect();
    let has = |table: i64, names: &[String]| {
        let columns = known.get(&table).map(|(_, columns)| columns);
        columns.is_some_and(|columns| names.iter().all(|name| columns.contains(name)))
    };
    for row in rows {
        let id: i64 = row.try_get(0)?;
        let other: i64 = row.try_get(2)?;
        let own: Vec<String> = row.try_get(3)?;
        let Some(one) = found.iter_mut().find(|one| i64::from(one.id) == id) else {
            continue;
        };
        if !has(id, &own) {
            continue;
        }
        if row.try_get::<String, _>(1)? == "p" {
            one.table.key = own;
            continue;
        }
        let to: Vec<String> = row.try_get(4)?;
        if let Some((table, _)) = known.get(&other).filter(|_| has(other, &to)) {
            one.table.references.push(SourceReference {
                columns: own,
                table: table.clone(),
                to,
            });
        }
    }
    Ok(())
}
