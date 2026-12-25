//! From a file to the final rows.

use crate::RunError;
use crate::files::{FileTables, Opened};
use crate::propose::add_file;
use crate::tables::{Areas, Count, count, plan};
use ds_engine::export::texts;
use ds_engine::{Resources, Work, rows};
use ds_import::{Limits, ReadError, Watch};
use ds_recipe::check::check;
use ds_recipe::ids::{ProjectId, TableId, ValueId};
use ds_recipe::private::Private;
use ds_recipe::recipe::{Action, Question, Recipe};
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;

const SALES: &str = "\
Reporte de ventas;;
;;
Cliente;Fecha;Importe
Ana;31/01/2026;1.234,50
Luis;15/02/2026;7,25
Eva;28/02/2026;sin dato
Total;;1.241,75
";

/// A folder with a project in memory.
struct Test {
    folder: TempDir,
    work: Work,
    recipe: Recipe,
    private: Private,
}

impl Test {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let resources = Resources {
            memory_mb: 256,
            threads: 2,
            disk_mb: 256,
        };
        Self {
            work: Work::open(folder.path(), "work.duckdb", resources).unwrap(),
            recipe: Recipe::new(ProjectId(1), "Ventas".to_owned()),
            private: Private::default(),
            folder,
        }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.folder.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn open(&self, name: &str, text: &str) -> Opened {
        let path = self.write(name, text);
        Opened::new(&path, None, Limits::default(), Arc::default()).unwrap()
    }

    fn read(&self, name: &str, text: &str) -> FileTables {
        self.open(name, text).tables(&self.work).unwrap()
    }

    fn add(&mut self, name: &str, file: &FileTables) -> Vec<TableId> {
        let values = &mut self.private.values;
        let mut keep = |value| {
            let id = ValueId(values.len() as u64 + 1);
            values.insert(id, value);
            Ok(id)
        };
        add_file(&self.work, &mut self.recipe, &mut keep, name, file, 2026).unwrap()
    }

    /// Runs the table over a file that the recipe already describes.
    fn run(&self, table: TableId, file: &mut Opened) -> (Count, Vec<Vec<Option<String>>>) {
        let checked = check(&self.recipe).unwrap();
        let mut areas = Areas::new();
        for area in self.recipe.sources.iter().flat_map(|source| &source.areas) {
            areas.insert(area.id, file.area(&self.work, area).unwrap().unwrap());
        }
        let plan = plan(&self.recipe, &checked, &self.private, &areas, table).unwrap();
        let (rows, count) = count(&self.work, &plan).unwrap();
        let finished = rows::finish(&self.work, &plan, &rows).unwrap();
        let mut found = Vec::new();
        let kinds: Vec<_> = plan.states.last.iter().map(|column| column.kind).collect();
        texts::<RunError>(&self.work, &finished, &kinds, |row| {
            found.push(row.iter().map(|text| text.map(str::to_owned)).collect());
            Ok(())
        })
        .unwrap();
        (count, found)
    }
}

fn row(cells: [&str; 3]) -> Vec<Option<String>> {
    let cell = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    cells.into_iter().map(cell).collect()
}

#[test]
fn a_messy_file_becomes_typed_rows_and_every_row_is_counted() {
    let mut test = Test::new();
    let file = test.read("ventas.csv", SALES);
    let [table] = test.add("ventas.csv", &file)[..] else {
        panic!("one table")
    };
    let checked = check(&test.recipe).unwrap();
    let columns = checked.tables[&table].last.iter();
    let names: Vec<String> = columns.map(|column| column.name.to_lowercase()).collect();
    assert_eq!(names, ["cliente", "fecha", "importe"]);
    let (count, rows) = test.run(table, &mut test.open("ventas.csv", SALES));
    let expected = [
        row(["Ana", "2026-01-31", "1234.50"]),
        row(["Luis", "2026-02-15", "7.25"]),
        row(["Eva", "2026-02-28", ""]),
    ];
    assert_eq!(rows, expected);
    assert_eq!((count.read, count.saved, count.removed), (4, 3, 1));
    assert!(count.balances());
}

#[test]
fn the_same_recipe_reads_a_file_whose_table_moved() {
    let mut test = Test::new();
    let file = test.read("enero.csv", SALES);
    let table = test.add("enero.csv", &file)[0];
    let next = "Importe;Cliente;Fecha\n2,00;Juan;03/04/2026\n3,10;Sara;30/04/2026\n";
    let (count, rows) = test.run(table, &mut test.open("febrero.csv", next));
    let expected = [
        row(["Juan", "2026-04-03", "2.00"]),
        row(["Sara", "2026-04-30", "3.10"]),
    ];
    assert_eq!((rows.as_slice(), count.saved), (expected.as_slice(), 2));
}

#[test]
fn a_file_that_was_read_is_not_read_again() {
    let test = Test::new();
    let first = test.read("a.csv", SALES);
    let tables = test.work.tables().unwrap();
    let copy = test.read("b.csv", SALES);
    assert_eq!((first, tables), (copy, test.work.tables().unwrap()));
}

#[test]
fn a_question_about_a_word_is_in_the_recipe_also_without_a_proposal() {
    let mut test = Test::new();
    let text = "Nombre,Edad\nAna,31\nLuis,22\nEva,40\nSara,999\nJuan,999\n";
    let file = test.read("edades.csv", text);
    test.add("edades.csv", &file);
    let asked = test.recipe.questions().collect::<Vec<_>>();
    let steps = test.recipe.tables.iter().flat_map(|table| &table.steps);
    let open: Vec<_> = steps.filter(|step| step.open).collect();
    assert!(matches!(asked[..], [Question::Step(..)]), "{asked:?}");
    assert!(matches!(open[..], [step] if matches!(step.action, Action::Missing { .. })));
}

#[test]
fn a_stop_leaves_no_table_that_looks_complete() {
    let test = Test::new();
    let path = test.write("ventas.csv", SALES);
    let watch = Arc::new(Watch::default());
    let mut file = Opened::new(&path, None, Limits::default(), Arc::clone(&watch)).unwrap();
    watch.stop();
    let result = file.tables(&test.work);
    assert_eq!(result, Err(RunError::Read(ReadError::Stopped)));
    assert!(test.work.tables().unwrap().is_empty());
}
