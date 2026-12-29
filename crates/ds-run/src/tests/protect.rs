//! Copies without the original values, in the working data.

mod save;

use super::Test;
use crate::prepare::Snapshot;
use crate::protect::about::{Guessed, guesses};
use crate::protect::improve::{Choice, Improved, improve};
use crate::protect::measure::{Block, LeftOut, Remains, is_worse, limit};
use crate::protect::{Finished, Made, make, try_copy};
use crate::tables::Areas;
use ds_engine::export::texts;
use ds_protect::guess::Reason;
use ds_protect::key::Key as Secret;
use ds_recipe::about::{Class, ColumnAbout, How, Identifier, Linked, Who};
use ds_recipe::check::{ColumnType, check};
use ds_recipe::copies::{CopiedColumn, CopyKey, Language, Method, Period, ProtectedCopy, Receiver};
use ds_recipe::ids::{ColumnId, CopyId, RelationId, TableId, ValueId};
use ds_recipe::private::Value;
use ds_recipe::recipe::{Action, Destination, Key, Misfits, Rule, Way};
use std::collections::{BTreeMap, BTreeSet};

/// People of the clinic.
const PEOPLE: usize = 40;
/// Visits of each one.
const VISITS: usize = 3;

/// A clinic with a table of patients and a table of visits that refers to it.
pub(super) struct Clinic {
    pub(super) test: Test,
    pub(super) patients: TableId,
    pub(super) visits: TableId,
    pub(super) relation: RelationId,
    pub(super) copy: ProtectedCopy,
}

fn mail(person: usize) -> String {
    format!("persona{person}@correo.example")
}

fn phone(person: usize) -> String {
    format!("33155{:05}", person * 397 + 10_000)
}

fn patients() -> String {
    let mut text = "Clave,Nombre,Correo,Nacimiento,Ciudad\n".to_owned();
    for person in 0..PEOPLE {
        let (year, month) = (1950 + person, person % 12 + 1);
        let city = ["Tepic", "Colima", "León"][person % 3];
        text.push_str(&format!(
            "P-{person:03},Persona Número {person},{},{year}-{month:02}-15,{city}\n",
            mail(person)
        ));
    }
    text
}

fn visits(note: impl Fn(usize) -> String) -> String {
    let mut text = "Folio,Paciente,Fecha,Cantidad,Precio,Total,Notas\n".to_owned();
    for visit in 0..PEOPLE * VISITS {
        let person = visit * 7 % PEOPLE;
        let (day, month) = (visit % 28 + 1, visit % 9 + 1);
        let (count, cents) = (visit % 4 + 1, 1_050 + visit * 37);
        let total = count * cents;
        text.push_str(&format!(
            "V-{visit:04},P-{person:03},2025-{month:02}-{day:02},{count},{}.{:02},{}.{:02},{}\n",
            cents / 100,
            cents % 100,
            total / 100,
            total % 100,
            note(person)
        ));
    }
    text
}

impl Clinic {
    pub(super) fn new(note: impl Fn(usize) -> String) -> Self {
        let mut test = Test::new();
        let patients = test.add_file("pacientes.csv", patients())[0];
        let visits = test.add_file("consultas.csv", visits(note))[0];
        let recipe = &mut test.recipe;
        for area in recipe.sources.iter_mut().flat_map(|one| &mut one.areas) {
            area.open.clear();
        }
        for step in recipe.tables.iter_mut().flat_map(|one| &mut one.steps) {
            step.open = false;
        }
        // A person gives names to the tables, so the name of a file is only in the recipe.
        for (table, name) in recipe.tables.iter_mut().zip(["Personas", "Visitas"]) {
            table.name = name.to_owned();
        }
        let last =
            |table: TableId, place: usize| check(recipe).unwrap().tables[&table].last[place].id;
        let (patient, folio, own) = (last(patients, 0), last(visits, 0), last(visits, 1));
        let key = |column| {
            Some(Key::Columns {
                columns: vec![column],
            })
        };
        recipe.set_key(patients, key(patient)).unwrap();
        recipe.set_key(visits, key(folio)).unwrap();
        let relation = recipe.relate(visits, vec![own], patients).unwrap();
        let copy = ProtectedCopy {
            id: CopyId(recipe.take_id()),
            name: "Copia".to_owned(),
            receiver: Receiver::Organization,
            group: 5,
            language: Language::Es,
            key: CopyKey::Once {},
            columns: Vec::new(),
            destination: Destination::Sqlite { way: Way::Replace },
            leaves_out: false,
            accepted: None,
        };
        let mut clinic = Self {
            test,
            patients,
            visits,
            relation,
            copy,
        };
        clinic.answer();
        clinic
    }

    /// The answers of a careful person.
    fn answer(&mut self) {
        let recipe = &mut self.test.recipe;
        let checked = check(recipe).unwrap();
        let id = |table: TableId, place: usize| checked.tables[&table].last[place].id;
        let (patients, visits, relation) = (self.patients, self.visits, self.relation);
        let column = id(patients, 0);
        recipe
            .set_who(patients, Some(Who::Column { column }))
            .unwrap();
        recipe
            .set_who(visits, Some(Who::Through { relation }))
            .unwrap();
        let (identifies, describes) = (Class::Identifies, Class::Describes);
        let code = Some(Identifier::Code);
        let token = Method::Token {};
        let columns = [
            (patients, 0, identifies, code, token.clone()),
            (
                patients,
                1,
                identifies,
                Some(Identifier::Name),
                Method::Invented {},
            ),
            (
                patients,
                2,
                identifies,
                Some(Identifier::Email),
                Method::Invented {},
            ),
            (
                patients,
                3,
                describes,
                None,
                Method::Period {
                    to: Period::TenYears,
                },
            ),
            (patients, 4, describes, None, Method::Keep {}),
            (visits, 0, identifies, code, token.clone()),
            (visits, 1, identifies, code, Method::Remove {}),
            (visits, 2, describes, None, Method::MoveDates {}),
            (visits, 3, Class::Other, None, Method::Keep {}),
            (visits, 4, Class::Other, None, Method::ChangeAmounts {}),
            (visits, 5, Class::Other, None, Method::Keep {}),
            (visits, 6, Class::FreeText, None, Method::Keep {}),
        ];
        for (table, place, class, identifier, method) in columns {
            let column = id(table, place);
            let about = ColumnAbout {
                column,
                class,
                identifier,
            };
            recipe.confirm(table, about).unwrap();
            self.copy.columns.push(CopiedColumn {
                table,
                column,
                method,
            });
        }
        // The column of the relation follows the key, whatever its own method says.
        self.change(visits, 1, token);
        let links = vec![Linked {
            result: self.column(visits, 5),
            parts: vec![self.column(visits, 3), self.column(visits, 4)],
            how: How::Product,
        }];
        self.test.recipe.set_links(visits, links).unwrap();
    }

    pub(super) fn column(&self, table: TableId, place: usize) -> ColumnId {
        check(&self.test.recipe).unwrap().tables[&table].last[place].id
    }

    pub(super) fn change(&mut self, table: TableId, place: usize, method: Method) {
        let column = self.column(table, place);
        let mut columns = self.copy.columns.iter_mut();
        let own = columns.find(|copied| copied.column == column).unwrap();
        own.method = method;
    }

    /// The next file of the visits.
    pub(super) fn write_visits(&self, note: impl Fn(usize) -> String) {
        self.test.write("consultas.csv", visits(note));
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        self.test.snapshot()
    }

    fn finished(&self, snapshot: &Snapshot) -> Finished {
        let mut areas = Areas::default();
        for name in ["pacientes.csv", "consultas.csv"] {
            let path = self.test.folder.path().join(name);
            let text = std::fs::read(path).unwrap();
            let mut file = self.test.open(name, text);
            areas.files.extend(self.test.areas(&mut file).files);
        }
        Finished::new(&self.test.work, snapshot, &mut areas).unwrap()
    }

    fn guesses(&self) -> BTreeMap<TableId, Guessed> {
        let snapshot = self.snapshot();
        let finished = self.finished(&snapshot);
        guesses(&self.test.work, &snapshot, &finished.originals()).unwrap()
    }

    fn make(&self, key: &Secret) -> Made {
        let (work, snapshot) = (&self.test.work, self.snapshot());
        let finished = self.finished(&snapshot);
        let guesses = guesses(work, &snapshot, &finished.originals()).unwrap();
        let copy = (&self.copy, key);
        try_copy(work, &snapshot, copy, &finished.originals(), &guesses).unwrap()
    }

    /// A copy, and the search for a better one.
    fn improved(&self, key: &Secret) -> (Made, Improved) {
        let (work, snapshot) = (&self.test.work, self.snapshot());
        let finished = self.finished(&snapshot);
        let originals = finished.originals();
        let guesses = guesses(work, &snapshot, &originals).unwrap();
        let made = try_copy(work, &snapshot, (&self.copy, key), &originals, &guesses).unwrap();
        let found = improve(work, &snapshot, &self.copy, (&made, &originals), &guesses);
        (made, found.unwrap().unwrap())
    }

    /// The rows of a copied table, in the order of the original.
    fn rows(&self, made: &Made, table: TableId) -> Vec<Vec<String>> {
        let kinds: Vec<ColumnType> = made
            .plan
            .table(table)
            .unwrap()
            .columns
            .iter()
            .map(|column| column.kind)
            .collect();
        let mut rows = Vec::new();
        let name = &made.tables[&table].name;
        texts::<crate::RunError>(&self.test.work, name, &kinds, |cells| {
            let cells = cells.iter().map(|cell| cell.unwrap_or("-").to_owned());
            rows.push(cells.collect());
            Ok(())
        })
        .unwrap();
        rows
    }
}

fn key(sign: u8) -> Secret {
    Secret::new(&[sign; 32]).unwrap()
}

fn quiet(_: usize) -> String {
    "Sin cambios".to_owned()
}

#[test]
fn a_copy_has_no_original_identifier_and_keeps_its_relations() {
    let clinic = Clinic::new(quiet);
    let made = clinic.make(&key(1));
    assert_eq!(made.remains.blocks, []);
    let (patients, visits) = (
        clinic.rows(&made, clinic.patients),
        clinic.rows(&made, clinic.visits),
    );
    assert_eq!((patients.len(), visits.len()), (PEOPLE, PEOPLE * VISITS));
    let all = [patients.concat(), visits.concat()].concat().join("\n");
    for person in 0..PEOPLE {
        for value in [
            mail(person),
            format!("P-{person:03}"),
            format!("Número {person}"),
        ] {
            assert!(!all.contains(&value), "{value}");
        }
    }
    let known: BTreeSet<&String> = patients.iter().map(|row| &row[0]).collect();
    assert_eq!(known.len(), PEOPLE);
    assert!(visits.iter().all(|row| known.contains(&row[1])));
    // The visits of the original go around the patients in steps of seven.
    let rows = visits.iter().enumerate();
    assert!(
        rows.into_iter()
            .all(|(visit, row)| row[1] == patients[visit * 7 % PEOPLE][0])
    );
    let plan = made.plan.table(clinic.visits).unwrap();
    assert_eq!(plan.relations, [clinic.relation]);
}

#[test]
fn two_keys_share_no_token_and_one_key_gives_the_same_ones() {
    let clinic = Clinic::new(quiet);
    let tokens = |key: &Secret| -> BTreeSet<String> {
        let made = clinic.make(key);
        let rows = clinic.rows(&made, clinic.patients);
        rows.into_iter().map(|row| row[0].clone()).collect()
    };
    let (first, second) = (tokens(&key(1)), tokens(&key(2)));
    assert_eq!(first, tokens(&key(1)));
    assert!(first.is_disjoint(&second));
}

#[test]
fn a_calculated_column_is_true_again_in_the_copy() {
    let clinic = Clinic::new(quiet);
    let made = clinic.make(&key(1));
    let cents = |text: &str| -> i64 {
        let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
        whole.parse::<i64>().unwrap() * 100 + format!("{part:0<2}").parse::<i64>().unwrap()
    };
    let mut changed = 0;
    for (visit, row) in clinic.rows(&made, clinic.visits).iter().enumerate() {
        let count: i64 = row[3].parse().unwrap();
        assert_eq!(count * cents(&row[4]), cents(&row[5]), "{row:?}");
        changed += usize::from(cents(&row[4]) != i64::try_from(1_050 + visit * 37).unwrap());
    }
    assert_eq!(changed, PEOPLE * VISITS);
}

#[test]
fn all_dates_of_a_person_move_by_the_same_days_and_people_by_others() {
    let clinic = Clinic::new(quiet);
    let made = clinic.make(&key(1));
    let mut moves: BTreeMap<usize, BTreeSet<i32>> = BTreeMap::new();
    for (visit, row) in clinic.rows(&made, clinic.visits).iter().enumerate() {
        let before = jiff::civil::date(
            2025,
            i8::try_from(visit % 9 + 1).unwrap(),
            i8::try_from(visit % 28 + 1).unwrap(),
        );
        let after: jiff::civil::Date = row[2].parse().unwrap();
        let days = (after - before).get_days();
        moves.entry(visit * 7 % PEOPLE).or_default().insert(days);
    }
    assert!(
        moves
            .values()
            .all(|days| days.len() == 1 && !days.contains(&0))
    );
    let different: BTreeSet<_> = moves.values().collect();
    assert!(different.len() > PEOPLE / 2);
}

#[test]
fn an_identifier_inside_a_note_stops_the_copy() {
    // Only the table of patients has the mail.
    let mut clinic = Clinic::new(|person| format!("Avisar a {}", mail(person)));
    let made = clinic.make(&key(1));
    let (table, column) = (clinic.visits, clinic.column(clinic.visits, 6));
    let people = PEOPLE as u64;
    let leftover = Block::Leftover {
        table,
        column,
        people,
    };
    assert_eq!(made.remains.blocks, std::slice::from_ref(&leftover));
    // Also when the table of patients stays at home, and nobody confirmed what its columns are.
    let patients = clinic.patients;
    clinic
        .copy
        .columns
        .retain(|copied| copied.table != patients);
    let mut tables = clinic.test.recipe.tables.iter_mut();
    let own = tables.find(|own| own.id == patients).unwrap();
    own.about.columns.clear();
    let made = clinic.make(&key(1));
    assert_eq!(made.remains.blocks, [leftover]);
    assert_eq!(made.remains.risk.people, PEOPLE as u64);
}

#[test]
fn a_column_that_nobody_confirmed_is_not_in_the_copy() {
    let mut clinic = Clinic::new(quiet);
    let (patients, city) = (clinic.patients, clinic.column(clinic.patients, 4));
    for table in &mut clinic.test.recipe.tables {
        table.about.columns.retain(|about| about.column != city);
    }
    let made = clinic.make(&key(1));
    let plan = made.plan.table(patients).unwrap();
    assert!(plan.columns.iter().all(|column| column.id != city));
    // Without any answer there is no copy at all.
    for table in &mut clinic.test.recipe.tables {
        table.about = Default::default();
    }
    assert_eq!(clinic.make(&key(1)).remains.blocks, [Block::NoColumns]);
}

#[test]
fn a_table_without_an_answer_about_its_people_stops_the_copy() {
    let mut clinic = Clinic::new(quiet);
    let table = clinic.visits;
    clinic.test.recipe.set_who(table, None).unwrap();
    let blocks = clinic.make(&key(1)).remains.blocks;
    assert!(blocks.contains(&Block::NoPerson { table }), "{blocks:?}");
}

#[test]
fn a_changed_value_keeps_the_rules_of_the_project_or_stops_the_copy() {
    let mut clinic = Clinic::new(quiet);
    let visits = clinic.visits;
    let column = clinic.column(visits, 3);
    let limit = ValueId(clinic.test.recipe.take_id().into());
    let values = &mut clinic.test.private.values;
    values.insert(limit, Value::Text("1".to_owned()));
    let rule = Rule::Range {
        column,
        least: Some(limit),
        most: None,
    };
    let otherwise = Misfits::Stop;
    let action = Action::Rule { rule, otherwise };
    clinic.test.recipe.add_step(visits, action).unwrap();
    let size = "10".to_owned();
    let (least, most) = (None, None);
    clinic.change(visits, 3, Method::Range { size, least, most });
    let made = clinic.make(&key(1));

    // The group of one to four starts at zero, and the project does not allow it.
    assert_eq!(made.remains.blocks, []);
    let rows = clinic.rows(&made, visits);
    assert!(rows.iter().all(|row| row[3] == "1"), "{:?}", rows[0]);
    // The total uses the new count.
    assert!(rows.iter().all(|row| row[5] == row[4]), "{:?}", rows[0]);
}

#[test]
fn a_method_without_a_result_stops_the_copy() {
    let mut clinic = Clinic::new(quiet);
    let table = clinic.patients;
    clinic.change(table, 4, Method::MoveDates {});
    let column = clinic.column(table, 4);
    let rows = PEOPLE as u64;
    assert_eq!(
        clinic.make(&key(1)).remains.blocks,
        [Block::NoValue {
            table,
            column,
            rows
        }]
    );
}

#[test]
fn a_name_with_an_identifier_stops_the_copy() {
    let mut clinic = Clinic::new(quiet);
    clinic.copy.name = format!("Copia para {}", mail(3));
    let (table, column) = (None, None);
    assert_eq!(
        clinic.make(&key(1)).remains.blocks,
        [Block::Name { table, column }]
    );
}

#[test]
fn the_guesses_name_the_people_and_the_calculated_column() {
    let clinic = Clinic::new(|person| format!("Llamar al {} por la tarde", phone(person)));
    let found = clinic.guesses();
    let (patients, visits) = (&found[&clinic.patients], &found[&clinic.visits]);
    let class = |guessed: &Guessed, table, place| {
        let guess = guessed.columns[&clinic.column(table, place)];
        (guess.class, guess.identifier)
    };
    let (own, other) = (clinic.patients, clinic.visits);
    let identifies = |identifier| (Class::Identifies, Some(identifier));
    assert_eq!(class(patients, own, 0), identifies(Identifier::Code));
    assert_eq!(class(patients, own, 2), identifies(Identifier::Email));
    assert_eq!(class(patients, own, 3), (Class::Describes, None));
    assert_eq!(class(visits, other, 6), (Class::FreeText, None));
    let column = clinic.column(own, 0);
    assert_eq!(patients.who, Some(Who::Column { column }));

    assert_eq!(class(visits, other, 3).0, Class::Other);
    let relation = clinic.relation;
    assert_eq!(visits.who, Some(Who::Through { relation }));
    let [(link, (right, all))] = &visits.links[..] else {
        panic!("{:?}", visits.links);
    };
    assert_eq!((link.how, right), (How::Product, all));
    assert_eq!(link.result, clinic.column(other, 5));
}

/// The guesses about the only table of a file.
fn guesses_of(test: &Test, name: &str, table: TableId) -> Guessed {
    let snapshot = test.snapshot();
    let text = std::fs::read(test.folder.path().join(name)).unwrap();
    let mut areas = test.areas(&mut test.open(name, text));
    let finished = Finished::new(&test.work, &snapshot, &mut areas).unwrap();
    let mut found = guesses(&test.work, &snapshot, &finished.originals()).unwrap();
    found.remove(&table).unwrap()
}

#[test]
fn the_number_of_a_visit_is_not_taken_for_the_person() {
    let mut test = Test::new();
    // The number of the visit is different in each row, and comes before the person.
    let mut visits = "Folio,Patient,Full name,Email\n".to_owned();
    // Here each row is one person, and nothing but the number says who.
    let mut guests = "Folio,Full name,Email\n".to_owned();
    for row in 0..90 {
        let person = row % 30;
        let name = format!("Ana {}", ["Rivas", "Luna", "Solis"][person % 3]);
        visits.push_str(&format!(
            "V-{},P-{person},{name},{}\n",
            500 + row,
            mail(person)
        ));
        guests.push_str(&format!("G-{},Ana Rivas {row},{}\n", 700 + row, mail(row)));
    }
    let visits = test.add_file("visits.csv", visits)[0];
    let found = guesses_of(&test, "visits.csv", visits);
    let columns = &test.snapshot().checked.tables[&visits].last;
    let column = columns[1].id;
    assert_eq!(found.who, Some(Who::Column { column }));

    let mut test = Test::new();
    let guests = test.add_file("guests.csv", guests)[0];
    let found = guesses_of(&test, "guests.csv", guests);
    let columns = &test.snapshot().checked.tables[&guests].last;
    let column = columns[0].id;
    assert_eq!(found.who, Some(Who::Column { column }));
}

#[test]
fn a_value_that_each_person_has_only_one_time_describes_them() {
    let mut test = Test::new();
    let mut text = "Member,Screen,Plan\n".to_owned();
    for event in 0..120 {
        let person = event % 30;
        let screen = ["home", "chat", "search", "settings"][event * 7 % 4];
        let plan = ["basic", "plus", "team"][person % 3];
        text.push_str(&format!("{},{screen},{plan}\n", mail(person)));
    }
    let table = test.add_file("events.csv", text)[0];
    let snapshot = test.snapshot();
    let mut file = test.open(
        "events.csv",
        std::fs::read(test.folder.path().join("events.csv")).unwrap(),
    );
    let mut areas = test.areas(&mut file);
    let finished = Finished::new(&test.work, &snapshot, &mut areas).unwrap();
    let found = guesses(&test.work, &snapshot, &finished.originals()).unwrap();
    let columns = &snapshot.checked.tables[&table].last;
    let guess = |place: usize| found[&table].columns[&columns[place].id];
    let column = columns[0].id;
    assert_eq!(found[&table].who, Some(Who::Column { column }));
    assert_eq!(
        (guess(1).class, guess(1).reason),
        (Class::Other, Reason::Nothing)
    );
    assert_eq!(
        (guess(2).class, guess(2).reason),
        (Class::Describes, Reason::OnePerPerson)
    );
    let fixed: Vec<ColumnId> = found[&table].fixed.iter().copied().collect();
    assert_eq!(fixed, [columns[0].id, columns[2].id]);
    let names = test.work.tables().unwrap();
    assert!(
        names.iter().all(|name| !name.starts_with("w_")),
        "{names:?}"
    );
}

#[test]
fn an_accepted_result_is_the_limit_of_the_next_copy() {
    let clinic = Clinic::new(quiet);
    let seen = clinic.make(&key(1)).remains;
    assert!(seen.risk.few > 0, "{:?}", seen.risk);
    assert!(!is_worse(&seen, &limit(&seen)));
    let mut better = seen.clone();
    better.risk.few = 0;
    assert!(is_worse(&seen, &limit(&better)));
    // A copy that leaves more people out than the accepted one is worse too.
    let mut emptier = seen.clone();
    emptier.left_out.people = seen.risk.people;
    assert!(is_worse(&emptier, &limit(&seen)));
    assert!(!is_worse(&emptier, &limit(&emptier)));
}

#[test]
fn a_small_accepted_share_does_not_let_a_large_one_pass() {
    let clinic = Clinic::new(quiet);
    let mut seen = clinic.make(&key(1)).remains;
    let shares = |seen: &Remains| limit(seen).alone;
    (seen.risk.people, seen.risk.few) = (100_000, 0);
    assert_eq!(shares(&seen), 0);
    seen.risk.few = 1;
    assert_eq!(shares(&seen), 1);
    let accepted = limit(&seen);
    seen.risk.few = 10;
    assert!(!is_worse(&seen, &accepted));
    seen.risk.few = 11;
    assert!(is_worse(&seen, &accepted));
    // Under one percent the step has the size of the first digit, and from there it is a whole percent.
    for (few, limit) in [
        (120, 20),
        (910, 100),
        (1_000, 100),
        (1_001, 200),
        (99_999, 10_000),
    ] {
        seen.risk.few = few;
        assert_eq!(shares(&seen), limit, "{few}");
    }
}

#[test]
fn nothing_of_a_copy_stays_in_the_working_data() {
    let clinic = Clinic::new(quiet);
    let made = clinic.make(&key(1));
    make::remove(&clinic.test.work, &made.plan).unwrap();
    let left = clinic.test.work.tables().unwrap();
    let left: Vec<&String> = left
        .iter()
        .filter(|name| name.starts_with("c_") || name.starts_with("w_"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_people_of_the_rows_leave_the_working_data_after_a_problem() {
    let clinic = Clinic::new(quiet);
    let (work, snapshot) = (&clinic.test.work, clinic.snapshot());
    let finished = clinic.finished(&snapshot);
    let mut originals = finished.originals();
    let guesses = guesses(work, &snapshot, &originals).unwrap();
    // The table of the visits does not have the rows that it should have, so its copy stops in the middle.
    originals.get_mut(&clinic.visits).unwrap().rows += 1;
    let copy = (&clinic.copy, &key(1));
    assert!(try_copy(work, &snapshot, copy, &originals, &guesses).is_err());
    let left = work.tables().unwrap();
    let left: Vec<&String> = left
        .iter()
        .filter(|name| name.starts_with("c_") || name.starts_with("w_"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn an_identifier_that_would_leave_open_or_in_parts_stops_the_copy() {
    let mut clinic = Clinic::new(quiet);
    let (patients, name) = (clinic.patients, clinic.column(clinic.patients, 1));
    let open = Block::Open {
        table: patients,
        column: name,
    };
    // The screen does not offer these ways for a name, but a recipe of another person can have them.
    let ways = [
        Method::Keep {},
        Method::Exchange {},
        Method::Start { letters: 2 },
        Method::Common {},
    ];
    for way in ways {
        clinic.change(patients, 1, way.clone());
        let blocks = clinic.make(&key(1)).remains.blocks;
        assert!(blocks.contains(&open), "{way:?} {blocks:?}");
    }
    for way in [Method::Token {}, Method::Invented {}] {
        clinic.change(patients, 1, way);
        assert_eq!(clinic.make(&key(1)).remains.blocks, []);
    }
    // Also in a table about nobody, where no person has an identifier to look for.
    clinic.change(patients, 1, Method::Exchange {});
    for table in [clinic.patients, clinic.visits] {
        clinic
            .test
            .recipe
            .set_who(table, Some(Who::Nobody {}))
            .unwrap();
    }
    let blocks = clinic.make(&key(1)).remains.blocks;
    assert!(blocks.contains(&open), "{blocks:?}");
}

#[test]
fn the_search_finds_the_smallest_change_that_makes_every_group_large_enough() {
    let mut clinic = Clinic::new(quiet);
    clinic.copy.group = 3;
    clinic.change(clinic.patients, 3, Method::Keep {});
    let (made, found) = clinic.improved(&key(1));
    // Every person has another year of birth.
    let all = PEOPLE as u64;
    assert_eq!((found.people, found.small), (all, all));
    assert_eq!(made.remains.risk.few, found.small);
    let (birth, city) = (
        clinic.column(clinic.patients, 3),
        clinic.column(clinic.patients, 4),
    );
    let sites: Vec<_> = found
        .columns
        .iter()
        .map(|one| (one.table, one.column))
        .collect();
    assert_eq!(sites, [(clinic.patients, birth), (clinic.patients, city)]);
    let methods = |choice: &Choice| -> Vec<Method> {
        choice
            .steps
            .iter()
            .map(|step| step.method.clone())
            .collect()
    };
    let small = |choice: &Choice| -> Vec<Option<u64>> {
        choice.steps.iter().map(|step| step.small).collect()
    };
    let period = |to| Method::Period { to };
    // The month and the year of the day put nobody together, so they are no steps.
    assert_eq!(
        methods(&found.columns[0]),
        [
            Method::Keep {},
            period(Period::FiveYears),
            period(Period::TenYears),
            Method::Remove {}
        ]
    );
    // Enough people live in each city, so only the common cities is no step.
    assert_eq!(
        methods(&found.columns[1]),
        [Method::Keep {}, Method::Remove {}]
    );
    // Ten people of each ten years live in three cities: four, three and three.
    assert_eq!(
        small(&found.columns[0]),
        [Some(all), Some(all), Some(0), Some(0)]
    );
    assert_eq!(small(&found.columns[1]), [Some(all), Some(all)]);
    let whole = found.whole.clone().unwrap();
    assert_eq!(
        (whole.steps.as_slice(), whole.small, whole.is_heavy),
        (&[2, 0][..], 0, false)
    );
    // The ten years lose log2(10) of the log2(40) that the day says, and the city loses nothing: 62% and 0%.
    assert_eq!((found.columns[0].steps[2].lost, whole.lost), (62, 31));
    assert_eq!(found.nearly, None);
    assert!(found.is_complete);
    // The copy with this method has what the search said.
    clinic.change(clinic.patients, 3, found.columns[0].steps[2].method.clone());
    assert_eq!(clinic.make(&key(1)).remains.risk.few, 0);
}

#[test]
fn a_copy_can_leave_out_the_people_of_small_groups_with_all_their_rows() {
    let mut clinic = Clinic::new(quiet);
    clinic.copy.group = 4;
    let seen = clinic.make(&key(1));
    // Ten people of each ten years live in three cities: four, three and three.
    assert_eq!(seen.remains.risk.few, 24);
    assert_eq!(seen.remains.left_out, LeftOut::default());
    clinic.copy.leaves_out = true;
    let made = clinic.make(&key(1));
    let left_out = LeftOut {
        people: 24,
        rows: 24 + 24 * VISITS as u64,
    };
    assert_eq!(made.remains.left_out, left_out);
    assert_eq!((made.remains.risk.people, made.remains.risk.few), (16, 0));
    assert_eq!(made.remains.blocks, []);
    let (patients, visits) = (
        clinic.rows(&made, clinic.patients),
        clinic.rows(&made, clinic.visits),
    );
    assert_eq!((patients.len(), visits.len()), (16, 16 * VISITS));
    let rows = |table: TableId| made.tables[&table].rows;
    assert_eq!(
        (rows(clinic.patients), rows(clinic.visits)),
        (16, 16 * VISITS as u64)
    );
    let known: BTreeSet<&String> = patients.iter().map(|row| &row[0]).collect();
    assert!(visits.iter().all(|row| known.contains(&row[1])));
}
