//! The dictionary that a run leaves with its result.

use super::{PLAIN, Saving};
use crate::save::End;
use ds_project::runs::{Dictionary, Outcome};
use ds_recipe::recipe::{FilesFormat, Way};
use std::fs;
use std::path::PathBuf;

impl Saving {
    /// The page or the data beside a database or a workbook.
    fn dictionary(&self, ending: &str) -> PathBuf {
        let name = self.place.file_name().unwrap().to_str().unwrap();
        self.place
            .with_file_name(format!("{name}.dictionary.{ending}"))
    }

    pub(super) fn described(&self, ending: &str) -> String {
        fs::read_to_string(self.dictionary(ending)).unwrap()
    }
}

#[test]
fn a_database_has_a_page_and_data_beside_it() {
    let mut saving = Saving::new("ventas.csv", PLAIN);
    let table = saving.test.recipe.tables[0].id;
    let column = saving.columns()[2];
    let recipe = &mut saving.test.recipe;
    recipe
        .set_note(table, Some(column), " Without <taxes> ")
        .unwrap();
    saving.saves();
    let (page, data) = (saving.described("html"), saving.described("json"));
    assert!(page.contains("Without &lt;taxes&gt;"), "{page}");
    assert!(data.contains("Without <taxes>"), "{data}");
    assert!(data.contains("Importe"), "{data}");
    // It describes the tables, and never shows a value of them.
    assert!(!page.contains("A-1") && !data.contains("A-1"));
    let name = "ventas.sqlite.dictionary.html".to_owned();
    assert_eq!(
        saving.last().dictionary,
        Some(Dictionary::Written { name, folder: None })
    );
}

#[test]
fn a_run_with_nothing_new_writes_the_dictionary_that_is_gone() {
    let saving = Saving::new("ventas.csv", PLAIN);
    saving.saves();
    let before = saving.described("json");
    fs::remove_file(saving.dictionary("json")).unwrap();
    let (_, result) = saving.save();
    assert!(matches!(result, Ok(End::NothingNew(_))), "{result:?}");
    assert_eq!(saving.described("json"), before);
}

#[test]
fn rows_that_go_into_the_same_database_keep_its_dictionary() {
    let saving = Saving::kept(Way::Add);
    fs::remove_file(saving.dictionary("html")).unwrap();
    saving.write("ventas.csv", format!("{PLAIN}A-5;Eva;9,00\n"));
    saving.saves();
    assert!(saving.dictionary("html").exists());
}

#[test]
fn a_file_of_a_person_with_its_name_stays_and_the_tables_are_saved() {
    let saving = Saving::new("ventas.csv", PLAIN);
    fs::write(saving.dictionary("html"), "my own notes").unwrap();
    saving.saves();
    assert_eq!(saving.described("html"), "my own notes");
    let last = saving.last();
    assert_eq!(last.outcome, Outcome::Saved);
    assert_eq!(last.dictionary, Some(Dictionary::Failed {}));
}

#[test]
fn it_says_what_a_file_changed_to_be_safe() {
    let text = "Folio;Importe\nA-1;12345678901234567,25\nA-2;2,00\nA-3;3,00\nA-4;4,50\n";
    let saving = Saving::of_files(text, FilesFormat::Excel);
    saving.saves();
    let data: serde_json::Value = serde_json::from_str(&saving.described("json")).unwrap();
    assert_eq!(data["tables"][0]["columns"][1]["stored"], "text");

    let text = "Folio;Nota\nA-1;=1+1\nA-2;dos\nA-3;tres\nA-4;cuatro\n";
    let saving = Saving::of_files(text, FilesFormat::Csv);
    saving.saves();
    let data = fs::read_to_string(saving.place.join("dictionary.json")).unwrap();
    let data: serde_json::Value = serde_json::from_str(&data).unwrap();
    assert_eq!(data["tables"][0]["guarded"], 1);
}
