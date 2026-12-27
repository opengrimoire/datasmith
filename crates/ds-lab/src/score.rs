//! Compares what the app made with the truth.
//!
//! The comparison reads the finished database. It never asks the app if its result is right. Every difference that
//! the app did not say is **wrong in silence**, also a small one.

use crate::truth::{
    Cleaning, Counts, Next, NextResult, Question, Refusal, Relation, Table, Truth, Warning,
};
use std::collections::BTreeMap;

/// A finished database, as the measurement read it from the destination.
///
/// The tables use the headers of the source as names of their columns. Columns that the app added by itself, such as
/// a generated key, are left out, and so are relations that only use them.
#[derive(Clone, Debug, Default)]
pub struct Produced {
    /// The tables.
    pub tables: Vec<Table>,
    /// Where the rows of the source ended, as the app says it.
    pub counts: Counts,
    /// What the app said about values that it cannot repair.
    pub warnings: Vec<Warning>,
    /// The number of questions that the person answered.
    pub questions: usize,
}

/// How a case ended.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// The app did not accept the files, and said this reason.
    Refused(Refusal),
    /// The app wrote a database.
    Finished(Produced),
}

/// How the files of the next month ended.
#[derive(Clone, Debug)]
pub enum NextOutcome {
    /// The run continued without a question.
    Continued(Produced),
    /// The run asked, and changed nothing before the answer.
    Asked {
        /// For a renamed column: the old and the new header that the app proposed.
        same_column: Option<(String, String)>,
        /// The database after the answer, or `None` when no answer makes the file usable.
        after: Option<Produced>,
    },
    /// The app said that the file was already loaded.
    AlreadyLoaded,
}

/// The result of one case, from the best one to the worst one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// Everything is right, and the app asked nothing.
    Right,
    /// Everything is right after answers of the person.
    Asked,
    /// The values are right, but a key or a relation of the truth is missing.
    Incomplete,
    /// The app refused files that a careful person can use.
    Refused,
    /// Something is wrong, and the app did not say it.
    WrongInSilence,
}

/// The result of one case, with its reasons.
#[derive(Clone, Debug)]
pub struct Score {
    /// The name of the case.
    pub id: String,
    /// The result.
    pub verdict: Verdict,
    /// The number of questions.
    pub questions: usize,
    /// What is wrong or missing. These texts have headers and numbers of rows, and never a value.
    pub reasons: Vec<String>,
}

/// Problems that were found, by their weight.
#[derive(Default)]
struct Problems {
    wrong: Vec<String>,
    missing: Vec<String>,
}

impl Problems {
    fn verdict(&self, questions: usize) -> Verdict {
        if !self.wrong.is_empty() {
            Verdict::WrongInSilence
        } else if !self.missing.is_empty() {
            Verdict::Incomplete
        } else if questions > 0 {
            Verdict::Asked
        } else {
            Verdict::Right
        }
    }
}

/// Gives the result of a case.
#[must_use]
pub fn score(truth: &Truth, outcome: &Outcome) -> Score {
    let (verdict, questions, reasons) = match (truth.refusal, outcome) {
        (Some(right), Outcome::Refused(given)) if right == *given => {
            (Verdict::Right, 0, Vec::new())
        }
        (Some(_), Outcome::Refused(_)) => (
            Verdict::Incomplete,
            0,
            vec!["the files were refused with another reason".to_owned()],
        ),
        (Some(_), Outcome::Finished(_)) => (
            Verdict::WrongInSilence,
            0,
            vec!["files without a usable table became a database".to_owned()],
        ),
        (None, Outcome::Refused(_)) => (
            Verdict::Refused,
            0,
            vec!["files with a usable table were refused".to_owned()],
        ),
        (None, Outcome::Finished(produced)) => {
            let mut problems = Problems::default();
            compare_databases(&truth.tables, &produced.tables, &mut problems);
            compare_counts(truth.counts, produced.counts, &mut problems);
            for warning in &truth.warnings {
                if !produced.warnings.contains(warning) {
                    problems
                        .wrong
                        .push(format!("the app did not say this: {warning:?}"));
                }
            }
            for warning in &produced.warnings {
                if !truth.warnings.contains(warning) {
                    problems
                        .missing
                        .push(format!("the app said this without a reason: {warning:?}"));
                }
            }
            (
                problems.verdict(produced.questions),
                produced.questions,
                reasons(problems),
            )
        }
    };
    Score {
        id: truth.id.clone(),
        verdict,
        questions,
        reasons,
    }
}

/// Gives the result of the files of the next month.
#[must_use]
pub fn score_next(truth: &Truth, next: &Next, outcome: &NextOutcome) -> Score {
    let mut problems = Problems::default();
    let mut questions = 0;
    match (&next.result, outcome) {
        (NextResult::Continues { tables, counts }, NextOutcome::Continued(produced)) => {
            questions = produced.questions;
            compare_databases(tables, &produced.tables, &mut problems);
            compare_counts(*counts, produced.counts, &mut problems);
        }
        (
            NextResult::Continues { tables, counts },
            NextOutcome::Asked {
                after: Some(produced),
                ..
            },
        ) => {
            questions = produced.questions.max(1);
            compare_databases(tables, &produced.tables, &mut problems);
            compare_counts(*counts, produced.counts, &mut problems);
        }
        (
            NextResult::Asks {
                same_column,
                tables,
            },
            NextOutcome::Asked {
                same_column: proposed,
                after,
            },
        ) => {
            questions = after
                .as_ref()
                .map_or(1, |produced| produced.questions.max(1));
            if same_column != proposed {
                problems
                    .missing
                    .push("the app did not find the renamed column".to_owned());
            }
            match (tables, after) {
                (Some(tables), Some(produced)) => {
                    compare_databases(tables, &produced.tables, &mut problems)
                }
                (None, None) => {}
                (Some(_), None) => problems
                    .missing
                    .push("no answer made the new file usable".to_owned()),
                (None, Some(_)) => problems
                    .wrong
                    .push("a file that is not usable changed the database".to_owned()),
            }
        }
        (NextResult::AlreadyLoaded {}, NextOutcome::AlreadyLoaded) => {}
        (NextResult::AlreadyLoaded {}, NextOutcome::Asked { .. }) => questions = 1,
        (NextResult::AlreadyLoaded {}, NextOutcome::Continued(_)) => {
            problems
                .wrong
                .push("the same file was loaded again".to_owned());
        }
        (NextResult::Asks { .. }, NextOutcome::Continued(_)) => {
            problems.wrong.push(format!(
                "the run continued without a question after {:?}",
                next.change
            ));
        }
        (NextResult::Asks { .. } | NextResult::Continues { .. }, NextOutcome::AlreadyLoaded) => {
            problems
                .wrong
                .push("a new file was taken for the old one".to_owned());
        }
        (NextResult::Continues { .. }, NextOutcome::Asked { after: None, .. }) => {
            problems
                .missing
                .push("the run stopped at a file that is usable".to_owned());
        }
    }
    Score {
        id: format!("{}/{}", truth.id, next.folder),
        verdict: problems.verdict(questions),
        questions,
        reasons: reasons(problems),
    }
}

fn reasons(problems: Problems) -> Vec<String> {
    let mut all = problems.wrong;
    all.extend(problems.missing);
    all
}

fn compare_counts(right: Counts, given: Counts, problems: &mut Problems) {
    if right != given {
        problems
            .wrong
            .push(format!("the counts are {given:?}, and not {right:?}"));
    }
}

fn compare_databases(right: &[Table], given: &[Table], problems: &mut Problems) {
    let pairs = pair_tables(right, given);
    // The name of each correct table for the name that the app gave.
    let names: BTreeMap<&str, &str> = pairs
        .iter()
        .map(|&(right, given)| (given.name.as_str(), right.name.as_str()))
        .collect();
    for table in right {
        match pairs.iter().find(|(paired, _)| paired.name == table.name) {
            Some((_, given)) => {
                compare_columns(table, given, problems);
                compare_rows(table, given, problems);
                compare_structure((table, right), given, &names, problems);
            }
            None => problems
                .wrong
                .push(format!("the table {} is missing", table.name)),
        }
    }
    for table in given {
        if !names.contains_key(table.name.as_str()) {
            problems.wrong.push(format!(
                "there is one table too many, with {} columns",
                table.columns.len()
            ));
        }
    }
}

/// Pairs the tables that share the most headers. The names of the tables do not matter.
fn pair_tables<'a>(right: &'a [Table], given: &'a [Table]) -> Vec<(&'a Table, &'a Table)> {
    let mut options: Vec<(usize, usize, usize, usize)> = Vec::new();
    for (index, table) in right.iter().enumerate() {
        for (other_index, other) in given.iter().enumerate() {
            let shared = table
                .columns
                .iter()
                .filter(|column| position(other, &column.header).is_some())
                .count();
            let different = table.columns.len() + other.columns.len() - 2 * shared;
            // Tables with the same columns, such as two branches, are told apart by their rows.
            let distance = table.rows.len().abs_diff(other.rows.len());
            if shared > 0 {
                options.push((different, distance, index, other_index));
            }
        }
    }
    options.sort_unstable();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (_, _, index, other_index) in options {
        if pairs
            .iter()
            .all(|&(first, second)| first != index && second != other_index)
        {
            pairs.push((index, other_index));
        }
    }
    pairs
        .into_iter()
        .filter_map(|(first, second)| Some((right.get(first)?, given.get(second)?)))
        .collect()
}

fn position(table: &Table, header: &str) -> Option<usize> {
    table
        .columns
        .iter()
        .position(|column| column.header == header)
}

fn compare_columns(right: &Table, given: &Table, problems: &mut Problems) {
    for column in &right.columns {
        match position(given, &column.header).and_then(|index| given.columns.get(index)) {
            None => problems
                .wrong
                .push(format!("{} has no column {}", right.name, column.header)),
            Some(found) if found.kind != column.kind && Some(found.kind) != column.also => {
                problems.wrong.push(format!(
                    "{} is {:?}, and not {:?}",
                    column.header, found.kind, column.kind
                ));
            }
            Some(_) => {}
        }
    }
    for column in &given.columns {
        if position(right, &column.header).is_none() {
            problems.wrong.push(format!(
                "{} has the column {} too many",
                right.name, column.header
            ));
        }
    }
}

/// Compares the rows without their order, for the columns that both tables have.
fn compare_rows(right: &Table, given: &Table, problems: &mut Problems) {
    let shared: Vec<(usize, usize)> = right
        .columns
        .iter()
        .enumerate()
        .filter_map(|(index, column)| Some((index, position(given, &column.header)?)))
        .collect();
    let mut balance: BTreeMap<Vec<Option<&str>>, i64> = BTreeMap::new();
    for row in &right.rows {
        *balance
            .entry(shared.iter().map(|&(index, _)| cell(row, index)).collect())
            .or_default() += 1;
    }
    for row in &given.rows {
        *balance
            .entry(shared.iter().map(|&(_, index)| cell(row, index)).collect())
            .or_default() -= 1;
    }
    let lost: i64 = balance.values().filter(|&&count| count > 0).sum();
    let added: i64 = balance
        .values()
        .filter(|&&count| count < 0)
        .map(|count| -count)
        .sum();
    if lost > 0 || added > 0 {
        let columns = different_columns(right, given, &shared);
        problems.wrong.push(format!(
            "{} has {lost} rows of the truth less and {added} other rows; columns with other values: {}",
            right.name,
            columns.join(", ")
        ));
    }
}

fn cell(row: &[Option<String>], index: usize) -> Option<&str> {
    row.get(index).and_then(Option::as_deref)
}

/// The headers of the columns whose values, taken alone, are different.
fn different_columns(right: &Table, given: &Table, shared: &[(usize, usize)]) -> Vec<String> {
    let sorted = |table: &Table, index: usize| {
        let mut values: Vec<Option<String>> = table
            .rows
            .iter()
            .map(|row| cell(row, index).map(str::to_owned))
            .collect();
        values.sort_unstable();
        values
    };
    shared
        .iter()
        .filter(|&&(first, second)| sorted(right, first) != sorted(given, second))
        .filter_map(|&(first, _)| right.columns.get(first).map(|column| column.header.clone()))
        .collect()
}

/// The pairs of columns of a relation. Their order has no meaning.
fn pairs(relation: &Relation) -> Vec<(String, String)> {
    let columns = relation.columns.iter().cloned();
    let mut pairs: Vec<_> = columns.zip(relation.to_columns.iter().cloned()).collect();
    pairs.sort_unstable();
    pairs
}

/// Relations that are always true because others are, as pairs of columns with the name of the other table. A payment has
/// an instalment and an instalment has a grant, so the payment has a grant. A database can say it too, but it does not
/// have to.
fn implied(tables: &[Table], from: &Table) -> Vec<(Vec<(String, String)>, String)> {
    let mut found: Vec<_> = from
        .relations
        .iter()
        .map(|relation| (pairs(relation), relation.to_table.clone()))
        .collect();
    let mut next = 0;
    while let Some((known, through)) = found.get(next).cloned() {
        next += 1;
        let through = tables.iter().find(|table| table.name == through);
        for relation in through.iter().flat_map(|table| &table.relations) {
            let own = |there: &String| {
                let mut known = known.iter();
                Some(known.find(|(_, other)| other == there)?.0.clone())
            };
            let steps = pairs(relation).into_iter();
            let steps: Option<Vec<_>> = steps.map(|(from, to)| Some((own(&from)?, to))).collect();
            let Some(mut steps) = steps else {
                continue;
            };
            steps.sort_unstable();
            let one = (steps, relation.to_table.clone());
            if one.1 != from.name && !found.contains(&one) {
                found.push(one);
            }
        }
    }
    found
}

fn compare_structure(
    (right, all): (&Table, &[Table]),
    given: &Table,
    names: &BTreeMap<&str, &str>,
    problems: &mut Problems,
) {
    let sorted = |headers: &[String]| {
        let mut headers = headers.to_vec();
        headers.sort_unstable();
        headers
    };
    if !right.key.is_empty() && sorted(&right.key) != sorted(&given.key) {
        problems.missing.push(format!(
            "the key of {} is not {}",
            right.name,
            right.key.join(" + ")
        ));
    }
    let same = |one: &Relation, other: &Relation| {
        pairs(one) == pairs(other)
            && names.get(other.to_table.as_str()) == Some(&one.to_table.as_str())
    };
    for relation in &right.relations {
        if !given.relations.iter().any(|other| same(relation, other)) {
            problems.missing.push(format!(
                "{} has no relation to {}",
                right.name, relation.to_table
            ));
        }
    }
    let implied = implied(all, right);
    for relation in &given.relations {
        let to = names.get(relation.to_table.as_str());
        let pairs = pairs(relation);
        let mut implied = implied.iter();
        if !implied.any(|(known, table)| *known == pairs && to == Some(&table.as_str())) {
            problems.wrong.push(format!(
                "{} has a false relation with {}",
                right.name,
                relation.columns.join(" + ")
            ));
        }
    }
}

/// The answer of the person to a question of the app, or `None` when the truth does not expect this question. Then
/// the person accepts the first proposal.
#[must_use]
pub fn answer<'a>(truth: &'a Truth, asked: &Question) -> Option<&'a Question> {
    truth
        .questions
        .iter()
        .find(|known| subject(known) == subject(asked))
}

/// The cleaning of the truth for a suggestion of the app, or `None` when the person does not want it.
#[must_use]
pub fn wanted<'a>(truth: &'a Truth, offered: &Cleaning) -> Option<&'a Cleaning> {
    truth.cleaning.iter().find(|known| match (known, offered) {
        (Cleaning::Spaces { column }, Cleaning::Spaces { column: other })
        | (Cleaning::Spellings { column, .. }, Cleaning::Spellings { column: other, .. })
        | (Cleaning::FillDown { column }, Cleaning::FillDown { column: other }) => column == other,
        (
            Cleaning::DuplicatesByKey { columns, .. },
            Cleaning::DuplicatesByKey { columns: other, .. },
        )
        | (
            Cleaning::ColumnsIntoRows { columns, .. },
            Cleaning::ColumnsIntoRows { columns: other, .. },
        ) => columns == other,
        (Cleaning::ExactDuplicates {}, Cleaning::ExactDuplicates {})
        | (Cleaning::EmptyColumns {}, Cleaning::EmptyColumns {}) => true,
        _ => false,
    })
}

/// What a question is about, without its answer.
fn subject(question: &Question) -> (u8, &str, &str) {
    match question {
        Question::DateOrder { column, .. } => (0, column, ""),
        Question::DecimalMark { column, .. } => (1, column, ""),
        Question::MixedFormats { column, .. } => (2, column, ""),
        Question::MissingWord { column, word, .. } => (3, column, word),
        Question::YesNo { column, .. } => (4, column, ""),
        Question::HeaderRow { file, .. } => (5, file, ""),
        Question::HiddenRows { file, .. } => (6, file, ""),
        Question::Identifier { column, .. } => (7, column, ""),
        Question::SameTable { file, .. } => (8, file, ""),
        Question::Exception { column, key, .. } => (9, column, key),
        Question::NoPartner { column, .. } => (10, column, ""),
    }
}

/// The totals of many cases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Cases.
    pub cases: usize,
    /// Right without a question.
    pub right: usize,
    /// Right after answers.
    pub asked: usize,
    /// Right values with a missing key or relation.
    pub incomplete: usize,
    /// Refused without a true reason.
    pub refused: usize,
    /// Wrong in silence.
    pub wrong: usize,
    /// The wrong ones that had a question, about something else or with an answer that saves the wrong values.
    pub wrong_after_a_question: usize,
    /// The middle number of questions.
    pub questions: usize,
}

impl std::fmt::Display for Totals {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} cases, {} right, {} right after a question, {} incomplete, {} refused, {} wrong in silence ({} after a question), middle number of questions {}",
            self.cases,
            self.right,
            self.asked,
            self.incomplete,
            self.refused,
            self.wrong,
            self.wrong_after_a_question,
            self.questions
        )
    }
}

impl Totals {
    /// Adds the results.
    #[must_use]
    pub fn of(scores: &[Score]) -> Self {
        let count = |verdict: Verdict| {
            scores
                .iter()
                .filter(|score| score.verdict == verdict)
                .count()
        };
        let is_late =
            |score: &&Score| score.verdict == Verdict::WrongInSilence && score.questions > 0;
        let mut questions: Vec<usize> = scores.iter().map(|score| score.questions).collect();
        questions.sort_unstable();
        Self {
            cases: scores.len(),
            right: count(Verdict::Right),
            asked: count(Verdict::Asked),
            incomplete: count(Verdict::Incomplete),
            refused: count(Verdict::Refused),
            wrong: count(Verdict::WrongInSilence),
            wrong_after_a_question: scores.iter().filter(is_late).count(),
            questions: questions.get(questions.len() / 2).copied().unwrap_or(0),
        }
    }

    /// True when the totals pass a gate: nothing wrong in silence, 90% right or asked, `right` percent right without
    /// a question, and at most `questions` as the middle number of questions.
    #[must_use]
    pub const fn passes(&self, right: usize, questions: usize) -> bool {
        self.cases > 0
            && self.wrong == 0
            && (self.right + self.asked) * 100 >= self.cases * 90
            && self.right * 100 >= self.cases * right
            && self.questions <= questions
    }
}

#[cfg(test)]
mod tests;
