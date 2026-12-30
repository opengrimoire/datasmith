//! The local API of the open project, as its pipeline folder has it: where it listens, what it serves, and its
//! tokens.
//!
//! The app does not start the server. It makes a token, which is visible one time, and says how the folder starts.

use crate::pipeline::PipelineInput;
use crate::view::Language;
use crate::{App, Problem};
use ds_cli::serve::reader::{Label, Reader, Unserved};
use ds_cli::serve::tokens::{self, Right, TokenError};
use ds_cli::serve::{self, words};
use ds_cli::text;
use ds_project::pipeline::{Pipeline, PipelineError};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What a token can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ApiRight {
    /// Read the tables.
    Read,
    /// Read the tables and start runs.
    Run,
}

/// What the API of the folder serves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ApiServes {
    /// The database of the project.
    Original,
    /// A protected copy.
    Copy {
        /// Its name.
        name: String,
    },
}

/// The local API of the open project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ApiView {
    /// Where the server listens when it runs, as `http://127.0.0.1:8737`. `None` without a folder.
    pub address: Option<String>,
    /// What a terminal in the folder writes to start the server.
    pub command: Option<String>,
    /// What it serves, when the settings of the folder are clear about it.
    pub serves: Option<ApiServes>,
    /// How many tokens the folder has.
    pub tokens: u32,
    /// A token that was made now. Nobody can read it again.
    pub token: Option<String>,
    /// Why the API cannot serve, or why the last action did not work.
    pub problem: Option<String>,
}

/// A new token.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApiTokenInput {
    /// What the token can do.
    pub right: ApiRight,
    /// The language of the person.
    pub language: Language,
}

/// How a terminal in the folder starts the server.
const COMMAND: &str = if cfg!(windows) {
    "datasmith serve"
} else {
    "./datasmith serve"
};

const EMPTY: ApiView = ApiView {
    address: None,
    command: None,
    serves: None,
    tokens: 0,
    token: None,
    problem: None,
};

fn of_folder(error: &PipelineError, language: Language) -> ApiView {
    ApiView {
        problem: Some(text::folder_problem(error, language.into())),
        ..EMPTY
    }
}

/// What the folder says about its API. `made` is a new token or the reason why there is none.
fn view(
    folder: Option<&Path>,
    language: Language,
    made: Option<Result<String, String>>,
) -> ApiView {
    let Some(folder) = folder else { return EMPTY };
    let pipeline = match Pipeline::open(folder) {
        Ok(pipeline) => pipeline,
        Err(error) => return of_folder(&error, language),
    };
    let tokens = match tokens::count(&pipeline) {
        Ok(tokens) => u32::try_from(tokens).unwrap_or(u32::MAX),
        Err(error) => return of_folder(&error, language),
    };
    let (serves, unserved) = match Reader::open(&pipeline, ds_postgres::never()) {
        Ok(reader) => match reader.label() {
            Label::Original => (Some(ApiServes::Original), None),
            Label::Copy(name) => (Some(ApiServes::Copy { name: name.clone() }), None),
        },
        Err(Unserved::Folder(error)) => (None, Some(text::folder_problem(&error, language.into()))),
        Err(why) => (
            None,
            Some(words::unserved(&why, language.into()).trim_end().to_owned()),
        ),
    };
    let (token, failed) = match made {
        Some(Ok(token)) => (Some(token), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
    };
    ApiView {
        address: Some(format!(
            "http://{}",
            serve::address(&pipeline.settings().api)
        )),
        command: Some(COMMAND.to_owned()),
        serves,
        tokens,
        token,
        problem: failed.or(unserved),
    }
}

fn create(folder: &Path, right: ApiRight, language: Language) -> Result<String, String> {
    let said = |error: &PipelineError| text::folder_problem(error, language.into());
    let pipeline = Pipeline::open(folder).map_err(|error| said(&error))?;
    let right = match right {
        ApiRight::Read => Right::Read,
        ApiRight::Run => Right::Run,
    };
    tokens::create(&pipeline, right).map_err(|why| match why {
        TokenError::Folder(error) => said(&error),
        other => words::not_made(&other, language.into())
            .trim_end()
            .to_owned(),
    })
}

impl App {
    fn folder(&self) -> Result<Option<std::path::PathBuf>, Problem> {
        self.with(|session| Ok(session.state().snapshot.private.pipeline.clone()))
    }

    /// The local API of the folder of the open project.
    pub(crate) fn local_api(&self, input: PipelineInput) -> Result<ApiView, Problem> {
        Ok(view(self.folder()?.as_deref(), input.language, None))
    }

    /// Makes a token for the API of the folder. The answer is the only place that has it.
    pub(crate) fn new_api_token(&self, input: ApiTokenInput) -> Result<ApiView, Problem> {
        let folder = self.folder()?.ok_or(Problem::NotThere)?;
        let made = create(&folder, input.right, input.language);
        Ok(view(Some(&folder), input.language, Some(made)))
    }

    /// Removes all tokens of the folder, so that no program can ask until a new one is made.
    pub(crate) fn remove_api_tokens(&self, input: PipelineInput) -> Result<ApiView, Problem> {
        let folder = self.folder()?.ok_or(Problem::NotThere)?;
        let removed = Pipeline::open(&folder).and_then(|pipeline| tokens::remove_all(&pipeline));
        let failed = removed
            .err()
            .map(|error| Err(text::folder_problem(&error, input.language.into())));
        Ok(view(Some(&folder), input.language, failed))
    }
}
