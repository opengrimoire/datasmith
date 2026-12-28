//! From a file to the final rows.

use crate::RunError;
use crate::evidence::keys;
use crate::files::{FileTables, Opened, Placed};
use crate::join::{Fitting, Studies, Target, fittings, unions, unite};
use crate::prepare::{Context, Ready, Snapshot, prepare};
use crate::propose::{Added, Chosen, Draft, study};
use crate::run::{Run, State};
use crate::tables::{Areas, Count, chain, finished};
use ds_engine::export::texts;
use ds_engine::rows::keep_finished;
use ds_engine::{Resources, Work};
use ds_import::layout::Start;
use ds_import::{Limits, ReadError, Watch};
use ds_recipe::check::check;
use ds_recipe::ids::{ColumnId, ProjectId, SourceId, TableId, ValueId};
use ds_recipe::place::Place;
use ds_recipe::private::Private;
use ds_recipe::reading::number::Unit;
use ds_recipe::recipe::{
    Action, AreaDoubt, Input, Key, Question, Recipe, RowChoice, Table, TypeChoice,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;

mod made;
mod protect;
mod save;

const SALES: &str = "\
Reporte de ventas;;
;;
Cliente;Fecha;Importe
Ana;31/01/2026;1.234,50
Luis;15/02/2026;7,25
Eva;28/02/2026;sin dato
Total;;1.241,75
";

fn context() -> Context {
    Context {
        limits: Limits::default(),
        this_year: 2026,
    }
}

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

    fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.folder.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn open(&self, name: &str, text: impl AsRef<[u8]>) -> Opened {
        let path = self.write(name, text);
        Opened::new(&path, None, Limits::default(), Arc::default()).unwrap()
    }

    fn read(&self, name: &str, text: impl AsRef<[u8]>) -> FileTables {
        self.open(name, text).tables(&self.work).unwrap()
    }

    fn add(&mut self, name: &str, file: &FileTables) -> Vec<TableId> {
        let draft = Draft::new(&self.work, file.clone(), 2026).unwrap();
        let added = self.add_draft(name, &draft).unwrap();
        added.tables.into_iter().map(|(table, ..)| table).collect()
    }

    fn add_draft(&mut self, name: &str, draft: &Draft) -> Result<Added, RunError> {
        self.add_chosen(name, draft, &draft.proposed(name), None)
    }

    fn add_chosen(
        &mut self,
        name: &str,
        draft: &Draft,
        chosen: &[Chosen],
        again: Option<SourceId>,
    ) -> Result<Added, RunError> {
        let before = self.private.values.clone();
        let values = &mut self.private.values;
        let mut keep = |value| {
            let id = ValueId(values.len() as u64 + 1);
            values.insert(id, value);
            Ok(id)
        };
        let mut target = Target {
            recipe: &mut self.recipe,
            keep: &mut keep,
            values: &before,
        };
        draft.add(&self.work, &mut target, name, chosen, again)
    }

    /// Adds a file that stays in the folder, as the app does.
    fn add_file(&mut self, name: &str, text: impl AsRef<[u8]>) -> Vec<TableId> {
        let file = self.read(name, text);
        let path = self.folder.path().join(name);
        self.add_read(name, path.into(), &file)
    }

    /// Adds what was read from a file or a server, as the app does.
    fn add_read(&mut self, name: &str, place: Place, file: &FileTables) -> Vec<TableId> {
        let draft = Draft::new(&self.work, file.clone(), 2026).unwrap();
        let added = self.add_draft(name, &draft).unwrap();
        self.private.places.insert(added.source, place);
        for (_, area, found) in &added.tables {
            let shape = found.remembered(&file.hash);
            self.private.shapes.insert(*area, shape);
        }
        self.private
            .contents
            .insert(added.source, file.hash.clone());
        added.tables.into_iter().map(|(table, ..)| table).collect()
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            recipe: Arc::new(self.recipe.clone()),
            checked: Arc::new(check(&self.recipe).unwrap()),
            private: Arc::new(self.private.clone()),
        }
    }

    /// Prepares all tables, and says each thing that became ready.
    fn prepare(&self, work: &Work) -> (Run, Result<(), RunError>, Vec<String>) {
        let (run, snapshot) = (Run::new(work), self.snapshot());
        let mut ready = Vec::new();
        let mut see = |found| {
            ready.push(match found {
                Ready::Area(area, ..) => format!("{area}"),
                Ready::Studied(area, columns) => format!("{area} studied {}", columns.len()),
                Ready::NoArea(area, error) => format!("{area}: {error}"),
                Ready::First(table, order) => format!("{table} first {}", order.rows),
                Ready::Counted(table, counted) => {
                    let (count, last) = (counted.count, &counted.last);
                    assert!(count.balances());
                    format!("{table} {} of {}", last.rows, count.read)
                }
                Ready::Partly(table, stages, _, error) => {
                    format!("{table} {} stages, {error}", stages.len())
                }
                Ready::Fits(table, fits) => format!("{table} fits {}", fits.len()),
                Ready::Made(table, columns) => format!("{table} made {}", columns.len()),
                Ready::Finished(table, _) => format!("{table} finished"),
                Ready::Related(table, found) => {
                    let found = found
                        .iter()
                        .map(|(id, order)| format!("{id} {}", order.rows));
                    let found: Vec<String> = found.collect();
                    format!("{table} related {}", found.join(", "))
                }
                Ready::Alone(table, steps) => {
                    let steps = steps.iter().map(|(step, alone)| {
                        format!("{step} {}+{}", alone.without_value, alone.without_partner)
                    });
                    format!("{table} alone {}", steps.collect::<Vec<_>>().join(", "))
                }
                Ready::NoTable(table, error) => format!("{table}: {error}"),
            });
        };
        let areas = Areas::default();
        let result = run.work(|run| prepare(run, work, &snapshot, areas, context(), &mut see));
        (run, result, ready)
    }

    /// Finds the areas of the recipe in a file.
    fn areas(&self, file: &mut Opened) -> Areas {
        let mut areas = Areas::default();
        for area in self.recipe.sources.iter().flat_map(|source| &source.areas) {
            let placed = file.areas(&self.work, &[(area, None)]).unwrap().pop();
            if let Some(Placed::Found(found)) = placed {
                areas.files.insert(area.id, *found);
            }
        }
        areas
    }

    /// Runs the table over a file that the recipe already describes.
    fn run(&self, table: TableId, file: &mut Opened) -> (Count, Vec<Vec<Option<String>>>) {
        let checked = check(&self.recipe).unwrap();
        let mut areas = self.areas(file);
        let decisions = (&self.recipe, &checked, &self.private);
        let chain = chain(&self.work, decisions, &mut areas, table).unwrap();
        let (stages, count) = chain.whole().unwrap();
        let finished = finished(&self.work, decisions, &areas, (table, &stages)).unwrap();
        let mut found = Vec::new();
        let last = &checked.tables[&table].last;
        let kinds: Vec<_> = last.iter().map(|column| column.kind).collect();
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
fn the_key_of_the_same_rows_needs_no_finished_table_again() {
    let mut test = Test::new();
    let file = "code,name\nA1,Ana\nA2,Luis\nA3,Ana\nA3,Eva\n";
    let table = test.add_file("people.csv", file)[0];
    let mut opened = test.open("people.csv", file);
    let areas = test.areas(&mut opened);
    let copies = || {
        let tables = test.work.tables().unwrap();
        tables.iter().filter(|name| name.starts_with("t_")).count()
    };
    let first = keys(&test.work, &test.snapshot(), &areas).unwrap();
    assert!(first[&table].is_ok());
    assert_eq!(copies(), 1);
    keep_finished(&test.work, &[]).unwrap();
    assert_eq!(
        keys(&test.work, &test.snapshot(), &areas),
        Ok(first.clone())
    );
    assert_eq!(copies(), 0);
    // A chosen key is another question about the same rows.
    let column = test.columns()[0].0;
    let key = Key::Columns {
        columns: vec![column],
    };
    test.recipe.set_key(table, Some(key)).unwrap();
    let chosen = keys(&test.work, &test.snapshot(), &areas).unwrap();
    let facts = chosen[&table].clone().unwrap().unwrap();
    assert_eq!((facts.columns, facts.repeated), (vec![column], 1));
}

#[test]
fn a_row_that_no_table_takes_is_shown_and_counted() {
    let test = Test::new();
    let text = format!("{SALES};;\nFuente: caja;;\n");
    let file = test.read("ventas.csv", &text);
    let [sheet] = &file.sheets[..] else {
        panic!("one sheet")
    };
    assert_eq!((sheet.name.as_deref(), sheet.hidden), (None, false));
    let lines: Vec<(u64, &str)> = sheet
        .outside
        .first
        .iter()
        .map(|row| (row.number, row.cells[0].as_str()))
        .collect();
    assert_eq!(lines, [(1, "Reporte de ventas"), (9, "Fuente: caja")]);
    assert_eq!(sheet.outside.rows, 2);
}

#[test]
fn a_person_sees_the_rows_as_they_are_in_the_file() {
    let test = Test::new();
    let mut file = test.open("ventas.csv", SALES);
    let rows = file.look(&test.work, None, 3).unwrap();
    assert_eq!((rows.len(), rows[0].number), (5, 3));
    assert_eq!(rows[0].cells, ["Cliente", "Fecha", "Importe"]);
    let long = format!("a,b\n{},{}\n", "x".repeat(5_000), "1,".repeat(200));
    let mut file = test.open("long.csv", &long);
    let rows = file.look(&test.work, None, 1).unwrap();
    assert_eq!((rows[1].cells.len(), rows[1].cells[0].len()), (100, 300));
}

#[test]
fn a_table_without_a_sure_header_waits_for_an_answer() {
    let mut test = Test::new();
    let file = test.read("sin.csv", "1,2\n3,4\n5,6\n7,8\n");
    let mut draft = Draft::new(&test.work, file, 2026).unwrap();
    assert_eq!(draft.tables[0].open, [AreaDoubt::Header]);
    let before = test.recipe.clone();
    let result = test.add_draft("sin.csv", &draft);
    assert_eq!(result, Err(RunError::NeedsHeader));
    test.recipe = before;
    draft.tables[0]
        .answer(&test.work, AreaDoubt::Header, RowChoice::Keep, 2026)
        .unwrap();
    assert_eq!(test.add_draft("sin.csv", &draft).unwrap().tables.len(), 1);
}

#[test]
fn an_answer_about_rows_changes_what_the_columns_show() {
    let test = Test::new();
    let text = "Nombre;Zona;Monto\nAna;Norte;10\nLuis;Sur;20\nTotal;;35\nEva;Sur;30\n";
    let file = test.read("a.csv", text);
    let mut draft = Draft::new(&test.work, file, 2026).unwrap();
    let table = &mut draft.tables[0];
    assert_eq!(table.open, [AreaDoubt::DoubtfulTotals]);
    assert_eq!(table.columns[0].summary.values, 3);
    let doubt = AreaDoubt::DoubtfulTotals;
    table
        .answer(&test.work, doubt, RowChoice::Keep, 2026)
        .unwrap();
    assert_eq!((table.columns[0].summary.values, table.open.len()), (4, 0));
    // The evidence is there without another look at the values.
    let known = study(&test.work, &table.loaded, table.rows, 2026).unwrap();
    assert_eq!(known, table.columns);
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

#[test]
fn a_hostile_header_is_only_a_name() {
    let mut test = Test::new();
    let hostile = "x'); DROP TABLE \"\"s\"\"; --";
    let text = format!("\"{hostile}\",Zona,Zona\nAna,Norte,1\nLuis,Sur,2\nEva,Sur,3\n");
    let mut file = test.open("a.csv", &text);
    let tables = file.tables(&test.work).unwrap();
    let [table] = test.add("a'; DROP TABLE x; --.csv", &tables)[..] else {
        panic!("one table")
    };
    let (count, rows) = test.run(table, &mut file);
    assert_eq!((count.read, count.saved), (3, 3));
    assert_eq!(rows[0], row(["Ana", "Norte", "1"]));
}

#[test]
fn a_project_shows_rows_before_it_counted_them() {
    let mut test = Test::new();
    test.add_file("ventas.csv", SALES);
    let (run, result, ready) = test.prepare(&test.work);
    assert_eq!((run.state(), result), (State::Finished, Ok(())));
    let [area, first, counted, fits, studied] = &ready[..] else {
        panic!("{ready:?}")
    };
    assert!(area.starts_with('a') && !area.contains(':'));
    assert!(first.ends_with(" first 3"), "{first}");
    assert!(counted.ends_with(" 3 of 4"), "{counted}");
    assert!(fits.ends_with(" fits 3"), "{fits}");
    assert!(studied.ends_with(" studied 3"), "{studied}");
}

#[test]
fn a_file_that_is_gone_is_not_needed_until_its_content_is() {
    let mut test = Test::new();
    test.add_file("ventas.csv", SALES);
    test.add_file("otras.csv", SALES.replace("Ana", "Juan"));
    std::fs::remove_file(test.folder.path().join("ventas.csv")).unwrap();
    let (.., ready) = test.prepare(&test.work);
    assert_eq!(ready.len(), 10, "{ready:?}");
    // On another computer the working data is empty.
    let resources = Resources {
        memory_mb: 256,
        threads: 2,
        disk_mb: 256,
    };
    let empty = Work::open(test.folder.path(), "empty.duckdb", resources).unwrap();
    let (run, result, ready) = test.prepare(&empty);
    assert_eq!((run.state(), result), (State::Finished, Ok(())));
    let problems = ready.iter().filter(|text| text.contains(':')).count();
    let counted = ready
        .iter()
        .filter(|text| text.ends_with(" 3 of 4"))
        .count();
    assert_eq!((problems, counted), (2, 1), "{ready:?}");
}

#[test]
fn work_has_one_end_also_when_the_program_makes_a_mistake() {
    let mut test = Test::new();
    test.add_file("ventas.csv", SALES);
    let work = test.work.another().unwrap();
    let run = Run::new(&work);
    run.stop();
    let snapshot = test.snapshot();
    let result = run.work(|run| {
        prepare(
            run,
            &work,
            &snapshot,
            Areas::default(),
            context(),
            &mut |_| {},
        )
    });
    assert!(result.is_err_and(RunError::is_stopped));
    assert_eq!(run.state(), State::Cancelled);

    let run = Run::new(&test.work);
    let result: Result<(), RunError> = run.work(|_| panic!("a mistake"));
    assert_eq!(
        (run.state(), result),
        (State::Failed, Err(RunError::Broken))
    );
    run.stop();
    assert_eq!(run.state(), State::Failed);
}

#[test]
fn a_person_says_where_the_table_starts() {
    let mut test = Test::new();
    let mut file = test.open("ventas.csv", SALES);
    let tables = file.tables(&test.work).unwrap();
    let mut draft = Draft::new(&test.work, tables, 2026).unwrap();
    let start = Start {
        row: 4,
        header_rows: 0,
    };
    let found = file.tables_at(&test.work, None, start).unwrap();
    draft.replace(&test.work, None, found, 2026).unwrap();
    let [table] = &draft.tables[..] else {
        panic!("one table")
    };
    assert_eq!((table.loaded.header, table.loaded.rows.0), (None, 4));
    let added = test.add_draft("ventas.csv", &draft);
    assert!(added.is_ok(), "{added:?}, open: {:?}", draft.tables[0].open);
}

const NORTH: &str = "\
Cliente;Fecha;Importe
Ana;31/01/2026;1.234,50
Luis;15/02/2026;7,25
";

impl Test {
    /// Reads a file, puts its only table into a table of the project or in the place of a source, and says how it fits.
    fn join(&mut self, text: &str, into: Option<TableId>, again: Option<SourceId>) -> Fitting {
        let file = self.read("otro.csv", text);
        let draft = Draft::new(&self.work, file, 2026).unwrap();
        let only = &draft.tables[0];
        let found = fittings(&self.recipe, &only.loaded.columns, &only.columns);
        let mut chosen = draft.proposed("otro");
        chosen[0].into = into;
        self.add_chosen("otro", &draft, &chosen, again).unwrap();
        check(&self.recipe).unwrap();
        found.into_iter().next().unwrap()
    }

    fn columns(&self) -> Vec<(ColumnId, String, usize)> {
        let Input::Areas { columns, .. } = &self.recipe.tables[0].input else {
            panic!("not from a file");
        };
        let columns = columns.iter();
        columns
            .map(|column| (column.id, column.name.clone(), column.from.len()))
            .collect()
    }

    fn open_steps(&self) -> usize {
        let steps = self.recipe.tables[0].steps.iter();
        steps.filter(|step| step.open).count()
    }
}

#[test]
fn a_file_with_the_same_columns_goes_below_the_rows_of_a_table() {
    let mut test = Test::new();
    let id = test.add_file("norte.csv", NORTH)[0];
    let steps = test.recipe.tables[0].steps.clone();
    let fitting = test.join(
        "FECHA;Cliente;Importe\n17/03/2026;Eva;2.000,10\n",
        Some(id),
        None,
    );
    assert!(fitting.is_complete());
    assert_eq!((fitting.table, fitting.same), (id, 3));
    assert_eq!(test.recipe.tables.len(), 1);
    assert_eq!(test.recipe.tables[0].steps, steps);
    assert!(test.columns().iter().all(|(.., files)| *files == 2));
}

#[test]
fn a_file_with_another_unit_asks_again() {
    let mut test = Test::new();
    let id = test.add_file("norte.csv", NORTH)[0];
    let unit = |test: &Test| {
        let steps = test.recipe.tables[0].steps.iter();
        steps.fold(None, |found, step| match &step.action {
            Action::SetType {
                to: TypeChoice::Decimal { unit, .. },
                ..
            } => *unit,
            _ => found,
        })
    };
    assert_eq!(unit(&test), None);
    let dollars = "Cliente;Fecha;Importe\nEva;13/02/2026;USD 1.234,50\n";
    let fitting = test.join(dollars, Some(id), None);
    assert_eq!(fitting.other_ways, ["Importe"]);
    assert_eq!(test.open_steps(), 1);
    assert_eq!(unit(&test), Unit::of("USD"));

    // The same currency needs no question, and another one does.
    let again = test.join(dollars, Some(id), None);
    assert!(again.other_ways.is_empty());
    let euros = test.join(&dollars.replace("USD", "EUR"), Some(id), None);
    assert_eq!(euros.other_ways, ["Importe"]);
    assert_eq!(unit(&test), Unit::of("USD"));
}

#[test]
fn a_file_with_another_order_of_dates_asks_again() {
    let mut test = Test::new();
    let id = test.add_file("norte.csv", NORTH)[0];
    assert_eq!(test.open_steps(), 0);
    let text = "Cliente;Fecha;Importe;Vendedor\nEva;12/31/2025;1,234.50;Sol\n";
    let fitting = test.join(text, Some(id), None);
    assert_eq!(fitting.other_ways, ["Fecha", "Importe"]);
    assert_eq!(fitting.new, ["Vendedor"]);
    assert_eq!(test.open_steps(), 2);
    let columns = test.columns();
    assert_eq!((columns[3].1.as_str(), columns[3].2), ("Vendedor", 1));
}

#[test]
fn another_reading_of_a_file_keeps_the_steps_of_the_same_columns() {
    let mut test = Test::new();
    test.add_file("norte.csv", NORTH);
    let before = test.columns();
    let source = test.recipe.sources[0].id;
    let area = test.recipe.sources[0].areas[0].id;
    let types = |table: &Table| {
        let steps = table.steps.iter();
        steps
            .filter(|step| matches!(step.action, Action::SetType { .. }))
            .count()
    };
    assert_eq!(types(&test.recipe.tables[0]), 2);

    // One column has another name in the same place, as with other letters.
    let text = NORTH.replace("Cliente", "Señor");
    test.join(&text, None, Some(source));
    let after = test.columns();
    assert_eq!(after[0], (before[0].0, "Señor".to_owned(), 1));
    assert_eq!(after[1..], before[1..]);

    // One column is gone with its step, and another one is new.
    test.join(
        "Señor;Importe;Zona;País\nAna;7,25;Sur;MX\n",
        None,
        Some(source),
    );
    let names: Vec<String> = test
        .columns()
        .into_iter()
        .map(|(_, name, _)| name)
        .collect();
    assert_eq!(names, ["Señor", "Importe", "Zona", "País"]);
    assert_eq!(types(&test.recipe.tables[0]), 1);
    assert_eq!(test.recipe.sources.len(), 1);
    assert_eq!(test.recipe.sources[0].areas[0].id, area);
    assert_eq!(test.recipe.tables.len(), 1);
}

#[test]
fn another_reading_of_several_tables_keeps_each_one_in_its_place() {
    let two = |second: &str| {
        format!(
            "Folio;Importe;;{second}\nA-1;1,50;;Norte;7\nA-2;2,00;;Sur;8\n;;;Este;8\n;;;Oeste;8\n;;;Centro;9\n"
        )
    };
    let mut test = Test::new();
    test.add_file("dos.csv", two("Zona;Meta"));
    let source = test.recipe.sources[0].id;
    let headers = |test: &Test| -> Vec<Vec<String>> {
        let areas = test.recipe.sources[0].areas.iter();
        let header = |area: &ds_recipe::recipe::Area| {
            let columns = area.columns.iter();
            columns.map(|column| column.header.clone()).collect()
        };
        areas.map(header).collect()
    };
    let before = headers(&test);
    assert_eq!(before.len(), 2);
    let ids: Vec<_> = test.recipe.sources[0]
        .areas
        .iter()
        .map(|one| one.id)
        .collect();

    // Only the second table is chosen again. It does not take the place of the first one.
    let file = test.read("otro.csv", two("Zona;Meta nueva"));
    let draft = Draft::new(&test.work, file, 2026).unwrap();
    let mut chosen = draft.proposed("otro");
    chosen.retain(|one| draft.tables[one.table].loaded.columns[0] == "Zona");
    assert_eq!(chosen.len(), 1);
    test.add_chosen("otro", &draft, &chosen, Some(source))
        .unwrap();
    let now: Vec<_> = test.recipe.sources[0]
        .areas
        .iter()
        .map(|one| one.id)
        .collect();
    let after = headers(&test);
    let kept = now.iter().position(|id| *id == ids[1]).unwrap();
    assert_eq!(after[kept], ["Zona", "Meta nueva"]);
}

#[test]
fn two_tables_of_the_project_become_one() {
    let mut test = Test::new();
    let north = test.add_file("norte.csv", NORTH)[0];
    let text = "Fecha;Quien;Importe;Ciudad\n17/03/2026;Eva;2.000,10;Lima\n18/03/2026;Ana;3,50;Lima\n19/03/2026;Luz;4,50;Cusco\n";
    let south = test.add_file("sur.csv", text)[0];
    let Input::Areas { columns, .. } = &test.recipe.tables[1].input else {
        panic!("not from a file");
    };
    let (who, city) = (columns[1].id, columns[3].id);
    let prepared = |test: &Test| {
        let (mut studies, mut last) = (Studies::new(), None);
        let mut see = |ready| match ready {
            Ready::Studied(area, found) => drop(studies.insert(area, found)),
            Ready::Counted(_, counted) => last = Some(counted.count),
            _ => {}
        };
        let (work, snapshot) = (&test.work, test.snapshot());
        let run = Run::new(work);
        run.work(|run| prepare(run, work, &snapshot, Areas::default(), context(), &mut see))
            .unwrap();
        (studies, last.unwrap())
    };
    let (studies, _) = prepared(&test);
    // The names that the person sees decide what goes together.
    let found = unions(&test.recipe, north, &studies);
    assert_eq!(found[0].fitting.new, ["Quien", "Ciudad"]);
    test.recipe
        .rename(south, who, "Cliente".to_owned())
        .unwrap();
    let fill = Action::Fill {
        columns: vec![city],
    };
    let fill = test.recipe.add_step(south, fill).unwrap();
    let found = unions(&test.recipe, north, &studies);
    let [union] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((union.table, &union.lost), (south, &vec![fill]));
    assert_eq!(
        (union.fitting.same, &union.fitting.new[..]),
        (3, &["Ciudad".to_owned()][..])
    );
    assert_eq!(unions(&test.recipe, north, &Studies::new()), []);

    let mut kept = BTreeMap::new();
    let mut next = 900_000;
    let mut keep = |value| {
        next += 1;
        kept.insert(ValueId(next), value);
        Ok(ValueId(next))
    };
    let mut target = Target {
        recipe: &mut test.recipe,
        keep: &mut keep,
        values: &test.private.values,
    };
    unite(&mut target, south, north, &studies).unwrap();
    test.private.values.extend(kept);
    check(&test.recipe).unwrap();
    assert_eq!(test.recipe.tables.len(), 1);
    let files: Vec<usize> = test.columns().iter().map(|(.., files)| *files).collect();
    assert_eq!(files, [2, 2, 2, 1]);
    let (_, count) = prepared(&test);
    assert!(count.balances());
    assert_eq!((count.read, count.saved), (5, 5));
}
