//! `datasmith answer`: shows the open question of a folder, and takes its answer.

use crate::job::{ANSWERS, Depth, Ended, Job, Part, QUESTION, Question, Stop};
use crate::output::{Exit, PartEnd, Report, waits};
use crate::text::{self, Line};
use crate::told::{Answer, Notice};
use ds_project::pipeline::{Pipeline, PipelineError};
use ds_recipe::copies::Language;
use ds_run::settle::settle;
use serde::{Deserialize, Serialize};

const COMMAND: &str = "answer";
/// The state file with the answers that changed the recipe of the folder since the last export.
pub const TAKEN: &str = "taken";
/// The most answers that the file keeps. The oldest ones go first.
const MOST_TAKEN: usize = 100;

/// An answer that changed the recipe of the folder. The app shows it before it takes the recipe in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Taken {
    /// The part that asked.
    pub part: Part,
    /// What it asked.
    pub notice: Notice,
    /// What the person said.
    pub answer: Answer,
}

fn only(exit: Exit, message: String) -> Report {
    Report {
        command: COMMAND,
        exit: exit.code(),
        message: Some(message),
        parts: Vec::new(),
    }
}

/// Shows the open question in a language. No word of an answer was given.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn show(pipeline: &Pipeline, language: Language) -> Result<Report, PipelineError> {
    let Some(question) = pipeline.read_state::<Question>(QUESTION)? else {
        let message = text::line(Line::NoQuestion, language).to_owned();
        return Ok(only(Exit::Done, message));
    };
    let recipe = pipeline.recipe()?;
    let exit = Exit::of_cause(question.notice.cause);
    let end = waits(question.part, question.notice, language);
    Ok(Report {
        command: COMMAND,
        exit: exit.code(),
        message: None,
        parts: vec![PartEnd::new(&recipe, question.part, end)],
    })
}

/// Takes the answer of the open question, and says in a language what happened. The command holds the lock of the
/// folder.
///
/// `seen` is the mark of the question that the person read. When the folder has another question now, the answer is
/// not used.
pub fn take(
    pipeline: &mut Pipeline,
    stop: &Stop,
    word: &str,
    seen: Option<&str>,
    language: Language,
) -> Report {
    match taken(pipeline, stop, word, seen, language) {
        Ok(report) => report,
        Err(error) => only(
            Exit::of_folder(&error),
            text::folder_problem_in(pipeline, &error, language),
        ),
    }
}

fn taken(
    pipeline: &mut Pipeline,
    stop: &Stop,
    word: &str,
    seen: Option<&str>,
    language: Language,
) -> Result<Report, PipelineError> {
    let Some(question) = pipeline.read_state::<Question>(QUESTION)? else {
        let message = text::line(Line::NoQuestion, language).to_owned();
        return Ok(only(Exit::Done, message));
    };
    // A run can put another question in the folder after the person read this one.
    if seen.is_some_and(|seen| seen != Question::mark(question.part, &question.notice)) {
        let mut report = show(pipeline, language)?;
        report.message = Some(text::line(Line::OtherQuestion, language).to_owned());
        return Ok(report);
    }
    let answer = Answer::of(word).filter(|answer| question.notice.answers.contains(answer));
    let Some(answer) = answer else {
        let mut report = show(pipeline, language)?;
        report.exit = Exit::Failed.code();
        report.message = Some(text::line(Line::NotAnAnswer, language).to_owned());
        return Ok(report);
    };
    // The files can be other ones now, so the question is asked again before its answer counts.
    let mut job = Job::open(pipeline, stop)?;
    let ended = job.part(question.part, Depth::Check);
    let same = match &ended {
        Ended::Waits(decision) => Notice::of(job.recipe(), decision) == question.notice,
        _ => false,
    };
    if !same {
        let last = (question.part, ended);
        job.keep_question(Some(&last))?;
        let (part, ended) = last;
        return Ok(Report {
            command: COMMAND,
            exit: Exit::of(&ended).code(),
            message: Some(text::line(Line::OtherQuestion, language).to_owned()),
            parts: vec![PartEnd::of(pipeline, job.recipe(), part, &ended, language)],
        });
    }
    let Ended::Waits(decision) = ended else {
        return Err(PipelineError::Storage);
    };
    let mut accepted = job.accepted.clone();
    let before = job.recipe().clone();
    drop(job);
    let is_taken = match answer {
        Answer::Accept => accepted.accept(&decision),
        Answer::Without => accepted.leave_out(&decision),
        Answer::Yes | Answer::No => {
            let mut recipe = before.clone();
            let is_settled = settle(&mut recipe, &decision, answer == Answer::Yes).is_ok();
            if is_settled {
                accepted.forget(&before, &recipe);
                pipeline.change_recipe(&recipe)?;
                let mut taken: Vec<Taken> = pipeline.read_state(TAKEN)?.unwrap_or_default();
                taken.push(Taken {
                    part: question.part,
                    notice: question.notice.clone(),
                    answer,
                });
                let old = taken.len().saturating_sub(MOST_TAKEN);
                pipeline.write_state(TAKEN, &taken.split_off(old))?;
            }
            is_settled
        }
    };
    if !is_taken {
        let message = text::line(Line::NeedsApp, language).to_owned();
        return Ok(only(Exit::Failed, message));
    }
    pipeline.write_state(ANSWERS, &accepted)?;
    pipeline.remove_state(QUESTION)?;
    let message = text::line(Line::Answered, language).to_owned();
    Ok(only(Exit::Done, message))
}
