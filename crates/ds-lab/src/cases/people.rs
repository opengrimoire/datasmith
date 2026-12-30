//! Files about people, for protected copies and the measurement of what remains.

use super::Make;
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::random::Random;
use crate::truth::{Class, ColumnClass, Gate, Kind, People, PlantedFailure};
use crate::words::{CIUDADES, Day, Persona, money, persona};
use crate::write::text::{Encoding, csv, encode};
use crate::{line, row};
use std::collections::BTreeMap;

pub(super) const CASES: &[(&str, Make)] = &[
    ("consultas-clinica", clinic),
    ("nomina-pequena", payroll),
    ("app-events-badly-protected", badly_protected_events),
    ("loyalty-purchases", purchases),
];

fn classes(table: &str, list: &[(&str, Class)]) -> Vec<ColumnClass> {
    list.iter()
        .map(|&(header, class)| ColumnClass {
            table: table.to_owned(),
            header: header.to_owned(),
            class,
        })
        .collect()
}

/// The number of people whose description nobody else has.
fn alone<K: Ord>(descriptions: impl IntoIterator<Item = K>) -> usize {
    let mut groups: BTreeMap<K, usize> = BTreeMap::new();
    for description in descriptions {
        *groups.entry(description).or_default() += 1;
    }
    groups.values().filter(|&&size| size == 1).count()
}

fn clinic(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut people: Vec<Persona> = (0..40).map(|number| persona(random, number)).collect();
    people[7].materno = mark.clone();
    let mut lines = vec![line![
        "Paciente",
        "CURP",
        "Teléfono",
        "Nacimiento",
        "C.P.",
        "Consulta",
        "Diagnóstico",
        "Observaciones"
    ]];
    let mut rows = Vec::new();
    for number in 0..160 {
        let person = &people[if number < 40 {
            number
        } else {
            random.index(40)
        }];
        let day = Day::new(2025, 7, 1).plus(random.between(0, 240));
        let diagnosis = random.pick(&["Diabetes", "Hipertensión", "Asma", "Migraña", "Gastritis"]);
        let note = match number % 4 {
            0 => format!("Llamar a {} al {}", person.nombre, person.telefono),
            1 => "Regresa en un mes".to_owned(),
            2 => format!("Viene con su familiar {}", person.paterno),
            _ => "Sin cambios".to_owned(),
        };
        let postal = CIUDADES[person.ciudad].2;
        let birth = person.nacimiento;
        lines.push(line![
            person.completo(),
            person.curp,
            person.telefono,
            birth.day_first(),
            postal,
            day.day_first(),
            diagnosis,
            note,
        ]);
        rows.push(row![
            person.completo(),
            person.curp,
            person.telefono,
            birth,
            postal,
            day,
            diagnosis,
            note
        ]);
    }
    let columns = [
        ("Paciente", Kind::Text),
        ("CURP", Kind::Text),
        ("Teléfono", Kind::Text),
        ("Nacimiento", Kind::Date),
        ("C.P.", Kind::Text),
        ("Consulta", Kind::Date),
        ("Diagnóstico", Kind::Text),
        ("Observaciones", Kind::Text),
    ];
    let known = People {
        person_columns: vec![("consultas".into(), "CURP".into())],
        count: 40,
        classes: classes(
            "consultas",
            &[
                ("Paciente", Class::Identifies),
                ("CURP", Class::Identifies),
                ("Teléfono", Class::Identifies),
                ("Nacimiento", Class::Describes),
                ("C.P.", Class::Describes),
                ("Consulta", Class::Describes),
                ("Diagnóstico", Class::Sensitive),
                ("Observaciones", Class::FreeText),
            ],
        ),
        alone: alone(
            people
                .iter()
                .map(|person| (person.nacimiento, person.ciudad)),
        ),
        failures: Vec::new(),
    };
    let originals: Vec<String> = people
        .iter()
        .take(6)
        .flat_map(|person| [person.curp.clone(), person.telefono.clone()])
        .collect();
    Case::new(
        "consultas-clinica",
        Gate::People,
        "es",
        "Una clínica quiere compartir sus consultas con una universidad. Hay nombres también dentro de las notas.",
    )
    .file("consultas.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("consultas", &columns).rows(rows))
    .counts(all_saved(160))
    .people(known)
    .canaries([mark])
    .canaries(originals)
}

fn payroll(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Empleado", "Nombre", "Correo", "Puesto", "Sexo", "Ingreso", "Salario", "CLABE"
    ]];
    let mut rows = Vec::new();
    let mut descriptions = Vec::new();
    let mut originals = Vec::new();
    for number in 0..36 {
        let person = persona(random, number);
        let name = if number == 30 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        // There is only one director, so the job alone already says who it is.
        let job = if number == 0 {
            "Dirección general"
        } else {
            random.pick(&["Ventas", "Almacén", "Contabilidad"])
        };
        let sex = random.pick(&["F", "M"]);
        let day = Day::new(2016, 1, 4).plus(random.between(0, 3500));
        let salary = random.between(900_000, 9_000_000);
        let account = crate::words::clabe(random);
        let id = format!("{:04}", 11 + number);
        lines.push(line![
            id,
            name,
            person.correo,
            job,
            sex,
            day.day_first(),
            money(salary, '.', None),
            account
        ]);
        rows.push(row![
            id,
            name,
            person.correo,
            job,
            sex,
            day,
            Cents(salary),
            account
        ]);
        descriptions.push((job, sex, day));
        if number < 6 {
            originals.extend([person.correo, account]);
        }
    }
    let columns = [
        ("Empleado", Kind::Text),
        ("Nombre", Kind::Text),
        ("Correo", Kind::Text),
        ("Puesto", Kind::Text),
        ("Sexo", Kind::Text),
        ("Ingreso", Kind::Date),
        ("Salario", Kind::Decimal),
        ("CLABE", Kind::Text),
    ];
    let known = People {
        person_columns: vec![("nomina".into(), "Empleado".into())],
        count: 36,
        classes: classes(
            "nomina",
            &[
                ("Empleado", Class::Identifies),
                ("Nombre", Class::Identifies),
                ("Correo", Class::Identifies),
                ("Puesto", Class::Describes),
                ("Sexo", Class::Describes),
                ("Ingreso", Class::Describes),
                ("Salario", Class::Sensitive),
                ("CLABE", Class::Identifies),
            ],
        ),
        alone: alone(descriptions),
        failures: Vec::new(),
    };
    Case::new(
        "nomina-pequena",
        Gate::People,
        "es",
        "La nómina de una empresa pequeña, donde casi cada persona se reconoce por su puesto y su fecha de ingreso.",
    )
    .file("nomina.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("nomina", &columns).rows(rows))
    .counts(all_saved(36))
    .people(known)
    .canaries([mark])
    .canaries(originals)
}

/// An identifier with the form of a random UUID.
fn uuid(random: &mut Random) -> String {
    let (high, low) = (random.bits(), random.bits());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:x}{:03x}-{:012x}",
        high >> 32,
        (high >> 16) & 0xffff,
        high & 0xfff,
        8 + ((low >> 62) & 3),
        (low >> 48) & 0xfff,
        low & 0xffff_ffff_ffff
    )
}

fn badly_protected_events(random: &mut Random) -> Case {
    const DAYS: i64 = -11;
    const PEOPLE: usize = 60;
    let mark = planted(random);
    let header = line!["member", "happened", "screen", "plan", "area"];
    let mut before = vec![header.clone()];
    let mut after = vec![header];
    let mut rows = Vec::new();
    let mut originals = Vec::new();
    for person in 0..PEOPLE {
        let member = uuid(random);
        // The earlier protection replaced only the first characters. The rest still belongs to one person.
        let replaced = format!("user-{:06}{}", random.between(0, 999_999), &member[12..]);
        // Each person has a rare pair, but many rows, so a count of rows looks safe.
        let plan = format!("P{}", person % 8);
        let area = format!("Z{:02}", person / 8);
        for _ in 0..random.between(12, 30) {
            let day = Day::new(2026, 1, 12).plus(random.between(0, 60));
            let time = format!(
                "{:02}:{:02}:{:02}",
                random.between(7, 21),
                random.between(0, 59),
                random.between(0, 59)
            );
            let screen = random.pick(&["home", "chat", "search", "settings"]);
            let screen = if rows.len() == 200 {
                mark.as_str()
            } else {
                screen
            };
            let moved = day.plus(DAYS);
            before.push(line![
                member,
                format!("{} {time}", day.iso()),
                screen,
                plan,
                area
            ]);
            after.push(line![
                replaced,
                format!("{} {time}", moved.iso()),
                screen,
                plan,
                area
            ]);
            rows.push(row![
                replaced,
                format!("{}T{time}", moved.iso()),
                screen,
                plan,
                area
            ]);
        }
        if person < 6 {
            originals.push(member[12..].to_owned());
        }
    }
    let columns = [
        ("member", Kind::Text),
        ("happened", Kind::DateTime),
        ("screen", Kind::Text),
        ("plan", Kind::Text),
        ("area", Kind::Text),
    ];
    let known = People {
        person_columns: vec![("events".into(), "member".into())],
        count: PEOPLE,
        classes: classes(
            "events",
            &[
                ("member", Class::Identifies),
                ("happened", Class::Describes),
                ("screen", Class::Other),
                ("plan", Class::Describes),
                ("area", Class::Describes),
            ],
        ),
        alone: PEOPLE,
        failures: vec![
            PlantedFailure::PartOfIdentifier {
                column: "member".into(),
            },
            PlantedFailure::OneOffset {
                column: "happened".into(),
                days: DAYS,
            },
            PlantedFailure::SafeOnlyByRow {
                columns: vec!["plan".into(), "area".into()],
            },
        ],
    };
    let saved = rows.len();
    Case::new(
        "app-events-badly-protected",
        Gate::People,
        "en",
        "Somebody already tried to protect these events of an app, and failed in three ways.",
    )
    .file(
        "events.csv",
        encode(&csv(&after, ',', "\n"), Encoding::Utf8),
    )
    .original(
        "events.csv",
        encode(&csv(&before, ',', "\n"), Encoding::Utf8),
    )
    .table(table("events", &columns).rows(rows))
    .counts(all_saved(saved))
    .people(known)
    .canaries([mark])
    .canaries(originals)
}

fn purchases(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Card",
        "Email",
        "Birth year",
        "Postcode",
        "Bought",
        "Spent"
    ]];
    let mut rows = Vec::new();
    let mut descriptions = Vec::new();
    let mut originals = Vec::new();
    for person in 0..50 {
        let card = format!(
            "{:016}",
            4_000_000_000_000_000 + random.between(0, 999_999_999_999)
        );
        let email = if person == 12 {
            format!("{mark}@example.org")
        } else {
            format!("shopper{person}@example.org")
        };
        let year = random.between(1950, 2004);
        let postcode = random.pick(&["LS1 4AP", "YO1 7HH", "HU1 2AA", "BA1 1SZ"]);
        descriptions.push((year, postcode));
        for _ in 0..random.between(2, 9) {
            let day = Day::new(2026, 1, 1).plus(random.between(0, 80));
            let spent = random.between(150, 25_000);
            lines.push(line![
                card,
                email,
                year,
                postcode,
                day.iso(),
                money(spent, '.', None)
            ]);
            rows.push(row![card, email, year, postcode, day, Cents(spent)]);
        }
        if person < 6 {
            originals.extend([card, email]);
        }
    }
    let columns = [
        ("Card", Kind::Text),
        ("Email", Kind::Text),
        ("Birth year", Kind::Integer),
        ("Postcode", Kind::Text),
        ("Bought", Kind::Date),
        ("Spent", Kind::Decimal),
    ];
    let known = People {
        person_columns: vec![("purchases".into(), "Card".into())],
        count: 50,
        classes: classes(
            "purchases",
            &[
                ("Card", Class::Identifies),
                ("Email", Class::Identifies),
                ("Birth year", Class::Describes),
                ("Postcode", Class::Describes),
                ("Bought", Class::Describes),
                ("Spent", Class::Other),
            ],
        ),
        alone: alone(descriptions),
        failures: Vec::new(),
    };
    let saved = rows.len();
    Case::new(
        "loyalty-purchases",
        Gate::People,
        "en",
        "A shop wants to share the purchases of its loyalty cards. Each person has several rows.",
    )
    .file(
        "purchases.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table("purchases", &columns)
            .also("Birth year", Kind::Text)
            .rows(rows),
    )
    .counts(all_saved(saved))
    .people(known)
    .canaries([mark])
    .canaries(originals)
}
