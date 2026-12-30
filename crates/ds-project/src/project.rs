//! One open project.

use crate::files::{self, Readers};
use crate::history::History;
use crate::runs::Runs;
use crate::store::{self, Card, Key, Store};
use ds_recipe::check::{Checked, Fault, check_with, used_values};
use ds_recipe::file::{self, OpenError};
use ds_recipe::ids::CopyId;
use ds_recipe::ids::ValueId;
use ds_recipe::private::{Private, Value};
use ds_recipe::recipe::Recipe;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Why a project cannot be opened or changed. It has no names, paths or values.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProjectError {
    /// The project or its recipe is not there.
    #[error("the project is not there")]
    NotFound,
    /// The file is not a recipe, or a file of the app is damaged.
    #[error("the file is not a project")]
    Damaged,
    /// A newer version of the app wrote it.
    #[error("a newer version of the app made this project")]
    Newer,
    /// The parts of the recipe do not fit together.
    #[error("the parts of the recipe do not fit together")]
    Faults(Vec<Fault>),
    /// Another program changed the recipe while it was open.
    #[error("the recipe changed outside of the app")]
    ChangedOutside,
    /// Another window or program has it open.
    #[error("the project is open in another place")]
    InUse,
    /// The project would be larger than what the app can read again. Nothing changed.
    #[error("the project is too large")]
    TooLarge,
    /// The disk has no space.
    #[error("the disk is full")]
    Full,
    /// The system does not allow to read or write.
    #[error("a file cannot be read or written")]
    Storage,
}

impl From<OpenError> for ProjectError {
    fn from(error: OpenError) -> Self {
        match error {
            OpenError::TooLarge | OpenError::NotARecipe => Self::Damaged,
            OpenError::Newer => Self::Newer,
            OpenError::Faults(faults) => Self::Faults(faults),
        }
    }
}

/// An open project. Each change is on the disk when its function returns, and only one place can have it open.
#[derive(Debug)]
pub struct Project {
    store: Store,
    key: Key,
    card: Card,
    path: PathBuf,
    /// The text of the recipe on the disk, to notice a change of another program.
    text: String,
    history: History,
    checked: Checked,
    private: Private,
    /// The system releases it when the project closes, also after a crash.
    _lock: File,
}

impl Project {
    pub(crate) fn start(
        lock: File,
        store: Store,
        key: Key,
        card: Card,
        path: PathBuf,
        recipe: Recipe,
        private: Private,
    ) -> Result<Self, ProjectError> {
        let checked = check_with(&recipe, &private).map_err(ProjectError::Faults)?;
        let text = file::write(&recipe).map_err(|_| ProjectError::Storage)?;
        Ok(Self {
            store,
            key,
            card,
            path,
            text,
            history: History::new(recipe),
            checked,
            private,
            _lock: lock,
        })
    }

    /// The name of its folder.
    #[must_use]
    pub const fn key(&self) -> &Key {
        &self.key
    }

    /// The folder with its working data.
    #[must_use]
    pub fn working(&self) -> PathBuf {
        self.store.working(&self.key)
    }

    /// What happened in its runs.
    #[must_use]
    pub fn runs(&self) -> Runs {
        Runs::new(self.store.folder(&self.key).join("runs"))
    }

    /// What happened in the runs of a protected copy.
    #[must_use]
    pub fn runs_of(&self, copy: CopyId) -> Runs {
        let own = self.store.folder(&self.key).join("copies");
        Runs::new(own.join(copy.to_string()).join("runs"))
    }

    /// Where its recipe is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Its decisions, with the states that can be undone.
    #[must_use]
    pub const fn history(&self) -> &History {
        &self.history
    }

    /// Its current decisions.
    #[must_use]
    pub const fn recipe(&self) -> &Arc<Recipe> {
        self.history.now()
    }

    /// The columns of its tables after each step.
    #[must_use]
    pub const fn checked(&self) -> &Checked {
        &self.checked
    }

    /// Its values.
    #[must_use]
    pub const fn private(&self) -> &Private {
        &self.private
    }

    /// Adds a value for a step. The step gets it with the next change.
    ///
    /// # Errors
    ///
    /// When the system has no random numbers.
    pub fn add_value(&mut self, value: Value) -> Result<ValueId, ProjectError> {
        let id = store::new_value_id()?;
        self.private.values.insert(id, value);
        Ok(id)
    }

    /// Changes the decisions. A change that does not fit is refused, and nothing happens.
    ///
    /// # Errors
    ///
    /// When the new decisions do not fit together, or the disk cannot be written.
    pub fn change(&mut self, change: impl FnOnce(&mut Recipe)) -> Result<(), ProjectError> {
        let mut recipe = Recipe::clone(self.recipe());
        change(&mut recipe);
        let mut history = self.history.clone();
        history.add(recipe);
        self.accept(history)
    }

    /// Takes the last change back. False when there is none.
    ///
    /// # Errors
    ///
    /// When the disk cannot be written.
    pub fn undo(&mut self) -> Result<bool, ProjectError> {
        let mut history = self.history.clone();
        let changed = history.undo();
        self.accept(history)?;
        Ok(changed)
    }

    /// Does the last undone change again. False when there is none.
    ///
    /// # Errors
    ///
    /// When the disk cannot be written.
    pub fn redo(&mut self) -> Result<bool, ProjectError> {
        let mut history = self.history.clone();
        let changed = history.redo();
        self.accept(history)?;
        Ok(changed)
    }

    /// Writes a new state, and only then shows it.
    fn accept(&mut self, history: History) -> Result<(), ProjectError> {
        let checked = check_with(history.now(), &self.private).map_err(ProjectError::Faults)?;
        let text = file::write(history.now()).map_err(|_| ProjectError::Storage)?;
        if text != self.text {
            if text.len() > ds_recipe::check::limits::FILE {
                return Err(ProjectError::TooLarge);
            }
            self.unchanged_outside()?;
            // The values come first, so that a recipe on the disk never waits for one.
            self.store.save_private(&self.key, &self.private)?;
            let readers = match self.card.recipe {
                Some(_) => Readers::Normal,
                None => Readers::Owner,
            };
            files::replace(&self.path, text.as_bytes(), readers).map_err(store::storage)?;
            self.text = text;
        }
        self.history = history;
        self.checked = checked;
        if self.card.name != self.recipe().name {
            self.card.name.clone_from(&self.history.now().name);
            self.store.save_card(&self.key, &self.card)?;
        }
        Ok(())
    }

    /// Checks that nobody else changed the recipe. A different form of the same decisions is not a change.
    fn unchanged_outside(&self) -> Result<(), ProjectError> {
        let content = files::read(&self.path, ds_recipe::check::limits::FILE)
            .map_err(|_| ProjectError::ChangedOutside)?;
        let same = content == self.text.as_bytes()
            || file::read(&content)
                .ok()
                .and_then(|(recipe, _)| file::write(&recipe).ok())
                .is_some_and(|text| text == self.text);
        if same {
            Ok(())
        } else {
            Err(ProjectError::ChangedOutside)
        }
    }

    /// Changes the private part without a change of the recipe, for example the place of a file.
    ///
    /// # Errors
    ///
    /// When the disk cannot be written.
    pub fn change_private(
        &mut self,
        change: impl FnOnce(&mut Private),
    ) -> Result<(), ProjectError> {
        let mut private = self.private.clone();
        change(&mut private);
        let checked = check_with(self.recipe(), &private).map_err(ProjectError::Faults)?;
        self.store.save_private(&self.key, &private)?;
        self.private = private;
        self.checked = checked;
        Ok(())
    }

    /// Moves the recipe to a place that the person chose. From then on, the app uses that file.
    ///
    /// # Errors
    ///
    /// When another program changed the recipe, or the disk cannot be written. The old file stays then.
    pub fn move_recipe(&mut self, path: &Path) -> Result<(), ProjectError> {
        self.unchanged_outside()?;
        let path = std::path::absolute(path).map_err(store::missing)?;
        files::replace(&path, self.text.as_bytes(), Readers::Normal).map_err(store::storage)?;
        let card = Card {
            recipe: Some(path.clone()),
            ..self.card.clone()
        };
        self.store.save_card(&self.key, &card)?;
        self.card = card;
        let old = std::mem::replace(&mut self.path, path);
        // The file inside of the folder of the app has no other owner. A file of the person stays.
        if old.starts_with(self.store.folder(&self.key)) && old != self.path {
            let _ = std::fs::remove_file(old);
        }
        Ok(())
    }

    /// Closes the project, and forgets the values that no step uses. When another program changed the recipe, all values
    /// stay, because its steps can need them.
    ///
    /// # Errors
    ///
    /// When the disk cannot be written.
    pub fn close(mut self) -> Result<(), ProjectError> {
        if self.unchanged_outside().is_err() {
            return Ok(());
        }
        let used = used_values(self.recipe());
        self.change_private(|private| private.keep_only(&used))
    }
}

#[cfg(test)]
mod tests {
    use super::{Project, ProjectError};
    use crate::store::{ENDING, Store};
    use ds_recipe::about::About;
    use ds_recipe::ids::{AreaId, ColumnId, SourceId, StepId, TableId, ValueId};
    use ds_recipe::private::Value;
    use ds_recipe::recipe::{
        Action, Area, AreaColumn, Existing, FileFormat, Input, InputColumn, RowChoice, RowChoices,
        Source, Step, Table,
    };
    use jiff::{SignedDuration, Timestamp};
    use std::fs;
    use std::path::Path;

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    struct Home {
        folder: tempfile::TempDir,
        store: Store,
    }

    fn home() -> Home {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().join("data"), folder.path().join("cache"));
        Home { folder, store }
    }

    /// Adds a source with one table and one step with a value.
    fn fill(project: &mut Project) -> ValueId {
        let words = project
            .add_value(Value::Texts(vec!["planted".to_owned()]))
            .unwrap();
        project
            .change(|recipe| {
                let ids = [(); 6].map(|()| recipe.take_id());
                recipe.sources.push(Source {
                    id: SourceId(ids[0]),
                    name: "ventas".to_owned(),
                    format: FileFormat::Book {},
                    folder: false,
                    areas: vec![Area {
                        id: AreaId(ids[1]),
                        sheet: None,
                        header_rows: 1,
                        columns: vec![AreaColumn::new(ColumnId(ids[2]), "Total".to_owned())],
                        rows: RowChoices {
                            hidden_rows: RowChoice::Keep,
                            doubtful_totals: RowChoice::Keep,
                            single_cells: RowChoice::Keep,
                        },
                        file: None,
                        open: Vec::new(),
                        ignored: Vec::new(),
                        positions: Vec::new(),
                    }],
                });
                recipe.tables.push(Table {
                    id: TableId(ids[3]),
                    name: "ventas".to_owned(),
                    input: Input::Areas {
                        areas: vec![AreaId(ids[1])],
                        columns: vec![InputColumn {
                            id: ColumnId(ids[4]),
                            name: "total".to_owned(),
                            from: vec![ColumnId(ids[2])],
                        }],
                    },
                    steps: vec![Step {
                        id: StepId(ids[5]),
                        off: false,
                        open: false,
                        action: Action::Missing {
                            column: ColumnId(ids[4]),
                            words,
                        },
                    }],
                    key: None,
                    required: Vec::new(),
                    notes: Vec::new(),
                    refused: Vec::new(),
                    existing: Existing::default(),
                    about: About::default(),
                });
            })
            .unwrap();
        words
    }

    fn has_planted(folder: &Path) -> bool {
        fs::read_dir(folder).unwrap().flatten().any(|entry| {
            let path = entry.path();
            !path.ends_with("private.json")
                && if path.is_dir() {
                    has_planted(&path)
                } else {
                    fs::read_to_string(&path).unwrap().contains("planted")
                }
        })
    }

    #[test]
    fn a_project_is_the_same_after_a_restart() {
        let home = home();
        let mut project = home.store.create(" Ventas ", NOW).unwrap();
        let words = fill(&mut project);
        let (key, recipe) = (project.key().clone(), project.recipe().clone());
        project.close().unwrap();
        let project = home.store.open(&key, NOW).unwrap();
        assert_eq!(*project.recipe(), recipe);
        assert_eq!(project.recipe().name, "Ventas");
        assert!(project.private().values.contains_key(&words));
        drop(project);
        assert!(!has_planted(home.folder.path()));
    }

    #[test]
    fn undo_works_with_values_and_a_bad_change_does_nothing() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        let words = fill(&mut project);
        let full = project.recipe().clone();
        assert!(matches!(
            project.change(|recipe| recipe.tables.clear_name()),
            Err(ProjectError::Faults(_))
        ));
        assert_eq!(*project.recipe(), full);
        assert_eq!(project.undo(), Ok(true));
        assert!(project.recipe().tables.is_empty());
        assert_eq!(project.redo(), Ok(true));
        assert_eq!(*project.recipe(), full);
        assert_eq!(project.redo(), Ok(false));
        // Closing after an undo forgets the value that no step has.
        assert_eq!(project.undo(), Ok(true));
        let key = project.key().clone();
        project.close().unwrap();
        let project = home.store.open(&key, NOW).unwrap();
        assert!(!project.private().values.contains_key(&words));
    }

    trait ClearName {
        fn clear_name(&mut self);
    }

    impl ClearName for Vec<Table> {
        fn clear_name(&mut self) {
            for table in self {
                table.name.clear();
            }
        }
    }

    #[test]
    fn a_change_of_another_program_is_not_lost() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        let path = home.folder.path().join(format!("a{ENDING}"));
        project.move_recipe(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        // The same decisions in another form are fine.
        fs::write(&path, text.replace('\n', "\r\n")).unwrap();
        project
            .change(|recipe| "b".clone_into(&mut recipe.name))
            .unwrap();
        fs::write(&path, text.replace("\"a\"", "\"other\"")).unwrap();
        assert_eq!(
            project.change(|recipe| "c".clone_into(&mut recipe.name)),
            Err(ProjectError::ChangedOutside)
        );
        assert_eq!(project.recipe().name, "b");
        let next = home.folder.path().join(format!("next{ENDING}"));
        assert_eq!(
            project.move_recipe(&next),
            Err(ProjectError::ChangedOutside)
        );
        assert!(!next.exists());
        // Its steps can use a value that the steps here do not have.
        let value = project.add_value(Value::Text("x".to_owned())).unwrap();
        project.change_private(|_| {}).unwrap();
        let key = project.key().clone();
        project.close().unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("other"));
        let project = home.store.open(&key, NOW).unwrap();
        assert!(project.private().values.contains_key(&value));
    }

    #[test]
    fn only_one_place_has_a_project_open() {
        let home = home();
        let project = home.store.create("a", NOW).unwrap();
        let key = project.key().clone();
        let refused = Some(ProjectError::InUse);
        assert_eq!(home.store.open(&key, NOW).err(), refused);
        assert_eq!(home.store.delete(&key, NOW).err(), refused);
        home.store.tidy(NOW).unwrap();
        assert_eq!(home.store.list().unwrap().len(), 1);
        project.close().unwrap();
        assert!(home.store.open(&key, NOW).is_ok());
    }

    #[test]
    fn a_project_that_was_never_complete_does_not_stay() {
        let home = home();
        let project = home.store.create("a", NOW).unwrap();
        let folder = home.store.folder(project.key());
        fs::remove_file(folder.join("project.json")).unwrap();
        home.store.tidy(NOW).unwrap();
        assert!(folder.exists());
        drop(project);
        home.store.tidy(NOW).unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn a_moved_file_and_a_copied_file_find_their_values() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        let words = fill(&mut project);
        let key = project.key().clone();
        let place = |name: &str| home.folder.path().join(format!("{name}{ENDING}"));
        project.move_recipe(&place("one")).unwrap();
        project
            .change_private(|private| private.pipeline = Some(home.folder.path().join("folder")))
            .unwrap();
        drop(project);
        fs::rename(place("one"), place("two")).unwrap();
        assert_eq!(
            home.store.open(&key, NOW).err(),
            Some(ProjectError::NotFound)
        );
        let project = home.store.open_file(&place("two"), NOW).unwrap();
        assert_eq!(*project.key(), key);
        fs::copy(place("two"), place("three")).unwrap();
        let copy = home.store.open_file(&place("three"), NOW).unwrap();
        assert_ne!(*copy.key(), key);
        assert!(copy.private().values.contains_key(&words));
        // The folder of the first project stays with the first project.
        assert!(project.private().pipeline.is_some());
        assert_eq!(copy.private().pipeline, None);
        assert_eq!(home.store.list().unwrap().len(), 2);
        // Both have the same number inside, and each one finds its own project after a move.
        let keys = [project.key().clone(), copy.key().clone()];
        drop((project, copy));
        for (name, key) in ["two", "three"].into_iter().zip(keys) {
            let moved = place(&format!("{name} moved"));
            fs::rename(place(name), &moved).unwrap();
            let project = home.store.open_file(&moved, NOW).unwrap();
            assert_eq!(*project.key(), key);
            drop(project);
            fs::rename(&moved, place(name)).unwrap();
            assert_eq!(*home.store.open_file(&place(name), NOW).unwrap().key(), key);
        }
        // On another computer there are no values.
        let other = Store::new(home.folder.path().join("x"), home.folder.path().join("y"));
        let project = other.open_file(&place("three"), NOW).unwrap();
        assert!(project.private().values.is_empty());
    }

    #[test]
    fn other_files_are_refused() {
        let home = home();
        let path = home.folder.path().join("x.json");
        let open = || home.store.open_file(&path, NOW).err();
        assert_eq!(open(), Some(ProjectError::NotFound));
        fs::write(&path, "{\"format\": 1").unwrap();
        assert_eq!(open(), Some(ProjectError::Damaged));
        fs::write(&path, "{\"format\": 7, \"future\": true}").unwrap();
        assert_eq!(open(), Some(ProjectError::Newer));
        assert!(home.store.create("  ", NOW).is_err());
        assert!(home.store.list().unwrap().is_empty());
    }

    #[test]
    fn a_step_that_does_not_exist_is_refused() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        fill(&mut project);
        let recipe = fs::read_to_string(project.path()).unwrap();
        project.close().unwrap();
        let path = home.folder.path().join("x.json");
        for (from, to) in [
            ("\"missing\"", "\"runSql\""),
            (
                "\"type\": \"missing\"",
                "\"type\": \"missing\", \"sql\": \"\"",
            ),
        ] {
            let hostile = recipe.replacen(from, to, 1);
            assert_ne!(hostile, recipe);
            fs::write(&path, hostile).unwrap();
            let result = home.store.open_file(&path, NOW);
            assert_eq!(result.err(), Some(ProjectError::Damaged));
        }
        fs::write(&path, recipe).unwrap();
        assert!(home.store.open_file(&path, NOW).is_ok());
    }

    #[test]
    fn a_project_that_could_not_be_read_again_is_not_written() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        let words = fill(&mut project);
        let key = project.key().clone();
        let large = Value::Text("x".repeat(65 * 1024 * 1024));
        let result = project.change_private(|private| {
            private.values.insert(ValueId(900), large);
        });
        assert_eq!(result, Err(ProjectError::TooLarge));
        assert!(!project.private().values.contains_key(&ValueId(900)));
        drop(project);
        let project = home.store.open(&key, NOW).unwrap();
        assert!(project.private().values.contains_key(&words));
    }

    #[test]
    fn damaged_values_are_said_and_not_replaced() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        fill(&mut project);
        let key = project.key().clone();
        let file = home.store.folder(&key).join("private.json");
        drop(project);
        for (content, error) in [
            ("{\"format\": 1, \"pri", ProjectError::Damaged),
            ("{\"format\": 2, \"more\": []}", ProjectError::Newer),
        ] {
            fs::write(&file, content).unwrap();
            assert_eq!(home.store.open(&key, NOW).err(), Some(error));
            assert_eq!(fs::read_to_string(&file).unwrap(), content);
        }
    }

    #[test]
    fn copies_are_independent_and_deleted_projects_can_come_back() {
        let home = home();
        let mut project = home.store.create("a", NOW).unwrap();
        fill(&mut project);
        let copy = home.store.copy(project.key(), "b", NOW).unwrap();
        assert_ne!(copy.recipe().id, project.recipe().id);
        assert_eq!(copy.recipe().tables, project.recipe().tables);
        let key = project.key().clone();
        project.close().unwrap();
        fs::create_dir_all(home.store.working(&key)).unwrap();
        home.store.delete(&key, NOW).unwrap();
        assert!(!home.store.working(&key).exists());
        home.store.tidy(NOW).unwrap();
        home.store.restore(&key).unwrap();
        assert!(home.store.open(&key, NOW).is_ok());
        home.store.delete(&key, NOW).unwrap();
        home.store
            .tidy(NOW + SignedDuration::from_hours(24 * 31))
            .unwrap();
        assert_eq!(
            home.store.open(&key, NOW).err(),
            Some(ProjectError::NotFound)
        );
        assert_eq!(home.store.list().unwrap().len(), 1);
    }
}
