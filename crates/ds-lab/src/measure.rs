//! Runs the path of the app over a case, with the answers that the truth has, and gives the result to the score.
//!
//! The files go into the working data, the proposal becomes a recipe, and the finished tables come out of the engine.
//! A case about several tables also takes the complete path to a database.

mod next;
mod people;
mod several;

pub use people::People;

use crate::THIS_YEAR;
use crate::score::{Outcome, Produced, Score, Totals, Verdict, answer, score, wanted};
use crate::structure::{Structure, structure};
use crate::truth::{
    Change, Cleaning, Column, Counts, Gate, Kind, Question, Refusal, Table, Truth, Warning,
};
use ds_engine::export::texts;
use ds_engine::{Resources, Work};
use ds_import::{Limits, ReadError};
use ds_model::guess::{reading_with_mark, reading_with_order};
use ds_model::{ColumnGuess, ColumnQuestion, ColumnSummary, ColumnWarning};
use ds_recipe::check::{Column as CheckedColumn, ColumnType, check_with};
use ds_recipe::file;
use ds_recipe::ids::{ColumnId, ProjectId, TableId, ValueId};
use ds_recipe::names::Names;
use ds_recipe::private::{Private, Value};
use ds_recipe::reading::number::Mark;
use ds_recipe::reading::{Reading, YesNo};
use ds_recipe::recipe::{AreaDoubt, Input, Recipe, RowChoice};
use ds_run::evidence::keys;
use ds_run::files::Opened;
use ds_run::join::{Studies, Target, fittings};
use ds_run::prepare::Snapshot;
use ds_run::proposals::{Proposal, proposals};
use ds_run::propose::{ColumnStudy, Draft, DraftTable};
use ds_run::suggest::{Suggestion, Summaries, quick, slow};
use ds_run::tables::{Areas, Count, chain, finished};
use ds_run::{ListNames, RunError};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

/// The result of a case.
#[derive(Clone, Debug)]
pub struct Measured {
    /// The score of the complete values. Only for cases where one file is one table.
    pub score: Option<Score>,
    /// The score of the complete database, with its keys and relations. Only for cases about several tables.
    pub database: Option<Score>,
    /// The tables that the app finds inside the table of a file: the ones without an exception, and the others. Only for
    /// cases where one file is one table, so all of them are false.
    pub proposals: (Vec<String>, Vec<String>),
    /// Columns whose type is right without a question, right after a question, and wrong in silence.
    pub columns: (usize, usize, usize),
    /// The proposed tables, keys and relations. Only for cases about them.
    pub structure: Option<Structure>,
    /// Headers with a wrong type.
    pub wrong: Vec<String>,
    /// The suggestions for cleaning.
    pub suggestions: Suggestions,
    /// The files of the next month, by what changed in them.
    pub next: Vec<(Change, Score)>,
    /// What the app guesses and measures about people. Only for cases about them.
    pub people: Option<People>,
}

/// The suggestions of the app next to what a careful person wants.
#[derive(Clone, Debug, Default)]
pub struct Suggestions {
    /// Offered and wanted.
    pub right: Vec<Cleaning>,
    /// Wanted and not offered.
    pub missing: Vec<Cleaning>,
    /// Offered and not wanted.
    pub extra: Vec<Cleaning>,
}

impl Suggestions {
    fn of(truth: &Truth, offered: Vec<Cleaning>) -> Self {
        let mut found = Self::default();
        let mut known = Vec::new();
        for cleaning in offered {
            if let Some(cleaning) = wanted(truth, &cleaning) {
                known.push(cleaning);
            } else {
                found.extra.push(cleaning);
            }
        }
        for cleaning in &truth.cleaning {
            let place = if known.contains(&cleaning) {
                &mut found.right
            } else {
                &mut found.missing
            };
            place.push(cleaning.clone());
        }
        found
    }
}

/// Measures the case in a folder.
///
/// # Errors
///
/// When the truth of the folder cannot be read.
pub fn measure(folder: &Path) -> std::io::Result<Measured> {
    let truth: Truth = serde_json::from_slice(&std::fs::read(folder.join("truth.json"))?)?;
    let working = tempfile::tempdir()?;
    let mut run = Run::new(&truth, working.path()).map_err(std::io::Error::other)?;
    let mut refused = None;
    for file in &truth.files {
        match run.file(&folder.join("files").join(file), file) {
            Ok(()) => {}
            Err(RunError::Read(error)) => {
                refused = Some(match error {
                    ReadError::NoTable => Refusal::NoTable,
                    ReadError::TooLarge => Refusal::TooLarge,
                    ReadError::Password => Refusal::Password,
                    _ => Refusal::Broken,
                });
            }
            // Another failure is a mistake of the program, and not a result.
            Err(error) => return Err(std::io::Error::other(error)),
        }
    }
    let (tables, counts) = run.finish().map_err(std::io::Error::other)?;
    let offered = run.suggestions().map_err(std::io::Error::other)?;
    let is_several = truth.gate == Gate::SeveralTables;
    let proposals = match is_several {
        true => (Vec::new(), Vec::new()),
        false => run.proposals().map_err(std::io::Error::other)?,
    };
    let database = match is_several {
        true => several::measure(&truth, folder)?,
        false => None,
    };
    let (mut right, mut asked, mut wrong) = (0, 0, Vec::new());
    for column in truth.tables.iter().flat_map(|table| &table.columns) {
        let found = tables
            .iter()
            .flat_map(|table| &table.columns)
            .find(|found| found.header == column.header);
        let is_right =
            found.is_some_and(|found| found.kind == column.kind || Some(found.kind) == column.also);
        match (is_right, run.asked.contains(&column.header)) {
            (true, false) => right += 1,
            (true, true) => asked += 1,
            (false, _) => wrong.push(column.header.clone()),
        }
    }
    let columns = (right, asked, wrong.len());
    let next = match refused {
        Some(_) => Vec::new(),
        None => next::measure(&run, folder)?,
    };
    // It measures the guesses, and a file that says its keys and relations needs none.
    let mut found = run.areas.files.values();
    let is_declared = found.any(|found| !found.loaded.links.references.is_empty());
    let structure = (is_several && !is_declared).then(|| structure(&truth, &tables));
    let people = match refused {
        Some(_) => None,
        None => people::measure(&run, folder).map_err(std::io::Error::other)?,
    };
    let outcome = match refused {
        Some(refusal) => Outcome::Refused(refusal),
        None => Outcome::Finished(Produced {
            tables,
            counts,
            warnings: std::mem::take(&mut run.warnings),
            questions: run.questions,
        }),
    };
    Ok(Measured {
        score: (truth.gate == Gate::OneTable).then(|| score(&truth, &outcome)),
        database,
        proposals,
        columns,
        structure,
        wrong,
        suggestions: Suggestions::of(&truth, offered),
        next,
        people,
    })
}

/// The sums of several cases.
#[derive(Clone, Debug, Default)]
pub struct Report {
    scores: Vec<Score>,
    databases: Vec<Score>,
    /// False tables without an exception, and with one.
    proposals: (usize, usize),
    columns: (usize, usize, usize),
    structures: Vec<Structure>,
    /// Offered and wanted, wanted and not offered, offered and not wanted.
    suggestions: (usize, usize, usize),
    /// The files of the next month, by what changed in them.
    next: Vec<(Change, Score)>,
    /// The cases about people.
    people: Vec<People>,
}

impl Report {
    /// Adds a case.
    pub fn add(&mut self, measured: Measured) {
        self.scores.extend(measured.score);
        self.databases.extend(measured.database);
        self.proposals.0 += measured.proposals.0.len();
        self.proposals.1 += measured.proposals.1.len();
        self.columns.0 += measured.columns.0;
        self.columns.1 += measured.columns.1;
        self.columns.2 += measured.columns.2;
        self.structures.extend(measured.structure);
        self.next.extend(measured.next);
        self.people.extend(measured.people);
        let found = &measured.suggestions;
        self.suggestions.0 += found.right.len();
        self.suggestions.1 += found.missing.len();
        self.suggestions.2 += found.extra.len();
    }

    /// The results that are wrong without a word, in files, databases and files of the next month.
    #[must_use]
    pub fn wrong_in_silence(&self) -> usize {
        let next = self.next.iter().map(|(_, score)| score);
        let scores = self.scores.iter().chain(&self.databases).chain(next);
        scores
            .filter(|score| score.verdict == Verdict::WrongInSilence)
            .count()
    }

    /// What the measurement of people misses: an older failure that is not found or gets another method, and a case
    /// where the people alone are not the calculated number.
    #[must_use]
    pub fn missed_about_people(&self) -> usize {
        let missed = |case: &People| {
            let failures = case.failures.iter();
            let failures =
                failures.filter(|(_, is_found, is_proposed)| !(*is_found && *is_proposed));
            failures.count() + usize::from(case.alone.0 != case.alone.1)
        };
        self.people.iter().map(missed).sum()
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(formatter, "files: {}", Totals::of(&self.scores))?;
        writeln!(formatter, "databases: {}", Totals::of(&self.databases))?;
        let (sure, others) = self.proposals;
        writeln!(
            formatter,
            "tables inside one table: {sure} without an exception, {others} with some"
        )?;
        let next = |change: Option<Change>| {
            let scores: Vec<Score> = self
                .next
                .iter()
                .filter(|(of, _)| change.is_none_or(|change| change == *of))
                .map(|(_, score)| score.clone())
                .collect();
            Totals::of(&scores)
        };
        writeln!(formatter, "next files: {}", next(None))?;
        let mut changes: Vec<Change> = Vec::new();
        for (change, _) in &self.next {
            if !changes.contains(change) {
                changes.push(*change);
            }
        }
        for change in changes {
            writeln!(formatter, "next files, {change:?}: {}", next(Some(change)))?;
        }
        let (right, asked, wrong) = self.columns;
        writeln!(
            formatter,
            "columns: {right} right, {asked} right after a question, {wrong} not right"
        )?;
        let (right, missing, extra) = self.suggestions;
        writeln!(
            formatter,
            "suggestions: {right} offered and wanted, {missing} wanted and not offered, {extra} offered and not wanted"
        )?;
        let sum = |part: fn(&Structure) -> usize| self.structures.iter().map(part).sum::<usize>();
        let people = |part: fn(&People) -> usize| self.people.iter().map(part).sum::<usize>();
        writeln!(
            formatter,
            "people: {} cases, the person found in {} of {} tables, classes: {} right, {} more careful, {} more open, \
             people alone as calculated in {} cases, older failures: {} of {} found, {} with the right method",
            self.people.len(),
            people(|case| case.person.0),
            people(|case| case.person.1),
            people(|case| case.right),
            people(|case| case.careful.len()),
            people(|case| case.open.len()),
            people(|case| usize::from(case.alone.0 == case.alone.1)),
            people(|case| case.failures.iter().filter(|failure| failure.1).count()),
            people(|case| case.failures.len()),
            people(|case| case.failures.iter().filter(|failure| failure.2).count()),
        )?;
        write!(
            formatter,
            "structure: {} cases, {} of {} tables, keys and relations found, {} false proposals, {} in one case at most",
            self.structures.len(),
            sum(|structure| structure.found),
            sum(|structure| structure.all),
            sum(|structure| structure.extra.len()),
            self.structures
                .iter()
                .map(|structure| structure.extra.len())
                .max()
                .unwrap_or(0)
        )
    }
}

/// Measures the held-out cases. It gives only sums, so that nobody corrects the app for one of these files.
///
/// # Errors
///
/// When a folder cannot be read.
pub fn measure_apart(folders: &[std::path::PathBuf]) -> std::io::Result<Report> {
    let mut report = Report::default();
    for folder in folders {
        report.add(measure(folder)?);
    }
    Ok(report)
}

/// Adds the rows of the files of one table.
fn add(counts: &mut Counts, count: &Count) {
    let size = |count: u64| usize::try_from(count).unwrap_or(usize::MAX);
    counts.read += size(count.read);
    counts.saved += size(count.saved);
    counts.joined += size(count.joined);
    counts.set_aside += size(count.set_aside);
    counts.removed += size(count.removed);
}

/// The cells of a row, as the truth writes them.
type Cells = Vec<Option<String>>;

/// The columns and rows of a finished table, with the headers of the files.
fn plain_rows(
    work: &Work,
    finished: &str,
    kinds: &[CheckedColumn],
    headers: &BTreeMap<ColumnId, String>,
) -> Result<(Vec<Column>, Vec<Cells>), RunError> {
    let columns: Vec<Column> = kinds
        .iter()
        .map(|column| Column {
            header: headers.get(&column.id).cloned().unwrap_or_default(),
            kind: kind(column.kind),
            also: None,
        })
        .collect();
    let types: Vec<ColumnType> = kinds.iter().map(|column| column.kind).collect();
    let mut rows = Vec::new();
    texts::<RunError>(work, finished, &types, |row| {
        let cells = row.iter().zip(&columns);
        rows.push(
            cells
                .map(|(text, column)| text.map(|text| plain(text, column.kind)))
                .collect(),
        );
        Ok(())
    })?;
    Ok((columns, rows))
}

struct Run<'a> {
    truth: &'a Truth,
    /// True when a file with the same columns continues a table, as in the app.
    joins: bool,
    work: Work,
    recipe: Recipe,
    private: Private,
    /// The tables of the files, by their place in the recipe.
    areas: Areas,
    /// The names of the measurement and the headers of each table of the recipe.
    named: Vec<(TableId, String, Vec<String>)>,
    warnings: Vec<Warning>,
    questions: usize,
    /// Headers with a question.
    asked: Vec<String>,
    /// What the values of the columns of each table show, in the order of the table.
    summaries: BTreeMap<TableId, Vec<ColumnSummary>>,
    /// What the values of each table of a file show.
    studies: Studies,
}

impl<'a> Run<'a> {
    fn new(truth: &'a Truth, folder: &Path) -> Result<Self, RunError> {
        let resources = Resources {
            memory_mb: 512,
            threads: 2,
            disk_mb: 1024,
        };
        Ok(Self {
            truth,
            joins: false,
            work: Work::open(folder, "work.duckdb", resources)?,
            recipe: Recipe::new(ProjectId(1), truth.id.clone()),
            private: Private::default(),
            areas: Areas::default(),
            named: Vec::new(),
            warnings: Vec::new(),
            questions: 0,
            asked: Vec::new(),
            summaries: BTreeMap::new(),
            studies: Studies::new(),
        })
    }

    fn ask(&mut self, question: &Question) -> Option<Question> {
        self.questions += 1;
        answer(self.truth, question).cloned()
    }

    /// Reads a file and proposes its tables, with the answers of the truth in place of the questions.
    fn file(&mut self, path: &Path, file: &str) -> Result<(), RunError> {
        let mut opened = Opened::new(path, None, Limits::default(), Arc::default())?;
        let found = opened.tables(&self.work)?;
        let mut draft = Draft::new(&self.work, found, THIS_YEAR)?;
        for table in &mut draft.tables {
            for doubt in table.open.clone() {
                let choice = self.answer_area(doubt, file, table);
                table.answer(&self.work, doubt, choice, THIS_YEAR)?;
            }
            for (header, ColumnStudy { summary, guess }) in
                table.loaded.columns.iter().zip(&mut table.columns)
            {
                self.answer_column(header, summary, guess);
                guess.questions.clear();
                let warnings = guess.warnings.iter();
                self.warnings
                    .extend(warnings.filter_map(|warning| to_warning(header, *warning)));
            }
        }
        // The names are the ones of the app, because they say what the rows are.
        let title = path.file_stem().unwrap_or(path.as_os_str());
        let mut chosen = draft.proposed(&title.to_string_lossy());
        let mut names = Names::default();
        self.recipe
            .tables
            .iter()
            .for_each(|known| names.take(&known.name));
        for chosen in &mut chosen {
            chosen.name = names.make(&chosen.name);
            if self.joins {
                let table = draft.tables.get(chosen.table).ok_or(RunError::Unknown)?;
                chosen.into = self.continued(&draft, table, file);
            }
        }
        let work = self.work.another()?;
        let added = self.change(|target| {
            let added = draft.add(&work, target, file, &chosen, None)?;
            draft.name_lists(target.recipe, &chosen, &added, &ListNames::default());
            Ok(added)
        })?;
        for ((table, area, found), chosen) in added.tables.into_iter().zip(chosen) {
            let studies = draft.tables.get(chosen.table);
            let studies = studies.ok_or(RunError::Unknown)?.columns.clone();
            let summaries = studies.iter().map(|study| study.summary.clone());
            self.summaries.insert(table, summaries.collect());
            self.studies.insert(area, studies);
            if !self.named.iter().any(|(known, ..)| *known == table) {
                let headers = found.loaded.columns.clone();
                self.named.push((table, chosen.name, headers));
            }
            self.areas.files.insert(area, found);
        }
        Ok(())
    }

    /// Changes the recipe, and keeps its values in the private part.
    fn change<T>(
        &mut self,
        change: impl FnOnce(&mut Target<'_, '_>) -> Result<T, RunError>,
    ) -> Result<T, RunError> {
        let before = self.private.values.clone();
        let values = &mut self.private.values;
        let mut keep = |value: Value| {
            let id = ValueId(values.len() as u64 + 1);
            values.insert(id, value);
            Ok(id)
        };
        change(&mut Target {
            recipe: &mut self.recipe,
            keep: &mut keep,
            values: &before,
        })
    }

    /// The table of the project that a table of a file continues. The person sees it before the rows go there.
    fn continued(&mut self, draft: &Draft, table: &DraftTable, file: &str) -> Option<TableId> {
        let headers = draft.headers(table);
        let studies = table.columns.get(..headers.len())?;
        let found = fittings(&self.recipe, &headers, studies);
        let into = found.first().filter(|fitting| fitting.is_complete())?.table;
        let asked = Question::SameTable {
            file: file.to_owned(),
            with: None,
        };
        match self.ask(&asked) {
            Some(Question::SameTable { with: None, .. }) => None,
            _ => Some(into),
        }
    }

    fn snapshot(&self) -> Result<Snapshot, RunError> {
        let checked = check_with(&self.recipe, &self.private).map_err(|_| RunError::Unknown)?;
        Ok(Snapshot {
            recipe: Arc::new(self.recipe.clone()),
            checked: Arc::new(checked),
            private: Arc::new(self.private.clone()),
        })
    }

    /// The header that each column of the project has in its file.
    fn headers(&self) -> Result<BTreeMap<ColumnId, String>, RunError> {
        let checked = self.snapshot()?.checked;
        let mut all = BTreeMap::new();
        for table in &self.recipe.tables {
            let columns = match &table.input {
                Input::Areas { columns, .. } => columns.as_slice(),
                Input::Split { .. } => &[],
            };
            let named = self.named.iter().find(|(id, ..)| *id == table.id);
            let headers = named.map_or(&[] as &[String], |(_, _, headers)| headers);
            let columns = columns.iter().map(|column| column.id);
            all.extend(columns.zip(headers.iter().cloned()));
        }
        if checked.tables.len() < self.recipe.tables.len() {
            return Err(RunError::Unknown);
        }
        Ok(all)
    }

    /// The tables that the app finds inside the tables, without an exception and with some.
    fn proposals(&self) -> Result<(Vec<String>, Vec<String>), RunError> {
        let headers = self.headers()?;
        let name = |id: &ColumnId| headers.get(id).map_or("?", String::as_str);
        let (mut sure, mut others) = (Vec::new(), Vec::new());
        let waiting = BTreeSet::new();
        for proposal in proposals(&self.work, &self.snapshot()?, &self.areas, &waiting)? {
            let text = match &proposal {
                Proposal::Split(things) => {
                    let columns: Vec<&str> = things.columns.iter().map(name).collect();
                    format!(
                        "{} ({} in {} rows) has {}; {} conflicts, {} without key, {} filled",
                        name(&things.key),
                        things.things,
                        things.rows,
                        columns.join(", "),
                        things.conflicts,
                        things.without_key,
                        things.filled
                    )
                }
                Proposal::Relation(reference) => {
                    let columns: Vec<&str> = reference.columns.iter().map(name).collect();
                    format!("{} refers to a table", columns.join(" + "))
                }
            };
            let list = match proposal.is_certain() {
                true => &mut sure,
                false => &mut others,
            };
            list.push(text);
        }
        Ok((sure, others))
    }

    /// The decision of a person about rows, or the present one when the truth has none.
    fn answer_area(&mut self, doubt: AreaDoubt, file: &str, table: &DraftTable) -> RowChoice {
        let loaded = &table.loaded;
        match doubt {
            AreaDoubt::Header => {
                let row = loaded.header.map_or(loaded.rows.0, |header| header.0);
                self.ask(&Question::HeaderRow {
                    file: file.to_owned(),
                    row: usize::try_from(row).unwrap_or(0),
                });
                RowChoice::Keep
            }
            AreaDoubt::HiddenRows => {
                let asked = Question::HiddenRows {
                    file: file.to_owned(),
                    keep: true,
                };
                match self.ask(&asked) {
                    Some(Question::HiddenRows { keep: false, .. }) => RowChoice::Remove,
                    _ => table.rows.hidden_rows,
                }
            }
            AreaDoubt::Letters => {
                self.questions += 1;
                RowChoice::Keep
            }
            AreaDoubt::DoubtfulTotals => {
                self.questions += 1;
                table.rows.doubtful_totals
            }
            AreaDoubt::SingleCells => {
                self.questions += 1;
                table.rows.single_cells
            }
        }
    }

    /// Runs the steps of all tables and reads the finished ones.
    fn finish(&self) -> Result<(Vec<Table>, Counts), RunError> {
        // The recipe goes through its file, because a run also reads it from there.
        let text = file::write(&self.recipe).map_err(|_| RunError::Unknown)?;
        let (recipe, checked) = file::read(text.as_bytes()).map_err(|_| RunError::Unknown)?;
        let mut tables = Vec::with_capacity(self.named.len());
        let mut counts = Counts::default();
        let mut areas = self.areas.clone();
        for (id, name, headers) in &self.named {
            let decisions = (&recipe, &checked, &self.private);
            let (stages, count) = chain(&self.work, decisions, &mut areas, *id)?.whole()?;
            add(&mut counts, &count);
            let finished = finished(&self.work, decisions, &areas, (*id, &stages))?;
            let kinds = &checked.tables.get(id).ok_or(RunError::Unknown)?.last;
            let ids = kinds.iter().map(|column| column.id);
            let headers = ids.zip(headers.iter().cloned()).collect();
            let (columns, rows) = plain_rows(&self.work, &finished, kinds, &headers)?;
            tables.push(Table {
                name: name.clone(),
                columns,
                key: Vec::new(),
                relations: Vec::new(),
                rows,
            });
        }
        Ok((tables, counts))
    }

    /// What the app suggests for the tables, in the words of the truth.
    fn suggestions(&self) -> Result<Vec<Cleaning>, RunError> {
        let snapshot = self.snapshot()?;
        let keys = keys(&self.work, &snapshot, &self.areas)?;
        let mut found = Vec::new();
        for table in &self.recipe.tables {
            let Input::Areas { columns, .. } = &table.input else {
                continue;
            };
            let studies = self.summaries.get(&table.id).ok_or(RunError::Unknown)?;
            let summaries: Summaries<'_> = columns
                .iter()
                .map(|column| column.id)
                .zip(studies)
                .collect();
            found.extend(quick(&snapshot, table.id, &summaries));
            let key = match keys.get(&table.id) {
                Some(Ok(key)) => key.as_ref(),
                _ => None,
            };
            let (work, areas) = (&self.work, &self.areas);
            found.extend(slow(work, &snapshot, areas, table.id, &summaries, key)?);
        }
        let columns = self
            .recipe
            .tables
            .iter()
            .flat_map(|table| match &table.input {
                Input::Areas { columns, .. } => columns.as_slice(),
                Input::Split { .. } => &[],
            });
        let names: HashMap<ColumnId, &str> = columns
            .map(|column| (column.id, column.name.as_str()))
            .collect();
        let name = |id: &ColumnId| {
            names
                .get(id)
                .map_or_else(String::new, |name| (*name).into())
        };
        let all = |ids: &[ColumnId]| ids.iter().map(name).collect::<Vec<_>>();
        let mut cleaning = Vec::new();
        for suggestion in found {
            match suggestion {
                Suggestion::Spaces { columns } => {
                    let columns = columns.iter().map(|(column, _)| name(column));
                    cleaning.extend(columns.map(|column| Cleaning::Spaces { column }));
                }
                Suggestion::Fill { columns } => {
                    let columns = columns.iter().map(|(column, _)| name(column));
                    cleaning.extend(columns.map(|column| Cleaning::FillDown { column }));
                }
                Suggestion::Empty { .. } => cleaning.push(Cleaning::EmptyColumns {}),
                Suggestion::Copies { .. } => cleaning.push(Cleaning::ExactDuplicates {}),
                Suggestion::Periods { columns } => cleaning.push(Cleaning::ColumnsIntoRows {
                    columns: all(&columns),
                    name_column: String::new(),
                    value_column: String::new(),
                }),
                Suggestion::Spellings { column, .. } => cleaning.push(Cleaning::Spellings {
                    column: name(&column),
                    groups: Vec::new(),
                }),
                Suggestion::Repeated { columns, date, .. } => {
                    cleaning.push(Cleaning::DuplicatesByKey {
                        columns: all(&columns),
                        by: date.as_ref().map(name),
                        keep_last: true,
                    });
                }
            }
        }
        Ok(cleaning)
    }

    fn answer_column(&mut self, header: &str, summary: &ColumnSummary, guess: &mut ColumnGuess) {
        let column = header.to_owned();
        if !guess.questions.is_empty() {
            self.asked.push(column.clone());
        }
        for question in guess.questions.clone() {
            match question {
                ColumnQuestion::DateOrder => {
                    let asked = Question::DateOrder {
                        column: column.clone(),
                        day_first: true,
                    };
                    if let Some(Question::DateOrder { day_first, .. }) = self.ask(&asked) {
                        guess.reading = reading_with_order(&guess.reading, day_first);
                    }
                }
                ColumnQuestion::MixedFormats { .. } => {
                    let asked = Question::MixedFormats {
                        column: column.clone(),
                        day_first: None,
                    };
                    if let Some(Question::MixedFormats {
                        day_first: Some(day_first),
                        ..
                    }) = self.ask(&asked)
                    {
                        guess.reading = reading_with_order(&guess.reading, day_first);
                    }
                }
                ColumnQuestion::DecimalMark => {
                    let asked = Question::DecimalMark {
                        column: column.clone(),
                        mark: '.',
                    };
                    if let Some(Question::DecimalMark { mark, .. }) = self.ask(&asked) {
                        let mark = if mark == ',' {
                            Mark::Comma
                        } else {
                            Mark::Point
                        };
                        guess.reading = reading_with_mark(&summary.numbers, mark);
                    }
                }
                ColumnQuestion::MissingWord(word) => {
                    let asked = Question::MissingWord {
                        column: column.clone(),
                        word: word.clone(),
                        missing: true,
                    };
                    let missing = !matches!(
                        self.ask(&asked),
                        Some(Question::MissingWord { missing: false, .. })
                    );
                    guess.missing.retain(|other| *other != word);
                    if missing {
                        guess.missing.push(word);
                    }
                }
                ColumnQuestion::YesNo => {
                    let asked = Question::YesNo {
                        column: column.clone(),
                        yes: None,
                    };
                    match self.ask(&asked) {
                        Some(Question::YesNo { yes: Some(yes), .. }) => {
                            let values = summary.common.iter().map(|(value, _)| value);
                            let no = values.into_iter().find(|value| **value != yes).cloned();
                            guess.reading = Reading::Boolean {
                                values: Some(YesNo { yes, no }),
                            };
                        }
                        Some(Question::YesNo { yes: None, .. }) => guess.reading = Reading::Text,
                        _ => {}
                    }
                }
                ColumnQuestion::Identifier => {
                    let asked = Question::Identifier {
                        column: column.clone(),
                        text: true,
                    };
                    match self.ask(&asked) {
                        Some(Question::Identifier { text: false, .. })
                            if guess.reading == Reading::Text =>
                        {
                            guess.reading = reading_with_mark(&summary.numbers, Mark::Point);
                        }
                        Some(Question::Identifier { text: true, .. }) => {
                            guess.reading = Reading::Text
                        }
                        _ => {}
                    }
                }
                ColumnQuestion::Misfits(_)
                | ColumnQuestion::Mostly(_)
                | ColumnQuestion::Currencies
                | ColumnQuestion::Percentages
                | ColumnQuestion::Century
                | ColumnQuestion::SerialDates => self.questions += 1,
            }
        }
    }
}

fn to_warning(header: &str, warning: ColumnWarning) -> Option<Warning> {
    let column = header.to_owned();
    let count = |count: u64| usize::try_from(count).unwrap_or(usize::MAX);
    match warning {
        ColumnWarning::DamagedNumbers(wrong) => Some(Warning::DamagedNumbers {
            column,
            count: count(wrong),
        }),
        ColumnWarning::DamagedText(wrong) => Some(Warning::DamagedText {
            column,
            count: count(wrong),
        }),
        ColumnWarning::WrongCheckDigits(_, wrong) => Some(Warning::WrongCheckDigits {
            column,
            count: count(wrong),
        }),
        ColumnWarning::FormulaErrors(_) => None,
    }
}

const fn kind(kind: ColumnType) -> Kind {
    match kind {
        ColumnType::Raw | ColumnType::Text => Kind::Text,
        ColumnType::Integer => Kind::Integer,
        ColumnType::Decimal { .. } => Kind::Decimal,
        ColumnType::Date => Kind::Date,
        ColumnType::DateTime => Kind::DateTime,
        ColumnType::Time => Kind::Time,
        ColumnType::Boolean => Kind::Boolean,
    }
}

/// A decimal as the truth writes it, without the zeros that only its column needs.
fn plain(text: &str, kind: Kind) -> String {
    if kind == Kind::Decimal && text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use crate::THIS_YEAR;
    use crate::write::sheet::{Cell, Sheet, Workbook};
    use crate::write::{ods, xls, xlsx};
    use ds_engine::{Resources, Work};
    use ds_import::Limits;
    use ds_run::files::Opened;
    use ds_run::propose::Draft;
    use std::sync::Arc;

    fn people(name: &str) -> Sheet {
        let rows = [
            ("Name", "Amount"),
            ("Ana", "1"),
            ("Luis", "2"),
            ("Eva", "3"),
        ];
        let rows = rows.map(|(name, amount)| vec![Cell::text(name), Cell::text(amount)]);
        Sheet::new(name, rows.into())
    }

    #[test]
    fn a_table_of_a_hidden_sheet_is_found_but_not_proposed() {
        let mut hidden = people("Old");
        hidden.hidden = true;
        let book = Workbook {
            sheets: vec![people("Now"), hidden],
            ..Workbook::default()
        };
        let folder = tempfile::tempdir().unwrap();
        let resources = Resources {
            memory_mb: 256,
            threads: 1,
            disk_mb: 256,
        };
        let work = Work::open(folder.path(), "work.duckdb", resources).unwrap();
        for (name, bytes) in [
            ("a.xlsx", xlsx::write(&book)),
            ("a.xls", xls::write(&book)),
            ("a.ods", ods::write(&book)),
        ] {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            let mut opened = Opened::new(&path, None, Limits::default(), Arc::default()).unwrap();
            let file = opened.tables(&work).unwrap();
            let draft = Draft::new(&work, file, THIS_YEAR).unwrap();
            assert_eq!(draft.tables.len(), 2, "{name}");
            let proposed = draft.proposed(name);
            let tables: Vec<usize> = proposed.iter().map(|chosen| chosen.table).collect();
            assert_eq!(tables, [0], "{name}");
        }
    }
}
