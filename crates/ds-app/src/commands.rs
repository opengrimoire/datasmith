//! The list of commands. Types for the interface come from the same list.

use crate::asking::{HelperAskInput, HelperKeyInput, HelperWay, HelperWayView};
use crate::changes::{
    CellInput, ChangeInput, OpenedCell, PlaceInput, PlaceServerInput, RepairInput, TryTextInput,
};
use crate::column::{ColumnDetail, ColumnInput};
use crate::drafts::{
    AddDraftInput, DraftChangeInput, DraftId, DraftView, FilePaths, RawRowView, RawRowsInput,
    ReadAgainInput,
};
use crate::helper::{
    HelperAnswerInput, HelperAnswerView, HelperStepInput, HelperStepView, HelperTextInput,
    HelperTextView,
};
use crate::licenses::LicensesView;
use crate::local_api::{ApiTokenInput, ApiView};
use crate::pipeline::{ExportPipelineInput, PipelineAnswerInput, PipelineInput, PipelineView};
use crate::projects::{
    CopyInput, Done, ExampleInput, FilePath, Nothing, ProjectCard, ProjectKey, ProjectName,
};
use crate::proposals::ProposalsInput;
use crate::protecting::view::ProtectionView;
use crate::protecting::{
    AcceptWayInput, AddCopyInput, ChangeCopyInput, ConfirmInput, CopyIdInput, CopyPlaceInput,
    CopyServerInput, SaveCopyInput, ShownCopy,
};
use crate::saving::{SaveInput, SavingView};
use crate::schedule::{ScheduleView, SetScheduleInput};
use crate::server::ServerInput;
use crate::steps::{OpenStepInput, StepInput, TrialNumber, TryStepInput};
use crate::table::{ColumnHead, CopyCellsInput, PageCell, TablePage, TablePageInput, ViewInput};
use crate::unions::{TableInput, UnionsView, UniteInput};
use crate::values::{ShapesView, SpellingsInput, SpellingsView, ValuesInput, ValuesView};
use crate::view::{ProjectView, Status};
use crate::{App, Problem};
use serde_json::Value;

macro_rules! commands {
    ($($(#[doc = $doc:literal])+ $name:ident($input:ty) -> $output:ty;)+) => {
        impl App {
            /// Runs the command with this name.
            ///
            /// # Errors
            ///
            /// When the name or the input is not known, or when the command fails.
            pub fn call(&self, name: &str, input: Value) -> Result<Value, Problem> {
                match name {
                    $(stringify!($name) => {
                        let input: $input = serde_json::from_value(input).map_err(|_| Problem::Request)?;
                        let output: $output = self.$name(input)?;
                        serde_json::to_value(output).map_err(|_| Problem::Internal)
                    })+
                    _ => Err(Problem::Request),
                }
            }
        }

        #[cfg(test)]
        fn describe(types: &mut tests::Types) {
            types.add::<Problem>();
            $(types.command::<$input, $output>(stringify!($name), &[$($doc),+]);)+
        }
    };
}

commands! {
    /// Lists the projects of this computer.
    projects(Nothing) -> Vec<ProjectCard>;
    /// Creates a project and opens it.
    create_project(ProjectName) -> ProjectView;
    /// Creates a project with the example files and opens it.
    example(ExampleInput) -> ProjectView;
    /// Opens a project of the list.
    open_project(ProjectKey) -> ProjectView;
    /// Opens a recipe file that a person chose.
    open_recipe_file(FilePath) -> ProjectView;
    /// Makes a copy of a project and opens it.
    copy_project(CopyInput) -> ProjectView;
    /// Takes a project out of the list. It can come back for 30 days.
    delete_project(ProjectKey) -> Done;
    /// Brings a deleted project back.
    restore_project(ProjectKey) -> Done;
    /// Closes the open project.
    close_project(Nothing) -> Done;
    /// Shows the open project.
    project(Nothing) -> ProjectView;
    /// Says what changed and what the app is doing. It is small, so the interface asks often.
    status(Nothing) -> Status;
    /// Starts to read files. Each one is a draft until a person adds it.
    read_files(FilePaths) -> Vec<u32>;
    /// Looks if the tables of a server can be read, before there is a project for them. It keeps nothing.
    try_server(ServerInput) -> Done;
    /// Starts to read the tables of a server, when it can be used. They are a draft until a person adds them.
    read_server(ServerInput) -> u32;
    /// Shows a draft.
    draft(DraftId) -> DraftView;
    /// Shows rows of the file of a draft as they are, or nothing when the app has to read them first.
    raw_rows(RawRowsInput) -> Option<Vec<RawRowView>>;
    /// Changes how the file of a draft is read.
    change_draft(DraftChangeInput) -> ProjectView;
    /// Adds tables of a draft to the project.
    add_draft(AddDraftInput) -> ProjectView;
    /// Reads a file of the project another time, as a draft that can take its place.
    read_again(ReadAgainInput) -> u32;
    /// Forgets a draft.
    drop_draft(DraftId) -> ProjectView;
    /// Says where a file of the project is now.
    place_source(PlaceInput) -> ProjectView;
    /// Says which server has the tables of a source now, when it can be used.
    place_server(PlaceServerInput) -> ProjectView;
    /// Makes a decision.
    change(ChangeInput) -> ProjectView;
    /// Reads a cell to change it.
    cell(CellInput) -> OpenedCell;
    /// Changes the text of a cell, and of all equal cells of its column.
    repair(RepairInput) -> ProjectView;
    /// Says what a text becomes in a column, before it replaces a cell.
    try_text(TryTextInput) -> PageCell;
    /// Gives a step as a person writes it, to change it.
    step(OpenStepInput) -> StepInput;
    /// Shows what a step would do, before it is a decision.
    try_step(TryStepInput) -> ProjectView;
    /// Forgets the step that a person tries.
    drop_trial(TrialNumber) -> ProjectView;
    /// Lists the columns that a tried step can use. They are the ones before it.
    trial_columns(TrialNumber) -> Vec<ColumnHead>;
    /// Makes the tried step a decision.
    accept_trial(TrialNumber) -> ProjectView;
    /// Lists the tables whose rows can go below the rows of a table.
    unions(TableInput) -> UnionsView;
    /// Puts the rows of one table below the rows of another one. The first table disappears.
    unite(UniteInput) -> ProjectView;
    /// Accepts proposals about the tables of the database. Several at once only when no row says something else.
    accept_proposals(ProposalsInput) -> ProjectView;
    /// Keeps the tables as they are. The proposals do not come back.
    refuse_proposals(ProposalsInput) -> ProjectView;
    /// Takes the last decision back.
    undo(Nothing) -> ProjectView;
    /// Makes the decision again that was taken back.
    redo(Nothing) -> ProjectView;
    /// Writes the exact text that a language model would get about a table. It has no value of the table.
    helper_text(HelperTextInput) -> HelperTextView;
    /// Reads the answer of a language model about a table. Its steps are only proposals, and nothing changes.
    read_helper_answer(HelperAnswerInput) -> HelperAnswerView;
    /// Makes one proposed step ready to open for the table as it is now. Nothing changes.
    helper_step(HelperStepInput) -> HelperStepView;
    /// Says how this computer reaches a language model. Without a decision it does not.
    helper_way(Nothing) -> HelperWayView;
    /// Chooses how this computer reaches a language model.
    set_helper_way(HelperWay) -> HelperWayView;
    /// Keeps or forgets the key of the service of the way.
    set_helper_key(HelperKeyInput) -> HelperWayView;
    /// Sends the text that the person saw to the model of the way, and reads its answer as proposed steps.
    ask_helper(HelperAskInput) -> HelperAnswerView;
    /// Gives the licenses of the packages inside the app, when the app was installed from a package.
    licenses(Nothing) -> LicensesView;
    /// Stops the present work.
    stop(Nothing) -> ProjectView;
    /// Prepares the tables again, after a problem or a stop.
    prepare(Nothing) -> ProjectView;
    /// Shows how the project is saved, and the last runs.
    saving(Nothing) -> SavingView;
    /// Chooses the file of the database.
    save_to(FilePath) -> SavingView;
    /// Chooses the server for the tables, when it can be used.
    use_server(ServerInput) -> SavingView;
    /// Saves the project into its database.
    save(SaveInput) -> SavingView;
    /// Shows who the rows are about, the protected copies, and what remains in one of them.
    protection(ShownCopy) -> ProtectionView;
    /// Adds a protected copy. No column is in it before a person confirms it.
    add_copy(AddCopyInput) -> ProtectionView;
    /// Changes a protected copy.
    change_copy(ChangeCopyInput) -> ProtectionView;
    /// Takes a protected copy out of the project. The files that it made stay.
    drop_copy(CopyIdInput) -> ProtectionView;
    /// Confirms who the rows are about and what the columns say.
    confirm(ConfirmInput) -> ProtectionView;
    /// Searches for the smallest loss that leaves nobody in a small group.
    search_better(CopyIdInput) -> ProtectionView;
    /// Uses the changes that the search found.
    accept_better(AcceptWayInput) -> ProtectionView;
    /// Chooses the file or the folder of a protected copy.
    copy_to(CopyPlaceInput) -> ProtectionView;
    /// Chooses the server of a protected copy, when it can be used.
    copy_to_server(CopyServerInput) -> ProtectionView;
    /// Accepts what remains in a protected copy, and writes it.
    save_copy(SaveCopyInput) -> ProtectionView;
    /// Reads again what the rows say about people, after a problem or a stop.
    look_again(Nothing) -> ProtectionView;
    /// Lists the columns of a view.
    columns(ViewInput) -> Vec<ColumnHead>;
    /// Reads some cells of a view.
    table_page(TablePageInput) -> TablePage;
    /// Gives cells of a view as text with tabs, for another program.
    copy_cells(CopyCellsInput) -> String;
    /// Lists the different values of a column before a step.
    values(ValuesInput) -> ValuesView;
    /// Lists the ways in which the texts of a column are written, before a step.
    shapes(ValuesInput) -> ShapesView;
    /// Finds the values of a column that look like the same thing.
    spellings(SpellingsInput) -> SpellingsView;
    /// Says everything about a column.
    column(ColumnInput) -> ColumnDetail;
    /// Shows the folder that runs the project without the app.
    pipeline(PipelineInput) -> PipelineView;
    /// Writes the folder that runs the project without the app, or renews it.
    export_pipeline(ExportPipelineInput) -> PipelineView;
    /// Writes the passwords and keys that the app has into the folder.
    put_pipeline_secrets(PipelineInput) -> PipelineView;
    /// Answers the open question of the folder.
    answer_pipeline(PipelineAnswerInput) -> PipelineView;
    /// Shows the schedule of the project, as the system has it.
    schedule(PipelineInput) -> ScheduleView;
    /// Installs the schedule of the project for this user.
    set_schedule(SetScheduleInput) -> ScheduleView;
    /// Removes the schedule of the project completely.
    remove_schedule(PipelineInput) -> ScheduleView;
    /// Shows the local API of the folder: its address, what it serves, and how many tokens it has.
    local_api(PipelineInput) -> ApiView;
    /// Makes a token for the local API. It is visible one time.
    new_api_token(ApiTokenInput) -> ApiView;
    /// Removes all tokens of the local API.
    remove_api_tokens(PipelineInput) -> ApiView;
}

#[cfg(test)]
mod tests {
    use super::describe;
    use crate::formula::tests::words;
    use crate::{App, Folders, Problem};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::Path;
    use ts_rs::{Config, TS, TypeVisitor};

    /// Collects the TypeScript declarations of all types that the commands use.
    pub(super) struct Types {
        config: Config,
        declared: BTreeMap<String, String>,
        commands: String,
    }

    impl Types {
        pub(super) fn add<T: TS + 'static + ?Sized>(&mut self) {
            if T::output_path().is_some() {
                let name = T::ident(&self.config);
                let docs = T::docs().unwrap_or_default();
                let declaration = T::decl(&self.config);
                let text = format!("{docs}export {declaration}\n");
                if let Some(earlier) = self.declared.get(&name) {
                    assert_eq!(*earlier, text, "two types have the name {name}");
                    return;
                }
                self.declared.insert(name, text);
            }
            T::visit_dependencies(self);
            T::visit_generics(self);
        }

        pub(super) fn command<I: TS + 'static, O: TS + 'static>(
            &mut self,
            name: &str,
            docs: &[&str],
        ) {
            self.add::<I>();
            self.add::<O>();
            let (input, output) = (I::name(&self.config), O::name(&self.config));
            let docs = docs.join("\n   *");
            self.commands.push_str(&format!(
                "  /**{docs} */\n  {name}: {{ input: {input}; output: {output} }};\n"
            ));
        }
    }

    impl TypeVisitor for Types {
        fn visit<T: TS + 'static + ?Sized>(&mut self) {
            self.add::<T>();
        }
    }

    /// Set `UPDATE_TYPES=1` to write the file, or run `pnpm run types`.
    #[test]
    fn the_types_of_the_interface_are_current() {
        let mut types = Types {
            config: Config::new().with_large_int("number"),
            declared: BTreeMap::new(),
            commands: String::new(),
        };
        describe(&mut types);
        let declared: Vec<String> = types.declared.into_values().collect();
        let content = format!(
            "// Written by a test of the crate `ds-app`. Do not edit it: run `pnpm run types`.\n\n{}\n{}\n/** Every command, with its input and its output. */\nexport interface Commands {{\n{}}}\n",
            declared.join("\n"),
            words(),
            types.commands
        );
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/desktop/src/lib/api/generated/commands.ts");
        if std::env::var_os("UPDATE_TYPES").is_some() {
            std::fs::write(&file, &content).unwrap();
        }
        let current = std::fs::read_to_string(&file).unwrap_or_default();
        assert!(current == content, "run `pnpm run types`");
    }

    #[test]
    fn an_unknown_request_has_an_answer() {
        let home = tempfile::tempdir().unwrap();
        let app = App::new(Folders {
            data: home.path().join("data"),
            cache: home.path().join("cache"),
            documents: home.path().to_path_buf(),
        });
        assert_eq!(app.call("nothing", json!({})), Err(Problem::Request));
        assert_eq!(
            app.call("table_page", json!({ "table": 1 })),
            Err(Problem::Request)
        );
        let page = json!({ "revision": 1, "table": "t1", "view": { "type": "all" }, "row": 0, "rows": 1, "column": 0, "columns": 1 });
        assert_eq!(app.call("table_page", page), Err(Problem::NothingOpen));
    }
}
