//! `datasmith answer`: shows the open question of a folder, and takes its answer.

use crate::job::{ANSWERS, Depth, Ended, Job, QUESTION, Question, Stop};
use crate::output::{Exit, PartEnd, Report, waits};
use crate::text::{self, Line};
use crate::told::{Answer, Notice};
use ds_project::pipeline::{Pipeline, PipelineError};
use ds_recipe::copies::Language;
use ds_run::settle::settle;

const COMMAND: &str = "answer";

fn only(exit: Exit, message: String) -> Report {
    Report {
        command: COMMAND,
        exit: exit.code(),
        message: Some(message),
        parts: Vec::new(),
    }
}

fn folder(error: &PipelineError, language: Language) -> Report {
    only(
        Exit::of_folder(error),
        text::folder_problem(error, language),
    )
}

/// Shows the open question. No word of an answer was given.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn show(pipeline: &Pipeline) -> Result<Report, PipelineError> {
    let language = pipeline.language();
    let Some(question) = pipeline.read_state::<Question>(QUESTION)? else {
        let message = text::line(Line::NoQuestion, language).to_owned();
        return Ok(only(Exit::Done, message));
    };
    let recipe = pipeline.recipe()?;
    let exit = Exit::of_cause(question.notice.cause);
    let end = waits(question.notice, language);
    Ok(Report {
        command: COMMAND,
        exit: exit.code(),
        message: None,
        parts: vec![PartEnd::new(&recipe, question.part, end)],
    })
}

/// Takes the answer of the open question. The command holds the lock of the folder.
pub fn take(pipeline: &mut Pipeline, stop: &Stop, word: &str) -> Report {
    let language = pipeline.language();
    match taken(pipeline, stop, word) {
        Ok(report) => report,
        Err(error) => folder(&error, language),
    }
}

fn taken(pipeline: &mut Pipeline, stop: &Stop, word: &str) -> Result<Report, PipelineError> {
    let language = pipeline.language();
    let Some(question) = pipeline.read_state::<Question>(QUESTION)? else {
        let message = text::line(Line::NoQuestion, language).to_owned();
        return Ok(only(Exit::Done, message));
    };
    let answer = Answer::of(word).filter(|answer| question.notice.answers.contains(answer));
    let Some(answer) = answer else {
        let mut report = show(pipeline)?;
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
            parts: vec![PartEnd::of(job.recipe(), part, &ended, language)],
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
