//! Copies in their destination.

use super::{Clinic, PEOPLE, VISITS, key, quiet};
use crate::RunError;
use crate::compare::Accepted;
use crate::protect::measure::{Block, limit};
use crate::protect::save::{End, Refusal, check, save};
use crate::run::{Run, State};
use crate::save::{Decision, Target};
use crate::tests::save::rows_of;
use crate::tests::{Test, context};

use ds_postgres::Password;
use ds_postgres::testing::Database;
use ds_project::runs::{Cause, Dictionary, Outcome, Record, Runs};
use ds_protect::key::Key as Secret;
use ds_recipe::copies::{self, CopyKey, Method};
use ds_recipe::formula::Language;
use ds_recipe::ids::KeyId;
use ds_recipe::place::Place;
use ds_recipe::recipe::{Destination, FilesFormat, Way};

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Texts that are only in the original: names, addresses, codes, birthdays, and the files that it comes from.
const PLANTED: [&str; 7] = [
    "Persona N",
    "correo.example",
    "P-0",
    "V-0",
    "1957-08-15",
    "pacientes.csv",
    "consultas.csv",
];

struct Copying {
    clinic: Clinic,
    runs: Runs,
    /// Everything that a run writes outside of the working data is in here.
    folder: PathBuf,
    place: Place,
    password: Password,
}

impl Copying {
    fn new(name: &str, destination: Destination) -> Self {
        Self::of(Clinic::new(quiet), name, destination)
    }

    /// A person saw the result and accepts it.
    fn of(mut clinic: Clinic, name: &str, destination: Destination) -> Self {
        let folder = clinic.test.folder.path().join("copia");
        fs::create_dir(&folder).unwrap();
        clinic.copy.destination = destination;
        let seen = clinic.make(&key(1));
        clinic.copy.accepted = Some(limit(&seen.remains));
        seen.remove(&clinic.test.work).unwrap();
        let mut copying = Self {
            runs: Runs::new(folder.join("runs")),
            place: folder.join(name).into(),
            password: Password::default(),
            folder,
            clinic,
        };
        copying.goes_to(copying.place.clone());
        copying
    }

    fn sqlite() -> Self {
        Self::new("copia.sqlite", Destination::Sqlite { way: Way::Replace })
    }

    fn goes_to(&mut self, place: Place) {
        let private = &mut self.clinic.test.private;
        private.copies.insert(self.clinic.copy.id, place.clone());
        self.place = place;
    }

    fn save(&self, key: &Secret) -> (State, Result<End, RunError>) {
        let work = self.clinic.test.work.another().unwrap();
        let password = self.password.clone();
        let run =
            Run::new(&work).with_servers("d1".to_owned(), Arc::new(move |_| password.clone()));
        let beside = self.folder.join("copia");
        let target = Target {
            place: &self.place,
            password: &self.password,
            beside: &beside,
            runs: &self.runs,
            accepted: &Accepted::default(),
            language: Language::Spanish,
        };
        let project = (&self.clinic.snapshot(), context());
        let result = run.work(|run| save(run, &work, project, (&self.clinic.copy, key, 2), target));
        // Nothing of the copy stays in the working data.
        let mut left = work.tables().unwrap();
        left.retain(|name| name.starts_with("c_"));
        assert!(left.is_empty(), "{left:?}");
        (run.state(), result)
    }

    fn saves(&self, key: &Secret) {
        let (state, result) = self.save(key);
        assert!(matches!(result, Ok(End::Saved { .. })), "{result:?}");
        assert_eq!(state, State::Finished);
        assert_eq!(self.last().outcome, Outcome::Saved);
    }

    /// The reason why the copy is not written. The old one stays as it was.
    fn is_refused(&self) -> Refusal {
        let read = || self.place.file().map(|place| fs::read(place).ok());
        let before = read();
        let (state, result) = self.save(&key(1));
        let Ok(End::Refused(refusal)) = result else {
            panic!("{result:?}")
        };
        assert_eq!(state, State::NeedsDecision);
        assert!(read() == before, "the place changed");
        let last = self.last();
        assert_eq!(last.outcome, Outcome::NeedsDecision);
        assert_eq!(last.cause, Some(Cause::Protection));
        refusal
    }

    fn last(&self) -> Record {
        self.runs.last(1).unwrap().remove(0).1
    }

    fn rows(&self, sql: &str) -> Vec<String> {
        let rows = rows_of(self.place.file().unwrap(), sql).into_iter();
        rows.map(|row| row.into_iter().flatten().collect())
            .collect()
    }

    /// No file of the copy, its dictionary and its records has a text of the original.
    fn has_nothing_planted(&self) {
        let files = files(&self.folder);
        assert!(files.len() >= 4, "{files:?}");
        for file in files {
            let content = content(&file);
            let content = String::from_utf8_lossy(&content);
            for text in PLANTED {
                assert!(!content.contains(text), "{text} in {file:?}");
            }
        }
    }
}

/// What a file says. The parts of a workbook are compressed, so they are opened first.
fn content(file: &Path) -> Vec<u8> {
    let content = fs::read(file).unwrap();
    if !content.starts_with(b"PK") {
        return content;
    }
    let mut parts = zip::ZipArchive::new(Cursor::new(content)).unwrap();
    let mut all = Vec::new();
    for place in 0..parts.len() {
        let mut part = parts.by_index(place).unwrap();
        part.read_to_end(&mut all).unwrap();
    }
    all
}

/// True when some bytes stand in others.
fn has(content: &[u8], wanted: &[u8]) -> bool {
    content.windows(wanted.len()).any(|part| part == wanted)
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[test]
fn a_copy_in_sqlite_has_valid_relations_and_nothing_of_the_original() {
    let copying = Copying::sqlite();
    copying.saves(&key(1));
    copying.has_nothing_planted();
    let count = |table: &str| copying.rows(&format!("SELECT CAST(count(*) AS TEXT) FROM {table}"));
    assert_eq!(count("personas"), [PEOPLE.to_string()]);
    assert_eq!(count("visitas"), [(PEOPLE * VISITS).to_string()]);
    assert_eq!(
        copying.rows("PRAGMA foreign_key_check"),
        Vec::<String>::new()
    );
    let joined = "SELECT CAST(count(*) AS TEXT) FROM visitas JOIN personas ON paciente = clave";
    assert_eq!(copying.rows(joined), [(PEOPLE * VISITS).to_string()]);
    // The total is true again after the prices changed.
    let wrong = "SELECT CAST(count(*) AS TEXT) FROM visitas \
                 WHERE abs(cantidad * CAST(precio AS REAL) - CAST(total AS REAL)) > 0.001";
    assert_eq!(copying.rows(wrong), ["0"]);
}

#[test]
fn the_rows_of_a_copy_have_their_own_order() {
    let copying = Copying::sqlite();
    copying.saves(&key(1));
    let order = || copying.rows("SELECT CAST(cantidad AS TEXT) FROM visitas ORDER BY rowid");
    let first = order();
    let original: Vec<_> = (0..PEOPLE * VISITS).map(|visit| visit % 4 + 1).collect();
    let same = first.iter().zip(&original);
    let same = same.filter(|(own, original)| **own == original.to_string());
    // By chance it is one of four.
    assert!(same.count() < PEOPLE * VISITS / 2);
    // Another key gives another order, and the same key the same one.
    copying.saves(&key(1));
    assert_eq!(order(), first);
    copying.saves(&key(2));
    assert_ne!(order(), first);
}

#[test]
fn a_dictionary_of_a_copy_says_what_happened_and_not_where_it_comes_from() {
    let copying = Copying::sqlite();
    copying.saves(&key(1));
    let read = |end: &str| {
        fs::read_to_string(
            copying
                .folder
                .join(format!("copia.sqlite.dictionary.{end}")),
        )
        .unwrap()
    };
    let page = read("html");
    for text in [
        "Esta es una copia protegida.",
        "Hay un código secreto en lugar de cada uno",
        "Son inventados.",
        "Se calculó de nuevo con otras columnas de esta copia",
    ] {
        assert!(page.contains(text), "{text}");
    }
    let json = read("json");
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["protected"], true);
    for table in json["tables"].as_array().unwrap() {
        assert_eq!(table["from"], serde_json::json!([]));
        for column in table["columns"].as_array().unwrap() {
            assert_eq!(column["from"], serde_json::json!([]));
        }
    }
    assert_eq!(json["tables"][0]["columns"][0]["changed"]["type"], "token");
    assert_eq!(
        json["tables"][1]["columns"][5]["changed"]["type"],
        "calculated"
    );
}

#[test]
fn a_report_of_a_copy_says_what_remains_and_has_no_value() {
    let copying = Copying::sqlite();
    copying.saves(&key(1));
    let page = fs::read_to_string(copying.folder.join("copia.sqlite.report.html")).unwrap();
    for text in [
        "Informe de la copia protegida",
        "La copia tiene 40 personas.",
        "Estas columnas describen a una persona:",
        "Hay un código secreto en lugar de cada valor de estas columnas: <code>personas.clave</code>",
        "La clave de esta copia no se guardó.",
        "Para qué sirve todavía la copia",
        "Lo que un archivo solo no puede mostrar",
    ] {
        assert!(page.contains(text), "{text}");
    }
    for text in PLANTED {
        assert!(!page.contains(text), "{text}");
    }
    let written = copying.last().report;
    assert!(
        matches!(written, Some(Dictionary::Written { name, .. }) if name == "copia.sqlite.report.html")
    );

    // Two copies were written before with a key that this computer keeps.
    let mut clinic = Clinic::new(quiet);
    clinic.copy.key = CopyKey::Kept { id: KeyId(7) };
    let destination = Destination::Sqlite { way: Way::Replace };
    let copying = Copying::of(clinic, "copia.sqlite", destination);
    copying.saves(&key(1));
    let page = fs::read_to_string(copying.folder.join("copia.sqlite.report.html")).unwrap();
    assert!(page.contains("Copias hechas con la misma clave, con esta: 3."));
}

#[test]
fn a_copy_in_text_files_has_nothing_of_the_original() {
    let destination = Destination::Files {
        format: FilesFormat::Csv,
    };
    let copying = Copying::new("tablas", destination);
    copying.saves(&key(1));
    copying.has_nothing_planted();
    // The report is in the folder, and the next run knows it as its own file.
    assert!(copying.place.file().unwrap().join("report.html").is_file());
    copying.saves(&key(1));
    assert!(copying.place.file().unwrap().join("report.html").is_file());
    let table = fs::read_to_string(copying.place.file().unwrap().join("personas.csv"));
    assert_eq!(table.unwrap().lines().count(), PEOPLE + 1);
}

#[test]
fn a_copy_in_a_server_has_valid_relations_and_nothing_of_the_original() {
    let Some(database) = Database::new() else {
        return;
    };
    let mut copying = Copying::new("nada", Destination::Postgres { way: Way::Replace });
    copying.password = database.password.clone();
    copying.goes_to(database.server.clone().into());
    copying.saves(&key(1));
    copying.saves(&key(1));
    let joined = "SELECT count(*)::text FROM public.visitas \
                  JOIN public.personas ON paciente = clave";
    assert_eq!(database.texts(joined), [(PEOPLE * VISITS).to_string()]);
    let relations = "SELECT count(*)::text FROM pg_constraint WHERE contype = 'f' AND convalidated";
    assert_eq!(database.texts(relations), ["1"]);
    let mut all = database.texts("SELECT to_jsonb(one)::text FROM public.personas one");
    all.extend(database.texts("SELECT to_jsonb(one)::text FROM public.visitas one"));
    all.extend(database.texts("SELECT to_jsonb(one)::text FROM public.datasmith_tables one"));
    all.extend(database.texts("SELECT description FROM pg_description WHERE classoid = 1259"));
    for text in PLANTED {
        assert!(!all.iter().any(|row| row.contains(text)), "{text}");
    }
}

#[test]
fn a_copy_waits_until_a_person_accepts_what_remains() {
    let mut copying = Copying::sqlite();
    copying.clinic.copy.accepted = None;
    assert_eq!(copying.is_refused(), Refusal::NotAccepted);
}

#[test]
fn a_worse_copy_does_not_replace_the_old_one() {
    let mut copying = Copying::sqlite();
    copying.saves(&key(1));
    copying.clinic.copy.accepted = Some(copies::Accepted::default());
    assert!(matches!(copying.is_refused(), Refusal::Worse(_)));
}

#[test]
fn a_new_file_with_a_name_in_a_note_does_not_replace_the_old_copy() {
    let mut copying = Copying::sqlite();
    copying.saves(&key(1));
    let (visits, note) = (copying.clinic.visits, 6);
    copying
        .clinic
        .write_visits(|person| format!("Hablar con Persona Número {person}"));
    copying.clinic.change(visits, note, Method::Keep {});
    let Refusal::Blocks(blocks) = copying.is_refused() else {
        panic!("it is not blocked")
    };
    let column = copying.clinic.column(visits, note);
    let is_note =
        |block: &Block| matches!(block, Block::Leftover { column: own, .. } if *own == column);
    assert!(blocks.iter().any(is_note), "{blocks:?}");
}

#[test]
fn a_file_name_with_an_identifier_stops_the_copy() {
    let mut copying = Copying::sqlite();
    let place = copying.folder.join("persona7@correo.example.sqlite");
    copying.goes_to(place.into());
    let expected = Refusal::Blocks(vec![Block::Name {
        table: None,
        column: None,
    }]);
    assert_eq!(copying.is_refused(), expected);
}

#[test]
fn a_copy_never_takes_the_place_of_the_original_or_of_another_copy() {
    let mut copying = Copying::sqlite();
    let own = copying.place.clone();
    let source = copying.clinic.test.folder.path().join("consultas.csv");
    copying.goes_to(source.into());
    assert_eq!(copying.is_refused(), Refusal::Original);
    copying.goes_to(own.clone());
    copying.clinic.test.private.destination = Some(own.clone());
    assert_eq!(copying.is_refused(), Refusal::Original);
    copying.clinic.test.private.destination = None;
    let recipe = &mut copying.clinic.test.recipe;
    let id = ds_recipe::ids::CopyId(recipe.take_id());
    let other = copies::ProtectedCopy {
        id,
        name: "Otra".to_owned(),
        ..copying.clinic.copy.clone()
    };
    recipe.copies = vec![copying.clinic.copy.clone(), other];
    let private = &mut copying.clinic.test.private;
    private.copies.insert(id, own);
    assert_eq!(copying.is_refused(), Refusal::Original);
}

#[test]
fn a_file_of_others_is_not_replaced_without_a_question() {
    let copying = Copying::sqlite();
    fs::write(copying.place.file().unwrap(), "something else").unwrap();
    let (_, result) = copying.save(&key(1));
    match result {
        Ok(End::Waits(Decision::Overwrites { .. })) | Err(RunError::Output(_)) => {}
        other => panic!("{other:?}"),
    }
    let content = fs::read(copying.place.file().unwrap()).unwrap();
    assert_eq!(content, b"something else");
}

#[test]
fn a_decision_of_the_project_comes_before_its_copy() {
    let mut copying = Copying::sqlite();
    let text = "Clave,Nombre,Correo\nP-001,Eva,eva@correo.example\n";
    let path = copying.clinic.test.folder.path().join("pacientes.csv");
    fs::write(path, text).unwrap();
    let (state, result) = copying.save(&key(1));
    assert!(matches!(result, Ok(End::Waits(_))), "{result:?}");
    assert_eq!(state, State::NeedsDecision);
    assert!(!copying.place.file().unwrap().exists());
    copying.clinic.copy.accepted = None;
}

#[test]
fn a_copy_that_leaves_people_out_is_written_without_their_rows() {
    let mut clinic = Clinic::new(quiet);
    clinic.copy.group = 4;
    clinic.copy.leaves_out = true;
    let destination = Destination::Sqlite { way: Way::Replace };
    let copying = Copying::of(clinic, "copia.sqlite", destination);
    copying.saves(&key(1));
    copying.has_nothing_planted();
    let count = |table: &str| copying.rows(&format!("SELECT CAST(count(*) AS TEXT) FROM {table}"));
    // Sixteen of the forty people are in a group of four.
    assert_eq!(
        (count("personas"), count("visitas")),
        (vec!["16".to_owned()], vec!["48".to_owned()])
    );
    assert_eq!(
        copying.rows("PRAGMA foreign_key_check"),
        Vec::<String>::new()
    );
    let joined = "SELECT CAST(count(*) AS TEXT) FROM visitas JOIN personas ON paciente = clave";
    assert_eq!(copying.rows(joined), ["48"]);
    let page = fs::read_to_string(copying.folder.join("copia.sqlite.report.html")).unwrap();
    let gone = "Personas que no están en la copia porque su grupo era demasiado pequeño: 24.";
    assert!(page.contains(gone));
}

#[test]
fn a_copy_in_a_workbook_is_written_again_with_its_report() {
    let destination = Destination::Files {
        format: FilesFormat::Excel,
    };
    let copying = Copying::new("copia.xlsx", destination);
    copying.saves(&key(1));
    copying.saves(&key(1));
    assert!(copying.folder.join("copia.xlsx.report.html").is_file());
    assert!(copying.folder.join("copia.xlsx.dictionary.html").is_file());
    // The city stays as it is, which shows that the parts of the workbook are read.
    let book = content(&copying.folder.join("copia.xlsx"));
    assert!(has(&book, b"Tepic"));
    copying.has_nothing_planted();
}

#[test]
fn a_copy_in_parquet_has_nothing_of_the_original() {
    let destination = Destination::Files {
        format: FilesFormat::Parquet,
    };
    let copying = Copying::new("tablas", destination);
    copying.saves(&key(1));
    // The format can compress a text, but the first one of its kind stays readable.
    let folder = copying.place.file().unwrap();
    assert!(has(&content(&folder.join("personas.parquet")), b"Tepic"));
    copying.has_nothing_planted();
}

#[test]
fn a_key_is_never_in_the_working_data_or_in_a_file_of_the_copy() {
    let bytes: Vec<u8> = (0..32_u8).map(|place| place * 7 + 13).collect();
    let copying = Copying::sqlite();
    copying.saves(&Secret::new(&bytes).unwrap());
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    // Windows lets nobody read the working data while the engine has it open.
    let Test { folder, work, .. } = copying.clinic.test;
    drop(work);
    let all = files(folder.path());
    assert!(
        all.iter().any(|file| file.ends_with("work.duckdb")),
        "{all:?}"
    );
    for file in all {
        let content = content(&file);
        assert!(!has(&content, &bytes), "{file:?}");
        assert!(
            !has(&content.to_ascii_lowercase(), hex.as_bytes()),
            "{file:?}"
        );
    }
}

#[test]
fn a_check_of_a_copy_measures_it_and_writes_nothing() {
    let copying = Copying::sqlite();
    let work = copying.clinic.test.work.another().unwrap();
    let run = Run::new(&work);
    let beside = copying.folder.join("copia");
    let target = Target {
        place: &copying.place,
        password: &copying.password,
        beside: &beside,
        runs: &copying.runs,
        accepted: &Accepted::default(),
        language: Language::Spanish,
    };
    let project = (&copying.clinic.snapshot(), context());
    let copy = (&copying.clinic.copy, &key(1));
    let end = run.work(|run| check(run, &work, project, copy, target));
    let Ok(End::Saved { tables, .. }) = end else {
        panic!("{end:?}")
    };
    let rows: Vec<String> = tables.iter().map(|(_, rows)| rows.to_string()).collect();
    assert_eq!(rows, [PEOPLE.to_string(), (PEOPLE * VISITS).to_string()]);
    assert!(!copying.place.file().unwrap().exists());
    assert!(copying.runs.last(1).unwrap().is_empty());
    let mut left = work.tables().unwrap();
    left.retain(|name| name.starts_with("c_"));
    assert!(left.is_empty(), "{left:?}");
}
