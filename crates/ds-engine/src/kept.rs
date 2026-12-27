//! Keys of rows that a database has and no file of the project has to have. A row can refer to them too.

use crate::filter::sql_type;
use crate::pages::{POSITION, column};
use crate::rows::write;
use crate::source::{Shape, SourceRow, SourceWriter};
use crate::work::Work;
use crate::{EngineError, quote};
use ds_recipe::check::ColumnType;
use ds_recipe::reading::Stored;
use ds_recipe::rows::RowKind;
use sha2::{Digest, Sha256};

/// The table where the texts of a database arrive. Each reading writes it again.
const ARRIVED: &str = "a_kept";
/// The tables with the keys of a database have names that start with it.
pub(crate) const KEPT: &str = "a";

/// Takes the keys of one table of a database.
pub struct KeptKeys<'a> {
    work: &'a Work,
    writer: SourceWriter<'a>,
    kinds: Vec<ColumnType>,
    hash: Sha256,
}

impl<'a> KeptKeys<'a> {
    /// Starts with no keys. The columns of the key have these types.
    ///
    /// # Errors
    ///
    /// When the engine cannot create a table.
    pub fn new(work: &'a Work, kinds: &[ColumnType]) -> Result<Self, EngineError> {
        let shape = Shape {
            columns: kinds.len(),
            with_stored: false,
        };
        Ok(Self {
            work,
            writer: SourceWriter::new(work, ARRIVED, shape)?,
            kinds: kinds.to_vec(),
            hash: Sha256::new(),
        })
    }

    /// Adds a key as exact texts, one for each column.
    ///
    /// # Errors
    ///
    /// When it has too many cells, or the engine fails.
    pub fn add(&mut self, cells: &[Option<&str>]) -> Result<(), EngineError> {
        for cell in cells {
            let text = cell.unwrap_or_default();
            // The length keeps ("ab", "c") and ("a", "bc") apart.
            self.hash.update((text.len() as u64).to_le_bytes());
            self.hash.update(text);
        }
        let row = SourceRow {
            line: 0,
            kind: RowKind::Data,
            hidden: false,
            extra: None,
        };
        let cells = cells
            .iter()
            .map(|cell| (cell.unwrap_or_default(), Stored::Text));
        self.writer.add(row, cells)
    }

    /// Ends the table and gives its name, which says its content. A text that is not exactly how the project writes a
    /// value of its type is no key, because the database would not find it either.
    ///
    /// # Errors
    ///
    /// When the engine fails or the work was stopped.
    pub fn finish(self) -> Result<String, EngineError> {
        let Self {
            work,
            writer,
            kinds,
            hash,
        } = self;
        let rows = writer.finish()?;
        let cells = kinds.iter().enumerate().map(|(place, kind)| {
            let name = quote::name(&column(place));
            let value = format!("TRY_CAST({name} AS {})", sql_type(*kind));
            let text = exact(&value, *kind);
            format!(", CASE WHEN {text} = {name} THEN {value} END AS {name}")
        });
        let hash = hash.finalize();
        let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        let sql = format!(
            "SELECT {POSITION}{} FROM {} WHERE '{hash}' <> '' ORDER BY {POSITION}",
            cells.collect::<String>(),
            quote::name(ARRIVED)
        );
        let table = write(work, KEPT, &sql.into(), rows)?;
        work.remove(ARRIVED)?;
        Ok(table)
    }
}

/// The exact text of a value, as SQL.
pub(crate) fn exact(value: &str, kind: ColumnType) -> String {
    let text = format!("CAST({value} AS VARCHAR)");
    // The engine writes a space where the recipe and the databases have a letter.
    if kind == ColumnType::DateTime {
        format!("replace({text}, ' ', 'T')")
    } else {
        text
    }
}
