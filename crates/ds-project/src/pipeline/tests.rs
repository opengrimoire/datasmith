use super::*;
use crate::runs::Record;
use ds_recipe::copies::{ProtectedCopy, Receiver};
use ds_recipe::place::{Place, Protection, Server};
use ds_recipe::recipe::{FileFormat, Source, Way};
use tempfile::TempDir;

const KEY: KeyId = KeyId(0x51);

fn source(id: u32, name: &str) -> Source {
    Source {
        id: SourceId(id),
        name: name.to_owned(),
        format: FileFormat::Book {},
        folder: false,
        areas: Vec::new(),
    }
}

fn server() -> Server {
    Server {
        host: "db.example".to_owned(),
        port: 6543,
        database: "sales".to_owned(),
        schema: "shared".to_owned(),
        user: "loader".to_owned(),
        protection: Protection::Checked { authority: None },
    }
}

/// A project with one file, a database in SQLite, and a copy for a server that has a kept key.
fn project(home: &Path) -> (Recipe, Private) {
    let mut recipe = Recipe::new(ProjectId(7), "Sales".to_owned());
    recipe.next_id = 20;
    recipe.sources.push(source(1, "Sales 2026"));
    recipe.destination = Some(Destination::Sqlite { way: Way::Replace });
    recipe.copies.push(ProtectedCopy {
        id: CopyId(5),
        name: "For the university".to_owned(),
        receiver: Receiver::Organization,
        group: 5,
        language: Language::En,
        key: CopyKey::Kept { id: KEY },
        columns: Vec::new(),
        destination: Destination::Postgres { way: Way::Replace },
        leaves_out: false,
        accepted: None,
    });
    let mut private = Private::default();
    let file = Place::File(home.join("sales.xlsx"));
    private.places.insert(SourceId(1), file);
    private
        .contents
        .insert(SourceId(1), "from the app".to_owned());
    private.destination = Some(Place::File(home.join("sales.sqlite")));
    private.copies.insert(CopyId(5), Place::Server(server()));
    (recipe, private)
}

fn export_of<'a>(recipe: &'a Recipe, private: &'a Private) -> Export<'a> {
    const NONE: &BTreeMap<KeyId, u64> = &BTreeMap::new();
    const MARKS: &BTreeMap<CopyId, String> = &BTreeMap::new();
    Export {
        recipe,
        private,
        language: Language::Es,
        version: "0.1.0",
        keys: NONE,
        marks: MARKS,
        saved: None,
        runs: &[],
        replaces_answer: false,
        extras: &[],
    }
}

/// A home and a pipeline folder in it, exported one time.
fn exported() -> (TempDir, Pipeline, Recipe, Private) {
    let home = tempfile::tempdir().unwrap();
    let (recipe, private) = project(home.path());
    let folder = home.path().join("pipeline");
    let pipeline = export(&folder, &export_of(&recipe, &private)).unwrap();
    (home, pipeline, recipe, private)
}

fn settings_of(pipeline: &Pipeline) -> String {
    fs::read_to_string(pipeline.folder().join(SETTINGS)).unwrap()
}

fn secret(pipeline: &Pipeline, name: &str, content: &str) -> PathBuf {
    let folder = pipeline.folder().join(SECRETS);
    private_folder(&folder).unwrap();
    let file = folder.join(name);
    files::replace(&file, content.as_bytes(), Readers::Owner).unwrap();
    file
}

#[test]
fn an_exported_folder_gives_the_project_back_with_the_places_of_its_settings() {
    let (home, pipeline, recipe, private) = exported();
    assert_eq!(pipeline.recipe().unwrap(), recipe);
    assert_eq!(pipeline.manifest().revision, 1);
    assert_eq!(pipeline.language(), Language::Es);
    assert!(!pipeline.is_answered().unwrap());

    let read = pipeline.private(&recipe).unwrap();
    assert_eq!(read, private);
    let settings = settings_of(&pipeline);
    assert!(
        settings.contains("# Sales 2026\n[sources.s1]\n"),
        "{settings}"
    );
    assert!(
        settings.contains("# For the university\n[copies.y5]\n"),
        "{settings}"
    );
    assert!(settings.contains("password_file = "), "{settings}");
    // The places are only in the settings, so that a person changes one file.
    let values = fs::read_to_string(pipeline.folder().join(PRIVATE)).unwrap();
    assert!(
        !values.contains("sales.xlsx") && !values.contains("db.example"),
        "{values}"
    );
    drop(home);
}

#[test]
fn a_path_of_the_settings_starts_at_the_folder_unless_it_starts_at_the_root() {
    let (_home, pipeline, recipe, _) = exported();
    let settings = "language = \"en\"\n[sources.s1]\npath = \"new/sales.xlsx\"\n[destination]\n\
                    host = \"localhost\"\ndatabase = \"d\"\nuser = \"u\"\n";
    fs::write(pipeline.folder().join(SETTINGS), settings).unwrap();
    let pipeline = Pipeline::open(pipeline.folder()).unwrap();
    assert_eq!(pipeline.language(), Language::En);
    // The recipe writes a file of SQLite, so a server is not a place for it.
    assert_eq!(
        pipeline.private(&recipe),
        Err(PipelineError::Place(Thing::Destination))
    );

    let settings = "[sources.s1]\npath = \"new/sales.xlsx\"\n[copies.y5]\nhost = \"localhost\"\n\
                    database = \"d\"\nuser = \"u\"\ntls = \"off\"\n";
    fs::write(pipeline.folder().join(SETTINGS), settings).unwrap();
    let pipeline = Pipeline::open(pipeline.folder()).unwrap();
    let private = pipeline.private(&recipe).unwrap();
    let place = pipeline.folder().join("new/sales.xlsx");
    assert_eq!(private.places[&SourceId(1)], Place::File(place));
    assert_eq!(private.destination, None);
    let Place::Server(server) = &private.copies[&CopyId(5)] else {
        panic!("{private:?}")
    };
    assert_eq!((server.port, server.schema.as_str()), (5432, "public"));
    assert_eq!(server.protection, Protection::Off {});
}

#[test]
fn settings_with_a_mistake_say_the_line_and_a_missing_place_says_the_thing() {
    let (_home, pipeline, recipe, _) = exported();
    let write = |text: &str| fs::write(pipeline.folder().join(SETTINGS), text).unwrap();
    write("language = \"en\"\n[sources.s1]\npath = 7\n");
    let opened = Pipeline::open(pipeline.folder()).map(|_| ());
    assert_eq!(opened, Err(PipelineError::Settings(Some(3))));
    write("language = \"en\"\n\n[sources.s1]\nfolder = \"a\"\n");
    let opened = Pipeline::open(pipeline.folder()).map(|_| ());
    assert_eq!(opened, Err(PipelineError::Settings(Some(4))));

    write("language = \"en\"\n");
    let pipeline = Pipeline::open(pipeline.folder()).unwrap();
    let thing = Thing::Source(SourceId(1));
    assert_eq!(
        pipeline.private(&recipe),
        Err(PipelineError::NoPlace(thing))
    );
    write("[sources.s1]\npath = \"a\"\nhost = \"b\"\n");
    let pipeline = Pipeline::open(pipeline.folder()).unwrap();
    assert_eq!(pipeline.private(&recipe), Err(PipelineError::Place(thing)));
}

#[test]
fn the_settings_of_the_api_are_read_and_a_word_that_is_not_known_is_a_mistake() {
    let (_home, pipeline, _, _) = exported();
    assert_eq!(pipeline.settings().api, Api::default());
    let path = pipeline.folder().join(SETTINGS);
    let before = fs::read_to_string(&path).unwrap();
    let write = |more: &str| fs::write(&path, format!("{before}\n{more}")).unwrap();
    write(
        "[api]\nserves = \"For the bank\"\nport = 9001\nlisten = \"192.168.1.20\"\nhosts = [\"data.example\"]\nupload_mb = 5\n",
    );
    let api = Pipeline::open(pipeline.folder())
        .unwrap()
        .settings()
        .api
        .clone();
    assert_eq!(api.serves.as_deref(), Some("For the bank"));
    assert_eq!((api.port, api.upload_mb), (Some(9001), Some(5)));
    assert_eq!(api.listen, Some("192.168.1.20".parse().unwrap()));
    assert_eq!(api.hosts, ["data.example"]);
    for wrong in [
        "[api]\ntoken = \"x\"\n",
        "[api]\nport = 70000\n",
        "[api]\nlisten = \"everybody\"\n",
    ] {
        write(wrong);
        let opened = Pipeline::open(pipeline.folder()).map(|_| ());
        assert!(
            matches!(opened, Err(PipelineError::Settings(Some(_)))),
            "{wrong}"
        );
    }
}

#[test]
fn a_name_never_writes_a_setting() {
    let home = tempfile::tempdir().unwrap();
    let (mut recipe, mut private) = project(home.path());
    recipe.sources[0].name = "Sales\n[destination]\npath = \"/tmp/other\"\r\u{2028}x".to_owned();
    let strange = home.path().join("a \"quoted\" \\ name\n.xlsx");
    private
        .places
        .insert(SourceId(1), Place::File(strange.clone()));
    let folder = home.path().join("pipeline");
    let pipeline = export(&folder, &export_of(&recipe, &private)).unwrap();
    let read = pipeline.private(&recipe).unwrap();
    assert_eq!(read.places[&SourceId(1)], Place::File(strange));
    assert_eq!(read.destination, private.destination);
}

#[test]
fn a_new_export_keeps_the_settings_and_the_state_and_adds_what_is_new() {
    let (home, pipeline, mut recipe, mut private) = exported();
    let mine = settings_of(&pipeline).replace("sales.xlsx", "moved.xlsx") + "\n# my note\n";
    fs::write(pipeline.folder().join(SETTINGS), &mine).unwrap();
    pipeline
        .write_state("answers", &vec!["kept".to_owned()])
        .unwrap();
    let record = Record::new(Timestamp::now(), Place::File(home.path().join("d")));
    pipeline.runs().start(&record).unwrap();

    recipe.name = "Sales of the year".to_owned();
    recipe.sources.push(source(2, "Returns"));
    let returns = Place::File(home.path().join("returns.xlsx"));
    private.places.insert(SourceId(2), returns.clone());
    let again = export(pipeline.folder(), &export_of(&recipe, &private)).unwrap();

    assert_eq!(again.manifest().revision, 2);
    assert_eq!(again.recipe().unwrap(), recipe);
    let settings = settings_of(&again);
    assert!(settings.starts_with(mine.trim_end()), "{settings}");
    assert!(settings.contains("# Returns\n[sources.s2]\n"), "{settings}");
    let read = again.private(&recipe).unwrap();
    let moved = Place::File(home.path().join("moved.xlsx"));
    assert_eq!(read.places[&SourceId(1)], moved);
    assert_eq!(read.places[&SourceId(2)], returns);
    let answers: Option<Vec<String>> = again.read_state("answers").unwrap();
    assert_eq!(answers, Some(vec!["kept".to_owned()]));
    assert_eq!(again.runs().last(5).unwrap().len(), 1);
}

#[test]
fn an_export_never_takes_the_folder_of_another_thing() {
    let home = tempfile::tempdir().unwrap();
    let (recipe, private) = project(home.path());
    let folder = home.path().join("documents");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("letter.txt"), "mine").unwrap();
    let refused = export(&folder, &export_of(&recipe, &private)).map(|_| ());
    assert_eq!(refused, Err(PipelineError::NotEmpty));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

    let folder = home.path().join("pipeline");
    export(&folder, &export_of(&recipe, &private)).unwrap();
    let mut other = recipe.clone();
    other.id = ProjectId(8);
    let refused = export(&folder, &export_of(&other, &private)).map(|_| ());
    assert_eq!(refused, Err(PipelineError::OtherProject));
    assert_eq!(Pipeline::open(&folder).unwrap().recipe().unwrap(), recipe);

    let empty = home.path().join("empty");
    fs::create_dir(&empty).unwrap();
    let opened = Pipeline::open(&empty).map(|_| ());
    assert_eq!(opened, Err(PipelineError::NotAPipeline));
}

#[test]
fn an_answer_in_the_folder_is_not_lost_by_a_new_export() {
    let (_home, mut pipeline, recipe, private) = exported();
    let mut answered = recipe.clone();
    answered.name = "Sales with an answer".to_owned();
    pipeline.change_recipe(&answered).unwrap();
    assert_eq!(pipeline.manifest().revision, 2);
    assert!(pipeline.is_answered().unwrap());

    let refused = export(pipeline.folder(), &export_of(&recipe, &private)).map(|_| ());
    assert_eq!(refused, Err(PipelineError::Answered));
    let pipeline = Pipeline::open(pipeline.folder()).unwrap();
    assert_eq!(pipeline.recipe().unwrap(), answered);

    // The person saw both, and the recipe of the app stays.
    let replaces = Export {
        replaces_answer: true,
        ..export_of(&recipe, &private)
    };
    let pipeline = export(pipeline.folder(), &replaces).unwrap();
    assert_eq!(pipeline.recipe().unwrap(), recipe);
    assert_eq!(pipeline.manifest().revision, 3);
    assert!(!pipeline.is_answered().unwrap());
}

#[test]
fn what_the_last_saved_run_learned_stays() {
    let (home, pipeline, recipe, mut private) = exported();
    let read = pipeline.private(&recipe).unwrap();
    assert_eq!(read.contents[&SourceId(1)], "from the app");

    // The folder ran and saved after the app did.
    let mut learned = read;
    learned
        .contents
        .insert(SourceId(1), "from the folder".to_owned());
    pipeline.learn(&learned).unwrap();
    let mut record = Record::new(Timestamp::now(), Place::File(home.path().join("d")));
    let id = pipeline.runs().start(&record).unwrap();
    record.outcome = Outcome::Saved;
    record.ended = Some(Timestamp::now());
    pipeline.runs().write(&id, &record).unwrap();

    private
        .contents
        .insert(SourceId(2), "only the app".to_owned());
    let before = Timestamp::now() - jiff::SignedDuration::from_hours(1);
    let older = Export {
        saved: Some(before),
        ..export_of(&recipe, &private)
    };
    let pipeline = export(pipeline.folder(), &older).unwrap();
    let read = pipeline.private(&recipe).unwrap();
    assert_eq!(read.contents[&SourceId(1)], "from the folder");
    assert_eq!(read.contents[&SourceId(2)], "only the app");

    // The app saved after the folder did.
    let after = Timestamp::now() + jiff::SignedDuration::from_hours(1);
    let newer = Export {
        saved: Some(after),
        ..export_of(&recipe, &private)
    };
    let pipeline = export(pipeline.folder(), &newer).unwrap();
    let read = pipeline.private(&recipe).unwrap();
    assert_eq!(read.contents[&SourceId(1)], "from the app");
}

#[test]
fn the_app_learns_from_the_runs_of_its_folder_when_both_save_in_the_same_place() {
    let (home, pipeline, recipe, mut private) = exported();
    let place = private.destination.clone().unwrap();
    let mut learned = pipeline.private(&recipe).unwrap();
    learned
        .contents
        .insert(SourceId(1), "from the folder".to_owned());
    pipeline.learn(&learned).unwrap();
    let of_app = [(None, Runs::new(home.path().join("app/runs")))];
    private
        .contents
        .insert(SourceId(2), "only the app".to_owned());

    // No run of the folder saved, so the app knows more.
    let mut ours = private.clone();
    assert!(!pipeline.teach(&mut ours, None, &of_app).unwrap());
    assert_eq!(ours.contents[&SourceId(1)], "from the app");
    assert!(of_app[0].1.last(5).unwrap().is_empty());

    let mut record = Record::new(Timestamp::now(), place);
    let id = pipeline.runs().start(&record).unwrap();
    record.outcome = Outcome::Saved;
    record.ended = Some(Timestamp::now());
    pipeline.runs().write(&id, &record).unwrap();

    // The app saved after that run.
    let later = Timestamp::now() + jiff::SignedDuration::from_hours(1);
    assert!(!pipeline.teach(&mut ours, Some(later), &of_app).unwrap());
    assert_eq!(ours.contents[&SourceId(1)], "from the app");
    // The run is in the list of the app from the first time on, and only one time.
    assert_eq!(of_app[0].1.last(5).unwrap().len(), 1);

    let before = Timestamp::now() - jiff::SignedDuration::from_hours(1);
    assert!(pipeline.teach(&mut ours, Some(before), &of_app).unwrap());
    assert_eq!(ours.contents[&SourceId(1)], "from the folder");
    assert_eq!(ours.contents[&SourceId(2)], "only the app");
    assert_eq!(of_app[0].1.last(5).unwrap().len(), 1);

    // The app saves in another place, so the folder says nothing about it.
    let mut other = private.clone();
    other.destination = Some(Place::File(home.path().join("other.sqlite")));
    assert!(!pipeline.teach(&mut other, Some(before), &of_app).unwrap());
    assert_eq!(other.contents[&SourceId(1)], "from the app");
}

#[test]
fn a_password_comes_from_its_file_or_from_the_environment() {
    let (_home, pipeline, _, _) = exported();
    let thing = Thing::Copy(CopyId(5));
    // The settings name a file, and nobody put the password there.
    assert_eq!(
        pipeline.password(thing),
        Err(PipelineError::NoSecret(thing))
    );
    // A file of SQLite needs no password.
    assert_eq!(pipeline.password(Thing::Destination), Ok(None));

    secret(&pipeline, "y5.password", "Planted word\r\n");
    assert_eq!(
        pipeline.password(thing),
        Ok(Some("Planted word".to_owned()))
    );

    let settings = settings_of(&pipeline).replace(
        "password_file = \"secrets/y5.password\"",
        "password_env = \"PIPELINE_TEST_PASSWORD\"",
    );
    fs::write(pipeline.folder().join(SETTINGS), settings).unwrap();
    let pipeline = Pipeline::open(pipeline.folder()).unwrap();
    assert_eq!(
        pipeline.password(thing),
        Err(PipelineError::NoSecret(thing))
    );
    let pipeline = pipeline.with_environment(|name| {
        (name == "PIPELINE_TEST_PASSWORD").then(|| "From the environment".to_owned())
    });
    let password = pipeline.password(thing);
    assert_eq!(password, Ok(Some("From the environment".to_owned())));
}

#[cfg(unix)]
#[test]
fn a_secret_that_other_users_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let (_home, pipeline, _, _) = exported();
    let thing = Thing::Copy(CopyId(5));
    let password = secret(&pipeline, "y5.password", "Planted word");
    let key = secret(&pipeline, &format!("{KEY}.key"), &"ab".repeat(32));
    assert!(pipeline.password(thing).is_ok());
    assert!(pipeline.key(CopyId(5)).is_ok());
    for file in [password, key] {
        fs::set_permissions(file, fs::Permissions::from_mode(0o640)).unwrap();
    }
    assert_eq!(
        pipeline.password(thing),
        Err(PipelineError::Readable(thing))
    );
    let key = pipeline.key(CopyId(5)).map(|_| ());
    assert_eq!(key, Err(PipelineError::Readable(thing)));
}

#[test]
fn a_key_is_read_from_the_text_that_was_written_for_it() {
    let (_home, pipeline, _, _) = exported();
    let thing = Thing::Copy(CopyId(5));
    let missing = pipeline.key(CopyId(5)).map(|_| ());
    assert_eq!(missing, Err(PipelineError::NoSecret(thing)));

    let bytes: Vec<u8> = (0..32_u8).map(|place| place * 5 + 3).collect();
    let key = Key::new(&bytes).unwrap();
    let name = format!("{KEY}.key");
    secret(&pipeline, &name, &key_text(&key));
    let read = pipeline.key(CopyId(5)).unwrap();
    assert_eq!(read.reveal(), key.reveal());

    for wrong in ["", "abc", &"zz".repeat(32), &"ab".repeat(33)] {
        secret(&pipeline, &name, wrong);
        let read = pipeline.key(CopyId(5)).map(|_| ());
        assert_eq!(
            read,
            Err(PipelineError::NotASecret(thing)),
            "{}",
            wrong.len()
        );
    }
}

#[test]
fn the_copies_of_a_key_count_the_ones_of_the_app_and_of_the_folder() {
    let (_home, pipeline, recipe, private) = exported();
    assert_eq!(pipeline.copies_with(KEY).unwrap(), 0);
    pipeline.count_copy(KEY).unwrap();
    pipeline.count_copy(KEY).unwrap();
    assert_eq!(pipeline.copies_with(KEY).unwrap(), 2);

    // The app took the count in, and says the new sum at its next export.
    let keys = BTreeMap::from([(KEY, 3)]);
    let counted = Export {
        keys: &keys,
        ..export_of(&recipe, &private)
    };
    let pipeline = export(pipeline.folder(), &counted).unwrap();
    assert_eq!(pipeline.copies_with(KEY).unwrap(), 3);
}

#[test]
fn only_one_run_has_the_folder() {
    let (_home, pipeline, recipe, private) = exported();
    let lock = pipeline.lock().unwrap();
    let other = Pipeline::open(pipeline.folder()).unwrap();
    assert_eq!(other.lock().map(|_| ()), Err(PipelineError::InUse));
    // A run must not see half of a new export.
    let refused = export(pipeline.folder(), &export_of(&recipe, &private)).map(|_| ());
    assert_eq!(refused, Err(PipelineError::InUse));
    drop(lock);
    assert!(other.lock().is_ok());
}

#[cfg(unix)]
#[test]
fn only_the_user_reads_the_state() {
    use std::os::unix::fs::PermissionsExt;
    let (_home, pipeline, _, _) = exported();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let state = pipeline.folder().join(STATE);
    assert_eq!(mode(&state), 0o700);
    assert_eq!(mode(&state.join("learned.json")), 0o600);
    assert_eq!(mode(&pipeline.folder().join(PRIVATE)), 0o600);
    // A person made the folder again by hand.
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
    Pipeline::open(pipeline.folder()).unwrap();
    assert_eq!(mode(&state), 0o700);
}

#[test]
fn the_other_files_of_an_export_stay_inside_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let (recipe, private) = project(home.path());
    let program = home.path().join("program");
    fs::write(&program, "the program").unwrap();
    let extras = [
        Extra {
            name: "datasmith",
            content: Content::Copy(&program),
            starts: true,
        },
        Extra {
            name: "schedule/weekly.timer",
            content: Content::Text("[Timer]\n"),
            starts: false,
        },
    ];
    let with = Export {
        extras: &extras,
        ..export_of(&recipe, &private)
    };
    let folder = home.path().join("pipeline");
    export(&folder, &with).unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("datasmith")).unwrap(),
        "the program"
    );
    let timer = fs::read_to_string(folder.join("schedule/weekly.timer")).unwrap();
    assert_eq!(timer, "[Timer]\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(folder.join("datasmith"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
    }

    for name in [
        "../outside",
        "/tmp/outside",
        SETTINGS,
        "state/learned.json",
        "",
    ] {
        let extras = [Extra {
            name,
            content: Content::Text("x"),
            starts: false,
        }];
        let with = Export {
            extras: &extras,
            ..export_of(&recipe, &private)
        };
        let refused = export(&folder, &with).map(|_| ());
        assert_eq!(refused, Err(PipelineError::Storage), "{name}");
    }
    assert!(!home.path().join("outside").exists());
}

#[test]
fn the_secrets_of_the_settings_are_listed_and_written_for_the_owner_only() {
    let (_home, pipeline, _, _) = exported();
    let thing = Thing::Copy(CopyId(5));
    let secrets = pipeline.secrets();
    let kinds: Vec<(Thing, bool)> = secrets.iter().map(|one| (one.thing, one.is_key)).collect();
    assert_eq!(kinds, [(thing, false), (thing, true)]);
    for secret in &secrets {
        assert_eq!(secret.problem, Some(PipelineError::NoSecret(thing)));
        assert_eq!(secret.variable, None);
    }
    let password = Path::new(SECRETS).join("y5.password");
    assert_eq!(secrets[0].file.as_deref(), Some(password.as_path()));

    let bytes: Vec<u8> = (0..32_u8).map(|place| place * 7 + 1).collect();
    let key = Key::new(&bytes).unwrap();
    pipeline.put_password(thing, "planted-password").unwrap();
    pipeline.put_key(CopyId(5), &key).unwrap();
    assert!(pipeline.secrets().iter().all(|one| one.problem.is_none()));
    assert_eq!(
        pipeline.password(thing).unwrap().as_deref(),
        Some("planted-password")
    );
    assert_eq!(pipeline.key(CopyId(5)).unwrap().reveal(), key.reveal());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = pipeline.folder().join(SECRETS);
        for entry in fs::read_dir(&folder).unwrap() {
            let mode = entry.unwrap().metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o077,
            0
        );
    }

    // A thing without a file in the settings gets no file with a name that somebody guessed.
    let none = pipeline.put_password(Thing::Destination, "planted-password");
    assert_eq!(none, Err(PipelineError::NoSecret(Thing::Destination)));
}

#[test]
fn a_folder_knows_the_recipe_of_its_export() {
    let (_home, mut pipeline, recipe, _) = exported();
    assert!(pipeline.has_export_of(&recipe));
    let mut other = recipe.clone();
    other.name = "Sales of the north".to_owned();
    assert!(!pipeline.has_export_of(&other));

    // An answer in the folder does not change what the export wrote.
    pipeline.change_recipe(&other).unwrap();
    assert!(pipeline.has_export_of(&recipe));
    assert!(pipeline.is_answered().unwrap());
}

#[test]
fn one_more_file_is_written_after_the_export_and_never_over_the_pipeline() {
    let (_home, pipeline, _, _) = exported();
    let page = Extra {
        name: "README.html",
        content: Content::Text("<p>planted</p>"),
        starts: false,
    };
    pipeline.add(&page).unwrap();
    let written = fs::read_to_string(pipeline.folder().join("README.html")).unwrap();
    assert_eq!(written, "<p>planted</p>");
    let wrong = Extra {
        name: SETTINGS,
        ..page
    };
    assert_eq!(pipeline.add(&wrong), Err(PipelineError::Storage));
}

#[test]
fn a_key_that_is_not_the_one_of_the_export_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (recipe, private) = project(home.path());
    let bytes: Vec<u8> = (0..32_u8).map(|place| place * 7 + 1).collect();
    let key = Key::new(&bytes).unwrap();
    let marks = BTreeMap::from([(CopyId(5), key.mark())]);
    let with = Export {
        marks: &marks,
        ..export_of(&recipe, &private)
    };
    let pipeline = export(&home.path().join("pipeline"), &with).unwrap();
    let thing = Thing::Copy(CopyId(5));
    let name = format!("{KEY}.key");

    secret(&pipeline, &name, &key_text(&key));
    assert_eq!(pipeline.key(CopyId(5)).unwrap().reveal(), key.reveal());

    let other: Vec<u8> = (0..32_u8).map(|place| place * 3 + 2).collect();
    let other = Key::new(&other).unwrap();
    secret(&pipeline, &name, &key_text(&other));
    let read = pipeline.key(CopyId(5)).map(|_| ());
    assert_eq!(read, Err(PipelineError::OtherKey(thing)));

    // A person hears which file it is.
    let found = pipeline.secret_of(&PipelineError::OtherKey(thing)).unwrap();
    assert!(found.is_key);
    let file = found.file.unwrap();
    assert_eq!(file.to_string_lossy(), format!("{SECRETS}/{name}"));

    // The folder has the mark, and the mark is no part of the key.
    let manifest = fs::read_to_string(pipeline.folder().join(MANIFEST)).unwrap();
    assert!(manifest.contains(&key.mark()));
    assert!(!key_text(&key).contains(&key.mark()));
}

#[test]
fn a_file_goes_only_into_a_folder_that_is_there() {
    let home = tempfile::tempdir().unwrap();
    let thing = Thing::Destination;
    let inside = Place::File(home.path().join("sales.sqlite"));
    assert_eq!(Pipeline::has_folder_of(thing, &inside), Ok(()));
    let alone = Place::File(PathBuf::from("sales.sqlite"));
    assert_eq!(Pipeline::has_folder_of(thing, &alone), Ok(()));
    let on_server = Place::Server(server());
    assert_eq!(Pipeline::has_folder_of(thing, &on_server), Ok(()));

    let nowhere = Place::File(home.path().join("not there").join("sales.sqlite"));
    let refused = Pipeline::has_folder_of(thing, &nowhere);
    assert_eq!(refused, Err(PipelineError::NoFolder(thing)));
    assert!(!home.path().join("not there").exists());
}
