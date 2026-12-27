//! Files that become several tables with keys and relations.

use super::{DOS, cells, date, float, name_en, whole};
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Counts, Gate, Kind, NoPartner, Question, Relation, Table};
use crate::words::{CIUDADES, Day, PRODUCTOS, money, persona};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("inscripciones-en-una-hoja", enrolments),
    ("taller-de-bicicletas", bicycle_workshop),
    ("youth-league-seasons", league),
    ("notas-de-remision", delivery_notes),
    ("cuotas-del-club", club_fees),
    ("appointment-book", appointments),
    ("licencias-e-inspecciones", inspections),
    ("conference-sign-ups", sign_ups),
    ("facilities-folder", facilities),
    ("viajes-de-la-flotilla", fleet),
    ("grants-and-instalments", grants),
    ("uniformes-del-personal", uniforms),
    ("allotment-rents", allotments),
    ("biblioteca-del-barrio", library),
    ("traspasos-entre-almacenes", transfers),
    ("staff-and-pay-bands", pay_bands),
];

fn enrolments(random: &mut Random) -> Case {
    const CAREERS: [&str; 4] = ["Derecho", "Enfermería", "Contaduría", "Arquitectura"];
    const COURSES: [(&str, i64); 8] = [
        ("Estadística", 8),
        ("Redacción", 6),
        ("Ética", 6),
        ("Economía", 8),
        ("Historia", 4),
        ("Inglés", 10),
        ("Informática", 8),
        ("Metodología", 4),
    ];
    let mark = planted(random);
    let courses: Vec<(String, String, i64)> = COURSES
        .iter()
        .enumerate()
        .map(|(number, &(name, credits))| {
            let name = if number == 5 {
                format!("{name} {mark}")
            } else {
                name.to_owned()
            };
            (format!("MT-{}", 101 + number), name, credits)
        })
        .collect();
    let mut names: Vec<String> = (0..24)
        .map(|number| persona(random, number).completo())
        .collect();
    // Two students with different careers have the same name, so a name is not a key.
    names[14] = names[3].clone();

    let mut sheet_rows = vec![
        cells(&["Inscripciones del semestre"]),
        vec![],
        cells(&[
            "Matrícula",
            "Alumno",
            "Carrera",
            "Clave",
            "Materia",
            "Créditos",
            "Calificación",
        ]),
    ];
    let mut students = Vec::new();
    let mut entries = Vec::new();
    for (number, name) in names.iter().enumerate() {
        let id = format!("{:07}", 210_034 + number * 17);
        let career = CAREERS[number % CAREERS.len()];
        students.push(row![id, name, career]);
        // Four different courses for each student, so that every course has students.
        for step in [0, 1, 3, 6] {
            let (code, course, credits) = &courses[(number + step) % courses.len()];
            let grade = random.between(50, 100);
            sheet_rows.push(vec![
                id.as_str().into(),
                name.as_str().into(),
                career.into(),
                code.as_str().into(),
                course.as_str().into(),
                Cell::whole(*credits),
                Cell::Number(float(grade) / 10.0, "0.0"),
            ]);
            entries.push(row![id, code, Cents(grade * 10)]);
        }
    }
    let course_rows = courses
        .iter()
        .map(|(code, name, credits)| row![code, name, credits])
        .collect();
    let read = entries.len();
    let mut sheet = Sheet::new("Inscripciones", sheet_rows);
    sheet.merges = vec![(0, 0, 0, 6)];
    Case::new(
        "inscripciones-en-una-hoja",
        Gate::SeveralTables,
        "es",
        "La escuela repite los datos del alumno y de la materia en cada inscripción, y dos alumnos se llaman igual.",
    )
    .file("inscripciones.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(
        table("alumnos", &[("Matrícula", Kind::Text), ("Alumno", Kind::Text), ("Carrera", Kind::Text)])
            .key(&["Matrícula"])
            .rows(students),
    )
    .table(
        table("materias", &[("Clave", Kind::Text), ("Materia", Kind::Text), ("Créditos", Kind::Integer)])
            .key(&["Clave"])
            .rows(course_rows),
    )
    .table(
        table(
            "inscripciones",
            &[("Matrícula", Kind::Text), ("Clave", Kind::Text), ("Calificación", Kind::Decimal)],
        )
        .key(&["Matrícula", "Clave"])
        .relation("Matrícula", "alumnos", "Matrícula")
        .relation("Clave", "materias", "Clave")
        .rows(entries),
    )
    .counts(all_saved(read))
    .question(Question::HeaderRow { file: "inscripciones.xlsx".into(), row: 3 })
    .canaries([mark])
}

fn library(random: &mut Random) -> Case {
    const MEMBERS: i64 = 36;
    let mark = planted(random);
    let card = |number: i64| 97 + number * 31;
    let mut member_lines = vec![line!["Carné", "Nombre", "Alta"]];
    let mut member_rows = Vec::new();
    for number in 0..MEMBERS {
        let person = persona(random, usize::try_from(number).unwrap_or(0));
        let name = if number == 15 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let shown = format!("{:05}", card(number));
        let day = Day::new(2019, 2, 4).plus(random.between(0, 2_200));
        member_lines.push(line![shown, name, day.day_first()]);
        member_rows.push(row![shown, name, day]);
    }
    let mut sheet_rows = vec![cells(&[
        "Préstamo",
        "Carné",
        "Título",
        "Prestado",
        "Devuelto",
    ])];
    let mut loan_rows = Vec::new();
    for number in 0..80 {
        let loan = format!("P-{}", 2201 + number);
        let member = card(random.between(0, MEMBERS - 1));
        let title = random.pick(&[
            "El faro de sal",
            "Cartas a la lluvia",
            "La casa de los relojes",
            "Historia del molino",
            "Un verano sin mapas",
            "Los pájaros del puerto",
            "Cocina de la abuela",
        ]);
        let lent = Day::new(2026, 1, 12).plus(number / 2);
        // Some books are still with the reader.
        let returned = (number % 7 != 3).then(|| lent.plus(random.between(2, 30)));
        sheet_rows.push(vec![
            loan.as_str().into(),
            // The cell has the number 97, and the person sees 00097, as in the other file.
            Cell::Number(float(member), "00000"),
            title.into(),
            date(lent, "dd/mm/yyyy"),
            returned.map_or(Cell::Empty, |day| date(day, "dd/mm/yyyy")),
        ]);
        loan_rows.push(row![loan, format!("{member:05}"), title, lent, returned]);
    }
    let read = member_rows.len() + loan_rows.len();
    let member_columns = [
        ("Carné", Kind::Text),
        ("Nombre", Kind::Text),
        ("Alta", Kind::Date),
    ];
    let loan_columns = [
        ("Préstamo", Kind::Text),
        ("Carné", Kind::Text),
        ("Título", Kind::Text),
        ("Prestado", Kind::Date),
        ("Devuelto", Kind::Date),
    ];
    Case::new(
        "biblioteca-del-barrio",
        Gate::SeveralTables,
        "es",
        "Una biblioteca de España guarda el carné como texto en un archivo y como número con formato en el otro.",
    )
    .file(
        "socios.csv",
        encode(&csv(&member_lines, ';', DOS), Encoding::Windows1252),
    )
    .file(
        "prestamos.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Préstamos", sheet_rows))),
    )
    .table(
        table("socios", &member_columns)
            .key(&["Carné"])
            .rows(member_rows),
    )
    .table(
        table("prestamos", &loan_columns)
            .key(&["Préstamo"])
            .relation("Carné", "socios", "Carné")
            .rows(loan_rows),
    )
    .counts(all_saved(read))
    .question(Question::Identifier {
        column: "Carné".into(),
        text: true,
    })
    .canaries([mark])
}

fn transfers(random: &mut Random) -> Case {
    const PLACES: [(&str, &str, &str); 8] = [
        ("ALM-CEN", "Central", "Ciudad de México"),
        ("ALM-NTE", "Norte", "Monterrey"),
        ("ALM-OCC", "Occidente", "Guadalajara"),
        ("ALM-SUR", "Sureste", "Mérida"),
        ("ALM-ANG", "Angelópolis", "Puebla"),
        ("ALM-BAJ", "Bajío", "León"),
        ("ALM-FRO", "Frontera", "Tijuana"),
        ("ALM-GOL", "Golfo", "Xalapa"),
    ];
    let mark = planted(random);
    let mut place_lines = vec![line!["Clave", "Almacén", "Ciudad"]];
    let mut place_rows = Vec::new();
    for (number, (code, name, city)) in PLACES.into_iter().enumerate() {
        let name = if number == 4 {
            format!("{name} {mark}")
        } else {
            name.to_owned()
        };
        place_lines.push(line![code, name, city]);
        place_rows.push(row![code, name, city]);
    }
    let mut lines = vec![line![
        "Traspaso", "Fecha", "Sale de", "Llega a", "Producto", "Piezas"
    ]];
    let mut rows = Vec::new();
    for number in 0..76 {
        let transfer = format!("TR-{:05}", 640 + number);
        let day = Day::new(2026, 2, 2).plus(number / 2);
        // The goods always go to another warehouse.
        let from = random.index(PLACES.len());
        let to = (from + 1 + random.index(PLACES.len() - 1)) % PLACES.len();
        let (from, to) = (PLACES[from].0, PLACES[to].0);
        let product = PRODUCTOS[random.index(PRODUCTOS.len())].0;
        let units = random.between(6, 480);
        lines.push(line![transfer, day.day_first(), from, to, product, units]);
        rows.push(row![transfer, day, from, to, product, units]);
    }
    let read = place_rows.len() + rows.len();
    let place_columns = [
        ("Clave", Kind::Text),
        ("Almacén", Kind::Text),
        ("Ciudad", Kind::Text),
    ];
    let columns = [
        ("Traspaso", Kind::Text),
        ("Fecha", Kind::Date),
        ("Sale de", Kind::Text),
        ("Llega a", Kind::Text),
        ("Producto", Kind::Text),
        ("Piezas", Kind::Integer),
    ];
    Case::new(
        "traspasos-entre-almacenes",
        Gate::SeveralTables,
        "es",
        "Cada traspaso nombra dos almacenes de la misma lista: el que entrega y el que recibe.",
    )
    .file(
        "almacenes.csv",
        encode(&csv(&place_lines, ',', DOS), Encoding::Utf8Mark),
    )
    .file(
        "traspasos.csv",
        encode(&csv(&lines, ',', DOS), Encoding::Utf8Mark),
    )
    .table(
        table("almacenes", &place_columns)
            .key(&["Clave"])
            .rows(place_rows),
    )
    .table(
        table("traspasos", &columns)
            .key(&["Traspaso"])
            .relation("Sale de", "almacenes", "Clave")
            .relation("Llega a", "almacenes", "Clave")
            .rows(rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn pay_bands(random: &mut Random) -> Case {
    const DEPARTMENTS: [&str; 9] = [
        "Admissions",
        "Catering",
        "Estates",
        "Finance",
        "Library",
        "Music",
        "Science",
        "Sport",
        "Transport",
    ];
    const BANDS: i64 = 7;
    let mark = planted(random);
    let mut department_lines = vec![line!["Department no", "Department", "Extension"]];
    let mut department_rows = Vec::new();
    for (number, name) in DEPARTMENTS.into_iter().enumerate() {
        let name = if number == 2 {
            format!("{name} {mark}")
        } else {
            name.to_owned()
        };
        let extension = format!("0{}", 410 + number * 12);
        department_lines.push(line![number + 1, name, extension]);
        department_rows.push(row![whole(number + 1), name, extension]);
    }
    let mut band_lines = vec![line!["Pay band", "Lowest salary", "Highest salary"]];
    let mut band_rows = Vec::new();
    for band in 1..=BANDS {
        let lowest = 2_150_000 + band * 420_000 + random.between(1, 90) * 100 + 50;
        let highest = lowest + 380_000;
        band_lines.push(line![
            band,
            money(lowest, '.', None),
            money(highest, '.', None)
        ]);
        band_rows.push(row![band, Cents(lowest), Cents(highest)]);
    }
    let mut staff_lines = vec![line![
        "Staff ID",
        "Name",
        "Department no",
        "Pay band",
        "Floor",
        "Started"
    ]];
    let mut staff_rows = Vec::new();
    for number in 0..64 {
        let id = format!("ST{:04}", 318 + number * 7);
        let name = name_en(random);
        // The numbers of the bands and the floors exist as departments too, but they are other things.
        let department = random.between(1, whole(DEPARTMENTS.len()));
        let band = random.between(1, BANDS);
        let floor = random.between(1, 4);
        let day = Day::new(2014, 9, 1).plus(random.between(0, 4_000));
        staff_lines.push(line![id, name, department, band, floor, day.day_first()]);
        staff_rows.push(row![id, name, department, band, floor, day]);
    }
    let read = department_rows.len() + band_rows.len() + staff_rows.len();
    let department_columns = [
        ("Department no", Kind::Integer),
        ("Department", Kind::Text),
        ("Extension", Kind::Text),
    ];
    let band_columns = [
        ("Pay band", Kind::Integer),
        ("Lowest salary", Kind::Decimal),
        ("Highest salary", Kind::Decimal),
    ];
    let staff_columns = [
        ("Staff ID", Kind::Text),
        ("Name", Kind::Text),
        ("Department no", Kind::Integer),
        ("Pay band", Kind::Integer),
        ("Floor", Kind::Integer),
        ("Started", Kind::Date),
    ];
    let content = |lines: &[Vec<String>]| encode(&csv(lines, ',', DOS), Encoding::Utf8);
    Case::new(
        "staff-and-pay-bands",
        Gate::SeveralTables,
        "en",
        "A British school numbers its departments and its pay bands from 1, so the same numbers exist in two lists.",
    )
    .file("departments.csv", content(&department_lines))
    .file("pay_bands.csv", content(&band_lines))
    .file("staff.csv", content(&staff_lines))
    .table(
        table("departments", &department_columns)
            .also("Department no", Kind::Text)
            .key(&["Department no"])
            .rows(department_rows),
    )
    .table(
        table("pay bands", &band_columns)
            .also("Pay band", Kind::Text)
            .key(&["Pay band"])
            .rows(band_rows),
    )
    .table(
        table("staff", &staff_columns)
            .also("Department no", Kind::Text)
            .also("Pay band", Kind::Text)
            .also("Floor", Kind::Text)
            .key(&["Staff ID"])
            .relation("Department no", "departments", "Department no")
            .relation("Pay band", "pay bands", "Pay band")
            .rows(staff_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

/// Adds a relation of two columns.
fn related(mut table: Table, columns: [&str; 2], to_table: &str, to_columns: [&str; 2]) -> Table {
    table.relations.push(Relation {
        columns: columns.map(str::to_owned).to_vec(),
        to_table: to_table.to_owned(),
        to_columns: to_columns.map(str::to_owned).to_vec(),
    });
    table
}

fn bicycle_workshop(random: &mut Random) -> Case {
    const PARTS: [&str; 14] = [
        "Cadena",
        "Cámara",
        "Llanta",
        "Pedal",
        "Freno delantero",
        "Freno trasero",
        "Asiento",
        "Manubrio",
        "Rayo",
        "Piñón",
        "Cable de cambios",
        "Funda",
        "Reflejante",
        "Timbre",
    ];
    const CLIENTS: usize = 30;
    let mark = planted(random);
    let mut client_sheet = vec![cells(&["Núm. cliente", "Nombre", "Teléfono"])];
    let mut client_rows = Vec::new();
    for number in 0..CLIENTS {
        let person = persona(random, number);
        let (id, name) = (201 + whole(number), person.completo());
        client_sheet.push(vec![
            Cell::whole(id),
            name.as_str().into(),
            person.telefono.as_str().into(),
        ]);
        client_rows.push(row![id, name, person.telefono]);
    }
    let part_code = |number: usize| format!("RF-{}", 10 + number * 5);
    let mut part_sheet = vec![cells(&["Código", "Descripción", "Existencia"])];
    let mut part_rows = Vec::new();
    for (number, name) in PARTS.into_iter().enumerate() {
        let name = if number == 6 {
            format!("{name} {mark}")
        } else {
            name.to_owned()
        };
        let (code, stock) = (part_code(number), random.between(0, 60));
        part_sheet.push(vec![
            code.as_str().into(),
            name.as_str().into(),
            Cell::whole(stock),
        ]);
        part_rows.push(row![code, name, stock]);
    }
    let mut order_sheet = vec![cells(&[
        "Orden",
        "Cliente",
        "Recibida",
        "Entregada",
        "Técnico",
    ])];
    let mut order_rows = Vec::new();
    let mut used_sheet = vec![cells(&[
        "Orden",
        "Refacción",
        "Cantidad",
        "Precio unitario",
    ])];
    let mut used_rows = Vec::new();
    for number in 0..72 {
        let order = format!("OT-{:04}", 655 + number);
        // Three orders have the number of a client that is not in the list any more.
        let known = number % 24 != 9;
        let client = if known {
            201 + whole(random.index(CLIENTS))
        } else {
            900 + whole(number)
        };
        let received = Day::new(2026, 2, 2).plus(whole(number / 2));
        let returned = (number % 9 != 7).then(|| received.plus(random.between(1, 8)));
        let technician = random.pick(&["Itzel", "Raúl", "Paola"]);
        order_sheet.push(vec![
            order.as_str().into(),
            Cell::whole(client),
            date(received, "dd/mm/yyyy"),
            returned.map_or(Cell::Empty, |day| date(day, "dd/mm/yyyy")),
            technician.into(),
        ]);
        order_rows.push(row![
            order,
            known.then_some(client),
            received,
            returned,
            technician
        ]);
        // Some orders only need work. An order never names the same part two times.
        let first = random.index(PARTS.len());
        for place in 0..random.index(4) {
            let code = part_code((first + place * 5) % PARTS.len());
            let (units, price) = (random.between(1, 6), random.between(2_500, 98_000));
            used_sheet.push(vec![
                order.as_str().into(),
                code.as_str().into(),
                Cell::whole(units),
                Cell::cents(price),
            ]);
            used_rows.push(row![order, code, units, Cents(price)]);
        }
    }
    let read = client_rows.len() + part_rows.len() + order_rows.len() + used_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Órdenes", order_sheet),
            Sheet::new("Refacciones usadas", used_sheet),
            Sheet::new("Clientes", client_sheet),
            Sheet::new("Catálogo", part_sheet),
        ],
        system_1904: false,
    };
    let client_columns = [
        ("Núm. cliente", Kind::Integer),
        ("Nombre", Kind::Text),
        ("Teléfono", Kind::Text),
    ];
    let part_columns = [
        ("Código", Kind::Text),
        ("Descripción", Kind::Text),
        ("Existencia", Kind::Integer),
    ];
    let order_columns = [
        ("Orden", Kind::Text),
        ("Cliente", Kind::Integer),
        ("Recibida", Kind::Date),
        ("Entregada", Kind::Date),
        ("Técnico", Kind::Text),
    ];
    let used_columns = [
        ("Orden", Kind::Text),
        ("Refacción", Kind::Text),
        ("Cantidad", Kind::Integer),
        ("Precio unitario", Kind::Decimal),
    ];
    Case::new(
        "taller-de-bicicletas",
        Gate::SeveralTables,
        "es",
        "Un taller guarda en un libro sus órdenes, clientes y refacciones, y las hojas no usan los mismos encabezados.",
    )
    .file("taller.xlsx", xlsx::write(&workbook))
    .table(
        table("clientes", &client_columns)
            .also("Núm. cliente", Kind::Text)
            .key(&["Núm. cliente"])
            .rows(client_rows),
    )
    .table(
        table("catalogo", &part_columns)
            .key(&["Código"])
            .rows(part_rows),
    )
    .table(
        table("ordenes", &order_columns)
            .also("Cliente", Kind::Text)
            .key(&["Orden"])
            .relation("Cliente", "clientes", "Núm. cliente")
            .rows(order_rows),
    )
    .table(
        table("refacciones usadas", &used_columns)
            .key(&["Orden", "Refacción"])
            .relation("Orden", "ordenes", "Orden")
            .relation("Refacción", "catalogo", "Código")
            .rows(used_rows),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner {
        column: "Cliente".into(),
        choice: NoPartner::MakeEmpty,
    })
    .question(Question::Identifier {
        column: "Teléfono".into(),
        text: true,
    })
    .canaries([mark])
}

fn league(random: &mut Random) -> Case {
    const CODES: [(&str, &str); 6] = [
        ("FOX", "Foxes"),
        ("OWL", "Owls"),
        ("BEA", "Bears"),
        ("HAW", "Hawks"),
        ("OTT", "Otters"),
        ("WOL", "Wolves"),
    ];
    // The sponsor is a part of the name, so a team has another name in each season.
    const SEASONS: [(&str, i32, [&str; 6]); 2] = [
        (
            "2024/25",
            2024,
            ["Bakery", "Garage", "Dairy", "Printers", "Florist", "Cafe"],
        ),
        (
            "2025/26",
            2025,
            ["Cinema", "Dairy", "Optician", "Bakery", "Garage", "Hotel"],
        ),
    ];
    const GROUNDS: [&str; 4] = ["North Park", "Mill Field", "School Lane", "Riverside"];
    let mark = planted(random);
    let mut ground_sheet = vec![cells(&["Ground", "Surface", "Seats"])];
    let mut ground_rows = Vec::new();
    for (ground, surface) in GROUNDS.into_iter().zip(["Grass", "Clay", "Grass", "Hall"]) {
        let seats = random.between(4, 30) * 10;
        ground_sheet.push(vec![ground.into(), surface.into(), Cell::whole(seats)]);
        ground_rows.push(row![ground, surface, seats]);
    }
    let mut team_sheet = vec![cells(&["Season", "Team code", "Team name", "Coach"])];
    let mut team_rows = Vec::new();
    let mut player_lines = vec![line!["Season", "Team", "Shirt", "Player", "Born"]];
    let mut player_rows = Vec::new();
    let mut match_lines = vec![line![
        "Match no",
        "Played",
        "Season",
        "Home",
        "Away",
        "Played at",
        "Home goals",
        "Away goals"
    ]];
    let mut match_rows = Vec::new();
    let mut match_number = 0_i64;
    for (season, year, sponsors) in SEASONS {
        for ((code, animal), sponsor) in CODES.into_iter().zip(sponsors) {
            let (name, coach) = (format!("{sponsor} {animal}"), name_en(random));
            team_sheet.push(cells(&[season, code, &name, &coach]));
            team_rows.push(row![season, code, name, coach]);
            for place in 0..9 {
                let shirt = 1 + place * 2 + random.between(0, 1);
                let player = if (year, code, place) == (2025, "OWL", 4) {
                    format!("Jamie {mark}")
                } else {
                    name_en(random)
                };
                let born = Day::new(year - 14, 1, 3).plus(random.between(0, 700));
                player_lines.push(line![season, code, shirt, player, born.day_first()]);
                player_rows.push(row![season, code, shirt, player, born]);
            }
        }
        // Every team plays against each other team, at home and away.
        let mut played = Day::new(year, 9, 7);
        for step in 1..CODES.len() {
            for (place, (home, _)) in CODES.into_iter().enumerate() {
                match_number += 1;
                let away = CODES[(place + step) % CODES.len()].0;
                let ground = random.pick(&GROUNDS);
                let (scored, received) = (random.between(0, 6), random.between(0, 6));
                match_lines.push(line![
                    match_number,
                    played.day_first(),
                    season,
                    home,
                    away,
                    ground,
                    scored,
                    received
                ]);
                match_rows.push(row![
                    match_number,
                    played,
                    season,
                    home,
                    away,
                    ground,
                    scored,
                    received
                ]);
                if match_number % 3 == 0 {
                    played = played.plus(7);
                }
            }
        }
    }
    let read = ground_rows.len() + team_rows.len() + player_rows.len() + match_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Teams", team_sheet),
            Sheet::new("Grounds", ground_sheet),
        ],
        system_1904: false,
    };
    let ground_columns = [
        ("Ground", Kind::Text),
        ("Surface", Kind::Text),
        ("Seats", Kind::Integer),
    ];
    let team_columns = [
        ("Season", Kind::Text),
        ("Team code", Kind::Text),
        ("Team name", Kind::Text),
        ("Coach", Kind::Text),
    ];
    let player_columns = [
        ("Season", Kind::Text),
        ("Team", Kind::Text),
        ("Shirt", Kind::Integer),
        ("Player", Kind::Text),
        ("Born", Kind::Date),
    ];
    let match_columns = [
        ("Match no", Kind::Integer),
        ("Played", Kind::Date),
        ("Season", Kind::Text),
        ("Home", Kind::Text),
        ("Away", Kind::Text),
        ("Played at", Kind::Text),
        ("Home goals", Kind::Integer),
        ("Away goals", Kind::Integer),
    ];
    let team_key = ["Season", "Team code"];
    let players = table("players", &player_columns)
        .also("Shirt", Kind::Text)
        .key(&["Season", "Team", "Shirt"])
        .rows(player_rows);
    let matches = table("matches", &match_columns)
        .also("Match no", Kind::Text)
        .key(&["Match no"])
        .relation("Played at", "grounds", "Ground")
        .rows(match_rows);
    let matches = related(matches, ["Season", "Home"], "teams", team_key);
    let matches = related(matches, ["Season", "Away"], "teams", team_key);
    Case::new(
        "youth-league-seasons",
        Gate::SeveralTables,
        "en",
        "A league uses the codes of its teams again in each season, with another name and another coach.",
    )
    .file("league.xlsx", xlsx::write(&workbook))
    .file(
        "players.csv",
        encode(&csv(&player_lines, ',', "\n"), Encoding::Utf8),
    )
    .file(
        "matches.csv",
        encode(&csv(&match_lines, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table("grounds", &ground_columns)
            .key(&["Ground"])
            .rows(ground_rows),
    )
    .table(
        table("teams", &team_columns)
            .key(&team_key)
            .rows(team_rows),
    )
    .table(related(players, ["Season", "Team"], "teams", team_key))
    .table(matches)
    .counts(all_saved(read))
    .canaries([mark])
}

fn delivery_notes(random: &mut Random) -> Case {
    const FILE: &str = "notas.xlsx";
    const CLIENTS: usize = 12;
    const NOTES: usize = 30;
    let mark = planted(random);
    let clients: Vec<(String, String, &str)> = (0..CLIENTS)
        .map(|number| {
            let name = if number == 4 {
                format!("Abarrotes {mark}")
            } else {
                format!("Abarrotes {}", persona(random, number).paterno)
            };
            // Several clients are in the same city.
            let city = CIUDADES[random.index(5)].0;
            (format!("CL-{:02}", 7 + number * 3), name, city)
        })
        .collect();
    let product_code = |number: usize| format!("A-{}", 101 + number);
    let mut sheets = Vec::new();
    let mut notes = Vec::new();
    let mut entries = Vec::new();
    for (month, name) in [(1, "Enero"), (2, "Febrero")] {
        let mut sheet_rows = vec![cells(&[
            "Nota",
            "Fecha",
            "Clave cliente",
            "Cliente",
            "Ciudad",
            "Partida",
            "Código",
            "Descripción",
            "Cantidad",
            "Precio",
        ])];
        for number in 0..NOTES {
            let note = 5_801 + whole(notes.len());
            let who = if number < CLIENTS {
                number
            } else {
                random.index(CLIENTS)
            };
            let (client, client_name, city) = &clients[who];
            let day = Day::new(2026, month, 5).plus(whole(number / 2));
            notes.push(row![note, day, client]);
            // Some notes have the same product in two lines, so the product does not identify the line.
            let repeats = number > 10 && number % 10 == 4;
            let count = if repeats { 3 } else { 1 + random.index(4) };
            let mut last = 0;
            for place in 0..count {
                let product = if repeats && place == 1 {
                    last
                } else if entries.len() < PRODUCTOS.len() {
                    entries.len()
                } else {
                    random.index(PRODUCTOS.len())
                };
                last = product;
                let (description, list_price) = PRODUCTOS[product];
                let code = product_code(product);
                let (line_number, units) = (whole(place + 1), random.between(1, 36));
                // The price is agreed in each line.
                let price = list_price * random.between(80, 120) / 100;
                sheet_rows.push(vec![
                    Cell::whole(note),
                    date(day, "dd/mm/yyyy"),
                    client.as_str().into(),
                    client_name.as_str().into(),
                    (*city).into(),
                    Cell::whole(line_number),
                    code.as_str().into(),
                    description.into(),
                    Cell::whole(units),
                    Cell::cents(price),
                ]);
                entries.push(row![note, line_number, code, units, Cents(price)]);
            }
        }
        sheets.push(Sheet::new(name, sheet_rows));
    }
    let read = entries.len();
    let client_rows = clients
        .iter()
        .map(|(code, name, city)| row![code, name, city])
        .collect();
    let product_rows = PRODUCTOS
        .iter()
        .enumerate()
        .map(|(number, &(name, _))| row![product_code(number), name])
        .collect();
    let client_columns = [
        ("Clave cliente", Kind::Text),
        ("Cliente", Kind::Text),
        ("Ciudad", Kind::Text),
    ];
    let note_columns = [
        ("Nota", Kind::Integer),
        ("Fecha", Kind::Date),
        ("Clave cliente", Kind::Text),
    ];
    let entry_columns = [
        ("Nota", Kind::Integer),
        ("Partida", Kind::Integer),
        ("Código", Kind::Text),
        ("Cantidad", Kind::Integer),
        ("Precio", Kind::Decimal),
    ];
    Case::new(
        "notas-de-remision",
        Gate::SeveralTables,
        "es",
        "Una hoja por mes repite el cliente y el producto en cada partida, y el precio cambia de una partida a otra.",
    )
    .file(
        FILE,
        xlsx::write(&Workbook {
            sheets,
            system_1904: false,
        }),
    )
    .table(
        table("clientes", &client_columns)
            .key(&["Clave cliente"])
            .rows(client_rows),
    )
    .table(
        table(
            "productos",
            &[("Código", Kind::Text), ("Descripción", Kind::Text)],
        )
        .key(&["Código"])
        .rows(product_rows),
    )
    .table(
        table("notas", &note_columns)
            .also("Nota", Kind::Text)
            .key(&["Nota"])
            .relation("Clave cliente", "clientes", "Clave cliente")
            .rows(notes),
    )
    .table(
        table("partidas", &entry_columns)
            .also("Nota", Kind::Text)
            .also("Partida", Kind::Text)
            .key(&["Nota", "Partida"])
            .relation("Nota", "notas", "Nota")
            .relation("Código", "productos", "Código")
            .rows(entries),
    )
    .counts(all_saved(read))
    .question(Question::SameTable {
        file: format!("{FILE}#Febrero"),
        with: Some(format!("{FILE}#Enero")),
    })
    .canaries([mark])
}

/// A text file with commas and the ends of line of Windows.
fn text_file(lines: &[Vec<String>], encoding: Encoding) -> Vec<u8> {
    encode(&csv(lines, ',', DOS), encoding)
}

/// A workbook with one sheet.
fn one_sheet(name: &str, rows: Vec<Vec<Cell>>) -> Vec<u8> {
    xlsx::write(&Workbook::one(Sheet::new(name, rows)))
}

fn club_fees(random: &mut Random) -> Case {
    const MEMBERS: usize = 45;
    const FEES: [(&str, i64); 4] = [
        ("Infantil", 35_000),
        ("Juvenil", 48_750),
        ("Adulto", 65_000),
        ("Familiar", 120_000),
    ];
    let mark = planted(random);
    let mut names: Vec<String> = (0..MEMBERS)
        .map(|number| persona(random, number).completo())
        .collect();
    names[17] = format!("{} {mark}", names[17]);
    // A parent and a child have the same name and pay different fees.
    names[30] = names[9].clone();
    names[31] = names[12].clone();
    let member = |number: usize| 1_007 + whole(number) * 3;
    let member_rows = names
        .iter()
        .enumerate()
        .map(|(number, name)| row![member(number), name, FEES[number % FEES.len()].0])
        .collect();
    let fee_rows = FEES
        .iter()
        .map(|&(name, fee)| row![name, Cents(fee)])
        .collect();
    let mut lines = vec![line![
        "Recibo", "Fecha", "No.", "Nombre", "Cat.", "Cuota", "Pagado", "Forma"
    ]];
    let mut payments = Vec::new();
    for month in 0..8 {
        for (number, name) in names.iter().enumerate() {
            let receipt = 20_416 + whole(payments.len());
            let (category, fee) = FEES[number % FEES.len()];
            let day = Day::new(2025, 9, 1).plus(month * 30 + random.between(0, 9));
            // Some members pay only a half.
            let paid = if random.chance(15) { fee / 2 } else { fee };
            let way = random.pick(&["Efectivo", "Transferencia", "Tarjeta"]);
            lines.push(line![
                receipt,
                day.day_first(),
                member(number),
                name,
                category,
                money(fee, '.', None),
                money(paid, '.', None),
                way
            ]);
            payments.push(row![receipt, day, member(number), Cents(paid), way]);
        }
    }
    let read = payments.len();
    let member_columns = [
        ("No.", Kind::Integer),
        ("Nombre", Kind::Text),
        ("Cat.", Kind::Text),
    ];
    let payment_columns = [
        ("Recibo", Kind::Integer),
        ("Fecha", Kind::Date),
        ("No.", Kind::Integer),
        ("Pagado", Kind::Decimal),
        ("Forma", Kind::Text),
    ];
    Case::new(
        "cuotas-del-club",
        Gate::SeveralTables,
        "es",
        "Un club repite en cada recibo el nombre del socio, su categoría y la cuota de esa categoría.",
    )
    .file("cuotas.csv", text_file(&lines, Encoding::Windows1252))
    .table(
        table(
            "categorias",
            &[("Cat.", Kind::Text), ("Cuota", Kind::Decimal)],
        )
        .key(&["Cat."])
        .rows(fee_rows),
    )
    .table(
        table("socios", &member_columns)
            .also("No.", Kind::Text)
            .key(&["No."])
            .relation("Cat.", "categorias", "Cat.")
            .rows(member_rows),
    )
    .table(
        table("pagos", &payment_columns)
            .also("Recibo", Kind::Text)
            .also("No.", Kind::Text)
            .key(&["Recibo"])
            .relation("No.", "socios", "No.")
            .rows(payments),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn appointments(random: &mut Random) -> Case {
    const DOCTORS: [(&str, &str, &str); 6] = [
        ("AB", "Amy Barton", "General"),
        ("CJD", "Colin Dale", "General"),
        ("EF", "Ella Frost", "Skin"),
        ("GH", "George Holt", "Heart"),
        ("MN", "Mary Nash", "Children"),
        ("RS", "Robert Stone", "Eyes"),
    ];
    /// A doctor who only came for some weeks and is not in the list.
    const VISITOR: &str = "KL";
    const PATIENTS: usize = 40;
    const ROOMS: i64 = 9;
    let mark = planted(random);
    let mut doctor_sheet = vec![cells(&["Initials", "Full name", "Speciality"])];
    let mut doctor_rows = Vec::new();
    for (initials, name, speciality) in DOCTORS {
        doctor_sheet.push(cells(&[initials, name, speciality]));
        doctor_rows.push(row![initials, name, speciality]);
    }
    let mut room_sheet = vec![cells(&["Rm", "Floor", "Ext"])];
    let mut room_rows = Vec::new();
    for room in 1..=ROOMS {
        let (floor, extension) = ((room - 1) / 4, format!("0{}", 210 + room * 6));
        room_sheet.push(vec![
            Cell::whole(room),
            Cell::whole(floor),
            extension.as_str().into(),
        ]);
        room_rows.push(row![room, floor, extension]);
    }
    let mut patients: Vec<(i64, String, Day)> = (0..PATIENTS)
        .map(|number| {
            let born = Day::new(1948, 2, 11).plus(random.between(0, 24_000));
            (5_003 + whole(number) * 7, name_en(random), born)
        })
        .collect();
    patients[22].1 = format!("Sam {mark}");
    // Two patients have the same name.
    patients[35].1 = patients[4].1.clone();
    let mut book_sheet = vec![cells(&[
        "Ref",
        "Date",
        "Time",
        "Dr",
        "Rm",
        "Patient no",
        "Patient",
        "Born",
        "Mins",
    ])];
    let mut book_rows = Vec::new();
    for number in 0..130 {
        let reference = format!("A{}", 7_712 + number);
        let day = Day::new(2026, 4, 1).plus(whole(number / 6));
        let (hour, minute) = (9 + number % 6, random.pick(&["00", "20", "40"]));
        let doctor = if number % 26 == 11 {
            VISITOR
        } else {
            DOCTORS[random.index(DOCTORS.len())].0
        };
        let room = random.between(1, ROOMS);
        // Every patient comes two times or more.
        let place = if number < PATIENTS * 2 {
            number % PATIENTS
        } else {
            random.index(PATIENTS)
        };
        let (patient, name, born) = &patients[place];
        // The shorter ones are also numbers of rooms.
        let minutes = random.between(1, 6) * 5;
        book_sheet.push(vec![
            reference.as_str().into(),
            date(day, "dd/mm/yyyy"),
            format!("{hour:02}:{minute}").into(),
            doctor.into(),
            Cell::whole(room),
            Cell::whole(*patient),
            name.as_str().into(),
            date(*born, "dd/mm/yyyy"),
            Cell::whole(minutes),
        ]);
        book_rows.push(row![
            reference,
            day,
            format!("{hour:02}:{minute}:00"),
            doctor,
            room,
            patient,
            minutes
        ]);
    }
    let read = book_rows.len() + doctor_rows.len() + room_rows.len();
    // The person wants an entry for the visitor. It does not come from a row of the file.
    doctor_rows.push(row![VISITOR, None::<String>, None::<String>]);
    let patient_rows = patients
        .iter()
        .map(|(number, name, born)| row![number, name, born])
        .collect();
    let doctor_columns = [
        ("Initials", Kind::Text),
        ("Full name", Kind::Text),
        ("Speciality", Kind::Text),
    ];
    let room_columns = [
        ("Rm", Kind::Integer),
        ("Floor", Kind::Integer),
        ("Ext", Kind::Text),
    ];
    let patient_columns = [
        ("Patient no", Kind::Integer),
        ("Patient", Kind::Text),
        ("Born", Kind::Date),
    ];
    let book_columns = [
        ("Ref", Kind::Text),
        ("Date", Kind::Date),
        ("Time", Kind::Time),
        ("Dr", Kind::Text),
        ("Rm", Kind::Integer),
        ("Patient no", Kind::Integer),
        ("Mins", Kind::Integer),
    ];
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Book", book_sheet),
            Sheet::new("Drs", doctor_sheet),
            Sheet::new("Rooms", room_sheet),
        ],
        system_1904: false,
    };
    Case::new(
        "appointment-book",
        Gate::SeveralTables,
        "en",
        "A clinic has lists of its doctors and rooms, but the patients are only in the book of appointments.",
    )
    .file("appointments.xlsx", xlsx::write(&workbook))
    .table(
        table("doctors", &doctor_columns)
            .key(&["Initials"])
            .rows(doctor_rows),
    )
    .table(
        table("rooms", &room_columns)
            .also("Rm", Kind::Text)
            .also("Floor", Kind::Text)
            .key(&["Rm"])
            .rows(room_rows),
    )
    .table(
        table("patients", &patient_columns)
            .also("Patient no", Kind::Text)
            .key(&["Patient no"])
            .rows(patient_rows),
    )
    .table(
        table("appointments", &book_columns)
            .also("Rm", Kind::Text)
            .also("Patient no", Kind::Text)
            .key(&["Ref"])
            .relation("Dr", "doctors", "Initials")
            .relation("Rm", "rooms", "Rm")
            .relation("Patient no", "patients", "Patient no")
            .rows(book_rows),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner {
        column: "Dr".into(),
        choice: NoPartner::AddEntry,
    })
    .question(Question::Identifier {
        column: "Ext".into(),
        text: true,
    })
    .canaries([mark])
}

fn inspections(random: &mut Random) -> Case {
    const FILE: &str = "licencias.xlsx";
    const TRADES: [(&str, &str); 11] = [
        ("Abarrotes", "Bajo"),
        ("Cafetería", "Medio"),
        ("Carnicería", "Alto"),
        ("Estética", "Medio"),
        ("Farmacia", "Medio"),
        ("Ferretería", "Bajo"),
        ("Lavandería", "Medio"),
        ("Panadería", "Medio"),
        ("Papelería", "Bajo"),
        ("Restaurante", "Alto"),
        ("Tortillería", "Alto"),
    ];
    const LICENCES: usize = 110;
    let mark = planted(random);
    let trade = |number: usize| format!("G{:02}", 3 + number * 4);
    let licence = |number: usize| format!("LIC/2025/{:04}", 12 + number * 2);
    let mut trade_lines = vec![line!["Clave", "Giro", "Riesgo"]];
    let mut trade_rows = Vec::new();
    for (number, (name, risk)) in TRADES.into_iter().enumerate() {
        trade_lines.push(line![trade(number), name, risk]);
        trade_rows.push(row![trade(number), name, risk]);
    }
    let mut licence_sheet = vec![
        cells(&["Dirección de Comercio: padrón de licencias"]),
        vec![],
        cells(&[
            "Licencia",
            "Titular",
            "Nombre comercial",
            "Giro",
            "Colonia",
            "Otorgada",
        ]),
    ];
    let mut licence_rows = Vec::new();
    for number in 0..LICENCES {
        let holder = persona(random, number);
        let shop = if number == 63 {
            format!("La {mark}")
        } else {
            format!(
                "{} {}",
                random.pick(&["La Esquina de", "El Rincón de", "Casa", "Comercial"]),
                holder.paterno
            )
        };
        // In this file the column has the code, and in the list the same header has the name.
        let code = trade(random.index(TRADES.len()));
        let area = random.pick(&[
            "Centro",
            "El Mirador",
            "Las Flores",
            "San Isidro",
            "Industrial",
        ]);
        let day = Day::new(2025, 1, 8).plus(whole(number * 3) + random.between(0, 2));
        licence_sheet.push(vec![
            licence(number).into(),
            holder.completo().into(),
            shop.as_str().into(),
            code.as_str().into(),
            area.into(),
            date(day, "dd/mm/yyyy"),
        ]);
        licence_rows.push(row![
            licence(number),
            holder.completo(),
            shop,
            code,
            area,
            day
        ]);
    }
    let mut visit_lines = vec![line![
        "Acta",
        "Fecha",
        "Licencia",
        "Inspector",
        "Resultado",
        "Multa"
    ]];
    let mut visit_rows = Vec::new();
    let mut set_aside = 0;
    for number in 0..320 {
        let act = format!("{}-26", 1_201 + number);
        let day = Day::new(2026, 1, 7).plus(whole(number / 4));
        // Five acts have a licence that the office never gave.
        let known = number % 64 != 20;
        let place = if known {
            random.index(LICENCES)
        } else {
            LICENCES + number
        };
        let shown = licence(place);
        let inspector = random.pick(&["M. Ibarra", "J. Olvera", "T. Rangel"]);
        let fine = random
            .chance(22)
            .then(|| random.between(8, 95) * 10_000 + random.between(0, 99));
        let result = match fine {
            Some(_) => "Con multa",
            None => random.pick(&["Sin observaciones", "Con observaciones"]),
        };
        let shown_fine = fine
            .map(|fine| money(fine, '.', Some(',')))
            .unwrap_or_default();
        visit_lines.push(line![
            act,
            day.day_first(),
            shown,
            inspector,
            result,
            shown_fine
        ]);
        if known {
            visit_rows.push(row![act, day, shown, inspector, result, fine.map(Cents)]);
        } else {
            set_aside += 1;
        }
    }
    let saved = trade_rows.len() + licence_rows.len() + visit_rows.len();
    let trade_columns = [
        ("Clave", Kind::Text),
        ("Giro", Kind::Text),
        ("Riesgo", Kind::Text),
    ];
    let licence_columns = [
        ("Licencia", Kind::Text),
        ("Titular", Kind::Text),
        ("Nombre comercial", Kind::Text),
        ("Giro", Kind::Text),
        ("Colonia", Kind::Text),
        ("Otorgada", Kind::Date),
    ];
    let visit_columns = [
        ("Acta", Kind::Text),
        ("Fecha", Kind::Date),
        ("Licencia", Kind::Text),
        ("Inspector", Kind::Text),
        ("Resultado", Kind::Text),
        ("Multa", Kind::Decimal),
    ];
    Case::new(
        "licencias-e-inspecciones",
        Gate::SeveralTables,
        "es",
        "Una oficina pública lleva sus giros, licencias e inspecciones, y algunas actas citan licencias que no existen.",
    )
    .file("giros.csv", text_file(&trade_lines, Encoding::Windows1252))
    .file(FILE, one_sheet("Padrón", licence_sheet))
    .file(
        "inspecciones.csv",
        text_file(&visit_lines, Encoding::Windows1252),
    )
    .table(
        table("giros", &trade_columns)
            .key(&["Clave"])
            .rows(trade_rows),
    )
    .table(
        table("licencias", &licence_columns)
            .key(&["Licencia"])
            .relation("Giro", "giros", "Clave")
            .rows(licence_rows),
    )
    .table(
        table("inspecciones", &visit_columns)
            .key(&["Acta"])
            .relation("Licencia", "licencias", "Licencia")
            .rows(visit_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::HeaderRow {
        file: FILE.into(),
        row: 3,
    })
    .question(Question::NoPartner {
        column: "Licencia".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn sign_ups(random: &mut Random) -> Case {
    const COMPANIES: [&str; 8] = [
        "Alder Foods",
        "Birch Print",
        "Cobalt Labs",
        "Delta Tools",
        "Elm Finance",
        "Fern Travel",
        "Granite Homes",
        "Hazel Media",
    ];
    /// The normal price of each ticket, the price of the first weeks and the price with a voucher.
    const TICKETS: [(&str, [i64; 3]); 4] = [
        ("Full", [32_000, 27_500, 24_000]),
        ("One day", [18_000, 14_950, 12_000]),
        ("Student", [9_000, 7_250, 5_000]),
        ("Online", [6_000, 4_500, 3_000]),
    ];
    let mark = planted(random);
    let mut lines = vec![line![
        "Booking",
        "Booked on",
        "Name",
        "Email",
        "Company",
        "Town",
        "Ticket",
        "Price",
        "Meal",
        "Paid"
    ]];
    let mut rows = Vec::new();
    for number in 0..168 {
        let booking = format!(
            "{}{}",
            random.pick(&["QX", "TR", "VK", "ZB"]),
            10_237 + number * 53
        );
        let day = Day::new(2026, 2, 2).plus(whole(number / 3));
        let name = if number == 77 {
            format!("Robin {mark}")
        } else {
            name_en(random)
        };
        let email = format!("guest{}@example.com", 311 + number * 7);
        // People give the town where they work, and a company has several offices.
        let company = random.pick(&COMPANIES);
        let town = random.pick(&["Ashford", "Brinton", "Carling", "Dunmore"]);
        let (ticket, prices) = TICKETS[random.index(TICKETS.len())];
        let price = prices[random.index(prices.len())];
        let meal = random.pick(&["Standard", "Vegetarian", "Vegan"]);
        let paid = random.chance(80);
        lines.push(line![
            booking,
            day.iso(),
            name,
            email,
            company,
            town,
            ticket,
            money(price, '.', None),
            meal,
            if paid { "Yes" } else { "No" }
        ]);
        rows.push(row![
            booking,
            day,
            name,
            email,
            company,
            town,
            ticket,
            Cents(price),
            meal,
            paid
        ]);
    }
    let read = rows.len();
    let columns = [
        ("Booking", Kind::Text),
        ("Booked on", Kind::Date),
        ("Name", Kind::Text),
        ("Email", Kind::Text),
        ("Company", Kind::Text),
        ("Town", Kind::Text),
        ("Ticket", Kind::Text),
        ("Price", Kind::Decimal),
        ("Meal", Kind::Text),
        ("Paid", Kind::Boolean),
    ];
    Case::new(
        "conference-sign-ups",
        Gate::SeveralTables,
        "en",
        "Companies and tickets repeat in the bookings, but nothing else in a row depends on them: it is one table.",
    )
    .file("sign-ups.csv", text_file(&lines, Encoding::Utf8))
    .table(table("bookings", &columns).key(&["Booking"]).rows(rows))
    .counts(all_saved(read))
    .question(Question::YesNo {
        column: "Paid".into(),
        yes: Some("Yes".into()),
    })
    .canaries([mark])
}

fn facilities(random: &mut Random) -> Case {
    let mark = planted(random);
    let first = Day::new(2026, 1, 1);
    let mut safety_sheet = vec![cells(&["No", "Floor", "Place", "Last check"])];
    let mut safety_rows = Vec::new();
    for number in 1..=36_i64 {
        let floor = (number + 8) / 9;
        let place = if number == 21 {
            format!("Behind {mark}")
        } else {
            random
                .pick(&["Stairs", "Lift", "Kitchen", "Corridor", "Store"])
                .to_owned()
        };
        let checked = Day::new(2025, 3, 3).plus(random.between(0, 200));
        safety_sheet.push(vec![
            Cell::whole(number),
            Cell::whole(floor),
            place.as_str().into(),
            date(checked, "dd/mm/yyyy"),
        ]);
        safety_rows.push(row![number, floor, place, checked]);
    }
    let mut post_lines = vec![line!["No", "Date", "Class", "Items", "Cost"]];
    let mut post_rows = Vec::new();
    for number in 1..=140_i64 {
        // Every date is also in the counts of the door, but a letter does not belong to a count.
        let day = first.plus(number / 2);
        let class = random.pick(&["First", "Second", "Parcel"]);
        let (items, cost) = (random.between(1, 30), random.between(170, 9_800));
        post_lines.push(line![
            number,
            day.day_first(),
            class,
            items,
            money(cost, '.', None)
        ]);
        post_rows.push(row![number, day, class, items, Cents(cost)]);
    }
    let mut door_lines = vec![line!["Date", "Visitors", "Deliveries"]];
    let mut door_rows = Vec::new();
    for number in 0..90 {
        let day = first.plus(number);
        let (visitors, deliveries) = (random.between(0, 85), random.between(0, 12));
        door_lines.push(line![day.day_first(), visitors, deliveries]);
        door_rows.push(row![day, visitors, deliveries]);
    }
    let read = safety_rows.len() + post_rows.len() + door_rows.len();
    let safety_columns = [
        ("No", Kind::Integer),
        ("Floor", Kind::Integer),
        ("Place", Kind::Text),
        ("Last check", Kind::Date),
    ];
    let post_columns = [
        ("No", Kind::Integer),
        ("Date", Kind::Date),
        ("Class", Kind::Text),
        ("Items", Kind::Integer),
        ("Cost", Kind::Decimal),
    ];
    let door_columns = [
        ("Date", Kind::Date),
        ("Visitors", Kind::Integer),
        ("Deliveries", Kind::Integer),
    ];
    Case::new(
        "facilities-folder",
        Gate::SeveralTables,
        "en",
        "An office keeps its extinguishers, its post and the counts of its door in one folder, and nothing is related.",
    )
    .file(
        "extinguishers.xlsx",
        one_sheet("Extinguishers", safety_sheet),
    )
    .file("post.csv", text_file(&post_lines, Encoding::Utf8))
    .file("door.csv", text_file(&door_lines, Encoding::Utf8))
    .table(
        table("extinguishers", &safety_columns)
            .also("No", Kind::Text)
            .also("Floor", Kind::Text)
            .key(&["No"])
            .rows(safety_rows),
    )
    .table(
        table("post", &post_columns)
            .also("No", Kind::Text)
            .key(&["No"])
            .rows(post_rows),
    )
    .table(
        table("door", &door_columns)
            .key(&["Date"])
            .rows(door_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn fleet(random: &mut Random) -> Case {
    const TRUCKS: [i64; 9] = [3, 5, 8, 11, 14, 17, 21, 22, 30];
    const ROUTES: [(&str, &str, i64); 10] = [
        ("N-1", "Monterrey", 910),
        ("N-2", "Saltillo", 830),
        ("N-3", "Torreón", 990),
        ("O-1", "Guadalajara", 540),
        ("O-2", "Morelia", 300),
        ("O-3", "Colima", 730),
        ("S-1", "Puebla", 135),
        ("S-2", "Oaxaca", 465),
        ("S-4", "Mérida", 1_320),
        ("C-1", "Toluca", 65),
    ];
    const DRIVERS: usize = 14;
    let mark = planted(random);
    let driver = |number: usize| format!("OP{:02}", 4 + number * 3);
    let mut truck_lines = vec![line!["Económico", "Placas", "Modelo", "Capacidad kg"]];
    let mut truck_rows = Vec::new();
    for truck in TRUCKS {
        let plate = format!(
            "{}{}-{:03}",
            random.pick(&["XA", "XC", "XF"]),
            random.pick(&["K", "M", "R"]),
            200 + truck * 9
        );
        let (year, load) = (random.between(2009, 2024), random.between(3, 30) * 500);
        truck_lines.push(line![truck, plate, year, load]);
        truck_rows.push(row![truck, plate, year, load]);
    }
    let mut driver_lines = vec![line!["Clave", "Nombre", "Licencia vence"]];
    let mut driver_rows = Vec::new();
    for number in 0..DRIVERS {
        let person = persona(random, number);
        let name = if number == 6 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let until = Day::new(2026, 5, 4).plus(random.between(0, 1_400));
        driver_lines.push(line![driver(number), name, until.day_first()]);
        driver_rows.push(row![driver(number), name, until]);
    }
    let mut route_lines = vec![line!["Ruta", "Destino", "Km"]];
    let mut route_rows = Vec::new();
    for (code, city, distance) in ROUTES {
        route_lines.push(line![code, city, distance]);
        route_rows.push(row![code, city, distance]);
    }
    let mut trip_sheet = vec![cells(&[
        "Folio", "Salida", "Unidad", "Operador", "Ruta", "Casetas", "Flete",
    ])];
    let mut trip_rows = Vec::new();
    for number in 0..420 {
        let folio = 88_140 + whole(number);
        let day = Day::new(2026, 1, 5).plus(whole(number / 5));
        let truck = TRUCKS[random.index(TRUCKS.len())];
        // Six trips have a code of a driver that is not in the list.
        let known = number % 70 != 33;
        let code = if known {
            driver(random.index(DRIVERS))
        } else {
            "OP91".to_owned()
        };
        let route = ROUTES[random.index(ROUTES.len())].0;
        let (tolls, price) = (random.between(0, 8), random.between(250_000, 3_900_000));
        trip_sheet.push(vec![
            Cell::whole(folio),
            date(day, "dd/mm/yyyy"),
            Cell::whole(truck),
            code.as_str().into(),
            route.into(),
            Cell::whole(tolls),
            Cell::cents(price),
        ]);
        trip_rows.push(row![
            folio,
            day,
            truck,
            known.then_some(code),
            route,
            tolls,
            Cents(price)
        ]);
    }
    let mut fuel_lines = vec![line!["Ticket", "Fecha", "Unidad", "Litros", "Importe"]];
    let mut fuel_rows = Vec::new();
    for number in 0..150 {
        let ticket = format!("T{:06}", 40_718 + number * 13);
        let day = Day::new(2026, 1, 5).plus(whole(number / 2));
        let truck = TRUCKS[random.index(TRUCKS.len())];
        let liters = random.between(4_000, 38_000);
        let price = liters * random.between(2_380, 2_590) / 100;
        fuel_lines.push(line![
            ticket,
            day.day_first(),
            truck,
            money(liters, '.', None),
            money(price, '.', Some(','))
        ]);
        fuel_rows.push(row![ticket, day, truck, Cents(liters), Cents(price)]);
    }
    let read =
        truck_rows.len() + driver_rows.len() + route_rows.len() + trip_rows.len() + fuel_rows.len();
    let truck_columns = [
        ("Económico", Kind::Integer),
        ("Placas", Kind::Text),
        ("Modelo", Kind::Integer),
        ("Capacidad kg", Kind::Integer),
    ];
    let driver_columns = [
        ("Clave", Kind::Text),
        ("Nombre", Kind::Text),
        ("Licencia vence", Kind::Date),
    ];
    let route_columns = [
        ("Ruta", Kind::Text),
        ("Destino", Kind::Text),
        ("Km", Kind::Integer),
    ];
    let trip_columns = [
        ("Folio", Kind::Integer),
        ("Salida", Kind::Date),
        ("Unidad", Kind::Integer),
        ("Operador", Kind::Text),
        ("Ruta", Kind::Text),
        ("Casetas", Kind::Integer),
        ("Flete", Kind::Decimal),
    ];
    let fuel_columns = [
        ("Ticket", Kind::Text),
        ("Fecha", Kind::Date),
        ("Unidad", Kind::Integer),
        ("Litros", Kind::Decimal),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "viajes-de-la-flotilla",
        Gate::SeveralTables,
        "es",
        "Una empresa de fletes exporta cinco archivos, y los viajes nombran la unidad, el operador y la ruta.",
    )
    .file("camiones.csv", text_file(&truck_lines, Encoding::Utf8Mark))
    .file("choferes.csv", text_file(&driver_lines, Encoding::Utf8Mark))
    .file("rutas.csv", text_file(&route_lines, Encoding::Utf8Mark))
    .file("viajes.xlsx", one_sheet("Viajes", trip_sheet))
    .file(
        "combustible.csv",
        text_file(&fuel_lines, Encoding::Utf8Mark),
    )
    .table(
        table("camiones", &truck_columns)
            .also("Económico", Kind::Text)
            .also("Modelo", Kind::Text)
            .key(&["Económico"])
            .rows(truck_rows),
    )
    .table(
        table("choferes", &driver_columns)
            .key(&["Clave"])
            .rows(driver_rows),
    )
    .table(
        table("rutas", &route_columns)
            .key(&["Ruta"])
            .rows(route_rows),
    )
    .table(
        table("viajes", &trip_columns)
            .also("Folio", Kind::Text)
            .also("Unidad", Kind::Text)
            .key(&["Folio"])
            .relation("Unidad", "camiones", "Económico")
            .relation("Operador", "choferes", "Clave")
            .relation("Ruta", "rutas", "Ruta")
            .rows(trip_rows),
    )
    .table(
        table("combustible", &fuel_columns)
            .also("Unidad", Kind::Text)
            .key(&["Ticket"])
            .relation("Unidad", "camiones", "Económico")
            .rows(fuel_rows),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner {
        column: "Operador".into(),
        choice: NoPartner::MakeEmpty,
    })
    .canaries([mark])
}

fn grants(random: &mut Random) -> Case {
    const NAMES: [&str; 12] = [
        "Friends of the Park",
        "Lantern Theatre",
        "Harbour Choir",
        "Open Door Meals",
        "Repair Shed",
        "Riverside Youth",
        "Second Page Books",
        "Silver Steps",
        "Small Paws Rescue",
        "Starlight Carers",
        "Townside Growers",
        "Village Hall Fund",
    ];
    const WARDS: [&str; 4] = ["North", "Quayside", "Old Town", "Meadows"];
    /// The charity that has its old name in one row.
    const RENAMED: usize = 5;
    let mark = planted(random);
    let charities: Vec<(i64, String, &str)> = NAMES
        .iter()
        .enumerate()
        .map(|(number, &name)| {
            let name = if number == 8 {
                format!("{name} {mark}")
            } else {
                name.to_owned()
            };
            (9_100_214 + whole(number) * 1_377, name, random.pick(&WARDS))
        })
        .collect();
    let mut lines = vec![line![
        "Ref",
        "Charity no",
        "Charity",
        "Ward",
        "Scheme",
        "Awarded",
        "Inst",
        "Due",
        "Amount"
    ]];
    let mut grant_rows = Vec::new();
    let mut part_rows = Vec::new();
    let mut paid_sheet = vec![cells(&[
        "Payment",
        "Paid on",
        "Grant",
        "Instalment",
        "Amount paid",
    ])];
    let mut paid_rows = Vec::new();
    for number in 0..34 {
        let reference = format!("CG-26-{:03}", 14 + number * 2);
        // Every charity has a grant, and the one with two names has several.
        let place = match number {
            0..12 => number,
            12..16 => RENAMED,
            _ => random.index(NAMES.len()),
        };
        let (charity, name, ward) = &charities[place];
        let scheme = random.pick(&["Arts", "Youth", "Food", "Green spaces"]);
        let awarded = Day::new(2026, 1, 12).plus(whole(number / 3) * 7);
        grant_rows.push(row![reference, charity, scheme, awarded]);
        let parts = 2 + random.between(0, 3);
        for part in 1..=parts {
            let shown = if number == RENAMED && part == 1 {
                "Riverside Boys Club"
            } else {
                name.as_str()
            };
            let due = awarded.plus(part * 30 + random.between(0, 6));
            let amount = random.between(300, 6_000) * 50;
            lines.push(line![
                reference,
                charity,
                shown,
                ward,
                scheme,
                awarded.day_first(),
                part,
                due.day_first(),
                money(amount, '.', None)
            ]);
            part_rows.push(row![reference, part, due, Cents(amount)]);
            // Some instalments are not paid yet, and some are paid in two halves.
            let payments = match random.index(10) {
                0 | 1 => 0,
                2 => 2,
                _ => 1,
            };
            for step in 0..payments {
                let payment = format!("BP{:05}", 3_380 + paid_rows.len());
                let day = due.plus(step * 9 + random.between(0, 5));
                let paid = amount / payments;
                paid_sheet.push(vec![
                    payment.as_str().into(),
                    date(day, "dd/mm/yyyy"),
                    reference.as_str().into(),
                    Cell::whole(part),
                    Cell::cents(paid),
                ]);
                paid_rows.push(row![payment, day, reference, part, Cents(paid)]);
            }
        }
    }
    let read = part_rows.len() + paid_rows.len();
    let charity_rows = charities
        .iter()
        .map(|(number, name, ward)| row![number, name, ward])
        .collect();
    let charity_columns = [
        ("Charity no", Kind::Integer),
        ("Charity", Kind::Text),
        ("Ward", Kind::Text),
    ];
    let grant_columns = [
        ("Ref", Kind::Text),
        ("Charity no", Kind::Integer),
        ("Scheme", Kind::Text),
        ("Awarded", Kind::Date),
    ];
    let part_columns = [
        ("Ref", Kind::Text),
        ("Inst", Kind::Integer),
        ("Due", Kind::Date),
        ("Amount", Kind::Decimal),
    ];
    let paid_columns = [
        ("Payment", Kind::Text),
        ("Paid on", Kind::Date),
        ("Grant", Kind::Text),
        ("Instalment", Kind::Integer),
        ("Amount paid", Kind::Decimal),
    ];
    let payments = table("payments", &paid_columns)
        .also("Instalment", Kind::Text)
        .key(&["Payment"])
        .rows(paid_rows);
    Case::new(
        "grants-and-instalments",
        Gate::SeveralTables,
        "en",
        "A council repeats the charity and the grant in each instalment, and the payments name the grant and the instalment.",
    )
    .file("awards.csv", text_file(&lines, Encoding::Utf8Mark))
    .file("payments.xlsx", one_sheet("Payments", paid_sheet))
    .table(
        table("charities", &charity_columns)
            .also("Charity no", Kind::Text)
            .key(&["Charity no"])
            .rows(charity_rows),
    )
    .table(
        table("grants", &grant_columns)
            .also("Charity no", Kind::Text)
            .key(&["Ref"])
            .relation("Charity no", "charities", "Charity no")
            .rows(grant_rows),
    )
    .table(
        table("instalments", &part_columns)
            .also("Inst", Kind::Text)
            .key(&["Ref", "Inst"])
            .relation("Ref", "grants", "Ref")
            .rows(part_rows),
    )
    .table(related(
        payments,
        ["Grant", "Instalment"],
        "instalments",
        ["Ref", "Inst"],
    ))
    .counts(all_saved(read))
    .question(Question::Exception {
        column: "Charity".into(),
        key: charities[RENAMED].0.to_string(),
        value: Some(charities[RENAMED].1.clone()),
    })
    .canaries([mark])
}

fn uniforms(random: &mut Random) -> Case {
    const STAFF: usize = 70;
    let mark = planted(random);
    let employee = |number: usize| format!("{:04}", 231 + number * 11);
    let mut staff_sheet = vec![cells(&["Clave", "Nombre", "Puesto", "Ingreso"])];
    let mut staff_rows = Vec::new();
    let mut size_lines = vec![line![
        "Empleado",
        "Camisa",
        "Pantalón",
        "Calzado",
        "Entregado"
    ]];
    let mut size_rows = Vec::new();
    let mut set_aside = 0;
    for number in 0..STAFF + 2 {
        // The last two people left the company, and only the list of uniforms still has them.
        let present = number < STAFF;
        let id = employee(number);
        if present {
            let person = persona(random, number);
            let name = if number == 40 {
                format!("{} {mark}", person.nombre)
            } else {
                person.completo()
            };
            let job = random.pick(&["Cajero", "Almacenista", "Vendedor", "Supervisor"]);
            let joined = Day::new(2017, 1, 9).plus(random.between(0, 3_100));
            staff_sheet.push(vec![
                id.as_str().into(),
                name.as_str().into(),
                job.into(),
                date(joined, "dd/mm/yyyy"),
            ]);
            staff_rows.push(row![id, name, job, joined]);
            // Some people do not have a uniform yet.
            if number % 4 == 1 {
                continue;
            }
        }
        let shirt = random.pick(&["CH", "M", "G", "XG"]);
        let trousers = random.between(14, 21) * 2;
        let shoes = random.between(46, 60) * 50;
        let day = Day::new(2026, 1, 19).plus(random.between(0, 40));
        size_lines.push(line![
            id,
            shirt,
            trousers,
            money(shoes, '.', None),
            day.day_first()
        ]);
        if present {
            size_rows.push(row![id, shirt, trousers, Cents(shoes), day]);
        } else {
            set_aside += 1;
        }
    }
    let mut leave_lines = vec![line!["Solicitud", "Clave emp.", "Del", "Al", "Autorizó"]];
    let mut leave_rows = Vec::new();
    for number in 0..95 {
        let request = format!("V-{}", 512 + number);
        let id = employee(random.index(STAFF));
        let first = Day::new(2026, 2, 3).plus(whole(number) + random.between(0, 6));
        let last = first.plus(random.between(0, 11));
        let chief = random.pick(&["RH", "Gerencia"]);
        leave_lines.push(line![
            request,
            id,
            first.day_first(),
            last.day_first(),
            chief
        ]);
        leave_rows.push(row![request, id, first, last, chief]);
    }
    let saved = staff_rows.len() + size_rows.len() + leave_rows.len();
    let staff_columns = [
        ("Clave", Kind::Text),
        ("Nombre", Kind::Text),
        ("Puesto", Kind::Text),
        ("Ingreso", Kind::Date),
    ];
    let size_columns = [
        ("Empleado", Kind::Text),
        ("Camisa", Kind::Text),
        ("Pantalón", Kind::Integer),
        ("Calzado", Kind::Decimal),
        ("Entregado", Kind::Date),
    ];
    let leave_columns = [
        ("Solicitud", Kind::Text),
        ("Clave emp.", Kind::Text),
        ("Del", Kind::Date),
        ("Al", Kind::Date),
        ("Autorizó", Kind::Text),
    ];
    Case::new(
        "uniformes-del-personal",
        Gate::SeveralTables,
        "es",
        "Cada empleado tiene un renglón o ninguno en la lista de uniformes, y dos personas de esa lista ya no están.",
    )
    .file("personal.xlsx", one_sheet("Personal", staff_sheet))
    .file(
        "uniformes.csv",
        text_file(&size_lines, Encoding::Windows1252),
    )
    .file(
        "vacaciones.csv",
        text_file(&leave_lines, Encoding::Windows1252),
    )
    .table(
        table("personal", &staff_columns)
            .key(&["Clave"])
            .rows(staff_rows),
    )
    .table(
        table("uniformes", &size_columns)
            .also("Pantalón", Kind::Text)
            .key(&["Empleado"])
            .relation("Empleado", "personal", "Clave")
            .rows(size_rows),
    )
    .table(
        table("vacaciones", &leave_columns)
            .key(&["Solicitud"])
            .relation("Clave emp.", "personal", "Clave")
            .rows(leave_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::NoPartner {
        column: "Empleado".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn allotments(random: &mut Random) -> Case {
    const SITES: [(&str, &[&str]); 3] = [
        (
            "Canal Side",
            &["1", "2", "3", "4", "5", "6", "7A", "7B", "8", "9", "10"],
        ),
        ("Hill Top", &["1", "2", "3", "4A", "4B", "5", "6", "7"]),
        ("Orchard", &["1", "2", "3", "4", "5", "6"]),
    ];
    const TENANTS: usize = 19;
    let mark = planted(random);
    let tenant = |number: usize| 104 + whole(number) * 5;
    let mut tenant_lines = vec![line!["Membership", "Name", "Joined"]];
    let mut tenant_rows = Vec::new();
    for number in 0..TENANTS {
        let name = if number == 10 {
            format!("Pat {mark}")
        } else {
            name_en(random)
        };
        let joined = Day::new(2008, 4, 1).plus(random.between(0, 5_500));
        tenant_lines.push(line![tenant(number), name, joined.day_first()]);
        tenant_rows.push(row![tenant(number), name, joined]);
    }
    let mut plot_lines = vec![line!["Site", "Plot", "Size m2", "Tenant"]];
    let mut plot_rows = Vec::new();
    let mut let_plots = Vec::new();
    for (site, plots) in SITES {
        for &plot in plots {
            let number = plot_rows.len();
            let size = random.between(5, 25) * 10;
            // Three plots are free, and some people have two.
            let holder = (number % 9 != 6).then(|| tenant(number % TENANTS));
            let shown = holder.map(|holder| holder.to_string()).unwrap_or_default();
            plot_lines.push(line![site, plot, size, shown]);
            plot_rows.push(row![site, plot, size, holder]);
            if holder.is_some() {
                let_plots.push((site, plot, size));
            }
        }
    }
    let mut rent_files = Vec::new();
    let mut rent_rows = Vec::new();
    for (year, price) in [(2024, 45), (2025, 48)] {
        let mut lines = vec![line!["Receipt", "Site", "Plot no", "Paid on", "Amount"]];
        random.shuffle(&mut let_plots);
        for (number, &(site, plot, size)) in let_plots.iter().enumerate() {
            let receipt = format!("{}/{:03}", year % 100, number + 1);
            let day = Day::new(year, 3, 25).plus(whole(number) + random.between(0, 4));
            let amount = size * price;
            lines.push(line![
                receipt,
                site,
                plot,
                day.day_first(),
                money(amount, '.', None)
            ]);
            rent_rows.push(row![receipt, site, plot, day, Cents(amount)]);
        }
        rent_files.push((
            format!("rent {year}.csv"),
            text_file(&lines, Encoding::Utf8),
        ));
    }
    let read = tenant_rows.len() + plot_rows.len() + rent_rows.len();
    let tenant_columns = [
        ("Membership", Kind::Integer),
        ("Name", Kind::Text),
        ("Joined", Kind::Date),
    ];
    let plot_columns = [
        ("Site", Kind::Text),
        ("Plot", Kind::Text),
        ("Size m2", Kind::Integer),
        ("Tenant", Kind::Integer),
    ];
    let rent_columns = [
        ("Receipt", Kind::Text),
        ("Site", Kind::Text),
        ("Plot no", Kind::Text),
        ("Paid on", Kind::Date),
        ("Amount", Kind::Decimal),
    ];
    let rents = table("rents", &rent_columns)
        .key(&["Receipt"])
        .rows(rent_rows);
    let mut case = Case::new(
        "allotment-rents",
        Gate::SeveralTables,
        "en",
        "A society numbers the plots again in each site, and it has one file of rents for each year.",
    )
    .file("tenants.csv", text_file(&tenant_lines, Encoding::Utf8))
    .file("plots.csv", text_file(&plot_lines, Encoding::Utf8));
    for (name, content) in rent_files {
        case = case.file(&name, content);
    }
    case.table(
        table("tenants", &tenant_columns)
            .also("Membership", Kind::Text)
            .key(&["Membership"])
            .rows(tenant_rows),
    )
    .table(
        table("plots", &plot_columns)
            .also("Tenant", Kind::Text)
            .key(&["Site", "Plot"])
            .relation("Tenant", "tenants", "Membership")
            .rows(plot_rows),
    )
    .table(related(
        rents,
        ["Site", "Plot no"],
        "plots",
        ["Site", "Plot"],
    ))
    .counts(all_saved(read))
    .question(Question::SameTable {
        file: "rent 2025.csv".into(),
        with: Some("rent 2024.csv".into()),
    })
    .canaries([mark])
}
