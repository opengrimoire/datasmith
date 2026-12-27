//! Runs that make files instead of a database.

use super::{PLAIN, Saving};
use crate::RunError;
use crate::save::{Decision, End, tidy};
use ds_output::files::{Misfit, aside};
use ds_project::runs::{Aside, Cause, Outcome, Record};
use ds_recipe::ids::ColumnId;
use ds_recipe::recipe::{Destination, FilesFormat, Key, NewColumn};
use std::fs;
use std::path::PathBuf;

impl Saving {
    /// A project with one file whose tables go to a workbook or to a folder.
    pub(super) fn of_files(text: &str, format: FilesFormat) -> Self {
        let mut saving = Self::new("ventas.csv", text);
        saving.makes(format);
        saving
    }

    fn makes(&mut self, format: FilesFormat) {
        let destination = Destination::Files { format };
        self.test.recipe.set_destination(destination);
        let name = if format == FilesFormat::Excel {
            "libro.xlsx"
        } else {
            "salida"
        };
        self.place = self.test.folder.path().join(name);
    }

    fn text(&self) -> String {
        let text = fs::read_to_string(self.place.join("ventas_csv.csv")).unwrap();
        text.trim_start_matches('\u{feff}').to_owned()
    }

    /// The files of the tables, without the dictionary.
    fn written(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.place).unwrap();
        let mut names: Vec<String> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.starts_with("dictionary."))
            .collect();
        names.sort();
        names
    }

    fn has_nothing_new(&self) {
        let (_, result) = self.save();
        assert!(matches!(result, Ok(End::NothingNew(_))), "{result:?}");
        self.is_clean();
    }

    fn is_refused(&self) {
        let (_, result) = self.save();
        let is_source = matches!(result, Err(RunError::IsSource));
        assert!(is_source, "{result:?}");
        self.is_clean();
    }

    /// A run that a crash ended after it had written its new files.
    fn crashed(&self) -> (Record, PathBuf) {
        let mut record = self.last();
        let old = aside(&self.place).unwrap();
        record.outcome = Outcome::Started;
        record.mark = Some("of the new files".to_owned());
        record.aside = Some(Aside {
            place: old.clone(),
            names: record.names.clone(),
        });
        self.runs.start(&record).unwrap();
        (record, old)
    }
}

#[test]
fn a_table_becomes_a_text_file_that_a_spreadsheet_does_not_run() {
    let text = "Folio;Cliente;Importe\nA-1;=1+1;1,50\nA-2;Luis;-2,00\nA-3;Eva;3,25\nA-4;Ana;4,00\n";
    let saving = Saving::of_files(text, FilesFormat::Csv);
    saving.saves();
    let expected = "folio,cliente,importe\r\nA-1,'=1+1,1.50\r\nA-2,Luis,-2.00\r\nA-3,Eva,3.25\r\nA-4,Ana,4.00\r\n";
    assert_eq!(saving.text().to_lowercase(), expected.to_lowercase());
    let record = saving.last();
    assert_eq!(record.tables[0].guarded, 1);
    assert_eq!(record.names, ["ventas_csv.csv"]);
    assert_eq!((record.aside, record.temporary), (None, None));
}

#[test]
fn the_same_files_have_nothing_new_and_other_ones_replace_the_folder() {
    for format in [FilesFormat::Csv, FilesFormat::Parquet, FilesFormat::Excel] {
        let mut saving = Saving::of_files(PLAIN, format);
        saving.learns();
        saving.has_nothing_new();
        let before = saving.last();
        saving.write("ventas.csv", format!("{PLAIN}A-5;Luz;9,00\n"));
        saving.saves();
        let after = saving.last();
        assert_eq!(after.tables[0].saved, 5, "{format:?}");
        assert_ne!(after.mark, before.mark);
    }
}

#[test]
fn a_change_by_hand_is_a_question() {
    let mut saving = Saving::of_files(PLAIN, FilesFormat::Csv);
    saving.saves();
    let file = saving.place.join("ventas_csv.csv");
    fs::write(&file, "my notes").unwrap();
    let decision = saving.waits();
    let Decision::Destination { changed: true, .. } = &decision else {
        panic!("{decision:?}")
    };
    assert_eq!(fs::read_to_string(&file).unwrap(), "my notes");
    assert!(saving.accepted.accept(&decision));
    saving.saves();
    assert!(saving.text().contains("Luis"));
}

#[test]
fn a_file_of_another_program_is_never_removed() {
    let saving = Saving::of_files(PLAIN, FilesFormat::Parquet);
    fs::create_dir(&saving.place).unwrap();
    fs::write(saving.place.join("photo.png"), "a").unwrap();
    let strange = Decision::StrangeFile {
        name: "photo.png".to_owned(),
    };
    assert_eq!(saving.waits(), strange);
    assert!(!strange.can_be_accepted());
    fs::remove_file(saving.place.join("photo.png")).unwrap();
    saving.saves();
    assert_eq!(saving.written(), ["ventas_csv.parquet"]);
    fs::write(saving.place.join("photo.png"), "a").unwrap();
    assert_eq!(saving.waits(), strange);
    assert_eq!(saving.written(), ["photo.png", "ventas_csv.parquet"]);
}

#[test]
fn another_format_replaces_the_files_that_a_run_wrote() {
    let mut saving = Saving::of_files(PLAIN, FilesFormat::Csv);
    saving.saves();
    saving.makes(FilesFormat::Parquet);
    saving.saves();
    assert_eq!(saving.written(), ["ventas_csv.parquet"]);
}

#[test]
fn a_run_never_writes_over_a_source() {
    let mut saving = Saving::of_files(PLAIN, FilesFormat::Csv);
    saving.place = saving.test.folder.path().join("ventas.csv");
    saving.is_refused();
    saving.place = saving.test.folder.path().to_path_buf();
    let (_, result) = saving.save();
    assert!(matches!(result, Err(RunError::IsSource)), "{result:?}");
    let source = fs::read_to_string(saving.test.folder.path().join("ventas.csv"));
    assert_eq!(source.unwrap(), PLAIN);
}

#[test]
fn a_crash_between_the_two_names_gives_the_old_folder_back() {
    let saving = Saving::of_files(PLAIN, FilesFormat::Csv);
    saving.saves();
    let before = saving.text();
    let (_, old) = saving.crashed();
    fs::rename(&saving.place, &old).unwrap();
    tidy(&saving.runs).unwrap();
    assert_eq!(saving.text(), before);
    let record = saving.last();
    assert_eq!((record.outcome, record.aside), (Outcome::Failed, None));
    saving.is_clean();
}

#[test]
fn a_crash_after_the_new_name_removes_the_old_folder() {
    let saving = Saving::of_files(PLAIN, FilesFormat::Csv);
    saving.saves();
    let (mut record, old) = saving.crashed();
    record.mark = saving.runs.last(2).unwrap().remove(1).1.mark;
    saving.runs.start(&record).unwrap();
    fs::create_dir(&old).unwrap();
    fs::copy(
        saving.place.join("ventas_csv.csv"),
        old.join("ventas_csv.csv"),
    )
    .unwrap();
    tidy(&saving.runs).unwrap();
    let last = saving.last();
    assert_eq!((last.outcome, last.aside), (Outcome::Saved, None));
    assert_eq!(saving.written(), ["ventas_csv.csv"]);
    saving.is_clean();
}

#[test]
fn a_workbook_that_cannot_have_a_text_says_which_column() {
    let long = "x".repeat(40_000);
    let text = format!("{PLAIN}A-5;{long};9,00\n");
    let saving = Saving::of_files(&text, FilesFormat::Excel);
    let decision = saving.waits();
    let Decision::NotInExcel { why, .. } = &decision else {
        panic!("{decision:?}")
    };
    assert_eq!(*why, Misfit::Cell(saving.columns()[1]));
    assert_eq!(saving.last().cause, Some(Cause::Workbook));
}

#[test]
fn numbers_that_a_workbook_would_change_go_as_texts() {
    let text = "Folio;Importe\nA-1;12345678901234567,25\nA-2;2,00\nA-3;3,00\nA-4;4,50\n";
    let saving = Saving::of_files(text, FilesFormat::Excel);
    saving.saves();
    assert_eq!(saving.last().tables[0].as_text, ["Importe"]);
}

#[test]
fn generated_numbers_are_new_in_each_run() {
    let mut saving = Saving::of_files(PLAIN, FilesFormat::Csv);
    let table = saving.test.recipe.tables[0].id;
    let id = saving.test.recipe.take_id();
    let key = Key::Generated {
        column: NewColumn {
            id: ColumnId(id),
            name: "Id".to_owned(),
        },
    };
    saving.test.recipe.set_key(table, Some(key)).unwrap();
    saving.learns();
    assert!(saving.text().contains("\r\n4,A-4,"));
    assert!(!saving.last().tables[0].new_numbers);
    saving.write("ventas.csv", format!("{PLAIN}A-5;Luz;9,00\n"));
    saving.saves();
    assert!(saving.last().tables[0].new_numbers);
}
