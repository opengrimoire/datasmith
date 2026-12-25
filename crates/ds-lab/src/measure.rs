//! Runs the reading of the app over a case, with the answers that the truth has, and gives the result to the score.
//!
//! This is the short path of one file to one table: no cleaning, no keys and no relations.

use crate::score::{Outcome, Produced, Score, Totals, answer, score};
use crate::structure::{Structure, structure};
use crate::truth::{Column, Counts, Gate, Kind, Question, Refusal, Table, Truth, Warning};
use ds_import::layout::{Doubt, Outline, RowKind};
use ds_import::{Cell, Limits, ReadError, Row, Source};
use ds_model::guess::{reading_with_mark, reading_with_order};
use ds_model::{ColumnGuess, ColumnProfile, ColumnQuestion, ColumnWarning, guess_columns};
use ds_recipe::reading::number::Mark;
use ds_recipe::reading::{Reading, YesNo};
use ds_recipe::words::trimmed;
use std::ops::ControlFlow;
use std::path::Path;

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
    let mut run = Run {
        truth: &truth,
        tables: Vec::new(),
        counts: Counts::default(),
        warnings: Vec::new(),
        questions: 0,
        asked: Vec::new(),
    };
    let mut refused = None;
    for file in &truth.files {
        if let Err(error) = run.file(&folder.join("files").join(file), file) {
            refused = Some(match error {
                ReadError::NoTable => Refusal::NoTable,
                ReadError::TooLarge => Refusal::TooLarge,
                ReadError::Password => Refusal::Password,
                _ => Refusal::Broken,
            });
        }
    }
    let (mut right, mut asked, mut wrong) = (0, 0, Vec::new());
    for column in truth.tables.iter().flat_map(|table| &table.columns) {
        let found = run
            .tables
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
    let structure = (truth.gate == Gate::SeveralTables).then(|| structure(&truth, &run.tables));
    let outcome = refused.map_or_else(
        || {
            Outcome::Finished(Produced {
                tables: std::mem::take(&mut run.tables),
                counts: run.counts,
                warnings: std::mem::take(&mut run.warnings),
                questions: run.questions,
            })
        },
        Outcome::Refused,
    );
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
    tables: Vec<Table>,
    counts: Counts,
    warnings: Vec<Warning>,
    questions: usize,
    /// Headers with a question.
    asked: Vec<String>,
}

impl Run<'_> {
    fn ask(&mut self, question: &Question) -> Option<Question> {
        self.questions += 1;
        answer(self.truth, question).cloned()
    }

    fn file(&mut self, path: &Path, file: &str) -> Result<(), ReadError> {
        let limits = Limits::default();
        let mut source = Source::open(path, &limits)?;
        let mut found_any = false;
        for sheet in source.sheets() {
            let merges = source.merges(&sheet.name)?;
            let mut outline = Outline::default();
            source.read_rows(&sheet.name, &limits, |row| {
                outline.add(&row);
                ControlFlow::Continue(())
            })?;
            for (position, table) in outline.tables(&merges).into_iter().enumerate() {
                found_any = true;
                let mut keep_hidden = true;
                for doubt in &table.doubts {
                    match doubt {
                        Doubt::HeaderRow | Doubt::NoHeader => {
                            let row = table.header.map_or(table.rows.0, |header| header.0);
                            let row = usize::try_from(row).unwrap_or(0);
                            self.ask(&Question::HeaderRow {
                                file: file.to_owned(),
                                row,
                            });
                        }
                        Doubt::HiddenRows(_) => {
                            let asked = Question::HiddenRows {
                                file: file.to_owned(),
                                keep: true,
                            };
                            if let Some(Question::HiddenRows { keep, .. }) = self.ask(&asked) {
                                keep_hidden = keep;
                            }
                        }
                        Doubt::TotalRow(_) | Doubt::SingleCells(_) => self.questions += 1,
                    }
                }
                let mut rows: Vec<Row> = Vec::new();
                source.read_rows(&sheet.name, &limits, |row| {
                    let kind = table.kind(&row);
                    self.counts.read += usize::from(kind != RowKind::Outside);
                    match kind {
                        RowKind::Data | RowKind::Single if row.hidden && !keep_hidden => {
                            self.counts.removed += 1;
                        }
                        RowKind::Data | RowKind::Single => rows.push(row),
                        RowKind::RepeatedHeader | RowKind::Total | RowKind::DoubtfulTotal => {
                            self.counts.removed += 1;
                        }
                        RowKind::Broken => self.counts.set_aside += 1,
                        RowKind::Outside => {}
                    }
                    ControlFlow::Continue(())
                })?;
                let name = format!("{file}/{}/{position}", sheet.name);
                self.table(name, &table, &rows);
            }
        }
        if found_any {
            Ok(())
        } else {
            Err(ReadError::NoTable)
        }
    }

    fn table(&mut self, name: String, table: &ds_import::layout::Table, rows: &[Row]) {
        let empty = Cell::default();
        let cell = |row: &'_ Row, place: usize| {
            row.cells
                .get(place)
                .cloned()
                .unwrap_or_else(|| empty.clone())
        };
        let profiles: Vec<ColumnProfile> = table
            .columns
            .iter()
            .map(|column| {
                let mut profile = ColumnProfile::default();
                for row in rows {
                    let cell = cell(row, column.place);
                    profile.add(&cell.text, cell.stored);
                }
                profile
            })
            .collect();
        let named: Vec<(&str, &ColumnProfile)> = table
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .zip(&profiles)
            .collect();
        let mut guesses = guess_columns(&named);
        for ((header, profile), guess) in named.iter().zip(&mut guesses) {
            self.answer_column(header, profile, guess);
            self.warnings.extend(
                guess
                    .warnings
                    .iter()
                    .filter_map(|warning| to_warning(header, *warning)),
            );
        }
        let mut saved = Vec::new();
        for row in rows {
            let values: Option<Vec<Option<String>>> = table
                .columns
                .iter()
                .zip(&guesses)
                .map(|(column, guess)| {
                    let cell = cell(row, column.place);
                    let missing = cell.is_blank()
                        || guess.missing.iter().any(|word| word == trimmed(&cell.text));
                    if missing {
                        Some(None)
                    } else {
                        guess
                            .reading
                            .convert(&cell.text, cell.stored)
                            .ok()
                            .map(Some)
                    }
                })
                .collect();
            match values {
                Some(values) => saved.push(values),
                None => self.counts.set_aside += 1,
            }
        }
        self.counts.saved += saved.len();
        let columns = table.columns.iter().zip(&guesses);
        self.tables.push(Table {
            name,
            columns: columns
                .map(|(column, guess)| Column {
                    header: column.name.clone(),
                    kind: kind(&guess.reading),
                    also: None,
                })
                .collect(),
            key: Vec::new(),
            relations: Vec::new(),
            rows: saved,
        });
    }

    fn answer_column(&mut self, header: &str, profile: &ColumnProfile, guess: &mut ColumnGuess) {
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
                        guess.reading = reading_with_mark(profile, mark);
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
                            let no = profile
                                .distinct
                                .keys()
                                .find(|value| **value != yes)
                                .cloned();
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
                            guess.reading = reading_with_mark(profile, Mark::Point);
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

const fn kind(reading: &Reading) -> Kind {
    match reading {
        Reading::Text => Kind::Text,
        Reading::Integer { .. } => Kind::Integer,
        Reading::Decimal { .. } => Kind::Decimal,
        Reading::Date { .. } => Kind::Date,
        Reading::DateTime { .. } => Kind::DateTime,
        Reading::Time => Kind::Time,
        Reading::Boolean { .. } => Kind::Boolean,
    }
}
