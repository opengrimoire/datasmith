//! Commands for the list of projects.

use crate::example;
use crate::session::Session;
use crate::view::Language;
use crate::view::{ProjectView, Status};
use crate::{App, Problem, overview};
use ds_project::keys::Keys;
use ds_project::project::{Project, ProjectError};
use ds_project::schedule::Name;
use ds_project::secrets::Secrets;
use ds_project::store::Key;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A command without an input.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

/// A command without an answer.
#[derive(Clone, Copy, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Done {}

/// A name for a project.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ProjectName {
    /// The name.
    pub name: String,
}

/// A name for a project, and the language of its example files.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ExampleInput {
    /// The name.
    pub name: String,
    /// The language.
    pub language: Language,
}

/// A project of the list.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ProjectKey {
    /// The name of its folder.
    pub key: String,
}

/// A project of the list, and a name for its copy.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CopyInput {
    /// The name of its folder.
    pub key: String,
    /// The name of the copy.
    pub name: String,
}

/// A file that a person chose.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FilePath {
    /// Its place.
    pub path: PathBuf,
}

/// A project in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ProjectCard {
    /// The name of its folder.
    pub key: String,
    /// Its name.
    pub name: String,
    /// When it was open the last time, in UTC.
    pub opened: String,
    /// True when it is deleted and can come back.
    pub deleted: bool,
    /// The place of its recipe, when the person chose one.
    pub recipe: Option<String>,
}

fn key(text: String) -> Result<Key, Problem> {
    Key::try_from(text).map_err(|_| Problem::Request)
}

impl App {
    pub(crate) fn projects(&self, _: Nothing) -> Result<Vec<ProjectCard>, Problem> {
        // Old projects that cannot be removed now do not take the list away. The next time tries again.
        let _ = self.store.tidy(Timestamp::now());
        let cards = self.store.list()?.into_iter();
        Ok(cards
            .map(|(key, card)| ProjectCard {
                key: key.as_str().to_owned(),
                name: card.name,
                opened: card.opened.to_string(),
                deleted: card.deleted.is_some(),
                recipe: card.recipe.map(|path| path.to_string_lossy().into_owned()),
            })
            .collect())
    }

    /// Closes the open project and opens another one.
    fn start(
        &self,
        next: impl FnOnce(Timestamp) -> Result<Project, ProjectError>,
    ) -> Result<ProjectView, Problem> {
        self.switch(|| {
            let project = next(Timestamp::now())?;
            let data = &self.folders.data;
            Session::open(project, self.resources, Secrets::new(data), Keys::new(data))
        })?;
        self.project(Nothing {})
    }

    pub(crate) fn create_project(&self, input: ProjectName) -> Result<ProjectView, Problem> {
        self.start(|now| self.store.create(&input.name, now))
    }

    pub(crate) fn open_project(&self, input: ProjectKey) -> Result<ProjectView, Problem> {
        let key = key(input.key)?;
        let is_open = self.with(|session| Ok(*session.state().project.key() == key));
        if is_open == Ok(true) {
            return self.project(Nothing {});
        }
        self.start(|now| self.store.open(&key, now))
    }

    pub(crate) fn open_recipe_file(&self, input: FilePath) -> Result<ProjectView, Problem> {
        self.start(|now| self.store.open_file(&input.path, now))
    }

    pub(crate) fn copy_project(&self, input: CopyInput) -> Result<ProjectView, Problem> {
        let key = key(input.key)?;
        self.start(|now| self.store.copy(&key, &input.name, now))
    }

    pub(crate) fn delete_project(&self, input: ProjectKey) -> Result<Done, Problem> {
        let key = key(input.key)?;
        // A deleted project cannot show or remove its schedule, so the schedule goes first.
        if let Some(project) = self.store.scheduled(&key)? {
            let removed = self.scheduler.remove(&Name::of(project));
            removed.map_err(|_| Problem::Schedule)?;
        }
        self.store.delete(&key, Timestamp::now())?;
        Ok(Done {})
    }

    pub(crate) fn restore_project(&self, input: ProjectKey) -> Result<Done, Problem> {
        self.store.restore(&key(input.key)?)?;
        Ok(Done {})
    }

    pub(crate) fn close_project(&self, _: Nothing) -> Result<Done, Problem> {
        self.close()?;
        Ok(Done {})
    }

    pub(crate) fn project(&self, _: Nothing) -> Result<ProjectView, Problem> {
        self.with(|session| Ok(overview::project(&session.state())))
    }

    pub(crate) fn status(&self, _: Nothing) -> Result<Status, Problem> {
        self.with(|session| Ok(overview::status(&session.state())))
    }

    /// Creates a project with the example files.
    pub(crate) fn example(&self, input: ExampleInput) -> Result<ProjectView, Problem> {
        let paths = example::write(&self.folders.data, input.language)?;
        self.create_project(ProjectName { name: input.name })?;
        self.with(|session| {
            let mut state = session.state();
            for path in paths {
                state.add_draft(path.into(), false)?;
            }
            session.shared.wake(&state);
            Ok(())
        })?;
        self.project(Nothing {})
    }
}
