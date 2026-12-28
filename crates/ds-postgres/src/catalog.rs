//! What the server knows about the tables: their structure, the things of others, and who can use them.

use crate::error::PostgresError;
use crate::schema::{Described, at, columns, key, literals, named, quoted};
use crate::session::Session;
use ds_output::compared::{Kind, Other};
use ds_output::table::Table;
use sqlx::Row;
use sqlx::postgres::PgRow;
use std::collections::{BTreeMap, BTreeSet};

/// The structure of a table that is there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Structure {
    columns: Vec<Described>,
    /// True when no column makes its own values or compares texts in another way.
    is_plain: bool,
    /// The columns of the key.
    key: Vec<String>,
    /// Columns that refer to the key of another table, which refuses to lose a row that somebody needs.
    references: BTreeSet<(Vec<String>, String, Vec<String>)>,
    /// All that belongs to the table, as the server writes it.
    pub lines: BTreeSet<String>,
}

impl Structure {
    /// Whether the table is what the recipe wants. More indexes do not matter.
    pub(crate) fn fits(&self, table: &Table, schema: &str) -> bool {
        let mut references = table.references.iter().map(|reference| {
            let own = named(table, &reference.columns);
            (own, at(schema, &reference.table), reference.key.clone())
        });
        self.is_plain
            && self.columns == columns(table)
            && self.key == key(table)
            && references.all(|reference| self.references.contains(&reference))
    }

    /// What each column is, in the order of the table.
    pub(crate) fn columns(&self) -> impl Iterator<Item = String> {
        self.columns.iter().map(Described::line)
    }

    /// The name of the first column.
    pub(crate) fn first(&self) -> Option<&String> {
        self.columns.first().map(|column| &column.name)
    }

    /// Whether the table has these columns with these types.
    pub(crate) fn has<'a>(&self, wanted: impl IntoIterator<Item = (&'a str, String)>) -> bool {
        wanted.into_iter().all(|(name, kind)| {
            let mut columns = self.columns.iter();
            columns.any(|column| column.name == name && column.kind == kind)
        })
    }
}

/// Reads the structure of a table.
pub(crate) fn structure(session: &mut Session, table: u32) -> Result<Structure, PostgresError> {
    let table = table.to_string();
    let mut found = Structure {
        is_plain: true,
        ..Structure::default()
    };
    let columns = session.rows(
        "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), a.attnotnull, \
         a.attidentity = '' AND a.attgenerated = '' AND a.attcollation = t.typcollation \
         FROM pg_attribute AS a JOIN pg_type AS t ON t.oid = a.atttypid \
         WHERE a.attrelid = $1::text::oid AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum",
        &[&table],
    )?;
    for row in columns {
        let column = Described {
            name: row.try_get(0)?,
            kind: row.try_get(1)?,
            required: row.try_get(2)?,
        };
        found.is_plain &= row.try_get::<bool, _>(3)?;
        found.lines.insert(column.line());
        found.columns.push(column);
    }
    // The kind 'n' is a column that needs a value, which newer servers keep as a constraint too.
    let constraints = session.rows(
        "SELECT c.contype::text, c.conname::text, pg_get_constraintdef(c.oid), \
         ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY AS k(n, o) \
           JOIN pg_attribute AS a ON a.attrelid = c.conrelid AND a.attnum = k.n ORDER BY k.o), \
         n.nspname::text, f.relname::text, \
         ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY AS k(n, o) \
           JOIN pg_attribute AS a ON a.attrelid = c.confrelid AND a.attnum = k.n ORDER BY k.o), \
         c.convalidated AND NOT c.condeferrable AND c.confupdtype IN ('a', ' ') AND c.confdeltype IN ('a', ' ') \
         FROM pg_constraint AS c LEFT JOIN pg_class AS f ON f.oid = c.confrelid \
         LEFT JOIN pg_namespace AS n ON n.oid = f.relnamespace \
         WHERE c.conrelid = $1::text::oid AND c.contype <> 'n' ORDER BY c.conname",
        &[&table],
    )?;
    for row in constraints {
        let kind: String = row.try_get(0)?;
        let own: Vec<String> = row.try_get(3)?;
        let is_plain: bool = row.try_get(7)?;
        match kind.as_str() {
            "p" => found.key = own,
            "f" if is_plain => {
                let schema: String = row.try_get(4)?;
                let name: String = row.try_get(5)?;
                let reference = (own, at(&schema, &name), row.try_get(6)?);
                found.references.insert(reference);
            }
            _ => {}
        }
        found.lines.insert(constraint(
            &row.try_get::<String, _>(1)?,
            &row.try_get::<String, _>(2)?,
        ));
    }
    let indexes = session.rows(
        "SELECT pg_get_indexdef(i.indexrelid) FROM pg_index AS i WHERE i.indrelid = $1::text::oid AND NOT EXISTS \
         (SELECT 1 FROM pg_constraint AS c WHERE c.conindid = i.indexrelid AND c.conrelid = i.indrelid)",
        &[&table],
    )?;
    for row in indexes {
        found.lines.insert(row.try_get(0)?);
    }
    Ok(found)
}

fn constraint(name: &str, rule: &str) -> String {
    format!("constraint {} {rule}", quoted(name))
}

/// A list of numbers of the catalogs, as one value.
pub(crate) fn numbers(tables: &[u32]) -> String {
    let all: Vec<String> = tables.iter().map(u32::to_string).collect();
    format!("{{{}}}", all.join(","))
}

/// The things of others that would go away with these tables. `own` has the lines of the structure that a run made.
pub(crate) fn others(
    session: &mut Session,
    tables: &[u32],
    own: &BTreeSet<String>,
) -> Result<Vec<Other>, PostgresError> {
    let tables = numbers(tables);
    // What needs a table, or needs the type of its rows. The type itself and the place for long texts are no things.
    let rows = session.rows(
        "WITH ours AS (SELECT c.oid, c.reltype, t.typarray FROM pg_class AS c \
           LEFT JOIN pg_type AS t ON t.oid = c.reltype WHERE c.oid = ANY ($1::text::oid[])), \
         needs AS (SELECT DISTINCT d.classid, d.objid, d.objsubid FROM pg_depend AS d JOIN ours AS o \
           ON (d.refclassid = 'pg_class'::regclass AND d.refobjid = o.oid) \
           OR (d.refclassid = 'pg_type'::regclass AND d.refobjid IN (o.reltype, o.typarray)) \
           WHERE NOT (d.classid = 'pg_type'::regclass AND d.deptype = 'i')) \
         SELECT DISTINCT CASE \
             WHEN r.oid IS NOT NULL THEN CASE WHEN r.ev_class IN (SELECT oid FROM ours) THEN 'other' \
               WHEN v.relkind IN ('v', 'm') THEN 'view' ELSE 'other' END \
             WHEN k.oid IS NOT NULL THEN CASE WHEN k.conrelid IN (SELECT oid FROM ours) THEN 'rule' ELSE 'table' END \
             WHEN g.oid IS NOT NULL THEN 'trigger' \
             WHEN n.classid = 'pg_policy'::regclass THEN 'policy' \
             WHEN c.relkind IN ('i', 'I') THEN 'index' \
             WHEN c.relkind IN ('v', 'm') THEN 'view' \
             WHEN c.relkind IN ('r', 'p', 'f') THEN 'table' \
             ELSE 'other' END, \
           CASE WHEN r.oid IS NOT NULL AND r.ev_class NOT IN (SELECT oid FROM ours) THEN r.ev_class::regclass::text \
             WHEN k.conrelid <> 0 AND k.conrelid NOT IN (SELECT oid FROM ours) THEN k.conrelid::regclass::text \
             WHEN c.oid IS NOT NULL THEN c.oid::regclass::text \
             ELSE (pg_identify_object(n.classid, n.objid, n.objsubid)).identity END, \
           CASE WHEN k.oid IS NOT NULL THEN pg_get_constraintdef(k.oid) \
             WHEN c.relkind IN ('i', 'I') THEN pg_get_indexdef(c.oid) END, \
           k.conname::text \
         FROM needs AS n \
         LEFT JOIN pg_rewrite AS r ON n.classid = 'pg_rewrite'::regclass AND r.oid = n.objid \
         LEFT JOIN pg_class AS v ON v.oid = r.ev_class \
         LEFT JOIN pg_constraint AS k ON n.classid = 'pg_constraint'::regclass AND k.oid = n.objid \
         LEFT JOIN pg_trigger AS g ON n.classid = 'pg_trigger'::regclass AND g.oid = n.objid \
         LEFT JOIN pg_class AS c ON n.classid = 'pg_class'::regclass AND c.oid = n.objid \
         WHERE coalesce(NOT g.tgisinternal, true) AND coalesce(k.contype <> 'n', true) \
           AND coalesce(c.relkind <> 't' AND c.oid NOT IN (SELECT oid FROM ours), true) \
         UNION SELECT 'policy', c.oid::regclass::text, NULL, NULL FROM pg_class AS c \
           WHERE c.oid IN (SELECT oid FROM ours) AND (c.relrowsecurity OR c.relforcerowsecurity) AND NOT EXISTS \
             (SELECT 1 FROM pg_policy AS p WHERE p.polrelid = c.oid)",
        &[&tables],
    )?;
    let mut found = BTreeSet::new();
    for row in rows {
        let kind: String = row.try_get(0)?;
        let name: Option<String> = row.try_get(1)?;
        let rule: Option<String> = row.try_get(2)?;
        let line = match (kind.as_str(), rule, row.try_get::<Option<String>, _>(3)?) {
            ("rule", Some(rule), Some(name)) => Some(constraint(&name, &rule)),
            ("index", rule, _) => rule,
            _ => None,
        };
        if line.is_some_and(|line| own.contains(&line)) {
            continue;
        }
        let kind = match kind.as_str() {
            "table" => Kind::Table,
            "view" => Kind::View,
            "index" => Kind::Index,
            "trigger" => Kind::Trigger,
            "policy" => Kind::Policy,
            _ => Kind::Other,
        };
        found.insert((kind, name.unwrap_or_default()));
    }
    let things = found.into_iter().map(|(kind, name)| Other {
        kind,
        name,
        is_lost: true,
    });
    Ok(things.collect())
}

/// A right that somebody has on a table or on one of its columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Grant {
    /// The column by its name, or the complete table.
    pub column: Option<String>,
    /// Who has it. Without a name it is everybody.
    who: Option<String>,
    right: String,
    /// Whether this person can give it to others.
    can_give: bool,
}

impl Grant {
    fn read(row: &PgRow) -> Result<Self, PostgresError> {
        let right: String = row.try_get(2)?;
        // It goes into a statement as it is.
        let is_word = |letter: char| letter.is_ascii_uppercase() || letter == ' ';
        if right.is_empty() || !right.chars().all(is_word) {
            return Err(PostgresError::Other(None));
        }
        Ok(Self {
            column: row.try_get(0)?,
            who: row.try_get(1)?,
            right,
            can_give: row.try_get(3)?,
        })
    }

    fn who(&self) -> String {
        let who = self.who.as_ref();
        who.map_or_else(|| "PUBLIC".to_owned(), |name| quoted(name))
    }

    /// The statement that gives the right again. `column` is the name that the column has now.
    pub(crate) fn give(&self, table: &str, column: Option<&str>) -> String {
        let column = column.map_or_else(String::new, |name| format!(" ({})", quoted(name)));
        let end = if self.can_give {
            " WITH GRANT OPTION"
        } else {
            ""
        };
        let (right, who) = (&self.right, self.who());
        format!("GRANT {right}{column} ON TABLE {table} TO {who}{end}")
    }

    /// The statement that takes all rights of this person.
    pub(crate) fn take(&self, table: &str) -> String {
        format!("REVOKE ALL ON TABLE {table} FROM {}", self.who())
    }
}

/// The rights that others have on a table.
pub(crate) fn grants(session: &mut Session, table: u32) -> Result<Vec<Grant>, PostgresError> {
    let table = table.to_string();
    let rows = session.rows(
        "WITH given AS (SELECT NULL::text AS own, c.relowner, (aclexplode(c.relacl)).* FROM pg_class AS c \
           WHERE c.oid = $1::text::oid \
         UNION ALL SELECT a.attname::text, c.relowner, (aclexplode(a.attacl)).* FROM pg_attribute AS a \
           JOIN pg_class AS c ON c.oid = a.attrelid WHERE a.attrelid = $1::text::oid AND NOT a.attisdropped) \
         SELECT g.own, r.rolname::text, g.privilege_type, bool_or(g.is_grantable) FROM given AS g \
         LEFT JOIN pg_roles AS r ON r.oid = g.grantee \
         WHERE g.grantee <> g.relowner AND (g.grantee = 0 OR r.oid IS NOT NULL) \
         GROUP BY 1, 2, 3 ORDER BY 1 NULLS FIRST, 2 NULLS FIRST, 3",
        &[&table],
    )?;
    rows.iter().map(Grant::read).collect()
}

/// The number of a table, view or type with this name in the catalogs, and whether it is an ordinary table.
pub(crate) fn there(
    session: &mut Session,
    schema: &str,
    names: &[String],
) -> Result<Vec<(String, Option<u32>)>, PostgresError> {
    let names = literals(names.iter().map(String::as_str));
    let rows = session.rows(
        &format!(
            "SELECT c.relname::text, CASE WHEN c.relkind = 'r' AND c.relpersistence <> 't' THEN c.oid::int8 END \
             FROM pg_class AS c JOIN pg_namespace AS n ON n.oid = c.relnamespace \
             WHERE n.nspname = $1 AND c.relname = ANY ({names}) \
             UNION ALL SELECT t.typname::text, NULL FROM pg_type AS t JOIN pg_namespace AS n ON n.oid = t.typnamespace \
             WHERE n.nspname = $1 AND t.typname = ANY ({names}) \
               AND NOT EXISTS (SELECT 1 FROM pg_type AS e WHERE e.typarray = t.oid) AND NOT EXISTS \
               (SELECT 1 FROM pg_class AS c WHERE c.reltype = t.oid)"
        ),
        &[schema],
    )?;
    let mut all = Vec::with_capacity(rows.len());
    for row in rows {
        let table: Option<i64> = row.try_get(1)?;
        let table = table.map(u32::try_from).transpose();
        all.push((
            row.try_get(0)?,
            table.map_err(|_| PostgresError::Other(None))?,
        ));
    }
    Ok(all)
}

/// The owner of a table, and whether the user of the connection has all rights of the owner.
pub(crate) fn owner(session: &mut Session, table: u32) -> Result<(String, bool), PostgresError> {
    let rows = session.rows(
        "SELECT pg_get_userbyid(relowner)::text, pg_has_role(relowner, 'USAGE') FROM pg_class WHERE oid = $1::text::oid",
        &[&table.to_string()],
    )?;
    let row = rows.first().ok_or(PostgresError::Changed)?;
    Ok((row.try_get(0)?, row.try_get(1)?))
}

/// The comments of a table and of its columns. The one of the table has no name.
pub(crate) fn comments(
    session: &mut Session,
    table: u32,
) -> Result<BTreeMap<Option<String>, String>, PostgresError> {
    let rows = session.rows(
        "SELECT a.attname::text, d.description FROM pg_description AS d LEFT JOIN pg_attribute AS a \
         ON a.attrelid = d.objoid AND a.attnum = d.objsubid AND d.objsubid > 0 \
         WHERE d.classoid = 'pg_class'::regclass AND d.objoid = $1::text::oid",
        &[&table.to_string()],
    )?;
    let pairs = rows
        .iter()
        .map(|row| Ok((row.try_get(0)?, row.try_get(1)?)));
    pairs.collect()
}

/// A reference of a table of others to one of the own tables.
#[derive(Debug)]
pub(crate) struct Foreign {
    /// The complete name of the table, in quotes where it needs them.
    pub table: String,
    pub columns: Vec<String>,
    /// The columns that it refers to.
    pub key: Vec<String>,
    /// Whether the user of the connection can read all rows of the table.
    pub can_read: bool,
}

/// The references of others to a table. `own` has the tables of the project.
pub(crate) fn from_others(
    session: &mut Session,
    table: u32,
    own: &[u32],
) -> Result<Vec<Foreign>, PostgresError> {
    // A part of a divided table repeats the reference of the complete one.
    let rows = session.rows(
        "SELECT c.conrelid::regclass::text, \
         ARRAY(SELECT a.attname::text FROM unnest(c.conkey) WITH ORDINALITY AS k(n, o) \
           JOIN pg_attribute AS a ON a.attrelid = c.conrelid AND a.attnum = k.n ORDER BY k.o), \
         ARRAY(SELECT a.attname::text FROM unnest(c.confkey) WITH ORDINALITY AS k(n, o) \
           JOIN pg_attribute AS a ON a.attrelid = c.confrelid AND a.attnum = k.n ORDER BY k.o), \
         has_schema_privilege(r.relnamespace, 'USAGE') AND has_table_privilege(r.oid, 'SELECT') \
           AND NOT row_security_active(r.oid) \
         FROM pg_constraint AS c JOIN pg_class AS r ON r.oid = c.conrelid \
         WHERE c.contype = 'f' AND c.conparentid = 0 AND c.confrelid = $1::text::oid \
           AND c.conrelid <> ALL ($2::text::oid[]) ORDER BY 1, c.conname",
        &[&table.to_string(), &numbers(own)],
    )?;
    let mut all = Vec::with_capacity(rows.len());
    for row in rows {
        all.push(Foreign {
            table: row.try_get(0)?,
            columns: row.try_get(1)?,
            key: row.try_get(2)?,
            can_read: row.try_get(3)?,
        });
    }
    Ok(all)
}
