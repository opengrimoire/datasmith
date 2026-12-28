//! What a project has in a schema, before a run writes.

use crate::error::PostgresError;
use crate::schema::{at, literal, quoted, stored, text};
use crate::session::{Access, Session};
use crate::staging::{Aim, Staging};
use crate::state::{self, State};
use ds_output::OutputError;
use ds_output::sqlite::Prints;
use ds_output::table::Table;
use ds_recipe::check::ColumnType;
use ds_recipe::ids::ColumnId;
use sqlx::Row;
use sqlx::postgres::PgRow;

/// How long the start of a run that writes waits for others.
const PATIENCE: &str = "5s";
/// Two runs in one schema at the same time would not see each other. The number only has to be the same in all runs.
const LOCK: i32 = 1_685_286_249;

/// The place of the tables of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Home {
    /// The schema, which is there.
    pub schema: String,
    /// The project, by its key.
    pub project: String,
}

/// Reads the tables of a project, all from one moment.
pub struct Before {
    session: Session,
    home: Home,
    state: State,
    mark: Option<String>,
}

impl Before {
    /// Looks at a schema.
    ///
    /// # Errors
    ///
    /// When the user cannot read the own tables, or the connection ended.
    pub fn new(mut session: Session, home: Home) -> Result<Self, PostgresError> {
        session.begin(Access::Read)?;
        let state = State::read(&mut session, &home.schema, &home.project)?;
        let mark = state.mark(&mut session, &home.schema)?;
        Ok(Self {
            session,
            home,
            state,
            mark,
        })
    }

    /// A text that changes when somebody changes a row. It is not there when the project has no table here.
    #[must_use]
    pub fn mark(&self) -> Option<&str> {
        self.mark.as_deref()
    }

    /// The number of the last run that changed something here.
    #[must_use]
    pub fn number(&self) -> Option<u32> {
        self.state.number()
    }

    /// Whether the tables are there as the recipe wants them.
    #[must_use]
    pub fn fits(&self, tables: &[Table]) -> bool {
        let schema = &self.home.schema;
        let mut tables = tables.iter();
        tables.all(|table| state::fits(&self.state, table, schema))
    }

    /// The highest number above zero in a column of a table. It is zero when there is none, also without the column.
    ///
    /// # Errors
    ///
    /// When the server cannot read it.
    pub fn highest(&mut self, table: &str, column: &str) -> Result<i64, PostgresError> {
        let kind = stored(ColumnType::Integer);
        if !self.has(table, [(column, kind)]) {
            return Ok(0);
        }
        let sql = format!(
            "SELECT greatest(max({}), 0) FROM {}",
            quoted(column),
            at(&self.home.schema, table)
        );
        let rows = self.session.rows(&sql, &[])?;
        let highest = rows.first().map(|row| row.try_get::<Option<i64>, _>(0));
        Ok(highest.transpose()?.flatten().unwrap_or(0))
    }

    /// Gives the bytes of each row of a table with generated numbers, with its number and in the order of the numbers.
    /// The columns of `without` are not in the bytes. They are the same bytes that [`Prints`] makes of a file.
    ///
    /// # Errors
    ///
    /// [`PostgresError::Changed`] when the project does not have the table with its columns. Others when the server
    /// cannot read it, or `see` returns an error.
    pub fn rows<E: From<PostgresError>>(
        &mut self,
        table: &Table,
        without: &[ColumnId],
        mut see: impl FnMut(i64, &[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        let columns = table.columns.iter();
        let wanted = columns.map(|column| (column.name.as_str(), stored(column.kind)));
        let generated = table.generated.as_ref().ok_or(PostgresError::Changed)?;
        let number = [(generated.as_str(), stored(ColumnType::Integer))];
        if !self.has(&table.name, wanted.chain(number)) {
            return Err(PostgresError::Changed.into());
        }
        let columns = table.columns.iter().map(|column| {
            if without.contains(&column.id) {
                "NULL::text".to_owned()
            } else {
                text(&quoted(&column.name), column.kind)
            }
        });
        let number = quoted(generated);
        let cells: Vec<String> = columns.collect();
        // Without the name of the table it would be the order of the texts.
        let sql = format!(
            "SELECT {number}::text, {} FROM {} AS t ORDER BY t.{number}",
            cells.join(", "),
            at(&self.home.schema, &table.name)
        );
        let mut prints = Prints::new(table, without);
        self.session.each(&sql, |row| {
            let number: String = row.try_get(0).map_err(PostgresError::from)?;
            let number = number.parse().map_err(|_| PostgresError::Changed)?;
            let cells = texts(row, 1)?;
            let bytes = prints.row(&cells).map_err(|error| match error {
                OutputError::Value => PostgresError::Changed,
                _ => PostgresError::Other(None),
            })?;
            see(number, bytes)
        })
    }

    /// Gives the values of some columns of a table, as exact texts. It is false when the project does not have a table
    /// with these columns.
    ///
    /// # Errors
    ///
    /// When the server cannot read it, or `see` returns an error.
    pub fn keys<E: From<PostgresError>>(
        &mut self,
        table: &str,
        columns: &[(&str, ColumnType)],
        mut see: impl FnMut(&[Option<&str>]) -> Result<(), E>,
    ) -> Result<bool, E> {
        let wanted = columns.iter().map(|(name, kind)| (*name, stored(*kind)));
        if columns.is_empty() || !self.has(table, wanted) {
            return Ok(false);
        }
        let cells: Vec<String> = columns
            .iter()
            .map(|(name, kind)| text(&quoted(name), *kind))
            .collect();
        let sql = format!(
            "SELECT {} FROM {}",
            cells.join(", "),
            at(&self.home.schema, table)
        );
        self.session.each(&sql, |row| see(&texts(row, 0)?))?;
        Ok(true)
    }

    /// Whether the project has a table with these columns.
    fn has<'a>(&self, table: &str, columns: impl IntoIterator<Item = (&'a str, String)>) -> bool {
        let known = self.state.of(table);
        known.is_some_and(|(_, known)| known.structure.has(columns))
    }

    /// Starts the transaction that writes. Nobody else can start one here until it ends.
    ///
    /// # Errors
    ///
    /// [`PostgresError::InUse`] when another run writes here now, and others when the connection ended.
    pub fn stage(self, aim: Aim) -> Result<Staging, PostgresError> {
        let Self {
            mut session,
            home,
            mark,
            ..
        } = self;
        session.commit()?;
        session.begin(Access::Write)?;
        session.run(&format!("SET LOCAL lock_timeout = {}", literal(PATIENCE)))?;
        // The name and not its number, because the schema can still be missing.
        let sql = "SELECT pg_try_advisory_xact_lock($1::text::int4, hashtext($2)), \
                   EXISTS (SELECT 1 FROM pg_namespace WHERE nspname = $2)";
        let rows = session.rows(sql, &[&LOCK.to_string(), &home.schema])?;
        let row = rows.first().ok_or(PostgresError::Changed)?;
        if !row.try_get::<bool, _>(0)? {
            return Err(PostgresError::InUse);
        }
        if !row.try_get::<bool, _>(1)? {
            session.run(&format!("CREATE SCHEMA {}", quoted(&home.schema)))?;
        }
        Ok(Staging::new(session, home, mark, aim))
    }

    /// Says goodbye to the server.
    pub fn leave(self) {
        self.session.close();
    }
}

pub(crate) fn texts(row: &PgRow, from: usize) -> Result<Vec<Option<&str>>, PostgresError> {
    let cells = (from..row.len()).map(|place| row.try_get(place));
    Ok(cells.collect::<Result<_, _>>()?)
}

/// Looks if the changes of a run are there, after the connection ended before the answer. It waits until the server
/// noticed that too.
///
/// # Errors
///
/// When this is not known, because the server does not answer or the run did not end there.
pub fn was_saved(mut session: Session, home: &Home, number: u32) -> Result<bool, PostgresError> {
    session.begin(Access::Write)?;
    session.run("SET LOCAL lock_timeout = '30s'")?;
    let sql = "SELECT pg_advisory_xact_lock($1::text::int4, hashtext($2))::text";
    session.rows(sql, &[&LOCK.to_string(), &home.schema])?;
    let state = State::read(&mut session, &home.schema, &home.project)?;
    session.roll_back()?;
    session.close();
    Ok(state.number() == Some(number))
}
