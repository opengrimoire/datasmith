//! The command on a folder: what it writes, what it leaves, and its exit codes.

use crate::answer::{TAKEN, Taken};
use crate::args::{Args, Command};
use crate::job::{QUESTION, Question, Stop};
use crate::told::{Answer, Kind};
use crate::watch::Pace;
use crate::{start, start_with, watched};
use ds_engine::{Resources, Work};
use ds_import::Limits;
use ds_project::pipeline::{Export, Pipeline, export};
use ds_recipe::copies::Language;
use ds_recipe::ids::{ProjectId, ValueId};
use ds_recipe::place::Place;
use ds_recipe::private::Private;
use ds_recipe::recipe::{Destination, Input, Key, Recipe, Way};
use ds_run::files::Opened;
use ds_run::join::Target;
use ds_run::propose::Draft;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;

pub(crate) const SALES: &str =
    "Folio;Cliente;Importe\nA-1;Ana;1,50\nA-2;Luis;2,00\nA-3;Eva;3,25\nA-4;Ana;4,00\n";

/// A home with a file of sales, and a pipeline folder that reads it into a database in SQLite.
pub(crate) struct Folder {
    pub(crate) home: TempDir,
    pub(crate) stop: Stop,
}

impl Folder {
    pub(crate) fn new(language: Language) -> Self {
        Self::with(language, |_, _, _| {})
    }

    /// The same, after a change to the project that the app would export.
    pub(crate) fn with(
        language: Language,
        change: impl FnOnce(&TempDir, &mut Recipe, &mut Private),
    ) -> Self {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("ventas.csv");
        std::fs::write(&file, SALES).unwrap();
        let (mut recipe, mut private) = project(&home, &file);
        recipe.destination = Some(Destination::Sqlite { way: Way::Replace });
        private.destination = Some(Place::File(home.path().join("ventas.sqlite")));
        change(&home, &mut recipe, &mut private);
        let exported = Export {
            recipe: &recipe,
            private: &private,
            language,
            version: "0.1.0",
            keys: &BTreeMap::new(),
            marks: &BTreeMap::new(),
            saved: None,
            runs: &[],
            replaces_answer: false,
            extras: &[],
        };
        export(&home.path().join("pipeline"), &exported).unwrap();
        Self {
            home,
            stop: Stop::default(),
        }
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.home.path().join("pipeline")
    }

    pub(crate) fn database(&self) -> PathBuf {
        self.home.path().join("ventas.sqlite")
    }

    fn write(&self, text: &str) {
        std::fs::write(self.home.path().join("ventas.csv"), text).unwrap();
    }

    pub(crate) fn pipeline(&self) -> Pipeline {
        Pipeline::open(&self.folder()).unwrap()
    }

    fn question(&self) -> Option<Question> {
        self.pipeline().read_state(QUESTION).unwrap()
    }

    /// Does a command on the folder, and gives its exit code and what it wrote.
    pub(crate) fn datasmith(&self, words: &[&str]) -> (u8, String) {
        let folder = [OsString::from("--folder"), self.folder().into()];
        let words = words.iter().map(OsString::from).chain(folder);
        let mut out = Vec::new();
        let code = start(words, &self.stop, &mut out);
        (code, String::from_utf8(out).unwrap())
    }

    /// Does a command on the folder, and gives its exit code and the notifications that it showed.
    fn told(&self, words: &[&str]) -> (u8, Vec<(String, String)>) {
        let folder = [OsString::from("--folder"), self.folder().into()];
        let words = words.iter().map(OsString::from).chain(folder);
        let told = std::cell::RefCell::new(Vec::new());
        let notify = |title: &str, text: &str| {
            told.borrow_mut().push((title.to_owned(), text.to_owned()));
        };
        let code = start_with(words, &self.stop, &mut Vec::new(), &notify);
        (code, told.into_inner())
    }

    pub(crate) fn json(&self, words: &[&str]) -> (u8, serde_json::Value) {
        let (code, text) = self.datasmith(&[words, &["--json"]].concat());
        (code, serde_json::from_str(&text).unwrap())
    }
}

/// The recipe that the app makes for a file, with no open question.
fn project(home: &TempDir, file: &std::path::Path) -> (Recipe, Private) {
    let resources = Resources {
        memory_mb: 256,
        threads: 2,
        disk_mb: 256,
    };
    let app = home.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let work = Work::open(&app, "work.duckdb", resources).unwrap();
    let mut recipe = Recipe::new(ProjectId(1), "Ventas".to_owned());
    let mut private = Private::default();
    let mut opened = Opened::new(file, None, Limits::default(), Arc::default()).unwrap();
    let tables = opened.tables(&work).unwrap();
    let draft = Draft::new(&work, tables.clone(), 2026).unwrap();
    let before = private.values.clone();
    let values = &mut private.values;
    let mut keep = |value| {
        let id = ValueId(values.len() as u64 + 1);
        values.insert(id, value);
        Ok(id)
    };
    let mut target = Target {
        recipe: &mut recipe,
        keep: &mut keep,
        values: &before,
    };
    let chosen = draft.proposed("ventas.csv");
    let added = draft
        .add(&work, &mut target, "ventas.csv", &chosen, None)
        .unwrap();
    private
        .places
        .insert(added.source, file.to_path_buf().into());
    for (_, area, found) in &added.tables {
        private.shapes.insert(*area, found.remembered(&tables.hash));
    }
    private.contents.insert(added.source, tables.hash.clone());
    for area in recipe.sources.iter_mut().flat_map(|one| &mut one.areas) {
        area.open.clear();
    }
    for step in recipe.tables.iter_mut().flat_map(|one| &mut one.steps) {
        step.open = false;
    }
    // The number of the sale names each row.
    let table = &recipe.tables[0];
    let Input::Areas { columns, .. } = &table.input else {
        panic!("the table reads a file")
    };
    let key = Key::Columns {
        columns: vec![columns[0].id],
    };
    recipe.set_key(table.id, Some(key)).unwrap();
    (recipe, private)
}

#[test]
fn a_check_changes_nothing_and_a_run_saves_the_tables() {
    let folder = Folder::new(Language::En);
    let (code, checked) = folder.json(&["check"]);
    assert_eq!(code, 0, "{checked}");
    assert_eq!(checked["parts"][0]["state"], "ready");
    assert_eq!(checked["parts"][0]["tables"][0]["rows"], 4);
    assert!(!folder.database().exists());

    let (code, said) = folder.datasmith(&["run"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.starts_with("Destination: saved\n"), "{said}");
    assert!(said.contains(": 4 rows\n"), "{said}");
    assert!(folder.database().exists());

    let (code, again) = folder.json(&["run"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["parts"][0]["state"], "nothingNew");
    assert_eq!(again["exit"], 0);
    assert_eq!(again["command"], "run");
}

#[test]
fn a_new_row_of_the_file_is_saved_by_the_next_run() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    folder.write(&format!("{SALES}A-5;Luz;9,00\n"));
    let (code, saved) = folder.json(&["run"]);
    assert_eq!(code, 0, "{saved}");
    assert_eq!(saved["parts"][0]["state"], "saved");
    assert_eq!(saved["parts"][0]["tables"][0]["rows"], 5);
}

#[test]
fn the_folder_speaks_the_language_of_its_settings() {
    let folder = Folder::new(Language::Es);
    let (code, said) = folder.datasmith(&["run"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.starts_with("Destino: guardado\n"), "{said}");
    assert!(said.contains(": 4 filas\n"), "{said}");
}

#[test]
fn a_file_without_a_needed_column_stops_with_code_2_and_only_the_app_can_answer() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let before = std::fs::read(folder.database()).unwrap();
    folder.write("Folio;Cliente\nA-1;Ana\nA-2;Luis\nA-3;Eva\nA-4;Ana\n");

    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 2, "{said}");
    assert_eq!(said["parts"][0]["state"], "waits");
    assert_eq!(said["parts"][0]["question"]["kind"], "noColumns");
    assert_eq!(said["parts"][0]["question"]["columns"][0], "Importe");
    assert_eq!(said["parts"][0]["answers"].as_array().unwrap().len(), 0);
    let question = folder.question().unwrap();
    assert_eq!(question.notice.kind, Kind::NoColumns);

    let (code, shown) = folder.datasmith(&["answer"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("Importe"), "{shown}");
    assert!(shown.contains("open the project in the app"), "{shown}");

    let (code, wrong) = folder.datasmith(&["answer", "accept"]);
    assert_eq!(code, 1, "{wrong}");
    assert!(folder.question().is_some());
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);
}

#[test]
fn a_file_with_far_fewer_rows_stops_with_code_2_and_its_answer_lets_the_run_save() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let before = std::fs::read(folder.database()).unwrap();
    folder.write("Folio;Cliente;Importe\nA-1;Ana;1,50\n");

    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 2, "{said}");
    assert_eq!(said["parts"][0]["state"], "waits");
    assert_eq!(said["parts"][0]["question"]["kind"], "fewRows");
    assert_eq!(said["parts"][0]["question"]["before"]["count"], 4);
    assert_eq!(said["parts"][0]["question"]["now"]["count"], 1);
    assert_eq!(said["parts"][0]["answers"][0]["word"], "accept");
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);
    let question = folder.question().unwrap();
    assert_eq!(question.notice.kind, Kind::FewRows);
    assert_eq!(question.notice.answers, [Answer::Accept]);

    let (code, shown) = folder.datasmith(&["answer"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("datasmith answer accept"), "{shown}");

    let (code, wrong) = folder.datasmith(&["answer", "yes"]);
    assert_eq!(code, 1, "{wrong}");
    assert!(folder.question().is_some());
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);

    // An answer that names another question is not used.
    let mark = said["parts"][0]["mark"].as_str().unwrap().to_owned();
    let (code, other) = folder.datasmith(&["answer", "accept", "--question", "0000000000000000"]);
    assert_eq!(code, 2, "{other}");
    assert!(folder.question().is_some());

    let (code, taken) = folder.datasmith(&["answer", "accept", "--question", &mark]);
    assert_eq!(code, 0, "{taken}");
    assert!(folder.question().is_none());
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);

    let (code, saved) = folder.json(&["run"]);
    assert_eq!(code, 0, "{saved}");
    assert_eq!(saved["parts"][0]["state"], "saved");
    assert_eq!(saved["parts"][0]["tables"][0]["rows"], 1);
}

#[test]
fn a_column_with_another_name_is_asked_and_yes_changes_the_recipe_of_the_folder() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let revision = folder.pipeline().manifest().revision;
    folder.write(&SALES.replace("Importe", "Monto"));

    let (code, said) = folder.json(&["check"]);
    assert_eq!(code, 2, "{said}");
    assert_eq!(said["parts"][0]["question"]["kind"], "sameColumn");
    assert_eq!(said["parts"][0]["question"]["other"], "Monto");
    assert!(!folder.pipeline().is_answered().unwrap());

    let (code, taken) = folder.datasmith(&["answer", "yes"]);
    assert_eq!(code, 0, "{taken}");
    assert!(folder.pipeline().is_answered().unwrap());
    assert!(folder.pipeline().manifest().revision > revision);
    // The app reads this, to show the answer before it takes the recipe in.
    let kept: Vec<Taken> = folder.pipeline().read_state(TAKEN).unwrap().unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].answer, Answer::Yes);
    assert_eq!(kept[0].notice.kind, Kind::SameColumn);

    let (code, saved) = folder.json(&["run"]);
    assert_eq!(code, 0, "{saved}");
    assert_eq!(saved["parts"][0]["tables"][0]["rows"], 4);
    // The old name still works, because the recipe knows both.
    folder.write(&format!("{SALES}A-5;Luz;9,00\n"));
    assert_eq!(folder.datasmith(&["run"]).0, 0);
}

#[test]
fn an_answer_for_a_question_that_changed_is_not_used() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    folder.write("Folio;Cliente;Importe\nA-1;Ana;1,50\n");
    assert_eq!(folder.datasmith(&["run"]).0, 2);
    // The file is right again before the person answers.
    folder.write(SALES);
    let (code, said) = folder.datasmith(&["answer", "accept"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("The question changed"), "{said}");
    assert!(folder.question().is_none());
    let answers: Option<serde_json::Value> = folder.pipeline().read_state("answers").unwrap();
    assert!(answers.is_none());
}

#[test]
fn a_file_that_is_gone_stops_with_code_2_and_the_database_stays() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let before = std::fs::read(folder.database()).unwrap();
    std::fs::remove_file(folder.home.path().join("ventas.csv")).unwrap();
    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 2, "{said}");
    assert_eq!(said["parts"][0]["question"]["kind"], "file");
    assert_eq!(said["parts"][0]["question"]["details"][0], "gone");
    assert_eq!(said["parts"][0]["answers"].as_array().unwrap().len(), 0);
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);
}

#[test]
fn only_one_command_works_on_a_folder_at_the_same_time() {
    let folder = Folder::new(Language::En);
    let pipeline = folder.pipeline();
    let lock = pipeline.lock().unwrap();
    let (code, said) = folder.datasmith(&["run"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("Another run uses this folder"), "{said}");
    assert!(!folder.database().exists());
    drop(lock);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
}

#[test]
fn a_stop_ends_with_code_1_and_leaves_no_database() {
    let folder = Folder::new(Language::En);
    assert!(!folder.stop.now());
    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 1, "{said}");
    assert_eq!(said["parts"][0]["state"], "stopped");
    assert!(!folder.database().exists());
    assert!(folder.stop.now());
}

#[test]
fn a_folder_that_is_no_pipeline_and_wrong_words_end_with_code_1() {
    let home = tempfile::tempdir().unwrap();
    let stop = Stop::default();
    let mut out = Vec::new();
    let words = ["run", "--folder"].map(OsString::from);
    let words = words.into_iter().chain([home.path().into()]);
    assert_eq!(start(words, &stop, &mut out), 1);
    let said = String::from_utf8(out).unwrap();
    assert!(said.contains("pipeline.json"), "{said}");

    let mut out = Vec::new();
    assert_eq!(start([OsString::from("launch")], &stop, &mut out), 1);
    let mut out = Vec::new();
    assert_eq!(start([OsString::from("help")], &stop, &mut out), 0);
    assert!(String::from_utf8(out).unwrap().contains("datasmith answer"));
}

#[test]
fn settings_without_the_place_of_the_file_end_with_code_2() {
    let folder = Folder::new(Language::En);
    let settings = folder.folder().join("settings.toml");
    let text = std::fs::read_to_string(&settings).unwrap();
    let from = text.find("[sources.").unwrap();
    let to = text.find("[destination]").unwrap();
    std::fs::write(&settings, format!("{}{}", &text[..from], &text[to..])).unwrap();
    let (code, said) = folder.datasmith(&["check"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("settings.toml"), "{said}");
}

#[test]
fn a_file_that_breaks_a_rule_of_the_database_stops_with_code_3() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let before = std::fs::read(folder.database()).unwrap();
    folder.write(&format!("{SALES}A-1;Luz;9,00\nA-2;Luz;9,00\n"));
    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 3, "{said}");
    assert_eq!(said["parts"][0]["state"], "waits");
    assert_eq!(said["parts"][0]["question"]["kind"], "key");
    assert_eq!(said["parts"][0]["question"]["rows"], 2);
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);
    let (code, checked) = folder.json(&["check"]);
    assert_eq!(code, 3, "{checked}");
}

#[test]
fn a_run_that_needs_a_person_shows_a_notification_without_values_when_it_is_asked_to() {
    let folder = Folder::new(Language::Es);
    // A run that saves has nothing to tell.
    assert_eq!(folder.told(&["run", "--notify"]), (0, Vec::new()));

    folder.write("Folio;Cliente\nA-1;Ana\nA-2;Luis\nA-3;Eva\nA-4;Ana\n");
    assert_eq!(folder.told(&["run"]), (2, Vec::new()));
    // A check is the work of a person at the terminal.
    assert_eq!(folder.told(&["check", "--notify"]), (2, Vec::new()));
    let (code, told) = folder.told(&["run", "--notify"]);
    assert_eq!(code, 2);
    let name = folder.pipeline().recipe().unwrap().name;
    let text = "Una ejecución se detuvo y te necesita. Abre el proyecto en Datasmith para ver qué pregunta.";
    assert_eq!(told, [(name, text.to_owned())]);

    folder.write(&format!("{SALES}A-1;Luz;9,00\nA-2;Luz;9,00\n"));
    let (code, told) = folder.told(&["run", "--notify"]);
    assert_eq!(code, 3);
    assert_eq!(told.len(), 1);
    assert!(told[0].1.starts_with("Una regla del proyecto"), "{told:?}");
    for planted in ["Luz", "A-1", "9,00", "Importe", "Cliente"] {
        assert!(!told[0].1.contains(planted), "{told:?}");
    }
}

#[test]
fn a_database_for_a_folder_that_is_not_there_stops_with_code_2_and_makes_no_folder() {
    let folder = Folder::new(Language::En);
    let settings = folder.folder().join("settings.toml");
    let text = std::fs::read_to_string(&settings).unwrap();
    let from = text.find("[destination]").unwrap();
    let elsewhere = "[destination]\npath = \"not there/ventas.sqlite\"\n";
    std::fs::write(&settings, format!("{}{elsewhere}", &text[..from])).unwrap();

    for command in ["check", "run"] {
        let (code, said) = folder.datasmith(&[command]);
        assert_eq!(code, 2, "{said}");
        assert!(said.contains("settings.toml"), "{said}");
        assert!(!folder.folder().join("not there").exists());
        assert!(folder.question().is_none());
    }
}

#[test]
fn an_answer_that_no_run_needed_is_forgotten_when_a_run_ends_well() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let short = "Folio;Cliente;Importe\nA-1;Ana;1,50\n";
    folder.write(short);
    assert_eq!(folder.datasmith(&["run"]).0, 2);
    assert_eq!(folder.datasmith(&["answer", "accept"]).0, 0);

    // The person sees the mistake, and puts the right file back. The run has nothing to save.
    folder.write(SALES);
    let before = std::fs::read(folder.database()).unwrap();
    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 0, "{said}");

    // The short file comes again another day. The old answer does not let it through.
    folder.write(short);
    let (code, said) = folder.json(&["run"]);
    assert_eq!(code, 2, "{said}");
    assert_eq!(said["parts"][0]["question"]["kind"], "fewRows");
    assert_eq!(std::fs::read(folder.database()).unwrap(), before);
}

#[test]
fn the_list_of_answers_says_how_the_program_starts_and_what_to_do_when_none_is_right() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    folder.write("Folio;Cliente;Importe\nA-1;Ana;1,50\n");
    let (code, said) = folder.datasmith(&["run"]);
    assert_eq!(code, 2, "{said}");
    let start = format!("{} answer accept", crate::text::PROGRAM);
    assert!(said.contains(&start), "{said}");
    assert!(said.contains("do not answer"), "{said}");
    assert!(said.contains("can leave the database"), "{said}");

    let (code, taken) = folder.datasmith(&["answer", "accept"]);
    assert_eq!(code, 0, "{taken}");
    assert!(taken.contains("Start the run again"), "{taken}");
}

/// What a watch wrote, for a test that reads it while the watch works.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Written {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    /// The reports of the runs, one in each line.
    fn runs(&self) -> Vec<serde_json::Value> {
        let text = self.text();
        let lines = text.lines();
        lines
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Waits until the watch wrote this number of reports.
    fn waits_for(&self, runs: usize) -> Vec<serde_json::Value> {
        let end = Instant::now() + Duration::from_secs(120);
        while self.runs().len() < runs {
            assert!(
                Instant::now() < end,
                "the watch did not run: {}",
                self.text()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        self.runs()
    }
}

const QUIET: Duration = Duration::from_millis(600);

/// Stops a watch also when its test fails, so that the test ends.
struct AtEnd<'a>(&'a Stop);

impl Drop for AtEnd<'_> {
    fn drop(&mut self) {
        self.0.now();
    }
}

impl Folder {
    /// The words of a watch on the folder.
    fn watch(&self, json: bool) -> Args {
        Args {
            command: Command::Watch,
            folder: Some(self.folder()),
            json,
            notify: false,
            wait: None,
            question: None,
        }
    }

    /// Watches the folder until `during` ends, and gives the exit code of the watch.
    fn watched(&self, out: &Written, during: impl FnOnce()) -> u8 {
        let pace = Pace {
            quiet: QUIET,
            look: QUIET / 6,
        };
        let args = self.watch(true);
        let stop = Stop::default();
        let mut out = out.clone();
        std::thread::scope(|scope| {
            let watch = scope.spawn(|| watched(&args, pace, &stop, &mut out, &|_, _| {}));
            let end = AtEnd(&stop);
            during();
            drop(end);
            watch.join().unwrap()
        })
    }
}

#[test]
fn a_watch_runs_when_a_file_is_complete_and_never_changes_the_files_of_the_person() {
    let folder = Folder::new(Language::En);
    let file = folder.home.path().join("ventas.csv");
    let more = format!("{SALES}A-5;Luz;9,00\nA-6;Eva;1,25\n");
    let out = Written::default();
    let code = folder.watched(&out, || {
        // The file that was there before the watch is read one time.
        let runs = out.waits_for(1);
        assert_eq!(runs[0]["parts"][0]["state"], "saved", "{}", runs[0]);
        assert_eq!(runs[0]["parts"][0]["tables"][0]["rows"], 4);
        assert_eq!(runs[0]["command"], "watch");
        // Another program writes the file in two parts. The first part ends in the middle of a row.
        let (first, rest) = more.split_at(SALES.len() + 9);
        std::fs::write(&file, first).unwrap();
        std::thread::sleep(QUIET / 6);
        let mut open = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        open.write_all(rest.as_bytes()).unwrap();
        drop(open);
        let runs = out.waits_for(2);
        assert_eq!(runs[1]["parts"][0]["state"], "saved", "{}", runs[1]);
        assert_eq!(runs[1]["parts"][0]["tables"][0]["rows"], 6);
        // Nothing changes, so nothing runs.
        std::thread::sleep(QUIET * 2);
        assert_eq!(out.runs().len(), 2);
    });
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), more);

    // A watch that starts again knows the files that it read.
    let again = Written::default();
    let code = folder.watched(&again, || std::thread::sleep(QUIET * 2));
    assert_eq!((code, again.text()), (0, String::new()));
    // A file that came while nobody watched is read by the next watch.
    folder.write(&format!("{more}A-7;Ana;2,00\n"));
    let later = Written::default();
    let code = folder.watched(&later, || {
        let runs = later.waits_for(1);
        assert_eq!(runs[0]["parts"][0]["tables"][0]["rows"], 7, "{}", runs[0]);
    });
    assert_eq!(code, 0);
}

#[test]
fn a_watch_tries_a_failed_run_again_with_the_same_files() {
    let folder = Folder::new(Language::En);
    // Something that is not a database is where the database must be.
    std::fs::create_dir_all(folder.database().join("inside")).unwrap();
    let out = Written::default();
    let code = folder.watched(&out, || {
        let runs = out.waits_for(2);
        assert_eq!(
            (&runs[0]["exit"], &runs[1]["exit"]),
            (&serde_json::json!(1), &serde_json::json!(1)),
            "{runs:?}"
        );
        std::fs::remove_dir_all(folder.database()).unwrap();
        // No file changed, and the watch still saves them when the place works again.
        let end = Instant::now() + Duration::from_secs(120);
        while out.runs().last().is_some_and(|run| run["exit"] != 0) {
            assert!(Instant::now() < end, "{}", out.text());
            std::thread::sleep(Duration::from_millis(20));
        }
        let runs = out.runs();
        let last = runs.last().unwrap();
        assert_eq!(last["parts"][0]["state"], "saved", "{last}");
    });
    assert_eq!(code, 0);
}

#[test]
fn a_question_stops_a_watch_from_running_again_until_the_person_answers() {
    let folder = Folder::new(Language::En);
    assert_eq!(folder.datasmith(&["run"]).0, 0);
    let out = Written::default();
    let code = folder.watched(&out, || {
        out.waits_for(1);
        // A file with far fewer rows needs a person.
        folder.write("Folio;Cliente;Importe\nA-1;Ana;1,50\n");
        let runs = out.waits_for(2);
        assert_eq!(runs[1]["exit"], 2, "{}", runs[1]);
        std::thread::sleep(QUIET * 2);
        assert_eq!(out.runs().len(), 2);
        // The answer comes from another terminal, and the watch does the run that waited.
        let (code, said) = folder.datasmith(&["answer", "accept"]);
        assert_eq!(code, 0, "{said}");
        let runs = out.waits_for(3);
        assert_eq!(runs[2]["exit"], 0, "{}", runs[2]);
        assert_eq!(runs[2]["parts"][0]["tables"][0]["rows"], 1);
    });
    assert_eq!(code, 0);
}

#[test]
fn a_watch_says_that_it_waits_and_ends_with_code_0_when_it_is_stopped() {
    for (language, said) in [
        (Language::En, "Waiting for new files. Stop with Ctrl+C.\n"),
        (
            Language::Es,
            "Esperando archivos nuevos. Detén con Ctrl+C.\n",
        ),
    ] {
        let folder = Folder::new(language);
        folder.stop.now();
        assert_eq!(folder.datasmith(&["watch"]), (0, said.to_owned()));
        assert!(!folder.database().exists());
    }
}

#[test]
fn a_watch_on_a_folder_that_cannot_run_says_why_and_ends() {
    let folder = Folder::new(Language::En);
    let settings = folder.folder().join("settings.toml");
    let text = std::fs::read_to_string(&settings).unwrap();
    let from = text.find("[sources.").unwrap();
    let to = text.find("[destination]").unwrap();
    std::fs::write(&settings, format!("{}{}", &text[..from], &text[to..])).unwrap();
    let (code, said) = folder.datasmith(&["watch"]);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("settings.toml"), "{said}");
    let nowhere = folder.home.path().join("nowhere");
    let words = ["watch", "--folder"].map(OsString::from);
    let words = words.into_iter().chain([nowhere.into()]);
    let mut out = Vec::new();
    assert_eq!(start(words, &folder.stop, &mut out), 1);
}
