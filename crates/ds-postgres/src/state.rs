//! The own table of records, which says what tables a project made in a schema.

use crate::catalog::{Structure, structure, there};
use crate::error::PostgresError;
use crate::schema::{at, literal, literals, quoted};
use crate::session::Session;
use ds_output::table::Table;
use ds_recipe::ids::{ColumnId, TableId};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::collections::BTreeSet;

/// The name of the table of records. No table of a recipe gets it.
pub(crate) const RECORDS: &str = "datasmith_tables";
/// The text that shows that this program made the table of records.
const MARKER: &str =
    "DataSmith knows from this table which tables it made. Please do not change it.";
/// The columns of the table of records. `made` is the number of the table in the catalogs, `run` the one of the last
/// run that changed it, and `structure` what the server said about it then.
const COLUMNS: &[(&str, &str)] = &[
    ("project", "text"),
    ("name", "text"),
    ("id", "bigint"),
    ("made", "oid"),
    ("run", "bigint"),
    ("column_ids", "bigint[]"),
    ("column_names", "text[]"),
    ("structure", "text[]"),
    ("saved", "timestamp with time zone"),
];

/// What is there with the name of the table of records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Records {
    /// Nothing, so the first run makes it.
    Nothing,
    /// The one of this program.
    Own,
    /// Something of others.
    Strange,
}

/// A table that a run of this project made.
#[derive(Debug)]
pub(crate) struct Known {
    pub name: String,
    pub id: TableId,
    /// The columns of the recipe with the names that they got.
    pub columns: Vec<(ColumnId, String)>,
    /// What the server said about the table after the run.
    pub lines: BTreeSet<String>,
    /// The table, when it is still there. After a backup came back it has another number and the same structure.
    pub table: Option<u32>,
    /// What the server says about it now.
    pub structure: Structure,
    run: u32,
}

/// All that a project has in a schema.
#[derive(Debug)]
pub(crate) struct State {
    pub records: Records,
    pub known: Vec<Known>,
}

impl State {
    /// Reads it.
    pub(crate) fn read(
        session: &mut Session,
        schema: &str,
        project: &str,
    ) -> Result<Self, PostgresError> {
        let records = records(session, schema)?;
        let mut state = Self {
            records,
            known: Vec::new(),
        };
        if records != Records::Own {
            return Ok(state);
        }
        let sql = format!(
            "SELECT name, id, made::int8, run, column_ids, column_names, structure FROM {} \
             WHERE project = $1 ORDER BY name",
            at(schema, RECORDS)
        );
        let rows = session.rows(&sql, &[project])?;
        let number = |number: i64| u32::try_from(number).map_err(|_| PostgresError::Changed);
        for row in rows {
            let name: String = row.try_get(0)?;
            let made = number(row.try_get(2)?)?;
            let ids: Vec<i64> = row.try_get(4)?;
            let names: Vec<String> = row.try_get(5)?;
            let ids = ids.into_iter().map(|id| number(id).map(ColumnId));
            let columns = ids.zip(names).map(|(id, name)| id.map(|id| (id, name)));
            let mut known = Known {
                id: TableId(number(row.try_get(1)?)?),
                columns: columns.collect::<Result<_, _>>()?,
                lines: row.try_get::<Vec<String>, _>(6)?.into_iter().collect(),
                run: number(row.try_get(3)?)?,
                table: None,
                structure: Structure::default(),
                name,
            };
            let names = std::slice::from_ref(&known.name);
            if let Some((_, Some(table))) = there(session, schema, names)?.first() {
                let structure = structure(session, *table)?;
                if *table == made || known.lines.is_subset(&structure.lines) {
                    known.table = Some(*table);
                    known.structure = structure;
                }
            }
            state.known.push(known);
        }
        Ok(state)
    }

    /// The own table with a name, when it is there.
    pub(crate) fn of(&self, name: &str) -> Option<(u32, &Known)> {
        let known = self.known.iter().find(|known| known.name == name)?;
        Some((known.table?, known))
    }

    /// The number of the last run that changed something.
    pub(crate) fn number(&self) -> Option<u32> {
        self.known.first().map(|known| known.run)
    }

    /// A text that changes when somebody changes a row or the structure of the tables. Without a table it is not there.
    ///
    /// Each row of Postgres knows the transaction that wrote it, so this needs no values. A new empty column writes no
    /// row, so the columns are in it too. Other things on a table have their own question when they are in the way.
    pub(crate) fn mark(
        &self,
        session: &mut Session,
        schema: &str,
    ) -> Result<Option<String>, PostgresError> {
        if self.known.is_empty() {
            return Ok(None);
        }
        let mut hash = Sha256::new();
        let mut add = |part: &str| {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        };
        for known in &self.known {
            let ((rows, sum), structure) = match known.table {
                Some(table) => (
                    written(session, &at(schema, &known.name))?,
                    structure(session, table)?,
                ),
                None => Default::default(),
            };
            let table = known.table.unwrap_or_default();
            add(&format!("{} {table} {rows} {sum}", known.name));
            structure.columns().for_each(|line| add(&line));
        }
        let hash = hash.finalize();
        Ok(Some(
            hash.iter()
                .take(16)
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        ))
    }
}

/// The number of rows of a table, and a sum over the transactions that wrote them.
fn written(session: &mut Session, name: &str) -> Result<(String, String), PostgresError> {
    let sql = format!(
        "SELECT count(*)::text, coalesce(sum(hashtextextended(xmin::text, 0)::numeric), 0)::text FROM {name}"
    );
    let rows = session.rows(&sql, &[])?;
    let row = rows.first().ok_or(PostgresError::Other(None))?;
    Ok((row.try_get(0)?, row.try_get(1)?))
}

/// Looks if the table of records is the one of this program. Somebody can have a table with the same name.
fn records(session: &mut Session, schema: &str) -> Result<Records, PostgresError> {
    let there = there(session, schema, &[RECORDS.to_owned()])?;
    let table = match there.first() {
        None => return Ok(Records::Nothing),
        Some((_, None)) => return Ok(Records::Strange),
        Some((_, Some(table))) => *table,
    };
    let rows = session.rows(
        "SELECT coalesce(obj_description(c.oid, 'pg_class'), '') = $2 AND NOT c.relrowsecurity \
           AND NOT EXISTS (SELECT 1 FROM pg_rewrite AS r WHERE r.ev_class = c.oid) \
           AND NOT EXISTS (SELECT 1 FROM pg_trigger AS t WHERE t.tgrelid = c.oid) \
         FROM pg_class AS c WHERE c.oid = $1::text::oid",
        &[&table.to_string(), MARKER],
    )?;
    let is_marked = rows.first().map(|row| row.try_get::<bool, _>(0));
    let is_marked = is_marked.transpose()?.unwrap_or(false);
    let wanted = COLUMNS
        .iter()
        .map(|(name, kind)| (*name, (*kind).to_owned()));
    if is_marked && structure(session, table)?.has(wanted) {
        Ok(Records::Own)
    } else {
        Ok(Records::Strange)
    }
}

/// Makes the table of records.
pub(crate) fn make(session: &mut Session, schema: &str) -> Result<(), PostgresError> {
    let columns = COLUMNS.iter().map(|(name, kind)| match *name {
        "name" => format!("{} {kind} PRIMARY KEY", quoted(name)),
        "saved" => format!("{} {kind} NOT NULL DEFAULT now()", quoted(name)),
        _ => format!("{} {kind} NOT NULL", quoted(name)),
    });
    let columns: Vec<String> = columns.collect();
    let name = at(schema, RECORDS);
    session.run(&format!(
        "CREATE TABLE {name} ({}); COMMENT ON TABLE {name} IS {}",
        columns.join(", "),
        literal(MARKER)
    ))
}

/// Writes what the project has now. Rows of tables that it does not have anymore go away.
pub(crate) fn write(
    session: &mut Session,
    schema: &str,
    (project, run): (&str, u32),
    tables: &[Table],
) -> Result<(), PostgresError> {
    let records = at(schema, RECORDS);
    session.run(&format!(
        "DELETE FROM {records} WHERE project = {}",
        literal(project)
    ))?;
    let names: Vec<String> = tables.iter().map(|table| table.name.clone()).collect();
    let all = there(session, schema, &names)?;
    for table in tables {
        let made = all.iter().find(|(name, _)| *name == table.name);
        let Some((_, Some(made))) = made else {
            return Err(PostgresError::Changed);
        };
        let lines = structure(session, *made)?.lines;
        let ids: Vec<String> = table
            .columns
            .iter()
            .map(|column| column.id.0.to_string())
            .collect();
        // Somebody can have dropped a table of another project, whose row is still here.
        session.run(&format!(
            "INSERT INTO {records} (project, name, id, made, run, column_ids, column_names, structure) \
             VALUES ({}, {}, {}, {made}, {run}, ARRAY[{}]::bigint[], {}, {}) ON CONFLICT (name) DO UPDATE SET \
             project = excluded.project, id = excluded.id, made = excluded.made, run = excluded.run, \
             column_ids = excluded.column_ids, column_names = excluded.column_names, \
             structure = excluded.structure, saved = excluded.saved",
            literal(project),
            literal(&table.name),
            table.id.0,
            ids.join(", "),
            literals(table.columns.iter().map(|column| column.name.as_str())),
            literals(lines.iter().map(String::as_str)),
        ))?;
    }
    Ok(())
}

/// Whether a table that is there is what the recipe wants.
pub(crate) fn fits(state: &State, table: &Table, schema: &str) -> bool {
    let known = state.of(&table.name);
    known.is_some_and(|(_, known)| known.id == table.id && known.structure.fits(table, schema))
}
