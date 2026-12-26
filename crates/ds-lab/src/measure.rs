//! Runs the path of the app over a case, with the answers that the truth has, and gives the result to the score.
//!
//! The files go into the working data, the proposal becomes a recipe, and the finished tables come out of the engine.
//! Keys and relations are only measured as proposals.

use crate::THIS_YEAR;
use crate::score::{Outcome, Produced, Score, Totals, answer, score};
use crate::structure::{Structure, structure};
use crate::truth::{Column, Counts, Gate, Kind, Question, Refusal, Table, Truth, Warning};
use ds_engine::export::texts;
use ds_engine::{Resources, Work};
use ds_import::{Limits, ReadError};
use ds_model::guess::{reading_with_mark, reading_with_order};
use ds_model::{ColumnGuess, ColumnQuestion, ColumnSummary, ColumnWarning};
use ds_recipe::check::ColumnType;
use ds_recipe::file;
use ds_recipe::ids::{ProjectId, TableId, ValueId};
use ds_recipe::private::{Private, Value};
use ds_recipe::reading::number::Mark;
use ds_recipe::reading::{Reading, YesNo};
use ds_recipe::recipe::{AreaDoubt, Recipe, RowChoice};
use ds_run::RunError;
use ds_run::files::Opened;
use ds_run::join::Target;
use ds_run::propose::{ColumnStudy, Draft, DraftTable};
use ds_run::tables::{Areas, chain, finished};
use std::path::Path;
use std::sync::Arc;

/// The result of a case.
#[derive(Clone, Debug)]
pub struct Measured {
    /// The score of the complete values. Only for cases where one file is one table.
    pub score: Option<Score>,
    /// Columns whose type is right without a question, right after a question, and wrong in silence.
    pub columns: (usize, usize, usize),
    /// The proposed tables, keys and relations. Only for cases about them.
    pub structure: Option<Structure>,
    /// Headers with a wrong type.
    pub wrong: Vec<String>,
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
    let structure = (truth.gate == Gate::SeveralTables).then(|| structure(&truth, &tables));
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
        columns,
        structure,
        wrong,
    })
}

/// The sums of several cases.
#[derive(Clone, Debug, Default)]
pub struct Report {
    scores: Vec<Score>,
    columns: (usize, usize, usize),
    structures: Vec<Structure>,
}

impl Report {
    /// Adds a case.
    pub fn add(&mut self, measured: Measured) {
        self.scores.extend(measured.score);
        self.columns.0 += measured.columns.0;
        self.columns.1 += measured.columns.1;
        self.columns.2 += measured.columns.2;
        self.structures.extend(measured.structure);
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let totals = Totals::of(&self.scores);
        writeln!(
            formatter,
            "files: {} cases, {} right, {} right after a question, {} incomplete, {} refused, {} wrong in silence, middle number of questions {}",
            totals.cases,
            totals.right,
            totals.asked,
            totals.incomplete,
            totals.refused,
            totals.wrong,
            totals.questions
        )?;
        let (right, asked, wrong) = self.columns;
        writeln!(
            formatter,
            "columns: {right} right, {asked} right after a question, {wrong} not right"
        )?;
        let sum = |part: fn(&Structure) -> usize| self.structures.iter().map(part).sum::<usize>();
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

struct Run<'a> {
    truth: &'a Truth,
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
            work: Work::open(folder, "work.duckdb", resources)?,
            recipe: Recipe::new(ProjectId(1), truth.id.clone()),
            private: Private::default(),
            areas: Areas::default(),
            named: Vec::new(),
            warnings: Vec::new(),
            questions: 0,
            asked: Vec::new(),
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
        let mut chosen = draft.proposed(file);
        for chosen in &mut chosen {
            chosen.name = format!("{file}/{}/{}", chosen.name, chosen.table);
        }
        let before = self.private.values.clone();
        let values = &mut self.private.values;
        let mut keep = |value: Value| {
            let id = ValueId(values.len() as u64 + 1);
            values.insert(id, value);
            Ok(id)
        };
        let added = {
            let mut target = Target {
                recipe: &mut self.recipe,
                keep: &mut keep,
                values: &before,
            };
            draft.add(&self.work, &mut target, file, &chosen, None)?
        };
        for ((table, area, found), chosen) in added.tables.into_iter().zip(chosen) {
            self.named
                .push((table, chosen.name, found.loaded.columns.clone()));
            self.areas.files.insert(area, found);
        }
        Ok(())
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
            let size = |count: u64| usize::try_from(count).unwrap_or(usize::MAX);
            counts.read += size(count.read);
            counts.saved += size(count.saved);
            counts.set_aside += size(count.set_aside);
            counts.removed += size(count.removed);
            let finished = finished(&self.work, decisions, &areas, (*id, &stages))?;
            let kinds = &checked.tables.get(id).ok_or(RunError::Unknown)?.last;
            let columns: Vec<Column> = headers
                .iter()
                .zip(kinds)
                .map(|(header, column)| Column {
                    header: header.clone(),
                    kind: kind(column.kind),
                    also: None,
                })
                .collect();
            let mut rows = Vec::new();
            let types: Vec<ColumnType> = kinds.iter().map(|column| column.kind).collect();
            texts::<RunError>(&self.work, &finished, &types, |row| {
                let cells = row.iter().zip(&columns);
                rows.push(
                    cells
                        .map(|(text, column)| text.map(|text| plain(text, column.kind)))
                        .collect(),
                );
                Ok(())
            })?;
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
