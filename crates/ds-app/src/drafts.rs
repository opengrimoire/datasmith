//! Commands for files that are not in the project yet.

use crate::projects::Nothing;
use crate::server::ServerInput;
use crate::session::{DraftJob, DraftSlot, SheetChoice, State, Subject, lock};
use crate::view::{
    AreaDoubt, ColumnAsk, ColumnNotice, Encoding, Format, ProjectView, Reading, RowChoice,
    RowChoices, TableStart, WhyOut,
};

use crate::{App, FileProblem, Problem, overview};
use ds_postgres::Purpose;
use ds_recipe::ids::{AreaId, ColumnId, SourceId, TableId};
use ds_recipe::reading::date::month_number;
use ds_recipe::reading::text::TextFormat;
use ds_recipe::recipe::{FileFormat, Input, Recipe, Table};
use ds_run::ListNames;
use ds_run::files::{KindCount, Outside, RawRow};
use ds_run::folder::{DraftFile, DraftFolder, FileState, Unfit};
use ds_run::join::{Fitting, Target, fittings};
use ds_run::propose::{Chosen, ColumnStudy, Draft, DraftTable};
use ds_run::save::read_instead;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

/// Examples that a column of a draft shows.
const EXAMPLES: usize = 4;

/// Files to add.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FilePaths {
    /// Their places.
    pub paths: Vec<PathBuf>,
}

/// A file of the project that is read again.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ReadAgainInput {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub source: SourceId,
    /// Columns of the file that a person wants now.
    pub wanted: Option<WantedColumns>,
}

/// Columns of a file that no table has yet.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct WantedColumns {
    /// The table of the file.
    #[cfg_attr(test, ts(as = "String"))]
    pub area: AreaId,
    /// Their headers.
    pub headers: Vec<String>,
}

/// A draft.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DraftId {
    /// Its number.
    pub draft: u32,
}

/// A part of a database that nobody reads.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LeftOutView {
    /// The table.
    pub table: String,
    /// The column, or nothing when it is the complete table.
    pub column: Option<String>,
    /// Why.
    pub why: WhyOut,
}

/// A file before it is in the project.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DraftView {
    /// Its number.
    pub id: u32,
    /// The name of the file.
    pub name: String,
    /// True when the app still works on it.
    pub busy: bool,
    /// Why it cannot be used.
    pub problem: Option<Problem>,
    /// The file of the project that it reads again, and whose place it takes.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub again: Option<SourceId>,
    /// The name of a file of the project with the same content.
    pub already: Option<String>,
    /// How it is read.
    pub format: Option<Format>,
    /// Its sheets. A text file has one without a name.
    pub sheets: Vec<SheetView>,
    /// The tables that were found.
    pub tables: Vec<DraftTableView>,
    /// The tables that the app would add, with their names.
    pub proposed: Vec<ChosenTable>,
    /// What a database has and nobody reads.
    #[serde(rename = "leftOut")]
    pub left_out: Vec<LeftOutView>,
    /// The files, when it is a folder.
    pub folder: Option<DraftFolderView>,
}

/// The files of a folder that is not in the project yet.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DraftFolderView {
    /// The files that the app can read.
    pub files: Vec<DraftFileView>,
    /// How many files have another ending.
    pub others: usize,
    /// How many files have a name that the app cannot write.
    pub unnamed: usize,
    /// The name of the file that the columns come from.
    pub model: Option<String>,
    /// The name of the column with the name of the file, when the project has one.
    pub column: Option<String>,
    /// True when the names of the files say something about the rows, such as a month.
    pub telling: bool,
}

/// A file of a folder.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DraftFileView {
    /// Its name.
    pub name: String,
    /// What happens with it.
    pub state: DraftFileState,
    /// The rows of its tables.
    pub rows: u64,
    /// Rows with text that belong to no table.
    pub outside: u64,
    /// Tables that nobody takes.
    pub others: usize,
    /// Columns that it does not have.
    pub lacks: Vec<String>,
    /// Columns that only this file has. Nobody takes them.
    pub more: Vec<String>,
}

/// What happens with a file of a folder.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DraftFileState {
    /// Its rows are in the tables.
    Used,
    /// Another file has the same content.
    Repeats {
        /// The name of the other file.
        name: String,
    },
    /// Another source of the project has the same content.
    Already {
        /// The name of the source.
        name: String,
    },
    /// A person left it out.
    Out,
    /// It cannot be read.
    Unreadable {
        /// The reason.
        why: FileProblem,
    },
    /// It is a spreadsheet and the others are text files, or the other way around.
    OtherKind,
    /// Its letters show another encoding.
    Letters,
    /// It does not have the tables of the others.
    NoTable,
    /// Several of its tables can be the same one.
    Unclear,
    /// Its dates or numbers are written in another way.
    OtherWay {
        /// The columns.
        columns: Vec<String>,
    },
}

/// A sheet of a file.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SheetView {
    /// Its name.
    pub name: Option<String>,
    /// True when the spreadsheet hides it.
    pub hidden: bool,
    /// Rows with text that belong to no table.
    pub outside: u64,
    /// The first ones.
    pub first: Vec<RawRowView>,
}

/// A row of a file as it is.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RawRowView {
    /// Its number in the file.
    pub number: u64,
    /// True when the spreadsheet hides it.
    pub hidden: bool,
    /// Its cells, cut when they are very long.
    pub cells: Vec<String>,
}

impl From<&RawRow> for RawRowView {
    fn from(row: &RawRow) -> Self {
        Self {
            number: row.number,
            hidden: row.hidden,
            cells: row.cells.clone(),
        }
    }
}

/// A table that was found in a file.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct DraftTableView {
    /// Its sheet.
    pub sheet: Option<String>,
    /// First and last row of the header.
    pub header: Option<(u64, u64)>,
    /// First and last row of the data.
    pub rows: (u64, u64),
    /// The number of its rows.
    pub count: u64,
    /// Its columns.
    pub columns: Vec<DraftColumnView>,
    /// What the app asks about how it is read.
    pub open: Vec<AreaDoubt>,
    /// The decisions about its rows.
    pub choices: RowChoices,
    /// Rows that the spreadsheet hides.
    pub hidden_rows: u64,
    /// Totals and repeated headers, which are always removed.
    pub totals: u64,
    /// Rows that look like totals.
    pub doubtful_totals: u64,
    /// Rows with only one cell.
    pub single_cells: u64,
    /// Tables of the project with similar columns, the best one first.
    pub similar: Vec<SimilarTable>,
}

/// A table of the project that can take the rows of a new file, or that can go below another table.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SimilarTable {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// Its name.
    pub name: String,
    /// Columns that both have.
    pub same: usize,
    /// Columns that only the new rows have. They come at the end of the table that stays.
    pub new: Vec<String>,
    /// Columns that only the table that stays has. The new rows have no value there.
    pub gone: Vec<String>,
    /// Columns whose dates or numbers are perhaps written in another way.
    pub other_ways: Vec<String>,
}

impl SimilarTable {
    /// The table with its name, and how the columns go with it.
    pub(crate) fn of(table: &Table, fitting: Fitting) -> Self {
        Self {
            table: table.id,
            name: table.name.clone(),
            same: fitting.same,
            new: fitting.new,
            gone: fitting.gone,
            other_ways: fitting.other_ways,
        }
    }
}

/// A column that was found in a file.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DraftColumnView {
    /// Its header.
    pub name: String,
    /// Its place in the file, from 0.
    pub place: usize,
    /// The type that the app proposes.
    pub reading: Reading,
    /// Some of its values.
    pub examples: Vec<String>,
    /// What the app asks about it.
    pub asks: Vec<ColumnAsk>,
    /// What a person should know about it.
    pub notices: Vec<ColumnNotice>,
}

/// A table that enters the project.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ChosenTable {
    /// Its place in the draft.
    pub table: usize,
    /// Its name in the project.
    pub name: String,
    /// The table of the project that takes its rows, or nothing for a new table.
    #[serde(default)]
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub into: Option<TableId>,
}

/// Part of a file as it is.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct RawRowsInput {
    /// The draft.
    pub draft: u32,
    /// The sheet.
    pub sheet: Option<String>,
    /// The number of the first row.
    pub from: u64,
}

/// A change of how a file is read.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DraftChangeInput {
    /// The draft.
    pub draft: u32,
    /// The change.
    pub change: DraftChange,
}

/// What a person says about a file.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum DraftChange {
    /// Tries it again.
    Again {},
    /// The letters and the separator of a text file.
    Text {
        /// The letters.
        encoding: Encoding,
        /// The separator, or nothing when each row has one value.
        separator: Option<char>,
    },
    /// Where the table of a sheet starts.
    Start {
        /// The sheet.
        sheet: Option<String>,
        /// The place.
        start: TableStart,
    },
    /// The answer to a question about a table.
    Answer {
        /// The place of the table in the draft.
        table: usize,
        /// The question.
        doubt: AreaDoubt,
        /// What happens with the rows. Questions about something else do not use it.
        choice: RowChoice,
    },
    /// Uses a file of a folder, or leaves it out.
    File {
        /// Its name.
        name: String,
        /// True to use it.
        uses: bool,
    },
}

/// A draft that enters the project.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AddDraftInput {
    /// The draft.
    pub draft: u32,
    /// The tables that enter.
    pub tables: Vec<ChosenTable>,
    /// For a folder, the name of a column with the name of the file, or nothing for no such column. A column that the
    /// project has already keeps its own name.
    #[serde(default)]
    pub column: Option<String>,
    /// For a file with lists, the names of the columns that the app makes for them.
    #[serde(default)]
    pub names: Option<MadeNames>,
}

/// The names of the columns that the app makes for the lists of a file.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MadeNames {
    /// What names a row.
    pub id: String,
    /// The place of a row in its list.
    pub place: String,
    /// A value that is alone in a list.
    pub value: String,
}

impl From<MadeNames> for ListNames {
    fn from(MadeNames { id, place, value }: MadeNames) -> Self {
        Self { id, place, value }
    }
}

fn kept(kinds: &[KindCount], is_kind: impl Fn(&KindCount) -> bool) -> u64 {
    let kinds = kinds.iter().filter(|count| is_kind(count));
    kinds.map(|count| count.rows).sum()
}

fn column((name, place): (&str, usize), study: &ColumnStudy) -> DraftColumnView {
    let examples = study.summary.common.iter().take(EXAMPLES);
    DraftColumnView {
        name: name.to_owned(),
        place,
        reading: Reading::proposed(&study.guess.reading),
        examples: examples.map(|(text, _)| text.clone()).collect(),
        asks: study.guess.questions.iter().map(Into::into).collect(),
        notices: study.guess.warnings.iter().map(Into::into).collect(),
    }
}

/// The tables of the project that can take the rows of a table of a file.
fn similar(state: &State, draft: &Draft, table: &DraftTable) -> Vec<SimilarTable> {
    let recipe = &state.snapshot.recipe;
    let headers = draft.headers(table);
    let studies = table.columns.get(..headers.len());
    let found = fittings(recipe, &headers, studies.unwrap_or(&table.columns));
    let named = found.into_iter().filter_map(|fitting| {
        let mut tables = recipe.tables.iter();
        let table = tables.find(|table| table.id == fitting.table)?;
        Some(SimilarTable::of(table, fitting))
    });
    named.collect()
}

fn table(draft: &Draft, table: &DraftTable, similar: Vec<SimilarTable>) -> DraftTableView {
    use ds_recipe::rows::RowKind;
    let loaded = &table.loaded;
    let columns = draft.columns(table).into_iter();
    DraftTableView {
        sheet: loaded.sheet.clone(),
        header: loaded.header,
        rows: loaded.rows,
        count: loaded.all_rows(),
        columns: columns
            .filter_map(|(at, name)| {
                let place = *loaded.places.get(at)?;
                Some(column((name, place), table.columns.get(at)?))
            })
            .collect(),
        open: table.open.iter().map(|&doubt| doubt.into()).collect(),
        choices: table.rows.into(),
        hidden_rows: kept(&loaded.kinds, |count| count.hidden),
        totals: kept(&loaded.kinds, |count| {
            matches!(count.kind, RowKind::Total | RowKind::RepeatedHeader)
        }),
        doubtful_totals: kept(&loaded.kinds, |count| count.kind == RowKind::DoubtfulTotal),
        single_cells: kept(&loaded.kinds, |count| count.kind == RowKind::Single),
        similar,
    }
}

fn outside(outside: &Outside) -> (u64, Vec<RawRowView>) {
    (outside.rows, outside.first.iter().map(Into::into).collect())
}

/// The tables that the app would add. A file that is read again only gives what the project has of it, and a file with
/// the columns of a table goes there.
fn proposed(
    state: &State,
    slot: &DraftSlot,
    draft: &Draft,
    tables: &[DraftTableView],
) -> Vec<Chosen> {
    let mut proposed = draft.proposed(&slot.name);
    let mut sources = state.snapshot.recipe.sources.iter();
    if let Some(source) = sources.find(|source| Some(source.id) == slot.source) {
        let mut left: Vec<&Option<String>> = source.areas.iter().map(|area| &area.sheet).collect();
        let all = draft.tables.iter().enumerate();
        let known = all.filter(|(_, table)| {
            let place = left.iter().position(|sheet| **sheet == table.loaded.sheet);
            place.map(|place| left.swap_remove(place)).is_some()
        });
        return known
            .map(|(table, _)| Chosen {
                table,
                name: slot.name.clone(),
                into: None,
            })
            .collect();
    }
    for chosen in &mut proposed {
        let best = tables
            .get(chosen.table)
            .and_then(|table| table.similar.first());
        chosen.into = best
            .filter(|best| {
                best.new.is_empty() && best.gone.is_empty() && best.other_ways.is_empty()
            })
            .map(|best| best.table);
    }
    proposed
}

fn source_name(recipe: &Recipe, id: SourceId) -> Option<String> {
    let mut sources = recipe.sources.iter();
    let source = sources.find(|source| source.id == id);
    source.map(|source| source.name.clone())
}

/// The name of the column that a table fills with the names of the files of a folder, as the person sees it.
fn file_column(state: &State, folder: SourceId) -> Option<String> {
    let recipe = &state.snapshot.recipe;
    let mut sources = recipe.sources.iter();
    let source = sources.find(|source| source.id == folder)?;
    let files: Vec<ColumnId> = source.areas.iter().filter_map(|area| area.file).collect();
    let columns = recipe.tables.iter().filter_map(|table| match &table.input {
        Input::Areas { columns, .. } => Some(columns),
        Input::Split { .. } => None,
    });
    let mut columns = columns.flatten();
    let column = columns.find(|column| column.from.iter().any(|from| files.contains(from)))?;
    let tables = state.snapshot.checked.tables.values();
    let mut last = tables.flat_map(|states| &states.last);
    let shown = last.find(|shown| shown.id == column.id);
    Some(shown.map_or(&column.name, |shown| &shown.name).clone())
}

/// True when a name has a number or the name of a month, so that it can say something about the rows of the file.
fn is_telling(name: &str) -> bool {
    let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
    let mut words = name.split(|letter: char| !letter.is_alphanumeric());
    name.chars().any(|letter| letter.is_ascii_digit())
        || words.any(|word| month_number(word).is_some())
}

fn file(recipe: &Recipe, file: &DraftFile) -> DraftFileView {
    let state = match &file.state {
        FileState::Used => DraftFileState::Used,
        FileState::Repeats(name) => DraftFileState::Repeats { name: name.clone() },
        FileState::Already(source) => DraftFileState::Already {
            name: source_name(recipe, *source).unwrap_or_default(),
        },
        FileState::Out => DraftFileState::Out,
        FileState::Unfit(why) => match why {
            Unfit::Read(error) => DraftFileState::Unreadable {
                why: match Problem::from(*error) {
                    Problem::File { why } => why,
                    _ => FileProblem::Unreadable,
                },
            },
            Unfit::OtherKind => DraftFileState::OtherKind,
            Unfit::Letters => DraftFileState::Letters,
            Unfit::NoTable => DraftFileState::NoTable,
            Unfit::Unclear => DraftFileState::Unclear,
            Unfit::OtherWay(columns) => DraftFileState::OtherWay {
                columns: columns.clone(),
            },
        },
    };
    DraftFileView {
        name: file.name.clone(),
        state,
        rows: file.rows,
        outside: file.outside,
        others: file.others,
        lacks: file.lacks.clone(),
        more: file.more.clone(),
    }
}

fn folder(state: &State, source: Option<SourceId>, folder: &DraftFolder) -> DraftFolderView {
    let recipe = &state.snapshot.recipe;
    let mut used = folder.files.iter();
    DraftFolderView {
        files: folder.files.iter().map(|one| file(recipe, one)).collect(),
        others: folder.others,
        unnamed: folder.unnamed,
        model: folder.files.get(folder.model).map(|file| file.name.clone()),
        column: source.and_then(|source| file_column(state, source)),
        telling: used.any(|file| file.state == FileState::Used && is_telling(&file.name)),
    }
}

fn view(state: &State, id: u32, slot: &DraftSlot) -> DraftView {
    let draft = slot.draft.as_deref();
    let recipe = &state.snapshot.recipe;
    // Each file of a folder says for itself where its content is already.
    let already = draft.filter(|draft| draft.folder.is_none());
    let already = already.and_then(|draft| {
        let contents = state.contents(slot.source);
        source_name(recipe, *contents.get(&draft.hash)?)
    });
    let sheets = draft.map_or(&[][..], |draft| &draft.sheets);
    let tables = draft.into_iter().flat_map(|draft| {
        let tables = draft.tables.iter();
        tables.map(move |one| {
            let similar = match slot.source {
                Some(_) => Vec::new(),
                None => similar(state, draft, one),
            };
            table(draft, one, similar)
        })
    });
    let tables: Vec<DraftTableView> = tables.collect();
    let files = draft.and_then(|draft| draft.folder.as_ref());
    let proposed = draft.map(|draft| proposed(state, slot, draft, &tables));
    DraftView {
        id,
        name: slot.name.clone(),
        busy: overview::is_reading(state, id),
        problem: slot.problem,
        again: slot.source,
        already,
        format: draft.map(|draft| draft.format.clone().into()),
        sheets: sheets
            .iter()
            .map(|sheet| {
                let (outside, first) = outside(&sheet.outside);
                SheetView {
                    name: sheet.name.clone(),
                    hidden: sheet.hidden,
                    outside,
                    first,
                }
            })
            .collect(),
        tables,
        proposed: proposed
            .unwrap_or_default()
            .into_iter()
            .map(|Chosen { table, name, into }| ChosenTable { table, name, into })
            .collect(),
        left_out: draft.map_or_else(Vec::new, |draft| {
            let parts = draft.left_out.iter().map(|part| LeftOutView {
                table: part.table.clone(),
                column: part.column.clone(),
                why: part.why.into(),
            });
            parts.collect()
        }),
        folder: files.map(|files| folder(state, slot.source, files)),
    }
}

impl App {
    pub(crate) fn read_files(&self, input: FilePaths) -> Result<Vec<u32>, Problem> {
        // A slow disk answers before the project is locked.
        let paths = input.paths.into_iter().map(|path| {
            let is_folder = path.is_dir();
            (path, is_folder)
        });
        let paths: Vec<(PathBuf, bool)> = paths.collect();
        self.with(|session| {
            let mut state = session.state();
            let paths = paths.into_iter();
            let ids = paths.map(|(path, is_folder)| state.add_draft(path.into(), is_folder));
            let ids = ids.collect::<Result<_, _>>();
            session.shared.wake(&state);
            ids
        })
    }

    /// Looks if a server can be used, keeps its password and starts a draft for its tables.
    pub(crate) fn read_server(&self, input: ServerInput) -> Result<u32, Problem> {
        self.connected(input, Purpose::Source, |session, server| {
            let mut state = session.state();
            let id = state.add_draft(server.into(), false)?;
            session.shared.wake(&state);
            Ok(id)
        })
    }

    pub(crate) fn draft(&self, input: DraftId) -> Result<DraftView, Problem> {
        self.with(|session| {
            let state = session.state();
            let slot = state.drafts.get(&input.draft).ok_or(Problem::NotThere)?;
            Ok(view(&state, input.draft, slot))
        })
    }

    pub(crate) fn read_again(&self, input: ReadAgainInput) -> Result<u32, Problem> {
        let ReadAgainInput { source, wanted } = input;
        let wanted = wanted
            .into_iter()
            .flat_map(|WantedColumns { area, headers }| {
                headers.into_iter().map(move |header| (area, header))
            });
        self.with(|session| {
            let mut state = session.state();
            let draft = state.read_again(source, wanted.collect())?;
            session.shared.wake(&state);
            Ok(draft)
        })
    }

    /// Gives the rows, or nothing when the app has to read them first.
    pub(crate) fn raw_rows(&self, input: RawRowsInput) -> Result<Option<Vec<RawRowView>>, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let slot = state.drafts.get(&input.draft).ok_or(Problem::NotThere)?;
            let place = (input.sheet, input.from);
            if let Some(rows) = slot.raw.get(&place) {
                return Ok(Some(rows.iter().map(Into::into).collect()));
            }
            if let Some(problem) = slot.problem {
                return Err(problem);
            }
            if !overview::is_reading(&state, input.draft) {
                state.push(input.draft, DraftJob::Look(place.0, place.1));
                session.shared.wake(&state);
            }
            Ok(None)
        })
    }

    pub(crate) fn change_draft(&self, input: DraftChangeInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let slot = state.drafts.get_mut(&input.draft);
            let slot = slot.ok_or(Problem::NotThere)?;
            let job = match input.change {
                DraftChange::Again {} => DraftJob::Read,
                DraftChange::Text {
                    encoding,
                    separator,
                } => {
                    slot.format = Some(FileFormat::Text {
                        read: TextFormat {
                            encoding: encoding.into(),
                            separator,
                        },
                    });
                    slot.raw.clear();
                    DraftJob::Read
                }
                DraftChange::Start { sheet, start } => {
                    // Other letters read the file again, and this place stays.
                    let choice = SheetChoice {
                        start: start.into(),
                        rows: None,
                    };
                    slot.sheets.insert(sheet.clone(), choice);
                    DraftJob::Start(sheet, start.into())
                }
                DraftChange::Answer {
                    table,
                    doubt,
                    choice,
                } => DraftJob::Answer(table, doubt.into(), choice.into()),
                DraftChange::File { name, uses } => {
                    let draft = slot.draft.as_deref();
                    let files = draft.and_then(|draft| draft.folder.as_ref());
                    let mut files = files.ok_or(Problem::NotThere)?.files.iter();
                    let file = files.find(|file| file.name == name);
                    let hash = &file.ok_or(Problem::NotThere)?.hash;
                    let choices = slot.folder.as_mut().filter(|_| !hash.is_empty());
                    choices.ok_or(Problem::Request)?.insert(hash.clone(), uses);
                    DraftJob::Read
                }
            };
            state.push(input.draft, job);
            session.shared.wake(&state);
            Ok(overview::project(&state))
        })
    }

    pub(crate) fn drop_draft(&self, input: DraftId) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            state.drop_draft(input.draft).ok_or(Problem::NotThere)?;
            Ok(overview::project(&state))
        })
    }

    pub(crate) fn add_draft(&self, input: AddDraftInput) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let desk = lock(&session.desk);
            let mut state = session.state();
            if overview::is_reading(&state, input.draft) {
                return Err(Problem::Stale);
            }
            let slot = state.drafts.get(&input.draft).ok_or(Problem::NotThere)?;
            let mut draft: Arc<Draft> = slot.draft.clone().ok_or(Problem::NotThere)?;
            let (name, place, source) = (slot.name.clone(), slot.place.clone(), slot.source);
            let chosen: Vec<Chosen> = input
                .tables
                .into_iter()
                .map(|ChosenTable { table, name, into }| Chosen { table, name, into })
                .collect();
            if chosen.is_empty() {
                return Err(Problem::Request);
            }
            if draft.folder.is_some() {
                let folder = &mut Arc::make_mut(&mut draft).folder;
                if let Some(folder) = folder {
                    folder.column = input.column;
                }
            } else if input.column.is_some() {
                return Err(Problem::Request);
            }
            let names = input.names.map(ListNames::from).unwrap_or_default();
            let private = Arc::clone(&state.snapshot.private);
            let mut added = None;
            state.change(|recipe, keep| {
                let mut target = Target {
                    recipe,
                    keep,
                    values: &private.values,
                };
                let new = draft.add(&desk, &mut target, &name, &chosen, source)?;
                draft.name_lists(recipe, &chosen, &new, &names);
                added = Some(new);
                Ok(())
            })?;
            let added = added.ok_or(Problem::Internal)?;
            // Each file of a folder has its own shape.
            let whole = added.tables.iter().filter(|_| added.folder.is_none());
            let shapes: Vec<_> = whole
                .map(|(_, area, found)| (*area, found.remembered(&draft.hash)))
                .collect();
            let folder = added.folder;
            state.project.change_private(|private| {
                private.places.insert(added.source, place);
                private.contents.insert(added.source, draft.hash.clone());
                read_instead(private, added.source, shapes, folder);
            })?;
            state.refresh_private();
            let areas = added
                .tables
                .into_iter()
                .map(|(_, area, found)| (area, found));
            let known = Arc::make_mut(&mut state.areas);
            known.files.extend(areas);
            // Other tables can read a table that has another content now.
            known.finished.clear();
            known.borders.clear();
            state.suggestions.clear();
            state.drop_draft(input.draft);
            session.shared.wake(&state);
            Ok(overview::project(&state))
        })
    }

    /// Stops the present work. It starts again when the person asks for it, or with the next decision.
    pub(crate) fn stop(&self, _: Nothing) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            if let Some(current) = &mut state.current
                && current.about != Subject::Idle
            {
                current.by_person = true;
                current.run.stop();
            }
            // A run that did not start is only a wish.
            let has_wish = state.save.take().is_some();
            if state.protecting.save.take().is_some() || has_wish {
                state.changes += 1;
            }
            Ok(overview::project(&state))
        })
    }

    /// Prepares the tables again, after a problem or a stop.
    pub(crate) fn prepare(&self, _: Nothing) -> Result<ProjectView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            state.decided();
            session.shared.wake(&state);
            Ok(overview::project(&state))
        })
    }
}
