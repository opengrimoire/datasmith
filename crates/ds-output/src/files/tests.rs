use super::{
    Extent, Found, Misfit, Ready, Writer, aside, is_exact, look, misfit, put_back, remove_aside,
    unfit,
};
use crate::OutputError;
use crate::dictionary::{Dictionary, Written};
use crate::sqlite::{remove_temporary, unfinished};
use crate::table::{Column, Table};
use calamine::{Data, Reader, Xlsx, open_workbook};
use ds_recipe::check::ColumnType;
use ds_recipe::formula::Language;
use ds_recipe::ids::{ColumnId, ProjectId, TableId};
use ds_recipe::recipe::{FilesFormat, Recipe};
use std::fs;
use std::path::{Path, PathBuf};

const SCALE: ColumnType = ColumnType::Decimal { scale: 2 };

fn table(title: &str, columns: &[(&str, ColumnType)]) -> Table {
    let columns = columns.iter().map(|(title, kind)| Column {
        id: ColumnId(7),
        name: title.to_lowercase(),
        title: (*title).to_owned(),
        comment: None,
        kind: *kind,
        digits: 10,
        required: false,
    });
    Table {
        id: TableId(1),
        name: title.to_lowercase(),
        title: title.to_owned(),
        comment: None,
        columns: columns.collect(),
        generated: None,
        key: Vec::new(),
        references: Vec::new(),
    }
}

struct Test {
    folder: tempfile::TempDir,
    place: PathBuf,
    format: FilesFormat,
    names: Vec<String>,
}

impl Test {
    fn new(format: FilesFormat) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("result");
        Self {
            folder,
            place,
            format,
            names: Vec::new(),
        }
    }

    fn ready(&mut self, table: &Table, rows: &[&[Option<&str>]]) -> Result<Ready, OutputError> {
        let temporary = unfinished(&self.place)?;
        let place = (self.place.as_path(), self.format);
        let mut writer = Writer::new(place, &temporary, &self.names, self.folder.path())?;
        let mut file = writer.table(table, &[])?;
        for row in rows {
            file.row(None, row)?;
        }
        file.finish()?;
        self.names = writer.names().to_vec();
        writer.finish()
    }

    fn save(&mut self, name: &str, value: &str) -> Result<(), OutputError> {
        let table = table(name, &[("City", ColumnType::Text)]);
        let ready = self.ready(&table, &[&[Some(value)]])?;
        ready.replace(&aside(&self.place)?)
    }

    fn look(&self) -> Result<Found, OutputError> {
        look(&self.place, self.format, &self.names)
    }

    /// The names beside the destination, without it.
    fn others(&self) -> Vec<String> {
        let entries = fs::read_dir(self.folder.path()).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names.filter(|name| name != "result").collect()
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_folder_gets_the_new_files_and_loses_the_old_ones() {
    let mut test = Test::new(FilesFormat::Csv);
    assert_eq!(test.look(), Ok(Found::Nothing));
    test.save("Towns", "Oaxaca").unwrap();
    let first = test.look().unwrap();
    assert_eq!(
        read(&test.place.join("towns.csv")),
        "\u{feff}City\r\nOaxaca\r\n"
    );
    test.save("Cities", "Puebla").unwrap();
    assert_ne!(test.look().unwrap(), first);
    assert!(!test.place.join("towns.csv").exists());
    assert_eq!(
        read(&test.place.join("cities.csv")),
        "\u{feff}City\r\nPuebla\r\n"
    );
    assert_eq!(test.others(), Vec::<String>::new());
}

#[test]
fn a_row_with_only_an_empty_cell_is_still_a_line() {
    let mut test = Test::new(FilesFormat::Csv);
    let table = table("Towns", &[("City", ColumnType::Text)]);
    let ready = test.ready(&table, &[&[None], &[Some("Puebla")]]).unwrap();
    ready.replace(&aside(&test.place).unwrap()).unwrap();
    let expected = "\u{feff}City\r\n\"\"\r\nPuebla\r\n";
    assert_eq!(read(&test.place.join("towns.csv")), expected);
}

#[cfg(unix)]
#[test]
fn the_new_files_have_the_readers_of_the_old_ones() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let limit = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let mut test = Test::new(FilesFormat::Csv);
    test.save("Towns", "Oaxaca").unwrap();
    let file = test.place.join("towns.csv");
    limit(&file, 0o600);
    limit(&test.place, 0o750);
    test.save("Towns", "Puebla").unwrap();
    assert_eq!((mode(&file), mode(&test.place)), (0o600, 0o750));
    let mut test = Test::new(FilesFormat::Excel);
    test.save("Towns", "Oaxaca").unwrap();
    limit(&test.place, 0o600);
    test.save("Towns", "Puebla").unwrap();
    assert_eq!(mode(&test.place), 0o600);
}

#[test]
fn a_text_file_keeps_each_kind_of_value() {
    let mut test = Test::new(FilesFormat::Csv);
    let columns = [
        ("=Name", ColumnType::Text),
        ("Total", SCALE),
        ("When", ColumnType::DateTime),
    ];
    let mut table = table("Sales", &columns);
    table.generated = Some("id".to_owned());
    let temporary = unfinished(&test.place).unwrap();
    let place = (test.place.as_path(), test.format);
    let mut writer = Writer::new(place, &temporary, &[], test.folder.path()).unwrap();
    let mut file = writer.table(&table, &[]).unwrap();
    let row = [Some("=1+1"), Some("-5.00"), Some("2026-01-31T10:00:00")];
    file.row(Some(1), &row).unwrap();
    file.row(Some(2), &[None, None, None]).unwrap();
    file.row(Some(3), &[Some(""), None, None]).unwrap();
    assert_eq!(file.finish(), Ok(1));
    test.names = writer.names().to_vec();
    let ready = writer.finish().unwrap();
    ready.replace(&aside(&test.place).unwrap()).unwrap();
    let expected = "\u{feff}id,'=Name,Total,When\r\n\
                    1,'=1+1,-5.00,2026-01-31 10:00:00\r\n\
                    2,,,\r\n\
                    3,\"\",,\r\n";
    assert_eq!(read(&test.place.join("sales.csv")), expected);
}

#[test]
fn files_of_other_people_are_never_touched() {
    let mut test = Test::new(FilesFormat::Csv);
    test.save("Towns", "Oaxaca").unwrap();
    fs::write(test.place.join("notes.txt"), "mine").unwrap();
    assert_eq!(test.look(), Ok(Found::Strange("notes.txt".to_owned())));
    fs::remove_file(test.place.join("notes.txt")).unwrap();
    // The person changes a file while the new ones are written.
    let table = table("Towns", &[("City", ColumnType::Text)]);
    let ready = test.ready(&table, &[]).unwrap();
    fs::write(test.place.join("towns.csv"), "changed").unwrap();
    let aside = aside(&test.place).unwrap();
    assert_eq!(ready.replace(&aside), Err(OutputError::Changed));
    assert_eq!(read(&test.place.join("towns.csv")), "changed");
    let ready = test.ready(&table, &[]).unwrap();
    fs::write(test.place.join("notes.txt"), "mine").unwrap();
    assert_eq!(ready.replace(&aside), Err(OutputError::Changed));
    assert_eq!(read(&test.place.join("notes.txt")), "mine");
    assert_eq!(test.others(), Vec::<String>::new());
}

#[test]
fn the_dictionary_of_a_folder_is_not_a_file_of_somebody() {
    let mut test = Test::new(FilesFormat::Csv);
    test.save("City", "León").unwrap();
    let before = test.look().unwrap();
    let write = |name: &str, text: &str| fs::write(test.place.join(name), text).unwrap();
    let recipe = Recipe::new(ProjectId(1), "Sales".to_owned());
    let written = Written {
        stored: &|_, _| None,
        guarded: &|_| 0,
    };
    let dictionary = Dictionary::new(&recipe, &[], &written);
    dictionary.write(&test.place, Language::English).unwrap();
    // It is newer than what a run compares.
    assert_eq!(test.look().unwrap(), before);
    write("dictionary.json", "{}");
    let strange = Found::Strange("dictionary.json".to_owned());
    assert_eq!(test.look().unwrap(), strange);
    // A crash can leave an empty one.
    write("dictionary.json", "");
    assert_eq!(test.look().unwrap(), before);
    dictionary.write(&test.place, Language::English).unwrap();
    // It goes away with the old folder.
    test.save("Town", "León").unwrap();
    assert_eq!(test.others(), Vec::<String>::new());
    assert!(!test.place.join("dictionary.html").exists());
}

#[test]
fn a_place_with_something_else_is_refused() {
    let test = Test::new(FilesFormat::Csv);
    fs::write(&test.place, "a file").unwrap();
    assert_eq!(test.look(), Err(OutputError::Occupied));
    let excel = |place: &Path| look(place, FilesFormat::Excel, &[]);
    assert_eq!(excel(&test.place), Err(OutputError::Occupied));
    assert_eq!(excel(test.folder.path()), Err(OutputError::Occupied));
    let missing = test.folder.path().join("no").join("result");
    assert_eq!(excel(&missing), Err(OutputError::NoFolder));
}

#[test]
fn a_crash_between_the_two_steps_can_be_completed() {
    let mut test = Test::new(FilesFormat::Csv);
    test.save("Towns", "Oaxaca").unwrap();
    let before = test.look().unwrap();
    let aside = aside(&test.place).unwrap();
    fs::rename(&test.place, &aside).unwrap();
    // It never takes a place that has something.
    fs::create_dir(&test.place).unwrap();
    put_back(&test.place, &aside).unwrap();
    assert!(aside.is_dir());
    fs::remove_dir(&test.place).unwrap();
    put_back(&test.place, &aside).unwrap();
    assert_eq!(test.look(), Ok(before));
    assert_eq!(test.others(), Vec::<String>::new());

    fs::rename(&test.place, &aside).unwrap();
    fs::write(aside.join("notes.txt"), "mine").unwrap();
    assert!(remove_aside(&aside, &test.names).is_err());
    assert_eq!(read(&aside.join("notes.txt")), "mine");
    fs::remove_file(aside.join("notes.txt")).unwrap();
    remove_aside(&aside, &test.names).unwrap();
    assert_eq!(test.others(), Vec::<String>::new());
    // A folder with another name is not one of ours.
    fs::create_dir(&test.place).unwrap();
    remove_aside(&test.place, &[]).unwrap();
    remove_temporary(&test.place).unwrap();
    assert!(test.place.is_dir());
}

#[test]
fn unfinished_files_go_away() {
    for format in [FilesFormat::Csv, FilesFormat::Excel] {
        let mut test = Test::new(format);
        let table = table("Towns", &[("City", ColumnType::Text)]);
        drop(test.ready(&table, &[&[Some("Oaxaca")]]).unwrap());
        assert_eq!(test.others(), Vec::<String>::new());
        assert_eq!(test.look(), Ok(Found::Nothing));
    }
}

#[test]
fn a_workbook_keeps_each_kind_of_value() {
    let mut test = Test::new(FilesFormat::Excel);
    let columns = [
        ("Name", ColumnType::Text),
        ("Units", ColumnType::Integer),
        ("Total", SCALE),
        ("Day", ColumnType::Date),
        ("When", ColumnType::DateTime),
        ("Paid", ColumnType::Boolean),
        ("Hour", ColumnType::Time),
    ];
    let names = ["=1+1", "007", "_x0041_", " a\tb\r\nc ", "\u{1}", "<&\">"];
    let row = |name| {
        let texts = [
            "-12",
            "1234567890123.45",
            "2026-01-31",
            "1999-12-31T23:59:59",
            "true",
            "08:30:00",
        ];
        let mut row = vec![Some(name)];
        row.extend(texts.map(Some));
        row
    };
    let mut rows: Vec<Vec<Option<&str>>> = names.map(row).to_vec();
    rows.push(vec![None; columns.len()]);
    let rows: Vec<&[Option<&str>]> = rows.iter().map(Vec::as_slice).collect();
    let ready = test
        .ready(&table("Sales of 2026", &columns), &rows)
        .unwrap();
    ready.replace(&aside(&test.place).unwrap()).unwrap();
    assert!(matches!(test.look(), Ok(Found::Files(_))));

    let mut book: Xlsx<_> = open_workbook(&test.place).unwrap();
    assert_eq!(book.sheet_names(), ["Sales of 2026"]);
    assert!(book.worksheet_formula("Sales of 2026").unwrap().is_empty());
    let sheet = book.worksheet_range("Sales of 2026").unwrap();
    for (place, name) in names.iter().enumerate() {
        let value = sheet.get((place + 1, 0)).unwrap();
        assert_eq!(value, &Data::String((*name).to_owned()));
    }
    let value = |column| sheet.get((1, column)).unwrap().clone();
    assert_eq!(value(1), Data::Float(-12.0));
    assert_eq!(value(2), Data::Float(1_234_567_890_123.45));
    assert_eq!(value(5), Data::Bool(true));
    let time = |column| match value(column) {
        Data::DateTime(time) => time.as_f64(),
        other => panic!("{other:?}"),
    };
    assert!((time(3) - 46_053.0).abs() < 1e-9);
    assert!((time(4) - 36_525.999_988_4).abs() < 1e-6);
    assert!((time(6) - 0.354_166_7).abs() < 1e-6);
}

#[test]
fn excel_gets_a_text_when_it_would_change_a_value() {
    let extent = |low: &str, high: &str| Extent {
        longest: low.len().max(high.len()) as u64,
        low: Some(low.to_owned()),
        high: Some(high.to_owned()),
    };
    let day = ColumnType::Date;
    let moment = ColumnType::DateTime;
    assert!(is_exact(
        ColumnType::Integer,
        &extent("-5", "999999999999999")
    ));
    assert!(!is_exact(
        ColumnType::Integer,
        &extent("-1234567890123456", "5")
    ));
    assert!(is_exact(SCALE, &extent("0.05", "1234567890123.45")));
    assert!(!is_exact(SCALE, &extent("0.05", "12345678901234.56")));
    assert!(is_exact(day, &extent("1900-03-01", "9999-12-31")));
    assert!(!is_exact(day, &extent("1900-02-28", "2026-01-01")));
    assert!(!is_exact(day, &extent("2026-01-01", "10000-01-01")));
    assert!(is_exact(
        moment,
        &extent("2026-01-01T00:00:00", "2026-01-01T10:00:00")
    ));
    assert!(!is_exact(
        moment,
        &extent("2026-01-01T00:00:00", "2026-01-01T10:00:00.5")
    ));
    assert!(!is_exact(
        ColumnType::Time,
        &extent("10:00:00", "10:00:00.25")
    ));
    assert!(is_exact(day, &Extent::default()));
}

#[test]
fn a_table_that_does_not_fit_in_a_workbook_is_found_before_it_is_written() {
    let named = |title: &str| table(title, &[("City", ColumnType::Text)]);
    let why = |titles: &[&str]| {
        let tables: Vec<Table> = titles.iter().map(|title| named(title)).collect();
        unfit(&tables).map(|(_, why)| why)
    };
    assert_eq!(why(&["Sales", "Towns", &"a".repeat(31)]), None);
    assert_eq!(why(&["Sales", "SALES"]), Some(Misfit::SameName));
    for name in [
        "a/b",
        "'a",
        "History",
        "",
        &"a".repeat(32),
        &"\u{1f600}".repeat(16),
    ] {
        assert_eq!(why(&[name]), Some(Misfit::Name), "{name}");
    }
    let wide = vec![("City", ColumnType::Text); 16_385];
    let wide = [table("Wide", &wide)];
    assert_eq!(unfit(&wide).map(|(_, why)| why), Some(Misfit::Columns));

    let long = |longest| Extent {
        longest,
        ..Extent::default()
    };
    let towns = named("Towns");
    assert_eq!(misfit(&towns, 1_048_575, &[long(32_767)]), None);
    assert_eq!(misfit(&towns, 1_048_576, &[long(1)]), Some(Misfit::Rows));
    let cell = Some(Misfit::Cell(ColumnId(7)));
    assert_eq!(misfit(&towns, 1, &[long(32_768)]), cell);
}
