//! Commands for files that are not in the project yet.

use crate::projects::Nothing;
use crate::session::{DraftJob, DraftSlot, SheetChoice, State, Subject, lock};
use crate::view::{
    AreaDoubt, ColumnAsk, ColumnNotice, Encoding, Format, ProjectView, Reading, RowChoice,
    RowChoices, TableStart,
};
use crate::{App, Problem, overview};
use ds_recipe::ids::{SourceId, TableId};
use ds_recipe::reading::text::TextFormat;
use ds_recipe::recipe::{Source, Table};
use ds_run::files::{KindCount, Outside, RawRow};
use ds_run::join::{Fitting, Target, fittings};
use ds_run::propose::{Chosen, ColumnStudy, Draft, DraftTable};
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

/// A file of the project.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SourceInput {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub source: SourceId,
}

/// A draft.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DraftId {
    /// Its number.
    pub draft: u32,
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
}

fn kept(kinds: &[KindCount], is_kind: impl Fn(&KindCount) -> bool) -> u64 {
    let kinds = kinds.iter().filter(|count| is_kind(count));
    kinds.map(|count| count.rows).sum()
}

fn column((name, place): (&String, usize), study: &ColumnStudy) -> DraftColumnView {
    let examples = study.summary.common.iter().take(EXAMPLES);
    DraftColumnView {
        name: name.clone(),
        place,
        reading: Reading::proposed(&study.guess.reading),
        examples: examples.map(|(text, _)| text.clone()).collect(),
        asks: study.guess.questions.iter().map(Into::into).collect(),
        notices: study.guess.warnings.iter().map(Into::into).collect(),
    }
}

/// The tables of the project that can take the rows of a table of a file.
fn similar(state: &State, table: &DraftTable) -> Vec<SimilarTable> {
    let recipe = &state.snapshot.recipe;
    let found = fittings(recipe, &table.loaded.columns, &table.columns);
    let named = found.into_iter().filter_map(|fitting| {
        let mut tables = recipe.tables.iter();
        let table = tables.find(|table| table.id == fitting.table)?;
        Some(SimilarTable::of(table, fitting))
    });
    named.collect()
}

fn table(table: &DraftTable, similar: Vec<SimilarTable>) -> DraftTableView {
    use ds_recipe::rows::RowKind;
    let loaded = &table.loaded;
    let names = loaded.columns.iter().zip(loaded.places.iter().copied());
    DraftTableView {
        sheet: loaded.sheet.clone(),
        header: loaded.header,
        rows: loaded.rows,
        count: loaded.all_rows(),
        columns: names
            .zip(&table.columns)
            .map(|(name, study)| column(name, study))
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

fn view(state: &State, id: u32, slot: &DraftSlot) -> DraftView {
    let draft = slot.draft.as_deref();
    let recipe = &state.snapshot.recipe;
    let contents = &state.snapshot.private.contents;
    let already = draft.and_then(|draft| {
        let is_same = |source: &&Source| contents.get(&source.id) == Some(&draft.hash);
        let mut others = recipe
            .sources
            .iter()
            .filter(|one| Some(one.id) != slot.source);
        others.find(is_same)
    });
    let sheets = draft.map_or(&[][..], |draft| &draft.sheets);
    let tables = draft.map_or(&[][..], |draft| &draft.tables);
    let tables: Vec<DraftTableView> = tables
        .iter()
        .map(|one| {
            let similar = match slot.source {
                Some(_) => Vec::new(),
                None => similar(state, one),
            };
            table(one, similar)
        })
        .collect();
    let proposed = draft.map(|draft| proposed(state, slot, draft, &tables));
    DraftView {
        id,
        name: slot.name.clone(),
        busy: overview::is_reading(state, id),
        problem: slot.problem,
        again: slot.source,
        already: already.map(|source| source.name.clone()),
        format: draft.map(|draft| draft.format.into()),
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
    }
}

impl App {
    pub(crate) fn read_files(&self, input: FilePaths) -> Result<Vec<u32>, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let paths = input.paths.into_iter();
            let ids = paths.map(|path| state.add_draft(path)).collect();
            session.shared.wake(&state);
            Ok(ids)
        })
    }

    pub(crate) fn draft(&self, input: DraftId) -> Result<DraftView, Problem> {
        self.with(|session| {
            let state = session.state();
            let slot = state.drafts.get(&input.draft).ok_or(Problem::NotThere)?;
            Ok(view(&state, input.draft, slot))
        })
    }

    pub(crate) fn read_again(&self, input: SourceInput) -> Result<u32, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let draft = state.read_again(input.source)?;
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
                    slot.format = Some(TextFormat {
                        encoding: encoding.into(),
                        separator,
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
            let draft: Arc<Draft> = slot.draft.clone().ok_or(Problem::NotThere)?;
            let (name, path, source) = (slot.name.clone(), slot.path.clone(), slot.source);
            let chosen: Vec<Chosen> = input
                .tables
                .into_iter()
                .map(|ChosenTable { table, name, into }| Chosen { table, name, into })
                .collect();
            if chosen.is_empty() {
                return Err(Problem::Request);
            }
            let private = Arc::clone(&state.snapshot.private);
            let mut added = None;
            state.change(|recipe, keep| {
                let mut target = Target {
                    recipe,
                    keep,
                    values: &private.values,
                };
                added = Some(draft.add(&desk, &mut target, &name, &chosen, source)?);
                Ok(())
            })?;
            let added = added.ok_or(Problem::Internal)?;
            let shapes: Vec<_> = added
                .tables
                .iter()
                .map(|(_, area, found)| (*area, found.remembered(&draft.hash)))
                .collect();
            state.project.change_private(|private| {
                private.places.insert(added.source, path);
                private.contents.insert(added.source, draft.hash.clone());
                private.shapes.extend(shapes);
            })?;
            state.refresh_private();
            let areas = added
                .tables
                .into_iter()
                .map(|(_, area, found)| (area, found));
            Arc::make_mut(&mut state.areas).files.extend(areas);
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
            if state.save.take().is_some() {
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
