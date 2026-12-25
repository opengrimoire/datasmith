//! Files about people, for protected copies and the measurement of what remains.

use super::{DOS, whole};
use crate::case::{Case, all_saved, planted, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Class, ColumnClass, Gate, Kind, People, PlantedFailure};
use crate::words::{CIUDADES, Day, FIRST_NAMES, LAST_NAMES, Persona, persona};
use crate::write::text::{Encoding, csv, encode};
use crate::{line, row};
use std::collections::BTreeMap;

pub(super) const CASES: &[(&str, Make)] = &[
    ("programa-deportivo", sports_program),
    ("bike-rides-badly-protected", bike_rides),
];

fn classes<'a>(
    table: &'a str,
    list: &'a [(&str, Class)],
) -> impl Iterator<Item = ColumnClass> + 'a {
    list.iter().map(move |&(header, class)| ColumnClass {
        table: table.to_owned(),
        header: header.to_owned(),
        class,
    })
}

/// The number of people whose description nobody else has.
fn alone<K: Ord>(descriptions: impl IntoIterator<Item = K>) -> usize {
    let mut groups: BTreeMap<K, usize> = BTreeMap::new();
    for description in descriptions {
        *groups.entry(description).or_default() += 1;
    }
    groups.values().filter(|&&size| size == 1).count()
}

/// The group of age of a person in the program.
fn age_group(birth: Day) -> &'static str {
    match birth.year {
        ..=1965 => "60 o más",
        1966..=1980 => "45 a 59",
        1981..=1995 => "30 a 44",
        _ => "18 a 29",
    }
}

fn sports_program(random: &mut Random) -> Case {
    const PEOPLE: usize = 45;
    let mark = planted(random);
    let mut people: Vec<Persona> = (0..PEOPLE).map(|number| persona(random, number)).collect();
    people[28].materno.clone_from(&mark);
    let id = |number: usize| format!("{:05}", 460 + number);

    let mut person_lines = vec![line![
        "Folio",
        "Nombre",
        "CURP",
        "Correo",
        "Grupo de edad",
        "Municipio",
        "Tipo de sangre"
    ]];
    let mut person_rows = Vec::new();
    let mut visit_lines = vec![line!["Folio", "Fecha", "Actividad", "Comentario"]];
    let mut visit_rows = Vec::new();
    for (number, person) in people.iter().enumerate() {
        let (age, city) = (age_group(person.nacimiento), CIUDADES[person.ciudad].0);
        let blood = random.pick(&["O+", "A+", "B+", "O-"]);
        person_lines.push(line![
            id(number),
            person.completo(),
            person.curp,
            person.correo,
            age,
            city,
            blood
        ]);
        person_rows.push(row![
            id(number),
            person.completo(),
            person.curp,
            person.correo,
            age,
            city,
            blood
        ]);
        let first = Day::new(2026, 1, 12).plus(random.between(0, 20));
        for visit in 0..random.between(3, 9) {
            let day = first.plus(visit * 7);
            let activity = random.pick(&["Natación", "Yoga", "Atletismo"]);
            let companion = &people[random.index(PEOPLE)];
            let comment = match random.index(4) {
                0 => format!("Vino con {} {}", companion.nombre, companion.paterno),
                1 => format!("{} pidió cambio de horario", person.nombre),
                2 => format!("Avisar a {} si falta otra vez", companion.correo),
                _ => "Llegó a tiempo y terminó la sesión".to_owned(),
            };
            visit_lines.push(line![id(number), day.day_first(), activity, comment]);
            visit_rows.push(row![id(number), day, activity, comment]);
        }
    }

    let known = People {
        person_columns: vec![
            ("participantes".into(), "Folio".into()),
            ("asistencias".into(), "Folio".into()),
        ],
        count: PEOPLE,
        classes: classes(
            "participantes",
            &[
                ("Folio", Class::Identifies),
                ("Nombre", Class::Identifies),
                ("CURP", Class::Identifies),
                ("Correo", Class::Identifies),
                ("Grupo de edad", Class::Describes),
                ("Municipio", Class::Describes),
                ("Tipo de sangre", Class::Sensitive),
            ],
        )
        .chain(classes(
            "asistencias",
            &[
                ("Folio", Class::Identifies),
                ("Fecha", Class::Describes),
                ("Actividad", Class::Other),
                ("Comentario", Class::FreeText),
            ],
        ))
        .collect(),
        alone: alone(
            people
                .iter()
                .map(|person| (age_group(person.nacimiento), person.ciudad)),
        ),
        failures: Vec::new(),
    };
    let originals: Vec<String> = people
        .iter()
        .take(6)
        .flat_map(|person| [person.curp.clone(), person.correo.clone()])
        .collect();
    let person_columns = [
        ("Folio", Kind::Text),
        ("Nombre", Kind::Text),
        ("CURP", Kind::Text),
        ("Correo", Kind::Text),
        ("Grupo de edad", Kind::Text),
        ("Municipio", Kind::Text),
        ("Tipo de sangre", Kind::Text),
    ];
    let visit_columns = [
        ("Folio", Kind::Text),
        ("Fecha", Kind::Date),
        ("Actividad", Kind::Text),
        ("Comentario", Kind::Text),
    ];
    let read = person_rows.len() + visit_rows.len();
    Case::new(
        "programa-deportivo",
        Gate::People,
        "es",
        "Un programa deportivo guarda a las personas en un archivo y sus asistencias en otro, con nombres en las notas.",
    )
    .file("participantes.csv", encode(&csv(&person_lines, ',', DOS), Encoding::Utf8Mark))
    .file("asistencias.csv", encode(&csv(&visit_lines, ',', DOS), Encoding::Utf8Mark))
    .table(table("participantes", &person_columns).key(&["Folio"]).rows(person_rows))
    .table(
        table("asistencias", &visit_columns)
            .relation("Folio", "participantes", "Folio")
            .rows(visit_rows),
    )
    .counts(all_saved(read))
    .people(known)
    .canaries([mark])
    .canaries(originals)
}

fn bike_rides(random: &mut Random) -> Case {
    const DAYS: i64 = 17;
    const PEOPLE: usize = 50;
    let mark = planted(random);
    let areas = ["Harbor", "Old Town", "University", "Airport", mark.as_str()];
    let header = line![
        "Rider",
        "Email",
        "Birth year",
        "Area",
        "Ride date",
        "Bike",
        "Minutes"
    ];
    let mut before = vec![header.clone()];
    let mut after = vec![header];
    let mut rows = Vec::new();
    let mut remains = Vec::new();
    for person in 0..PEOPLE {
        let (rider, token) = (
            format!("R-{:05}", 310 + person),
            format!("{:016x}", random.bits()),
        );
        let family: String = random
            .pick(LAST_NAMES)
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect();
        // The earlier protection replaced only the first name. The rest still belongs to one person.
        let rest = format!("{}{:03}@example.com", family.to_lowercase(), 200 + person);
        let email = format!("{}.{rest}", random.pick(FIRST_NAMES).to_lowercase());
        let replaced = format!("{:06x}.{rest}", random.between(0, 0x00ff_ffff));
        // Each person has a pair that nobody else has, but many rows, so a count of rows looks safe.
        let year = 1978 + whole(person % 10);
        let area = areas[person / 10];
        for _ in 0..random.between(12, 26) {
            let day = Day::new(2026, 2, 3).plus(random.between(0, 70));
            let moved = day.plus(DAYS);
            let bike = random.pick(&["City", "Electric", "Cargo"]);
            let minutes = random.between(4, 95);
            before.push(line![rider, email, year, area, day.iso(), bike, minutes]);
            after.push(line![
                token,
                replaced,
                year,
                area,
                moved.iso(),
                bike,
                minutes
            ]);
            rows.push(row![token, replaced, year, area, moved, bike, minutes]);
        }
        if person < 6 {
            remains.push(rest);
        }
    }
    let columns = [
        ("Rider", Kind::Text),
        ("Email", Kind::Text),
        ("Birth year", Kind::Integer),
        ("Area", Kind::Text),
        ("Ride date", Kind::Date),
        ("Bike", Kind::Text),
        ("Minutes", Kind::Integer),
    ];
    let known = People {
        person_columns: vec![("rides".into(), "Rider".into())],
        count: PEOPLE,
        classes: classes(
            "rides",
            &[
                ("Rider", Class::Identifies),
                ("Email", Class::Identifies),
                ("Birth year", Class::Describes),
                ("Area", Class::Describes),
                ("Ride date", Class::Describes),
                ("Bike", Class::Other),
                ("Minutes", Class::Other),
            ],
        )
        .collect(),
        alone: PEOPLE,
        failures: vec![
            PlantedFailure::PartOfIdentifier {
                column: "Email".into(),
            },
            PlantedFailure::OneOffset {
                column: "Ride date".into(),
                days: DAYS,
            },
            PlantedFailure::SafeOnlyByRow {
                columns: vec!["Birth year".into(), "Area".into()],
            },
        ],
    };
    let saved = rows.len();
    Case::new(
        "bike-rides-badly-protected",
        Gate::People,
        "en",
        "A bike service shared its rides after a protection that replaced and moved too little.",
    )
    .file("rides.csv", encode(&csv(&after, ',', "\n"), Encoding::Utf8))
    .original(
        "rides.csv",
        encode(&csv(&before, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table("rides", &columns)
            .also("Birth year", Kind::Text)
            .rows(rows),
    )
    .counts(all_saved(saved))
    .people(known)
    .canaries([mark])
    .canaries(remains)
}
