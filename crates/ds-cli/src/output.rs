//! The result of a command, as text for a person or as JSON for a program. It never has a value of the data.

use crate::job::{Ended, Part, Question, Refused};
use crate::text::{self, Line};
use crate::told::{Answer, IN_FOLDER, Notice, clean};
use ds_project::pipeline::{Pipeline, PipelineError};
use ds_project::runs::Cause;
use ds_recipe::copies::Language;
use ds_recipe::ids::TableId;
use ds_recipe::recipe::Recipe;
use serde::Serialize;
use std::fmt::Write;

/// How a command ended, as the system sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Saved, or nothing was new.
    Done,
    /// Something failed, or the work was stopped.
    Failed,
    /// A person must decide. The part that stopped did not change.
    Decide,
    /// A rule of the project stopped the work. The part that stopped did not change.
    Rule,
}

impl Exit {
    /// The code for the system.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::Failed => 1,
            Self::Decide => 2,
            Self::Rule => 3,
        }
    }

    /// The code of a question: a rule of the project that rows break, or something that a person decides.
    #[must_use]
    pub const fn of_cause(cause: Cause) -> Self {
        match cause {
            Cause::Misfits | Cause::Rule | Cause::Key | Cause::Tables => Self::Rule,
            _ => Self::Decide,
        }
    }

    /// The code of a folder that cannot be used. A person must change the settings when a place or a secret is
    /// missing.
    #[must_use]
    pub const fn of_folder(error: &PipelineError) -> Self {
        match error {
            PipelineError::NoPlace(_)
            | PipelineError::Place(_)
            | PipelineError::NoSecret(_)
            | PipelineError::NotASecret(_)
            | PipelineError::Readable(_)
            | PipelineError::OtherKey(_)
            | PipelineError::NoFolder(_) => Self::Decide,
            _ => Self::Failed,
        }
    }

    /// The code of a part.
    #[must_use]
    pub fn of(ended: &Ended) -> Self {
        match ended {
            Ended::Saved(_)
            | Ended::Ready(_)
            | Ended::NothingNew
            | Ended::Copied(_)
            | Ended::WouldCopy(_) => Self::Done,
            Ended::Waits(decision) => Self::of_cause(decision.cause()),
            Ended::Refused(Refused::Original | Refused::Shared) => Self::Decide,
            Ended::Refused(_) => Self::Rule,
            Ended::Folder(error) => Self::of_folder(error),
            Ended::Failed(_) | Ended::Stopped => Self::Failed,
        }
    }
}

/// The rows of a table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    /// The name of the table.
    pub table: String,
    /// The rows that the table has.
    pub rows: u64,
    /// The rows that the files gave.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read: Option<u64>,
    /// The rows that joined another row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joined: Option<u64>,
    /// The rows that a step removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<u64>,
    /// The rows that were set aside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_aside: Option<u64>,
}

/// An answer that the terminal can give.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    /// The word for `datasmith answer`.
    pub word: &'static str,
    /// What it does.
    pub text: &'static str,
}

/// How a part ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum End {
    /// The destination has the tables.
    Saved {
        /// The rows of each table.
        tables: Vec<Rows>,
    },
    /// A run would save these tables.
    Ready {
        /// The rows of each table.
        tables: Vec<Rows>,
    },
    /// The destination has these files already.
    NothingNew,
    /// A person must decide.
    Waits {
        /// The mark of the question, for an answer that counts only for this question.
        mark: String,
        /// The question, with names and counts.
        question: Box<Notice>,
        /// The question as a sentence.
        text: String,
        /// The answers that the terminal can give.
        answers: Vec<Choice>,
    },
    /// A protected copy must not be written like this.
    Refused {
        /// Why, as a word of the program.
        reason: &'static str,
        /// Why, as a sentence.
        text: String,
    },
    /// The work failed.
    Failed {
        /// The group of the problem.
        cause: Cause,
        /// The problem as a sentence.
        text: String,
        /// The problem in the words of the program.
        detail: String,
    },
    /// The folder cannot be used.
    Folder {
        /// The problem as a sentence.
        text: String,
    },
    /// A person or the system stopped the work.
    Stopped {
        /// What that means.
        text: String,
    },
}

/// A part of a run and its end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartEnd {
    /// `destination` or `copy`.
    pub part: &'static str,
    /// The name of the protected copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
    /// How it ended.
    #[serde(flatten)]
    pub end: End,
}

/// The result of a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The command.
    pub command: &'static str,
    /// The exit code.
    pub exit: u8,
    /// A sentence about the whole command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The parts in the order of the run. The last one gives the exit code.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartEnd>,
}

fn table_name(recipe: &Recipe, id: TableId) -> String {
    let mut tables = recipe.tables.iter();
    let table = tables.find(|table| table.id == id);
    table.map_or_else(|| id.to_string(), |table| clean(&table.name))
}

/// The question of a notice, with its sentence and its answers.
#[must_use]
pub fn waits(part: Part, notice: Notice, language: Language) -> End {
    let in_folder = notice.details.iter().any(|detail| detail == IN_FOLDER);
    let choice = |answer: &Answer| Choice {
        word: answer.word(),
        text: text::answer(notice.kind, in_folder, *answer, language),
    };
    End::Waits {
        mark: Question::mark(part, &notice),
        text: text::question(&notice, language),
        answers: notice.answers.iter().map(choice).collect(),
        question: Box::new(notice),
    }
}

const fn reason(refused: Refused) -> &'static str {
    match refused {
        Refused::Blocks(_) => "blocks",
        Refused::NotAccepted => "notAccepted",
        Refused::Worse => "worse",
        Refused::Original => "original",
        Refused::Shared => "shared",
    }
}

impl PartEnd {
    /// Describes the end of a part with the names of the recipe.
    #[must_use]
    pub fn of(
        pipeline: &Pipeline,
        recipe: &Recipe,
        part: Part,
        ended: &Ended,
        language: Language,
    ) -> Self {
        let counted = |tables: &[(TableId, ds_run::tables::Count)]| {
            let rows = tables.iter().map(|(table, count)| Rows {
                table: table_name(recipe, *table),
                rows: count.rows,
                read: Some(count.read),
                joined: Some(count.joined),
                removed: Some(count.removed),
                set_aside: Some(count.set_aside),
            });
            rows.collect()
        };
        let copied = |tables: &[(TableId, u64)]| {
            let rows = tables.iter().map(|(table, rows)| Rows {
                table: table_name(recipe, *table),
                rows: *rows,
                read: None,
                joined: None,
                removed: None,
                set_aside: None,
            });
            rows.collect()
        };
        let end = match ended {
            Ended::Saved(tables) => End::Saved {
                tables: counted(tables),
            },
            Ended::Ready(tables) => End::Ready {
                tables: counted(tables),
            },
            Ended::NothingNew => End::NothingNew,
            Ended::Copied(tables) => End::Saved {
                tables: copied(tables),
            },
            Ended::WouldCopy(tables) => End::Ready {
                tables: copied(tables),
            },
            Ended::Waits(decision) => waits(part, Notice::of(recipe, decision), language),
            Ended::Refused(refused) => End::Refused {
                reason: reason(*refused),
                text: text::refused(*refused, language),
            },
            Ended::Failed(error) => {
                let cause = ds_run::save::cause(*error);
                End::Failed {
                    cause,
                    text: text::failure(cause, language).to_owned(),
                    detail: error.to_string(),
                }
            }
            Ended::Folder(error) => End::Folder {
                text: text::folder_problem_in(pipeline, error, language),
            },
            Ended::Stopped => End::Stopped {
                text: text::line(Line::Stopped, language).to_owned(),
            },
        };
        Self::new(recipe, part, end)
    }

    /// A part with the name of its copy.
    #[must_use]
    pub fn new(recipe: &Recipe, part: Part, end: End) -> Self {
        let copy = match part {
            Part::Destination => None,
            Part::Copy(id) => {
                let mut copies = recipe.copies.iter();
                let copy = copies.find(|copy| copy.id == id);
                Some(copy.map_or_else(|| id.to_string(), |copy| clean(&copy.name)))
            }
        };
        Self {
            part: if copy.is_some() {
                "copy"
            } else {
                "destination"
            },
            copy,
            end,
        }
    }
}

impl Report {
    /// The result as JSON, in one line.
    #[must_use]
    pub fn json(&self) -> String {
        // The parts are plain texts and numbers, which always become JSON.
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The result as text for a person.
    #[must_use]
    pub fn text(&self, language: Language) -> String {
        let mut text = String::new();
        for part in &self.parts {
            let name = match &part.copy {
                Some(name) => text::copy(name, language),
                None => text::line(Line::Destination, language).to_owned(),
            };
            let word = text::line(
                match part.end {
                    End::Saved { .. } => Line::Saved,
                    End::Ready { .. } => Line::Ready,
                    End::NothingNew => Line::NothingNew,
                    End::Waits { .. } => Line::Waits,
                    End::Refused { .. } => Line::Refused,
                    End::Failed { .. } => Line::Failed,
                    End::Folder { .. } => Line::CannotStart,
                    End::Stopped { .. } => Line::StoppedShort,
                },
                language,
            );
            let _ = writeln!(text, "{name}: {word}");
            match &part.end {
                End::Saved { tables } | End::Ready { tables } => {
                    for table in tables {
                        let rows = text::rows(table.rows, language);
                        let aside = table.set_aside.filter(|count| *count > 0);
                        let aside = aside.map_or_else(String::new, |count| {
                            format!(" ({})", text::set_aside(count, language))
                        });
                        let _ = writeln!(text, "  {}: {rows}{aside}", table.table);
                    }
                }
                End::NothingNew => {}
                End::Waits {
                    text: sentence,
                    answers,
                    ..
                } => {
                    let _ = writeln!(text, "  {sentence}");
                    if answers.is_empty() {
                        let _ = writeln!(text, "  {}", text::line(Line::NeedsApp, language));
                    } else {
                        let _ = writeln!(text, "  {}", text::line(Line::Answers, language));
                    }
                    for answer in answers {
                        let _ = writeln!(
                            text,
                            "    {} answer {:<9} {}",
                            text::PROGRAM,
                            answer.word,
                            answer.text
                        );
                    }
                    if !answers.is_empty() {
                        let _ = writeln!(text, "  {}", text::line(Line::NoneRight, language));
                    }
                }
                End::Refused { text: sentence, .. }
                | End::Failed { text: sentence, .. }
                | End::Folder { text: sentence }
                | End::Stopped { text: sentence } => {
                    let _ = writeln!(text, "  {sentence}");
                }
            }
        }
        if let Some(message) = &self.message {
            let _ = writeln!(text, "{message}");
        }
        text
    }
}
