//! The folder that runs a project without the app: its export, its secrets, and the way back of its question.
//!
//! The folder is the one of `ds_project::pipeline`, and the sentences about it are the ones of the command
//! `datasmith`, so the app and the terminal say the same.

use crate::destination::written;
use crate::saving::{RunView, run_view};
use crate::schedule;
use crate::session::State;
use crate::view::Language;
use crate::{App, Problem};
use ds_cli::answer::{TAKEN, Taken};
use ds_cli::guide;
use ds_cli::job::{Part, QUESTION, Question, Stop};
use ds_cli::output::waits;
use ds_cli::text::{self, Line};
use ds_project::pipeline::{
    Content, Export, Extra, MANIFEST, Pipeline, PipelineError, Secret, Thing, export, kept_key,
};
use ds_project::project::ProjectError;
use ds_project::runs::{Outcome, Runs};
use ds_project::schedule::{Name, Plan, ScheduleError, Scheduler};
use ds_recipe::ids::{CopyId, KeyId};
use ds_recipe::place::Place;
use ds_recipe::private::Private;
use ds_recipe::recipe::Recipe;
use ds_recipe::schedule::Start;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The runs of the folder that the view shows.
const SHOWN_RUNS: usize = 20;

/// The runs of the app that an export looks at, to know when the app saved the last time.
const LAST_RUNS: usize = 50;

/// The language of the sentences.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PipelineInput {
    /// The language of the person.
    pub language: Language,
}

/// Which recipe stays, when the folder has an answer and the project changed too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PipelineSide {
    /// The recipe of the folder. The changes of the app since the export go away, and can come back with undo.
    Folder,
    /// The recipe of the app. The answer of the folder goes away, and the folder asks again.
    App,
}

/// An export.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ExportPipelineInput {
    /// The folder. Without it, the folder of the last export.
    pub path: Option<PathBuf>,
    /// The language of the person. A new folder speaks it.
    pub language: Language,
    /// Which recipe stays, when both changed.
    pub keep: Option<PipelineSide>,
}

/// An answer to the open question of the folder.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PipelineAnswerInput {
    /// The word of the answer, one of the list of the question.
    pub word: String,
    /// The mark of the question that the person saw. Another question does not get this answer.
    pub question: String,
    /// The language of the person.
    pub language: Language,
}

/// How the folder and the project stand to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PipelineState {
    /// The project has no folder.
    None,
    /// The folder is not there any more, or has no pipeline.
    Gone,
    /// The folder cannot be used. The view has the sentence.
    Problem,
    /// The folder has the project as it is now.
    Current,
    /// The project changed after the export.
    Behind,
    /// The folder has an answer that the project does not have. The next export takes it in first.
    Answered,
    /// The folder has an answer, and the project changed too. A person chooses which one stays.
    Both,
}

/// Whose secret it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SecretOf {
    /// A source on a server.
    Source,
    /// The database of the project.
    Destination,
    /// A protected copy.
    Copy,
}

/// What a run finds where the settings name a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SecretState {
    /// The secret is there.
    Ready,
    /// Nothing is there.
    Missing,
    /// Other users of the computer can read the file.
    Readable,
    /// The file is not a password or a key.
    Wrong,
    /// The key is not the one of the app, so the same person would get other codes.
    Other,
}

/// A password or a key that the folder needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct SecretView {
    /// Whose secret it is.
    pub of: SecretOf,
    /// The name of the source or of the copy.
    pub name: Option<String>,
    /// True for the key of a copy, false for a password.
    pub is_key: bool,
    /// Its file, as the settings name it.
    pub file: Option<String>,
    /// Its variable of the environment, when the settings name one.
    pub variable: Option<String>,
    /// What a run finds.
    pub state: SecretState,
    /// True when the app has the secret, and can write it into the file.
    pub can_write: bool,
}

/// An answer that a question can get.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChoiceView {
    /// The word for the command.
    pub word: String,
    /// What it does.
    pub text: String,
}

/// The open question of the folder. It has names and counts, never a value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    /// The protected copy that asked, or nothing for the database.
    pub copy: Option<String>,
    /// The mark of the question. The answer sends it back.
    pub mark: String,
    /// The question.
    pub text: String,
    /// Its answers. A question without them needs a change of the project, and a new export.
    pub answers: Vec<ChoiceView>,
}

/// An answer of the terminal that changed the recipe of the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TakenView {
    /// The question.
    pub text: String,
    /// What the person said.
    pub answer: String,
}

/// The folder that runs the project without the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PipelineView {
    /// The folder, as a person writes it.
    pub folder: Option<String>,
    /// How it stands to the project.
    pub state: PipelineState,
    /// Why the folder cannot be used, or why the last action did not work.
    pub problem: Option<String>,
    /// What the last answer did.
    pub said: Option<String>,
    /// The passwords and keys that the settings name.
    pub secrets: Vec<SecretView>,
    /// The open question.
    pub question: Option<QuestionView>,
    /// Where the window for a new folder starts: beside the database when it is a file.
    pub proposed: String,
    /// The answers of the terminal that the project does not have yet.
    pub taken: Vec<TakenView>,
    /// The name of the page of instructions in the folder.
    pub page: Option<String>,
    /// The last runs of the folder, with the newest first. They also happen while the app is closed.
    pub runs: Vec<FolderRunView>,
}

/// A run of the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct FolderRunView {
    /// The protected copy that the run made, or nothing for the database.
    pub copy: Option<String>,
    /// The run.
    pub run: RunView,
}

/// Why an action on the folder did not work.
enum Failed {
    /// Something of the project.
    App(Problem),
    /// Something of the folder.
    Folder(PipelineError),
    /// A short sentence says it.
    Line(Line),
    /// The system did not take the schedule for the folder.
    Schedule(ScheduleError),
    /// A person must choose a side first. It is no problem.
    Choose,
}

impl From<Problem> for Failed {
    fn from(problem: Problem) -> Self {
        Self::App(problem)
    }
}

impl From<ProjectError> for Failed {
    fn from(error: ProjectError) -> Self {
        Self::App(error.into())
    }
}

impl From<PipelineError> for Failed {
    fn from(error: PipelineError) -> Self {
        Self::Folder(error)
    }
}

impl Failed {
    /// The sentence for the person, or the problem of the app.
    fn said(self, language: Language) -> Result<Option<String>, Problem> {
        let language = language.into();
        match self {
            Self::App(problem) => Err(problem),
            Self::Folder(error) => Ok(Some(text::folder_problem(&error, language))),
            Self::Line(line) => Ok(Some(text::line(line, language).to_owned())),
            Self::Schedule(error) => {
                let line = schedule::line(&error).ok_or(Problem::Request)?;
                Ok(Some(text::line(line, language).to_owned()))
            }
            Self::Choose => Ok(None),
        }
    }
}

fn name_of(recipe: &Recipe, thing: Thing) -> (SecretOf, Option<String>) {
    match thing {
        Thing::Source(id) => {
            let source = recipe.sources.iter().find(|source| source.id == id);
            (SecretOf::Source, source.map(|source| source.name.clone()))
        }
        Thing::Destination => (SecretOf::Destination, None),
        Thing::Copy(id) => {
            let copy = recipe.copies.iter().find(|copy| copy.id == id);
            (SecretOf::Copy, copy.map(|copy| copy.name.clone()))
        }
    }
}

/// The key of the app for a copy of the folder.
fn key_of(state: &State, thing: Thing) -> Result<Option<ds_protect::key::Key>, ProjectError> {
    let Thing::Copy(id) = thing else {
        return Ok(None);
    };
    let mut copies = state.snapshot.recipe.copies.iter();
    let key = copies.find(|copy| copy.id == id);
    let Some(key) = key.and_then(|copy| kept_key(copy.key)) else {
        return Ok(None);
    };
    Ok(state.vault.read(key)?.map(|kept| kept.key))
}

/// The password of the app for a server of the folder. The app only has it when the folder goes to the same server.
fn password_of(
    state: &State,
    pipeline: &Pipeline,
    thing: Thing,
) -> Result<Option<String>, ProjectError> {
    let private: &Private = &state.snapshot.private;
    let ours = match thing {
        Thing::Source(id) => private.places.get(&id),
        Thing::Destination => private.destination.as_ref(),
        Thing::Copy(id) => private.copies.get(&id),
    };
    let settings = pipeline.settings();
    let theirs = match thing {
        Thing::Source(id) => settings.sources.get(&id),
        Thing::Destination => settings.destination.as_ref(),
        Thing::Copy(id) => settings.copies.get(&id),
    };
    let theirs = theirs.and_then(|entry| entry.place(pipeline.folder()));
    match (ours.and_then(Place::server), theirs.as_ref()) {
        (Some(server), Some(Place::Server(other))) if server == other => state.secrets.read(server),
        _ => Ok(None),
    }
}

fn secret_view(
    state: &State,
    pipeline: &Pipeline,
    secret: &Secret,
) -> Result<SecretView, ProjectError> {
    let (of, name) = name_of(&state.snapshot.recipe, secret.thing);
    let mut found = match secret.problem {
        None => SecretState::Ready,
        Some(PipelineError::Readable(_)) => SecretState::Readable,
        Some(PipelineError::NotASecret(_)) => SecretState::Wrong,
        Some(PipelineError::OtherKey(_)) => SecretState::Other,
        Some(_) => SecretState::Missing,
    };
    let has = if secret.is_key {
        let ours = key_of(state, secret.thing)?;
        let theirs = match secret.thing {
            Thing::Copy(copy) if found == SecretState::Ready => pipeline.key(copy).ok(),
            _ => None,
        };
        if let (Some(ours), Some(theirs)) = (&ours, &theirs)
            && ours.reveal() != theirs.reveal()
        {
            found = SecretState::Other;
        }
        ours.is_some()
    } else {
        password_of(state, pipeline, secret.thing)?.is_some()
    };
    Ok(SecretView {
        of,
        name,
        is_key: secret.is_key,
        file: secret
            .file
            .as_ref()
            .map(|file| file.to_string_lossy().into_owned()),
        variable: secret.variable.clone(),
        state: found,
        can_write: has && secret.file.is_some() && found != SecretState::Ready,
    })
}

fn copy_name(recipe: &Recipe, part: Part) -> Option<String> {
    match part {
        Part::Destination => None,
        Part::Copy(id) => name_of(recipe, Thing::Copy(id)).1,
    }
}

/// What the folder says, read from its files.
fn read(
    state: &State,
    folder: &Path,
    language: Language,
    view: &mut PipelineView,
) -> Result<(), Failed> {
    let pipeline = Pipeline::open(folder)?;
    let recipe = &state.snapshot.recipe;
    if pipeline.manifest().project != recipe.id {
        return Err(PipelineError::OtherProject.into());
    }
    let is_answered = pipeline.is_answered()?;
    view.state = match (is_answered, pipeline.has_export_of(recipe)) {
        (false, true) => PipelineState::Current,
        (false, false) => PipelineState::Behind,
        (true, true) => PipelineState::Answered,
        (true, false) => PipelineState::Both,
    };
    view.page = Some(guide::page_name(pipeline.language()).to_owned());
    for secret in pipeline.secrets() {
        view.secrets.push(secret_view(state, &pipeline, &secret)?);
    }
    let theirs = pipeline.recipe()?;
    let said = |notice, part| {
        let ds_cli::output::End::Waits { text, answers, .. } = waits(part, notice, language.into())
        else {
            return None;
        };
        Some((copy_name(&theirs, part), text, answers))
    };
    let question = pipeline.read_state::<Question>(QUESTION)?;
    let mark = question
        .as_ref()
        .map(|question| Question::mark(question.part, &question.notice));
    if let Some(question) = question
        && let Some(mark) = mark
        && let Some((copy, text, answers)) = said(question.notice, question.part)
    {
        let answers = answers.iter().map(|choice| ChoiceView {
            word: choice.word.to_owned(),
            text: choice.text.to_owned(),
        });
        view.question = Some(QuestionView {
            copy,
            mark,
            text,
            answers: answers.collect(),
        });
    }
    let taken: Vec<Taken> = pipeline.read_state(TAKEN)?.unwrap_or_default();
    for taken in taken {
        let word = taken.answer.word();
        if let Some((_, text, answers)) = said(taken.notice, taken.part) {
            let answer = answers.iter().find(|choice| choice.word == word);
            view.taken.push(TakenView {
                text,
                answer: answer.map_or(word, |choice| choice.text).to_owned(),
            });
        }
    }
    let mut runs = Vec::new();
    for (_, record) in pipeline.runs().last(SHOWN_RUNS)? {
        runs.push((None, record));
    }
    for copy in &theirs.copies {
        for (_, record) in pipeline.runs_of(copy.id).last(SHOWN_RUNS)? {
            runs.push((Some(copy.name.clone()), record));
        }
    }
    runs.sort_by_key(|(_, record)| std::cmp::Reverse(record.started));
    runs.truncate(SHOWN_RUNS);
    view.runs
        .extend(runs.into_iter().map(|(copy, record)| FolderRunView {
            copy,
            run: run_view(record, &theirs),
        }));
    Ok(())
}

/// Gives the schedule of the project its new folder, when the system has the schedule. It still names the old
/// folder, and two folders must not write the same database.
fn move_schedule(
    scheduler: &dyn Scheduler,
    name: &Name,
    plan: Result<Plan, ScheduleError>,
) -> Result<(), ScheduleError> {
    if !matches!(scheduler.is_there(name), Ok(true)) {
        return Ok(());
    }
    let installed = plan.and_then(|plan| scheduler.install(&plan));
    if installed.is_err() {
        // The view then says that the schedule is lost, and the person can install it again.
        scheduler.remove(name)?;
    }
    installed
}

/// The view of the folder. A sentence that an action gave comes first.
/// A place for a new folder. A person can choose another one.
fn proposed(state: &State) -> String {
    const WORD: &str = "pipeline";
    let Some(Place::File(file)) = &state.snapshot.private.destination else {
        return WORD.to_owned();
    };
    let name = file.file_stem().map_or_else(
        || WORD.to_owned(),
        |stem| format!("{}-{WORD}", stem.to_string_lossy()),
    );
    written(&Place::File(file.with_file_name(name)))
}

fn view(
    state: &State,
    language: Language,
    problem: Option<String>,
    said: Option<String>,
) -> Result<PipelineView, Problem> {
    let folder = state.snapshot.private.pipeline.clone();
    let mut view = PipelineView {
        folder: folder.clone().map(|folder| written(&folder.into())),
        state: PipelineState::None,
        problem,
        said,
        proposed: proposed(state),
        secrets: Vec::new(),
        question: None,
        taken: Vec::new(),
        page: None,
        runs: Vec::new(),
    };
    let Some(folder) = folder else {
        return Ok(view);
    };
    if !folder.join(MANIFEST).is_file() {
        view.state = PipelineState::Gone;
        return Ok(view);
    }
    if let Err(failed) = read(state, &folder, language, &mut view) {
        let sentence = failed.said(language)?;
        view.state = PipelineState::Problem;
        view.problem = view.problem.or(sentence);
        view.secrets.clear();
        view.question = None;
        view.taken.clear();
        view.runs.clear();
    }
    Ok(view)
}

/// The copies that each kept key of the project has, and the mark of the key of each copy.
type Keys = (BTreeMap<KeyId, u64>, BTreeMap<CopyId, String>);

fn keys_of(state: &State) -> Result<Keys, ProjectError> {
    let (mut keys, mut marks) = (BTreeMap::new(), BTreeMap::new());
    for copy in &state.snapshot.recipe.copies {
        if let Some(id) = kept_key(copy.key)
            && let Some(kept) = state.vault.read(id)?
        {
            keys.insert(id, kept.copies);
            marks.insert(copy.id, kept.key.mark());
        }
    }
    Ok((keys, marks))
}

/// The page of instructions of a folder, with the files that its settings name.
fn page(pipeline: &Pipeline, recipe: &Recipe, schedule: Option<&Plan>) -> String {
    let secrets = pipeline.secrets();
    let secrets = secrets.iter().filter_map(|secret| {
        let file = secret.file.as_ref()?;
        let (of, name) = name_of(recipe, secret.thing);
        let of = match (of, name) {
            (_, Some(name)) => name,
            (_, None) => recipe.name.clone(),
        };
        Some(guide::Secret {
            of,
            file: file.to_string_lossy().into_owned(),
            is_key: secret.is_key,
        })
    });
    let facts = guide::Facts {
        project: recipe.name.clone(),
        secrets: secrets.collect(),
        schedule: schedule.map(|plan| guide::Schedule {
            name: plan.name().text().to_owned(),
            is_windows: cfg!(windows),
            is_watch: plan.start() == Start::NewFile,
        }),
    };
    guide::page(pipeline.language(), &facts)
}

/// The moment of the last save of the app, and the lists of its runs: of the database, and of each copy.
type OfApp = (Option<Timestamp>, Vec<(Option<CopyId>, Runs)>);

fn of_app(state: &State) -> Result<OfApp, ProjectError> {
    let runs = state.project.runs().last(LAST_RUNS)?;
    let mut saved = runs
        .iter()
        .filter(|(_, record)| matches!(record.outcome, Outcome::Saved | Outcome::NothingNew));
    let copies = state.snapshot.recipe.copies.iter();
    let copies = copies.map(|copy| (Some(copy.id), state.project.runs_of(copy.id)));
    let lists = std::iter::once((None, state.project.runs())).chain(copies);
    Ok((saved.find_map(|(_, record)| record.ended), lists.collect()))
}

/// Takes in what the runs of a folder of this project know.
fn learn(state: &mut State, pipeline: &Pipeline) -> Result<(), Failed> {
    let (saved, runs) = of_app(state)?;
    let mut private = (*state.snapshot.private).clone();
    if pipeline.teach(&mut private, saved, &runs)? {
        state.project.change_private(|own| *own = private)?;
        state.refresh_private();
    }
    Ok(())
}

/// Takes in what the runs of the folder of the project know, before the app works on the same database or the same
/// copy.
///
/// Without a folder, or with one that cannot be read, the app knows what it knew. It then asks before it writes
/// over the work of a run that it does not know, so nothing is lost without a question.
pub(crate) fn follow(state: &mut State) {
    let Some(folder) = state.snapshot.private.pipeline.clone() else {
        return;
    };
    if !folder.join(MANIFEST).is_file() {
        return;
    }
    let Ok(pipeline) = Pipeline::open(&folder) else {
        return;
    };
    if pipeline.manifest().project == state.snapshot.recipe.id {
        // The question of the save says what the app could not learn.
        let _ = learn(state, &pipeline);
    }
}

/// Writes or renews the folder. An answer of the folder that the project does not have comes in first.
fn export_to(
    state: &mut State,
    scheduler: &dyn Scheduler,
    program: Option<&Path>,
    folder: &Path,
    input: &ExportPipelineInput,
) -> Result<(), Failed> {
    let program = program.filter(|program| program.is_file());
    let program = program.ok_or(Failed::Line(Line::NoProgram))?;
    let mut replaces_answer = false;
    let mut is_same = false;
    if folder.join(MANIFEST).is_file() {
        let before = Pipeline::open(folder)?;
        if before.manifest().project != state.snapshot.recipe.id {
            return Err(PipelineError::OtherProject.into());
        }
        if before.is_answered()? {
            let side = match (before.has_export_of(&state.snapshot.recipe), input.keep) {
                (true, _) => PipelineSide::Folder,
                (false, Some(side)) => side,
                (false, None) => return Err(Failed::Choose),
            };
            if side == PipelineSide::Folder {
                let theirs = before.recipe()?;
                state.change(|recipe, _| {
                    *recipe = theirs;
                    Ok(())
                })?;
            }
            replaces_answer = true;
        }
        is_same = before.recipe()? == *state.snapshot.recipe;
        learn(state, &before)?;
    }
    let (keys, marks) = keys_of(state)?;
    let (saved, of_app) = of_app(state)?;
    let mut extras = vec![
        Extra {
            name: guide::PROGRAM,
            content: Content::Copy(program),
            starts: true,
        },
        Extra {
            name: guide::RUN_SH,
            content: Content::Text(guide::RUN_SH_TEXT),
            starts: true,
        },
        Extra {
            name: guide::RUN_CMD,
            content: Content::Text(guide::RUN_CMD_TEXT),
            starts: false,
        },
    ];
    // The image is for Linux, so only a program for Linux can be in it.
    if cfg!(target_os = "linux") {
        extras.push(Extra {
            name: guide::CONTAINER,
            content: Content::Text(guide::CONTAINER_TEXT),
            starts: false,
        });
    }
    let recipe = state.snapshot.recipe.clone();

    let pipeline = export(
        folder,
        &Export {
            recipe: &recipe,
            private: &state.snapshot.private,
            language: input.language.into(),
            version: env!("CARGO_PKG_VERSION"),
            keys: &keys,
            marks: &marks,
            saved,
            runs: &of_app,
            replaces_answer,
            extras: &extras,
        },
    )?;
    let start = state.snapshot.private.schedule;
    // A folder whose path a file of the system cannot name has no files of a schedule.
    let plan = schedule::plan(state, start.unwrap_or(Start::USUAL), folder);
    if let Ok(plan) = &plan {
        schedule::write_ready(&pipeline, plan)?;
    }
    let page = page(&pipeline, &recipe, plan.as_ref().ok());
    pipeline.add(&Extra {
        name: guide::page_name(pipeline.language()),
        content: Content::Text(&page),
        starts: false,
    })?;
    // The project has these answers now, or the person chose to leave them.
    pipeline.remove_state(TAKEN)?;
    if !is_same {
        // A question about another recipe is not a question about this one. The next check asks again.
        pipeline.remove_state(QUESTION)?;
    }
    if state.snapshot.private.pipeline.as_deref() != Some(folder) {
        let folder = folder.to_owned();
        state
            .project
            .change_private(|private| private.pipeline = Some(folder))?;
        state.refresh_private();
        if start.is_some() {
            move_schedule(scheduler, &schedule::name(state), plan).map_err(Failed::Schedule)?;
        }
    }
    Ok(())
}

/// Writes the passwords and keys that the app has into the files that the settings name.
fn put_secrets(state: &State, folder: &Path) -> Result<(), Failed> {
    let pipeline = Pipeline::open(folder)?;
    if pipeline.manifest().project != state.snapshot.recipe.id {
        return Err(PipelineError::OtherProject.into());
    }
    let mut is_complete = true;
    for secret in pipeline.secrets() {
        let seen = secret_view(state, &pipeline, &secret)?;
        if seen.state == SecretState::Ready {
            continue;
        }
        if !seen.can_write {
            // A variable of the environment is the business of the person who chose it.
            is_complete &= secret.file.is_none();
            continue;
        }
        match secret.thing {
            Thing::Copy(copy) if secret.is_key => {
                if let Some(key) = key_of(state, secret.thing)? {
                    pipeline.put_key(copy, &key)?;
                }
            }
            thing => {
                if let Some(password) = password_of(state, &pipeline, thing)? {
                    pipeline.put_password(thing, &password)?;
                }
            }
        }
    }
    if is_complete {
        Ok(())
    } else {
        Err(Failed::Line(Line::NotKept))
    }
}

impl App {
    /// The folder that runs the open project without the app.
    pub(crate) fn pipeline(&self, input: PipelineInput) -> Result<PipelineView, Problem> {
        self.with(|session| view(&session.state(), input.language, None, None))
    }

    /// Writes the folder, or renews it. The settings, the state and the answers of the folder stay.
    pub(crate) fn export_pipeline(
        &self,
        input: ExportPipelineInput,
    ) -> Result<PipelineView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let folder = match &input.path {
                Some(path) => std::path::absolute(path).map_err(|_| Problem::Request)?,
                None => {
                    let known = state.snapshot.private.pipeline.clone();
                    known.ok_or(Problem::Request)?
                }
            };
            let revision = state.revision;
            let scheduler = self.scheduler.as_ref();
            let done = export_to(
                &mut state,
                scheduler,
                self.runner.as_deref(),
                &folder,
                &input,
            );
            if state.revision != revision {
                session.shared.wake(&state);
            }
            let problem = match done {
                Ok(()) => None,
                Err(failed) => failed.said(input.language)?,
            };
            view(&state, input.language, problem, None)
        })
    }

    /// Writes the passwords and keys that the app has into the folder, each in a file for its owner only.
    pub(crate) fn put_pipeline_secrets(
        &self,
        input: PipelineInput,
    ) -> Result<PipelineView, Problem> {
        self.with(|session| {
            let state = session.state();
            let folder = state.snapshot.private.pipeline.clone();
            let folder = folder.ok_or(Problem::NotThere)?;
            let problem = match put_secrets(&state, &folder) {
                Ok(()) => None,
                Err(failed) => failed.said(input.language)?,
            };
            view(&state, input.language, problem, None)
        })
    }

    /// Gives an answer to the open question of the folder, as `datasmith answer` does.
    pub(crate) fn answer_pipeline(
        &self,
        input: PipelineAnswerInput,
    ) -> Result<PipelineView, Problem> {
        self.with(|session| {
            let folder = session.state().snapshot.private.pipeline.clone();
            let folder = folder.ok_or(Problem::NotThere)?;
            // The folder reads its files again, which takes time. Other commands go on meanwhile.
            let answered = answer(&folder, &input);
            let state = session.state();
            let (problem, said) = match answered {
                Ok((true, said)) => (None, Some(said)),
                Ok((false, said)) => (Some(said), None),
                Err(error) => {
                    let language = input.language.into();
                    (Some(text::folder_problem(&error, language)), None)
                }
            };
            view(&state, input.language, problem, said)
        })
    }
}

/// Takes an answer in the folder. Gives what the folder said, and whether the answer was taken.
fn answer(folder: &Path, input: &PipelineAnswerInput) -> Result<(bool, String), PipelineError> {
    let mut pipeline = Pipeline::open(folder)?;
    let _lock = pipeline.lock()?;
    let stop = Stop::default();
    let seen = Some(input.question.as_str());
    let report = ds_cli::answer::take(
        &mut pipeline,
        &stop,
        &input.word,
        seen,
        input.language.into(),
    );
    let said = report.message.unwrap_or_default();
    Ok((report.exit == 0, said))
}
