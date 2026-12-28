//! Writes the new files beside the destination, and gives them its name.

use super::csv::CsvFile;
use super::excel::{Book, SheetWriter};
use super::place::{Found, look, put_back, remove_aside};
use crate::OutputError;
use crate::names::file_stem;
use crate::sqlite::{Mark, create, remove_temporary, resolve, sync, sync_folder};
use crate::table::Table;
use ds_recipe::recipe::FilesFormat;
use std::fs;
use std::path::{Path, PathBuf};

/// Files that nobody sees yet. They go away when they do not get their place.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        // The record of the run has the name, so the next start of the project tries it again.
        let _ = remove_temporary(&self.0);
    }
}

/// New files that are not at their place yet.
pub struct Writer {
    // The order matters: the files close before they are removed.
    book: Option<Book>,
    temporary: Unfinished,
    place: PathBuf,
    format: FilesFormat,
    before: Found,
    known: Vec<String>,
    names: Vec<String>,
}

impl Writer {
    /// Starts new files for this place, and remembers what is there now. `temporary` is a name of
    /// [`crate::sqlite::unfinished`], `known` has the names of the files that the last run wrote there, and `cache` is a
    /// folder for large working files.
    ///
    /// # Errors
    ///
    /// When [`look`] refuses the place, or the system does not allow to write there.
    pub fn new(
        (place, format): (&Path, FilesFormat),
        temporary: &Path,
        known: &[String],
        cache: &Path,
    ) -> Result<Self, OutputError> {
        let place = resolve(place)?;
        let before = look(&place, format, known)?;
        let book = if format.is_folder() {
            fs::create_dir(temporary)?;
            if place.exists() {
                // Nobody else sees the files before they have the readers of the old ones.
                only_for_owner(temporary)?;
            }
            None
        } else {
            create(temporary, &place)?;
            Some(Book::new(cache)?)
        };
        Ok(Self {
            book,
            temporary: Unfinished(temporary.to_owned()),
            place,
            format,
            before,
            known: known.to_vec(),
            names: Vec::new(),
        })
    }

    /// What is at the destination now.
    #[must_use]
    pub const fn before(&self) -> &Found {
        &self.before
    }

    /// The names of the files in the folder. A workbook has none.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The path of the file of a table, for a program that writes it itself.
    pub fn file(&mut self, table: &Table) -> PathBuf {
        let name = format!("{}.{}", file_stem(&table.name), self.format.ending());
        let path = self.temporary.0.join(&name);
        self.names.push(name);
        path
    }

    /// Starts the file or the sheet of a table. `as_text` has the columns whose values go as texts, by their place.
    ///
    /// # Errors
    ///
    /// When it cannot be created.
    pub fn table(
        &mut self,
        table: &Table,
        as_text: &[usize],
    ) -> Result<TableFile<'_>, OutputError> {
        if self.book.is_none() {
            let file = CsvFile::new(&self.file(table), table)?;
            return Ok(TableFile::Csv(Box::new(file)));
        }
        let book = self.book.as_mut().ok_or(OutputError::Write)?;
        Ok(TableFile::Sheet(Box::new(book.sheet(table, as_text)?)))
    }

    /// Completes the files, and reads them again to know them later.
    ///
    /// # Errors
    ///
    /// When the disk is full.
    pub fn finish(self) -> Result<Ready, OutputError> {
        let Self {
            book,
            temporary,
            place,
            format,
            before,
            known,
            names,
        } = self;
        if let Some(book) = book {
            book.save(&temporary.0)?;
            sync(&temporary.0)?;
        }
        for name in &names {
            let path = temporary.0.join(name);
            sync(&path)?;
            keep_readers(&path, &place.join(name))?;
        }
        let Found::Files(mark) = look(&temporary.0, format, &names)? else {
            return Err(OutputError::Write);
        };
        // The new files are for the same people as the old ones.
        if let Ok(old) = fs::metadata(&place) {
            fs::set_permissions(&temporary.0, old.permissions())?;
        }
        Ok(Ready {
            temporary,
            place,
            format,
            before,
            known,
            mark,
        })
    }
}

#[cfg(unix)]
fn only_for_owner(path: &Path) -> Result<(), OutputError> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::set_permissions(
        path,
        fs::Permissions::from_mode(0o700),
    )?)
}

/// Windows gives new files the rights of the folder that they are in.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps, reason = "the other systems can fail")]
const fn only_for_owner(_: &Path) -> Result<(), OutputError> {
    Ok(())
}

/// Gives a new file the readers of the old one with the same name, if there is one.
#[cfg(unix)]
fn keep_readers(new: &Path, old: &Path) -> Result<(), OutputError> {
    if let Ok(old) = fs::metadata(old) {
        fs::set_permissions(new, old.permissions())?;
    }
    Ok(())
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps, reason = "the other systems can fail")]
const fn keep_readers(_: &Path, _: &Path) -> Result<(), OutputError> {
    Ok(())
}

/// New files that are complete, and wait to get their place.
pub struct Ready {
    temporary: Unfinished,
    place: PathBuf,
    format: FilesFormat,
    before: Found,
    known: Vec<String>,
    mark: Mark,
}

impl Ready {
    /// A hash of the new files, to know them again.
    #[must_use]
    pub const fn mark(&self) -> &Mark {
        &self.mark
    }

    /// Replaces the old files. `aside` is a name of [`super::aside`], for the old folder.
    ///
    /// # Errors
    ///
    /// When somebody changed the old files in the meantime, or another program uses them. The old ones are still there
    /// then.
    pub fn replace(self, aside: &Path) -> Result<(), OutputError> {
        if matches!(self.before, Found::Files(_)) && self.format.is_folder() {
            return self.replace_folder(aside);
        }
        if look(&self.place, self.format, &self.known)? != self.before {
            return Err(OutputError::Changed);
        }
        if self.format.is_folder() && self.place.is_dir() {
            // It is empty. If somebody puts a file there now, the system refuses this.
            fs::remove_dir(&self.place).map_err(|_| OutputError::Changed)?;
        }
        self.rename()
    }

    fn rename(&self) -> Result<(), OutputError> {
        fs::rename(&self.temporary.0, &self.place).map_err(|error| {
            // Windows does not replace a file that a program has open.
            if cfg!(windows) && self.before != Found::Nothing {
                OutputError::InUse
            } else {
                error.into()
            }
        })?;
        sync_folder(&self.place);
        Ok(())
    }

    fn replace_folder(self, aside: &Path) -> Result<(), OutputError> {
        fs::rename(&self.place, aside).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => OutputError::Changed,
            // Windows does not rename a folder while a program has one of its files open.
            _ if cfg!(windows) => OutputError::InUse,
            _ => error.into(),
        })?;
        // Nobody finds the folder by its name now, so what it has is what goes away.
        let result = match look(aside, self.format, &self.known) {
            Ok(found) if found == self.before => self.rename(),
            Ok(_) => Err(OutputError::Changed),
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            put_back(&self.place, aside)?;
            return Err(error);
        }
        // The new files are there, so a problem here is not one of the run. The next start tries it again.
        let _ = remove_aside(aside, &self.known);
        Ok(())
    }
}

/// The file or the sheet of one table, while its rows arrive.
pub enum TableFile<'a> {
    /// A text file.
    Csv(Box<CsvFile>),
    /// A sheet of a workbook.
    Sheet(Box<SheetWriter<'a>>),
}

impl TableFile<'_> {
    /// Writes one row. `number` is for a table with generated numbers.
    ///
    /// # Errors
    ///
    /// When a value does not fit its column, or the disk is full.
    pub fn row(&mut self, number: Option<u64>, cells: &[Option<&str>]) -> Result<(), OutputError> {
        match self {
            Self::Csv(file) => file.row(number, cells),
            Self::Sheet(sheet) => sheet.row(number, cells),
        }
    }

    /// Completes the table. Gives the number of texts that got a mark, so that a spreadsheet does not run them.
    ///
    /// # Errors
    ///
    /// When the disk is full.
    pub fn finish(self) -> Result<u64, OutputError> {
        match self {
            Self::Csv(file) => file.finish(),
            Self::Sheet(sheet) => {
                sheet.finish()?;
                Ok(0)
            }
        }
    }
}
