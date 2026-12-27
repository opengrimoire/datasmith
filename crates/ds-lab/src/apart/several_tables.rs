//! Files that become several tables with keys and relations.

use super::{DOS, cells, date, float, name_en, whole};
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Counts, Gate, Kind, NoPartner, Question, Relation};
use crate::words::{CIUDADES, Day, PRODUCTOS, money, persona};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::{ods, xlsx};
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("inscripciones-en-una-hoja", enrolments),
    ("taller-de-bicicletas", bicycle_workshop),
    ("notas-de-remision", delivery_notes),
    ("appointment-book", appointments),
    ("licencias-e-inspecciones", inspections),
    ("conference-sign-ups", sign_ups),
    ("biblioteca-del-barrio", library),
    ("traspasos-entre-almacenes", transfers),
    ("staff-and-pay-bands", pay_bands),
    ("room-bookings-export", room_bookings),
    ("recetas-surtidas", prescriptions),
    ("caja-chica", petty_cash),
    ("print-shop-jobs", print_shop),
    ("village-hall-lists", village_hall),
    ("plantilla-de-personal", staff_list),
    ("museum-loans", museum),
    ("ferreteria-enero-febrero", hardware_store),
    ("cooperativa-de-miel", honey),
    ("estimaciones-de-obra", public_works),
    ("driving-school-lessons", driving_lessons),
    ("science-fair-scores", science_fair),
    ("churchyard-records", churchyard),
    ("casa-de-empeno", pawn_shop),
    ("vivero-comunitario", nursery),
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

fn room_bookings(random: &mut Random) -> Case {
    const ROOMS: [(i64, &str, i64); 14] = [
        (101, "Single", 1),
        (102, "Double", 1),
        (103, "Double", 2),
        (104, "Family", 3),
        (105, "Single", 1),
        (201, "Double", 2),
        (202, "Double", 1),
        (203, "Family", 4),
        (204, "Double", 2),
        (205, "Single", 1),
        (301, "Family", 3),
        (302, "Double", 1),
        (303, "Suite", 2),
        (304, "Suite", 3),
    ];
    /// The booking that still has the type of the room before the building works.
    const OLD: usize = 31;
    let mark = planted(random);
    let mut lines = vec![line![
        "Booking", "Arrives", "Nights", "Guest", "Adults", "Room", "Type", "Beds", "Board", "Rate"
    ]];
    let mut bookings = Vec::new();
    for number in 0..196 {
        let (room, kind, beds) = ROOMS[number % ROOMS.len()];
        let shown = if number == OLD { "Double" } else { kind };
        let booking = format!("BK{}", 20_417 + number * 3);
        // The next guests of a room arrive when the others have left.
        let day = Day::new(2026, 5, 1).plus(whole(number / ROOMS.len()) * 5 + random.between(0, 1));
        let nights = random.between(1, 4);
        let guest = if number == 88 {
            format!("Alex {mark}")
        } else {
            name_en(random)
        };
        let adults = random.between(1, 2);
        let board = random.pick(&["Room only", "Breakfast", "Half board"]);
        let rate = random.between(6_200, 21_900);
        lines.push(line![
            booking,
            day.day_first(),
            nights,
            guest,
            adults,
            room,
            shown,
            beds,
            board,
            money(rate, '.', None)
        ]);
        bookings.push(row![
            booking,
            day,
            nights,
            guest,
            adults,
            room,
            board,
            Cents(rate)
        ]);
    }
    let read = bookings.len();
    let (old_room, right_type, _) = ROOMS[OLD % ROOMS.len()];
    let room_rows = ROOMS
        .iter()
        .map(|(room, kind, beds)| row![room, kind, beds])
        .collect();
    let room_columns = [
        ("Room", Kind::Integer),
        ("Type", Kind::Text),
        ("Beds", Kind::Integer),
    ];
    let booking_columns = [
        ("Booking", Kind::Text),
        ("Arrives", Kind::Date),
        ("Nights", Kind::Integer),
        ("Guest", Kind::Text),
        ("Adults", Kind::Integer),
        ("Room", Kind::Integer),
        ("Board", Kind::Text),
        ("Rate", Kind::Decimal),
    ];
    Case::new(
        "room-bookings-export",
        Gate::SeveralTables,
        "en",
        "A guest house repeats the type and the beds of the room in each booking, and one booking has an old type.",
    )
    .file("bookings.csv", text_file(&lines, Encoding::Utf8))
    .table(
        table("rooms", &room_columns)
            .also("Room", Kind::Text)
            .key(&["Room"])
            .rows(room_rows),
    )
    .table(
        table("bookings", &booking_columns)
            .also("Room", Kind::Text)
            .key(&["Booking"])
            .relation("Room", "rooms", "Room")
            .rows(bookings),
    )
    .counts(all_saved(read))
    .question(Question::Exception {
        column: "Type".into(),
        key: old_room.to_string(),
        value: Some(right_type.into()),
    })
    .canaries([mark])
}

fn prescriptions(random: &mut Random) -> Case {
    const MEDICINES: [(&str, &str); 15] = [
        ("Paracetamol", "Tabletas 500 mg"),
        ("Paracetamol", "Jarabe 120 ml"),
        ("Ibuprofeno", "Tabletas 400 mg"),
        ("Ibuprofeno", "Suspensión 100 ml"),
        ("Amoxicilina", "Cápsulas 500 mg"),
        ("Loratadina", "Tabletas 10 mg"),
        ("Loratadina", "Jarabe 120 ml"),
        ("Omeprazol", "Cápsulas 20 mg"),
        ("Metformina", "Tabletas 850 mg"),
        ("Losartán", "Tabletas 50 mg"),
        ("Diclofenaco", "Gel 60 g"),
        ("Salbutamol", "Aerosol 100 mcg"),
        ("Naproxeno", "Tabletas 250 mg"),
        ("Ambroxol", "Jarabe 120 ml"),
        ("Clotrimazol", "Crema 30 g"),
    ];
    const DOCTORS: usize = 12;
    /// The medicine that has another presentation in one row.
    const CHANGED: usize = 5;
    let mark = planted(random);
    let code = |number: usize| format!("MED-{:03}", 14 + number * 9);
    let doctors: Vec<(i64, String, i64)> = (0..DOCTORS)
        .map(|number| {
            let person = persona(random, number);
            let name = if number == 7 {
                format!("Dra. {} {mark}", person.nombre)
            } else {
                format!("Dr(a). {} {}", person.nombre, person.paterno)
            };
            // Some doctors share an office.
            let office = whole(number % 8) + 1;
            (4_100_233 + whole(number) * 20_719, name, office)
        })
        .collect();
    let mut lines = vec![line![
        "Receta",
        "Surtida",
        "Paciente",
        "Cédula",
        "Médico",
        "Consultorio",
        "Clave",
        "Medicamento",
        "Presentación",
        "Piezas"
    ]];
    let mut rows = Vec::new();
    for number in 0..260 {
        let prescription = format!("R-{:05}", 3_311 + number);
        let day = Day::new(2026, 2, 2).plus(whole(number / 7));
        let patient = persona(random, number).completo();
        let place = if number < DOCTORS {
            number
        } else {
            random.index(DOCTORS)
        };
        let (licence, doctor, office) = &doctors[place];
        let medicine = match number {
            0..30 => number % MEDICINES.len(),
            30..38 => CHANGED,
            _ => random.index(MEDICINES.len()),
        };
        let (name, form) = MEDICINES[medicine];
        let shown = if number == 34 { "Tabletas 5 mg" } else { form };
        let units = random.between(1, 4);
        lines.push(line![
            prescription,
            day.day_first(),
            patient,
            licence,
            doctor,
            office,
            code(medicine),
            name,
            shown,
            units
        ]);
        rows.push(row![
            prescription,
            day,
            patient,
            licence,
            code(medicine),
            units
        ]);
    }
    let read = rows.len();
    let doctor_rows = doctors
        .iter()
        .map(|(licence, name, office)| row![licence, name, office])
        .collect();
    let medicine_rows = MEDICINES
        .iter()
        .enumerate()
        .map(|(number, (name, form))| row![code(number), name, form])
        .collect();
    let doctor_columns = [
        ("Cédula", Kind::Integer),
        ("Médico", Kind::Text),
        ("Consultorio", Kind::Integer),
    ];
    let medicine_columns = [
        ("Clave", Kind::Text),
        ("Medicamento", Kind::Text),
        ("Presentación", Kind::Text),
    ];
    let columns = [
        ("Receta", Kind::Text),
        ("Surtida", Kind::Date),
        ("Paciente", Kind::Text),
        ("Cédula", Kind::Integer),
        ("Clave", Kind::Text),
        ("Piezas", Kind::Integer),
    ];
    Case::new(
        "recetas-surtidas",
        Gate::SeveralTables,
        "es",
        "Una farmacia repite el médico y el medicamento en cada receta, y una receta tiene otra presentación.",
    )
    .file("recetas.csv", text_file(&lines, Encoding::Utf8Mark))
    .table(
        table("medicos", &doctor_columns)
            .also("Cédula", Kind::Text)
            .also("Consultorio", Kind::Text)
            .key(&["Cédula"])
            .rows(doctor_rows),
    )
    .table(
        table("medicamentos", &medicine_columns)
            .key(&["Clave"])
            .rows(medicine_rows),
    )
    .table(
        table("recetas", &columns)
            .also("Cédula", Kind::Text)
            .key(&["Receta"])
            .relation("Cédula", "medicos", "Cédula")
            .relation("Clave", "medicamentos", "Clave")
            .rows(rows),
    )
    .counts(all_saved(read))
    .question(Question::Exception {
        column: "Presentación".into(),
        key: code(CHANGED),
        value: Some(MEDICINES[CHANGED].1.into()),
    })
    .canaries([mark])
}

fn petty_cash(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Vale",
        "Fecha",
        "Descripción",
        "Solicitó",
        "Pagado con",
        "Importe",
        "Factura"
    ]];
    let mut rows = Vec::new();
    for number in 0..96 {
        let voucher = 1_160 + whole(number);
        let day = Day::new(2026, 1, 7).plus(whole(number / 2));
        let reason = if number == 58 {
            format!("Regalo para {mark}")
        } else {
            random
                .pick(&[
                    "Taxi al banco",
                    "Agua de garrafón",
                    "Café y azúcar",
                    "Copias",
                    "Focos",
                    "Paquetería",
                    "Estacionamiento",
                ])
                .to_owned()
        };
        let person = random.pick(&["Alma", "Beto", "Chela", "Darío", "Elsa"]);
        let way = random.pick(&["Efectivo", "Tarjeta"]);
        let amount = random.between(1_800, 145_000);
        let invoice = random.chance(60);
        lines.push(line![
            voucher,
            day.day_first(),
            reason,
            person,
            way,
            money(amount, '.', Some(',')),
            if invoice { "Sí" } else { "No" }
        ]);
        rows.push(row![
            voucher,
            day,
            reason,
            person,
            way,
            Cents(amount),
            invoice
        ]);
    }
    let read = rows.len();
    let columns = [
        ("Vale", Kind::Integer),
        ("Fecha", Kind::Date),
        ("Descripción", Kind::Text),
        ("Solicitó", Kind::Text),
        ("Pagado con", Kind::Text),
        ("Importe", Kind::Decimal),
        ("Factura", Kind::Boolean),
    ];
    Case::new(
        "caja-chica",
        Gate::SeveralTables,
        "es",
        "Los vales de la caja chica repiten motivos y personas, pero todo es de cada vale: es una sola tabla.",
    )
    .file("caja chica.csv", text_file(&lines, Encoding::Windows1252))
    .table(
        table("vales", &columns)
            .also("Vale", Kind::Text)
            .key(&["Vale"])
            .rows(rows),
    )
    .counts(all_saved(read))
    .question(Question::YesNo {
        column: "Factura".into(),
        yes: Some("Sí".into()),
    })
    .canaries([mark])
}

fn print_shop(random: &mut Random) -> Case {
    const CUSTOMERS: usize = 26;
    let mark = planted(random);
    let account = |number: usize| format!("PR{:03}", 14 + number * 6);
    let mut customer_lines = vec![line!["Account", "Customer", "Town"]];
    let mut customer_rows = Vec::new();
    for number in 0..CUSTOMERS {
        let name = if number == 19 {
            format!("{mark} Signs")
        } else {
            let trade = random.pick(&["Bakery", "Estates", "Garage", "Florist", "Dental"]);
            format!("{} {trade}", name_en(random))
        };
        let town = random.pick(&["Ashford", "Brinton", "Carling", "Dunmore", "Eastleigh"]);
        customer_lines.push(line![account(number), name, town]);
        customer_rows.push(row![account(number), name, town]);
    }
    let mut quote_lines = vec![line!["Quote", "Account", "Quoted", "Value", "Status"]];
    let mut quote_rows = Vec::new();
    let mut job_lines = vec![line![
        "Job", "Quote no", "Product", "Machine", "Copies", "Finished"
    ]];
    let mut job_rows = Vec::new();
    for number in 0..150 {
        let day = Day::new(2026, 1, 6).plus(whole(number / 2));
        // Every fifth job is a reprint without a quote. The others come from an accepted quote, one job for each.
        let quote = (number % 5 != 3).then(|| 3_308 + whole(number));
        let mut accepted = true;
        if let Some(quote) = quote {
            let id = account(random.index(CUSTOMERS));
            let value = random.between(3_500, 240_000);
            let status = random.pick(&["Accepted", "Accepted", "Declined", "Open"]);
            accepted = status == "Accepted";
            quote_lines.push(line![
                quote,
                id,
                day.day_first(),
                money(value, '.', None),
                status
            ]);
            quote_rows.push(row![quote, id, day, Cents(value), status]);
        }
        if !accepted {
            continue;
        }
        let job = format!("J{:04}", 871 + job_rows.len());
        let product = random.pick(&["Leaflets", "Posters", "Menus", "Business cards"]);
        let (machine, copies) = (random.between(1, 4), random.between(1, 80) * 50);
        // The last jobs are not finished.
        let finished = (number < 138).then(|| day.plus(random.between(3, 16)));
        job_lines.push(line![
            job,
            quote.map(|quote| quote.to_string()).unwrap_or_default(),
            product,
            machine,
            copies,
            finished.map(Day::day_first).unwrap_or_default()
        ]);
        job_rows.push(row![job, quote, product, machine, copies, finished]);
    }
    let read = customer_rows.len() + quote_rows.len() + job_rows.len();
    let customer_columns = [
        ("Account", Kind::Text),
        ("Customer", Kind::Text),
        ("Town", Kind::Text),
    ];
    let quote_columns = [
        ("Quote", Kind::Integer),
        ("Account", Kind::Text),
        ("Quoted", Kind::Date),
        ("Value", Kind::Decimal),
        ("Status", Kind::Text),
    ];
    let job_columns = [
        ("Job", Kind::Text),
        ("Quote no", Kind::Integer),
        ("Product", Kind::Text),
        ("Machine", Kind::Integer),
        ("Copies", Kind::Integer),
        ("Finished", Kind::Date),
    ];
    Case::new(
        "print-shop-jobs",
        Gate::SeveralTables,
        "en",
        "A print shop has customers, quotes and jobs. A job can come from one quote, and reprints have none.",
    )
    .file("customers.csv", text_file(&customer_lines, Encoding::Utf8))
    .file("quotes.csv", text_file(&quote_lines, Encoding::Utf8))
    .file("jobs.csv", text_file(&job_lines, Encoding::Utf8))
    .table(
        table("customers", &customer_columns)
            .key(&["Account"])
            .rows(customer_rows),
    )
    .table(
        table("quotes", &quote_columns)
            .also("Quote", Kind::Text)
            .key(&["Quote"])
            .relation("Account", "customers", "Account")
            .rows(quote_rows),
    )
    .table(
        table("jobs", &job_columns)
            .also("Quote no", Kind::Text)
            .also("Machine", Kind::Text)
            .key(&["Job"])
            .relation("Quote no", "quotes", "Quote")
            .rows(job_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn village_hall(random: &mut Random) -> Case {
    const DOORS: [&str; 12] = [
        "Front door",
        "Back door",
        "Kitchen",
        "Office",
        "Stage",
        "Cellar",
        "Garage",
        "Gate",
        "Boiler room",
        "Bar",
        "Loft",
        "Notice board",
    ];
    let mark = planted(random);
    // Every list has small numbers of its own, and none of them is a number of another list.
    let mut stock_sheet = vec![cells(&["No", "Item", "Quantity", "Cupboard"])];
    let mut stock_rows = Vec::new();
    for number in 1..=34_i64 {
        let item = format!(
            "{} {}",
            random.pick(&["Large", "Small", "Old", "Blue", "Steel"]),
            random.pick(&["plates", "cups", "trays", "jugs", "pans"])
        );
        let (units, cupboard) = (random.between(2, 90), random.between(1, 5));
        stock_sheet.push(vec![
            Cell::whole(number),
            item.as_str().into(),
            Cell::whole(units),
            Cell::whole(cupboard),
        ]);
        stock_rows.push(row![number, item, units, cupboard]);
    }
    let mut raffle_sheet = vec![cells(&["Ticket", "Buyer", "Sold on"])];
    let mut raffle_rows = Vec::new();
    for ticket in 1..=150_i64 {
        let buyer = name_en(random);
        let day = Day::new(2026, 6, 1).plus(random.between(0, 24));
        raffle_sheet.push(vec![
            Cell::whole(ticket),
            buyer.as_str().into(),
            date(day, "dd/mm/yyyy"),
        ]);
        raffle_rows.push(row![ticket, buyer, day]);
    }
    let mut key_sheet = vec![cells(&["Key", "Opens", "Holder", "Since"])];
    let mut key_rows = Vec::new();
    for (place, door) in DOORS.into_iter().enumerate() {
        let key = whole(place) + 1;
        let holder = if place == 5 {
            format!("Lee {mark}")
        } else {
            name_en(random)
        };
        let day = Day::new(2019, 5, 6).plus(random.between(0, 2_300));
        key_sheet.push(vec![
            Cell::whole(key),
            door.into(),
            holder.as_str().into(),
            date(day, "dd/mm/yyyy"),
        ]);
        key_rows.push(row![key, door, holder, day]);
    }
    let read = stock_rows.len() + raffle_rows.len() + key_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Kitchen", stock_sheet),
            Sheet::new("Raffle", raffle_sheet),
            Sheet::new("Keys", key_sheet),
        ],
        system_1904: false,
    };
    let stock_columns = [
        ("No", Kind::Integer),
        ("Item", Kind::Text),
        ("Quantity", Kind::Integer),
        ("Cupboard", Kind::Integer),
    ];
    let raffle_columns = [
        ("Ticket", Kind::Integer),
        ("Buyer", Kind::Text),
        ("Sold on", Kind::Date),
    ];
    let key_columns = [
        ("Key", Kind::Integer),
        ("Opens", Kind::Text),
        ("Holder", Kind::Text),
        ("Since", Kind::Date),
    ];
    Case::new(
        "village-hall-lists",
        Gate::SeveralTables,
        "en",
        "A village hall keeps three lists in one workbook. All of them have small numbers, and nothing is related.",
    )
    .file("hall.xlsx", xlsx::write(&workbook))
    .table(
        table("kitchen", &stock_columns)
            .also("No", Kind::Text)
            .also("Cupboard", Kind::Text)
            .key(&["No"])
            .rows(stock_rows),
    )
    .table(
        table("raffle", &raffle_columns)
            .also("Ticket", Kind::Text)
            .key(&["Ticket"])
            .rows(raffle_rows),
    )
    .table(
        table("keys", &key_columns)
            .also("Key", Kind::Text)
            .key(&["Key"])
            .rows(key_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn staff_list(random: &mut Random) -> Case {
    const FILE: &str = "plantilla.xlsx";
    const DEPARTMENTS: [(&str, &str, &str); 7] = [
        ("D10", "Dirección", "Segundo piso"),
        ("D15", "Contabilidad", "Segundo piso"),
        ("D20", "Ventas", "Planta baja"),
        ("D25", "Almacén", "Bodega"),
        ("D30", "Producción", "Nave 1"),
        ("D35", "Mantenimiento", "Bodega"),
        ("D40", "Recursos humanos", "Primer piso"),
    ];
    let mark = planted(random);
    let mut sheet_rows = vec![
        cells(&["Plantilla de personal"]),
        cells(&["Corte al 15 de enero de 2026"]),
        vec![],
        cells(&[
            "No. empleado",
            "Nombre",
            "Depto.",
            "Nombre del depto.",
            "Ubicación",
            "Puesto",
            "Ingreso",
            "Sueldo",
        ]),
    ];
    let mut staff_rows = Vec::new();
    for number in 0..64 {
        let id = format!("{:05}", 318 + number * 23);
        let person = persona(random, number);
        let name = if number == 37 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        // Every department has two people or more.
        let place = if number < DEPARTMENTS.len() * 2 {
            number % DEPARTMENTS.len()
        } else {
            random.index(DEPARTMENTS.len())
        };
        let (code, department, floor) = DEPARTMENTS[place];
        let job = random.pick(&["Auxiliar", "Analista", "Coordinador", "Jefe"]);
        let joined = Day::new(2012, 2, 1).plus(random.between(0, 4_900));
        let salary = random.between(920_000, 4_800_000);
        sheet_rows.push(vec![
            id.as_str().into(),
            name.as_str().into(),
            code.into(),
            department.into(),
            floor.into(),
            job.into(),
            date(joined, "dd/mm/yyyy"),
            Cell::cents(salary),
        ]);
        staff_rows.push(row![id, name, code, job, joined, Cents(salary)]);
    }
    let read = staff_rows.len();
    let department_rows = DEPARTMENTS
        .iter()
        .map(|(code, name, floor)| row![code, name, floor])
        .collect();
    let department_columns = [
        ("Depto.", Kind::Text),
        ("Nombre del depto.", Kind::Text),
        ("Ubicación", Kind::Text),
    ];
    let staff_columns = [
        ("No. empleado", Kind::Text),
        ("Nombre", Kind::Text),
        ("Depto.", Kind::Text),
        ("Puesto", Kind::Text),
        ("Ingreso", Kind::Date),
        ("Sueldo", Kind::Decimal),
    ];
    Case::new(
        "plantilla-de-personal",
        Gate::SeveralTables,
        "es",
        "La lista de empleados repite el nombre y el lugar de cada departamento, debajo de dos títulos.",
    )
    .file(FILE, one_sheet("Plantilla", sheet_rows))
    .table(
        table("departamentos", &department_columns)
            .key(&["Depto."])
            .rows(department_rows),
    )
    .table(
        table("empleados", &staff_columns)
            .key(&["No. empleado"])
            .relation("Depto.", "departamentos", "Depto.")
            .rows(staff_rows),
    )
    .counts(all_saved(read))
    .question(Question::HeaderRow {
        file: FILE.into(),
        row: 4,
    })
    .canaries([mark])
}

fn museum(random: &mut Random) -> Case {
    const OBJECTS: usize = 48;
    const BORROWERS: [(&str, &str, &str); 7] = [
        ("ASH", "Ashford Town Museum", "Ashford"),
        ("BRG", "Brinton Gallery", "Brinton"),
        ("CMH", "Carling Maritime House", "Carling"),
        ("CSC", "Carling School of Craft", "Carling"),
        ("DUN", "Dunmore Castle", "Dunmore"),
        ("MOB", "The Mobile Museum", "Brinton"),
        ("NRA", "North Road Archive", "Dunmore"),
    ];
    /// A borrower of two loans that nobody wrote in the list.
    const NEW: &str = "WEX";
    let mark = planted(random);
    // The number has the year of the gift and its position in that year: 1971.10 is not 1971.1.
    let numbers: Vec<String> = (0..OBJECTS)
        .map(|number| format!("{}.{}", 1962 + number, random.between(1, 60)))
        .collect();
    let mut object_sheet = vec![cells(&["Accession no", "Title", "Material", "Case"])];
    let mut object_rows = Vec::new();
    for (place, number) in numbers.iter().enumerate() {
        let title = if place == 29 {
            format!("Portrait of {mark}")
        } else {
            format!(
                "{} {}",
                random.pick(&["Carved", "Painted", "Broken", "Child's"]),
                random.pick(&["bowl", "chair", "clock", "whistle", "lamp"])
            )
        };
        let material = random.pick(&["Wood", "Brass", "Clay", "Glass"]);
        let shown_in = random.between(1, 12);
        object_sheet.push(vec![
            number.as_str().into(),
            title.as_str().into(),
            material.into(),
            Cell::whole(shown_in),
        ]);
        object_rows.push(row![number, title, material, shown_in]);
    }
    let mut borrower_sheet = vec![cells(&["Code", "Name", "Town"])];
    let mut borrower_rows = Vec::new();
    for (code, name, town) in BORROWERS {
        borrower_sheet.push(cells(&[code, name, town]));
        borrower_rows.push(row![code, name, town]);
    }
    let mut loan_sheet = vec![cells(&[
        "Loan",
        "Object",
        "Borrower",
        "Out",
        "Back",
        "Insured for",
    ])];
    let mut loan_rows = Vec::new();
    for number in 0..66 {
        let loan = format!("L{}", 507 + number);
        let object = &numbers[random.index(OBJECTS)];
        let borrower = if number % 40 == 22 {
            NEW
        } else {
            BORROWERS[random.index(BORROWERS.len())].0
        };
        let out = Day::new(2023, 2, 6).plus(whole(number) * 17);
        // The last loans are still away.
        let back = (number < 60).then(|| out.plus(random.between(20, 200)));
        let value = random.between(150, 9_000) * 1_000 + 50;
        loan_sheet.push(vec![
            loan.as_str().into(),
            object.as_str().into(),
            borrower.into(),
            date(out, "dd/mm/yyyy"),
            back.map_or(Cell::Empty, |day| date(day, "dd/mm/yyyy")),
            Cell::cents(value),
        ]);
        loan_rows.push(row![loan, object, borrower, out, back, Cents(value)]);
    }
    let read = object_rows.len() + borrower_rows.len() + loan_rows.len();
    // The person wants an entry for the new borrower. It does not come from a row of the file.
    borrower_rows.push(row![NEW, None::<String>, None::<String>]);
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Objects", object_sheet),
            Sheet::new("Borrowers", borrower_sheet),
            Sheet::new("Loans", loan_sheet),
        ],
        system_1904: false,
    };
    let object_columns = [
        ("Accession no", Kind::Text),
        ("Title", Kind::Text),
        ("Material", Kind::Text),
        ("Case", Kind::Integer),
    ];
    let borrower_columns = [
        ("Code", Kind::Text),
        ("Name", Kind::Text),
        ("Town", Kind::Text),
    ];
    let loan_columns = [
        ("Loan", Kind::Text),
        ("Object", Kind::Text),
        ("Borrower", Kind::Text),
        ("Out", Kind::Date),
        ("Back", Kind::Date),
        ("Insured for", Kind::Decimal),
    ];
    let mut case = Case::new(
        "museum-loans",
        Gate::SeveralTables,
        "en",
        "A small museum lends its objects. Their numbers look like decimals, and one borrower is not in the list.",
    )
    .file("collection.ods", ods::write(&workbook));
    for column in ["Accession no", "Object"] {
        case = case.question(Question::Identifier {
            column: column.into(),
            text: true,
        });
    }
    case.table(
        table("objects", &object_columns)
            .also("Case", Kind::Text)
            .key(&["Accession no"])
            .rows(object_rows),
    )
    .table(
        table("borrowers", &borrower_columns)
            .key(&["Code"])
            .rows(borrower_rows),
    )
    .table(
        table("loans", &loan_columns)
            .key(&["Loan"])
            .relation("Object", "objects", "Accession no")
            .relation("Borrower", "borrowers", "Code")
            .rows(loan_rows),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner {
        column: "Borrower".into(),
        choice: NoPartner::AddEntry,
    })
    .canaries([mark])
}

fn hardware_store(random: &mut Random) -> Case {
    const SUPPLIERS: [(&str, &str, i64); 6] = [
        ("PV02", "Aceros del Centro", 30),
        ("PV05", "Tornillos Lara", 15),
        ("PV06", "Pinturas Arcoíris", 30),
        ("PV09", "Eléctrica Sol", 45),
        ("PV11", "Maderas Roble", 15),
        ("PV14", "Tubos y Llaves", 60),
    ];
    const PRODUCTS: usize = 42;
    let mark = planted(random);
    let mut supplier_lines = vec![line!["Clave", "Razón social", "Días de crédito"]];
    let mut supplier_rows = Vec::new();
    for (code, name, days) in SUPPLIERS {
        supplier_lines.push(line![code, name, days]);
        supplier_rows.push(row![code, name, days]);
    }
    let mut product_lines = vec![line!["SKU", "Artículo", "Prov.", "Precio lista"]];
    let mut product_rows = Vec::new();
    let mut products = Vec::new();
    for number in 0..PRODUCTS {
        let (prefix, name) = [
            ("TOR", "Tornillo"),
            ("PIN", "Pintura"),
            ("CAB", "Cable"),
            ("TUB", "Tubo"),
            ("CLA", "Clavo"),
        ][number % 5];
        let code = format!("{prefix}-{:03}", 11 + number * 4);
        let name = if number == 23 {
            format!("{name} {mark}")
        } else {
            format!("{name} modelo {}", 11 + number * 4)
        };
        let supplier = SUPPLIERS[random.index(SUPPLIERS.len())].0;
        let price = random.between(250, 92_000);
        product_lines.push(line![code, name, supplier, money(price, '.', Some(','))]);
        product_rows.push(row![code, name, supplier, Cents(price)]);
        products.push((code, price));
    }
    let mut sale_files = Vec::new();
    let mut sale_rows = Vec::new();
    for (month, name) in [(1, "enero"), (2, "febrero")] {
        let mut lines = vec![line![
            "Ticket", "Fecha", "SKU", "Cantidad", "Precio", "Vendedor"
        ]];
        for number in 0..205 {
            let ticket = 61_022 + whole(sale_rows.len());
            let day = Day::new(2026, month, 2).plus(whole(number / 8));
            let (code, price) = &products[random.index(PRODUCTS)];
            // Four sales have a code that somebody wrote wrong.
            let known = number % 110 != 64;
            let shown = if known { code.as_str() } else { "TOR-1I" };
            let units = random.between(1, 24);
            // The seller can give a discount.
            let paid = price * random.between(88, 100) / 100;
            let seller = random.pick(&["Lupita", "Memo", "Nacho"]);
            lines.push(line![
                ticket,
                day.day_first(),
                shown,
                units,
                money(paid, '.', Some(',')),
                seller
            ]);
            sale_rows.push(row![
                ticket,
                day,
                known.then_some(code),
                units,
                Cents(paid),
                seller
            ]);
        }
        sale_files.push((
            format!("ventas {name}.csv"),
            text_file(&lines, Encoding::Windows1252),
        ));
    }
    let read = supplier_rows.len() + product_rows.len() + sale_rows.len();
    let supplier_columns = [
        ("Clave", Kind::Text),
        ("Razón social", Kind::Text),
        ("Días de crédito", Kind::Integer),
    ];
    let product_columns = [
        ("SKU", Kind::Text),
        ("Artículo", Kind::Text),
        ("Prov.", Kind::Text),
        ("Precio lista", Kind::Decimal),
    ];
    let sale_columns = [
        ("Ticket", Kind::Integer),
        ("Fecha", Kind::Date),
        ("SKU", Kind::Text),
        ("Cantidad", Kind::Integer),
        ("Precio", Kind::Decimal),
        ("Vendedor", Kind::Text),
    ];
    let mut case = Case::new(
        "ferreteria-enero-febrero",
        Gate::SeveralTables,
        "es",
        "Una ferretería tiene sus proveedores, sus artículos y un archivo de ventas por mes, con una clave mal escrita.",
    )
    .file(
        "proveedores.csv",
        text_file(&supplier_lines, Encoding::Windows1252),
    )
    .file(
        "articulos.csv",
        text_file(&product_lines, Encoding::Windows1252),
    );
    for (name, content) in sale_files {
        case = case.file(&name, content);
    }
    case.table(
        table("proveedores", &supplier_columns)
            .key(&["Clave"])
            .rows(supplier_rows),
    )
    .table(
        table("articulos", &product_columns)
            .key(&["SKU"])
            .relation("Prov.", "proveedores", "Clave")
            .rows(product_rows),
    )
    .table(
        table("ventas", &sale_columns)
            .also("Ticket", Kind::Text)
            .key(&["Ticket"])
            .relation("SKU", "articulos", "SKU")
            .rows(sale_rows),
    )
    .counts(all_saved(read))
    .question(Question::SameTable {
        file: "ventas febrero.csv".into(),
        with: Some("ventas enero.csv".into()),
    })
    .question(Question::NoPartner {
        column: "SKU".into(),
        choice: NoPartner::MakeEmpty,
    })
    .canaries([mark])
}

fn honey(random: &mut Random) -> Case {
    const PRODUCERS: usize = 24;
    const APIARIES: usize = 41;
    let mark = planted(random);
    let producer = |number: usize| 12 + whole(number) * 3;
    let apiary = |number: usize| format!("AP-{:03}", 7 + number * 6);
    let mut producer_sheet = vec![cells(&["Clave", "Productor", "Localidad", "Ingreso"])];
    let mut producer_rows = Vec::new();
    for number in 0..PRODUCERS {
        let person = persona(random, number);
        let name = if number == 13 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let place = random.pick(&["El Encino", "La Loma", "Los Pocitos", "Agua Fría"]);
        let joined = Day::new(2011, 3, 7).plus(random.between(0, 4_800));
        producer_sheet.push(vec![
            Cell::whole(producer(number)),
            name.as_str().into(),
            place.into(),
            date(joined, "dd/mm/yyyy"),
        ]);
        producer_rows.push(row![producer(number), name, place, joined]);
    }
    let mut apiary_sheet = vec![cells(&["Apiario", "Clave prod.", "Colmenas", "Floración"])];
    let mut apiary_rows = Vec::new();
    for number in 0..APIARIES {
        let owner = if number < PRODUCERS {
            producer(number)
        } else {
            producer(random.index(PRODUCERS))
        };
        // The numbers of hives are also numbers of producers.
        let hives = random.between(8, 60);
        let flower = random.pick(&["Mezquite", "Naranjo", "Multifloral"]);
        apiary_sheet.push(vec![
            apiary(number).into(),
            Cell::whole(owner),
            Cell::whole(hives),
            flower.into(),
        ]);
        apiary_rows.push(row![apiary(number), owner, hives, flower]);
    }
    let mut delivery_sheet = vec![cells(&[
        "Folio", "Fecha", "Apiario", "Tambos", "Kilos", "Humedad",
    ])];
    let mut delivery_rows = Vec::new();
    for number in 0..178 {
        let folio = format!("E-{:04}", 903 + number);
        let day = Day::new(2025, 10, 6).plus(whole(number / 3));
        let from = apiary(random.index(APIARIES));
        let drums = random.between(1, 5);
        let weight = drums * 29_000 + random.between(-900, 900);
        let humidity = random.between(165, 204) * 10;
        delivery_sheet.push(vec![
            folio.as_str().into(),
            date(day, "dd/mm/yyyy"),
            from.as_str().into(),
            Cell::whole(drums),
            Cell::cents(weight),
            Cell::cents(humidity),
        ]);
        delivery_rows.push(row![
            folio,
            day,
            from,
            drums,
            Cents(weight),
            Cents(humidity)
        ]);
    }
    let mut advance_lines = vec![line!["Recibo", "Fecha", "Productor", "Anticipo", "Forma"]];
    let mut advance_rows = Vec::new();
    let mut set_aside = 0;
    for number in 0..87 {
        let receipt = 2_204 + whole(number);
        let day = Day::new(2025, 10, 9).plus(whole(number));
        // Three receipts have the number of a producer who is not in the cooperative.
        let known = number % 30 != 17;
        let who = if known {
            producer(random.index(PRODUCERS))
        } else {
            140 + whole(number)
        };
        let amount = random.between(8, 160) * 5_000;
        let way = random.pick(&["Efectivo", "Cheque", "Transferencia"]);
        advance_lines.push(line![
            receipt,
            day.day_first(),
            who,
            money(amount, '.', Some(',')),
            way
        ]);
        if known {
            advance_rows.push(row![receipt, day, who, Cents(amount), way]);
        } else {
            set_aside += 1;
        }
    }
    let saved = producer_rows.len() + apiary_rows.len() + delivery_rows.len() + advance_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Entregas", delivery_sheet),
            Sheet::new("Productores", producer_sheet),
            Sheet::new("Apiarios", apiary_sheet),
        ],
        system_1904: false,
    };
    let producer_columns = [
        ("Clave", Kind::Integer),
        ("Productor", Kind::Text),
        ("Localidad", Kind::Text),
        ("Ingreso", Kind::Date),
    ];
    let apiary_columns = [
        ("Apiario", Kind::Text),
        ("Clave prod.", Kind::Integer),
        ("Colmenas", Kind::Integer),
        ("Floración", Kind::Text),
    ];
    let delivery_columns = [
        ("Folio", Kind::Text),
        ("Fecha", Kind::Date),
        ("Apiario", Kind::Text),
        ("Tambos", Kind::Integer),
        ("Kilos", Kind::Decimal),
        ("Humedad", Kind::Decimal),
    ];
    let advance_columns = [
        ("Recibo", Kind::Integer),
        ("Fecha", Kind::Date),
        ("Productor", Kind::Integer),
        ("Anticipo", Kind::Decimal),
        ("Forma", Kind::Text),
    ];
    Case::new(
        "cooperativa-de-miel",
        Gate::SeveralTables,
        "es",
        "Una cooperativa lleva sus productores, apiarios y entregas en un libro, y los anticipos en otro archivo.",
    )
    .file("cooperativa.xlsx", xlsx::write(&workbook))
    .file(
        "anticipos.csv",
        text_file(&advance_lines, Encoding::Windows1252),
    )
    .table(
        table("productores", &producer_columns)
            .also("Clave", Kind::Text)
            .key(&["Clave"])
            .rows(producer_rows),
    )
    .table(
        table("apiarios", &apiary_columns)
            .also("Clave prod.", Kind::Text)
            .key(&["Apiario"])
            .relation("Clave prod.", "productores", "Clave")
            .rows(apiary_rows),
    )
    .table(
        table("entregas", &delivery_columns)
            .key(&["Folio"])
            .relation("Apiario", "apiarios", "Apiario")
            .rows(delivery_rows),
    )
    .table(
        table("anticipos", &advance_columns)
            .also("Recibo", Kind::Text)
            .also("Productor", Kind::Text)
            .key(&["Recibo"])
            .relation("Productor", "productores", "Clave")
            .rows(advance_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::NoPartner {
        column: "Productor".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn public_works(random: &mut Random) -> Case {
    const FILE: &str = "estimaciones.xlsx";
    /// Each work with its neighbourhood and its contractor.
    const WORKS: [(&str, &str, &str); 9] = [
        ("Andador peatonal", "Las Palmas", "Constructora Tepeyac"),
        ("Barda de la primaria", "Centro", "Obras del Bajío"),
        ("Cancha techada", "El Roble", "Grupo Cimbra"),
        ("Drenaje pluvial", "San Isidro", "Constructora Tepeyac"),
        ("Guarniciones y banquetas", "La Joya", "Obras del Bajío"),
        ("Jardín central", "Centro", "Edificaciones Sáenz"),
        ("Pavimento", "El Roble", "Grupo Cimbra"),
        ("Red de agua potable", "Santa Cruz", "Edificaciones Sáenz"),
        ("Salón comunitario", "La Joya", "Constructora Tepeyac"),
    ];
    /// Each concept with its unit and its price in cents. The prices are even, so that a half unit is exact.
    const CONCEPTS: [(&str, &str, &str, i64); 16] = [
        ("PRE-01", "Limpieza y trazo", "m2", 1_854),
        ("PRE-02", "Demolición de concreto", "m3", 48_620),
        ("PRE-03", "Acarreo de escombro", "m3", 13_290),
        ("TER-01", "Excavación a mano", "m3", 26_548),
        ("TER-02", "Relleno compactado", "m3", 31_206),
        ("TER-03", "Plantilla de concreto pobre", "m2", 17_432),
        ("CIM-01", "Zapata corrida", "ml", 98_750),
        ("CIM-02", "Cadena de desplante", "ml", 42_318),
        ("ALB-01", "Muro de tabique", "m2", 39_864),
        ("ALB-02", "Castillo de concreto", "ml", 36_120),
        ("ALB-03", "Aplanado fino", "m2", 21_476),
        ("ALB-04", "Firme de concreto", "m2", 28_992),
        ("INS-01", "Tubo de PVC de 4 pulgadas", "ml", 18_534),
        ("INS-02", "Registro sanitario", "pza", 145_300),
        ("ACA-01", "Pintura vinílica", "m2", 9_648),
        ("ACA-02", "Limpieza final", "m2", 2_416),
    ];
    /// The work with another contractor in one row.
    const MISTYPED: usize = 4;
    let mark = planted(random);
    let code = |number: usize| format!("OP-2026-{:02}", number * 2 + 3);
    let names: Vec<String> = WORKS
        .iter()
        .enumerate()
        .map(|(number, (name, _, _))| {
            if number == 6 {
                format!("{name} de la calle {mark}")
            } else {
                (*name).to_owned()
            }
        })
        .collect();
    let mut sheet_rows = vec![
        cells(&["Dirección de Obras Públicas: estimaciones 2026"]),
        vec![],
        cells(&[
            "Obra",
            "Nombre de la obra",
            "Colonia",
            "Contratista",
            "Estimación",
            "Captura",
            "Concepto",
            "Descripción",
            "Unidad",
            "Cantidad",
            "P.U.",
            "Importe",
        ]),
    ];
    let mut entry_rows = Vec::new();
    let mut total = 0;
    for estimate in 0..3 {
        for (number, (_, area, contractor)) in WORKS.into_iter().enumerate() {
            // Five different concepts in each estimate. Every concept comes several times.
            for step in [0, 1, 4, 7, 10] {
                let place = (number * 5 + estimate * 3 + step) % CONCEPTS.len();
                let (concept, description, unit, price) = CONCEPTS[place];
                let day = Day::new(2026, 2, 16)
                    .plus(whole(estimate * 30 + number) + random.between(0, 6));
                let shown = if number == MISTYPED && estimate == 1 && step == 4 {
                    "Grupo Cimbra"
                } else {
                    contractor
                };
                // A piece is never a half.
                let halves = if unit == "pza" {
                    random.between(1, 9) * 2
                } else {
                    random.between(9, 420)
                };
                let amount = halves * price / 2;
                total += amount;
                sheet_rows.push(vec![
                    code(number).into(),
                    names[number].as_str().into(),
                    area.into(),
                    shown.into(),
                    Cell::whole(whole(estimate) + 1),
                    date(day, "dd/mm/yyyy"),
                    concept.into(),
                    description.into(),
                    unit.into(),
                    Cell::cents(halves * 50),
                    Cell::cents(price),
                    Cell::cents(amount),
                ]);
                entry_rows.push(row![
                    code(number),
                    whole(estimate) + 1,
                    day,
                    concept,
                    Cents(halves * 50),
                    Cents(amount)
                ]);
            }
        }
    }
    let mut total_row = cells(&["TOTAL", "", "", "", "", "", "", "", "", "", ""]);
    total_row.push(Cell::cents(total));
    sheet_rows.push(total_row);
    let work_rows = WORKS
        .iter()
        .enumerate()
        .map(|(number, (_, area, contractor))| row![code(number), names[number], area, contractor])
        .collect();
    let concept_rows = CONCEPTS
        .iter()
        .map(|(concept, description, unit, price)| row![concept, description, unit, Cents(*price)])
        .collect();
    let saved = entry_rows.len();
    let work_columns = [
        ("Obra", Kind::Text),
        ("Nombre de la obra", Kind::Text),
        ("Colonia", Kind::Text),
        ("Contratista", Kind::Text),
    ];
    let concept_columns = [
        ("Concepto", Kind::Text),
        ("Descripción", Kind::Text),
        ("Unidad", Kind::Text),
        ("P.U.", Kind::Decimal),
    ];
    let entry_columns = [
        ("Obra", Kind::Text),
        ("Estimación", Kind::Integer),
        ("Captura", Kind::Date),
        ("Concepto", Kind::Text),
        ("Cantidad", Kind::Decimal),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "estimaciones-de-obra",
        Gate::SeveralTables,
        "es",
        "Obras Públicas repite la obra y el concepto en cada renglón de sus estimaciones, y un renglón tiene otro contratista.",
    )
    .file(FILE, one_sheet("Estimaciones", sheet_rows))
    .table(
        table("obras", &work_columns)
            .key(&["Obra"])
            .rows(work_rows),
    )
    .table(
        table("conceptos", &concept_columns)
            .key(&["Concepto"])
            .rows(concept_rows),
    )
    .table(
        table("estimaciones", &entry_columns)
            .also("Estimación", Kind::Text)
            .key(&["Obra", "Estimación", "Concepto"])
            .relation("Obra", "obras", "Obra")
            .relation("Concepto", "conceptos", "Concepto")
            .rows(entry_rows),
    )
    .counts(some_removed(saved, 1))
    .question(Question::HeaderRow {
        file: FILE.into(),
        row: 3,
    })
    .question(Question::Exception {
        column: "Contratista".into(),
        key: code(MISTYPED),
        value: Some(WORKS[MISTYPED].2.into()),
    })
    .canaries([mark])
}

fn driving_lessons(random: &mut Random) -> Case {
    const INSTRUCTORS: [(i64, &str); 5] = [
        (318_442, "Gary Holt"),
        (327_905, "Nadia Pearce"),
        (341_268, "Steve Marsh"),
        (356_610, "Linda Croft"),
        (372_187, "Owen Blake"),
    ];
    /// Each car with its model and its gearbox. The last one is the spare car.
    const CARS: [(&str, &str, &str); 6] = [
        ("QX19 HTA", "Pico 1.2", "Manual"),
        ("QX21 KLE", "Pico 1.2", "Manual"),
        ("QX21 MRB", "Lumo", "Automatic"),
        ("QX22 DVN", "Tarn", "Manual"),
        ("QX23 PWS", "Lumo", "Automatic"),
        ("QX17 GCY", "Tarn", "Automatic"),
    ];
    const LEARNERS: usize = 31;
    /// The learner who changed the phone after the first lesson.
    const NEW_PHONE: usize = 12;
    const OLD_PHONE: &str = "07700 900871";
    let mark = planted(random);
    let learners: Vec<(String, String, String)> = (0..LEARNERS)
        .map(|number| {
            let name = if number == 20 {
                format!("Jo {mark}")
            } else {
                name_en(random)
            };
            let phone = format!("07700 900{:03}", 104 + number * 17);
            (format!("L{:04}", 231 + number * 2), name, phone)
        })
        .collect();
    let mut lines = vec![line![
        "Lesson",
        "Date",
        "Start",
        "Learner no",
        "Learner",
        "Mobile",
        "ADI no",
        "Instructor",
        "Car",
        "Model",
        "Gearbox",
        "Hours",
        "Charge",
        "Paid by"
    ]];
    let mut lesson_rows = Vec::new();
    for number in 0..236 {
        let lesson = 8_401 + whole(number);
        let day = Day::new(2026, 1, 5).plus(whole(number / 3));
        let start = format!(
            "{:02}:{}",
            9 + number % 3 * 3 + random.index(2),
            random.pick(&["00", "15", "30"])
        );
        // Every learner comes three times or more.
        let learner = if number < LEARNERS * 3 {
            number % LEARNERS
        } else {
            random.index(LEARNERS)
        };
        let (learner_no, name, phone) = &learners[learner];
        let shown_phone = if number == NEW_PHONE {
            OLD_PHONE
        } else {
            phone.as_str()
        };
        // A learner has a usual instructor, and an instructor has a usual car. On some days it is another one.
        let usual = learner % INSTRUCTORS.len();
        let place = if number % 7 == 3 {
            (usual + 1 + random.index(3)) % INSTRUCTORS.len()
        } else {
            usual
        };
        let (instructor_no, instructor) = INSTRUCTORS[place];
        let car = if number % 9 == 4 {
            number / 9 % CARS.len()
        } else {
            place
        };
        let (plate, model, gearbox) = CARS[car];
        let halves = random.between(2, 4);
        let price = if gearbox == "Manual" { 1_850 } else { 2_000 };
        let discount = if random.chance(20) { 500 } else { 0 };
        let charge = halves * price - discount;
        let paid_by = random.pick(&["Card", "Cash", "Transfer"]);
        lines.push(line![
            lesson,
            day.day_first(),
            start,
            learner_no,
            name,
            shown_phone,
            instructor_no,
            instructor,
            plate,
            model,
            gearbox,
            money(halves * 50, '.', None),
            money(charge, '.', None),
            paid_by
        ]);
        lesson_rows.push(row![
            lesson,
            day,
            format!("{start}:00"),
            learner_no,
            instructor_no,
            plate,
            Cents(halves * 50),
            Cents(charge),
            paid_by
        ]);
    }
    let read = lesson_rows.len();
    let learner_rows = learners
        .iter()
        .map(|(number, name, phone)| row![number, name, phone])
        .collect();
    let instructor_rows = INSTRUCTORS
        .iter()
        .map(|(number, name)| row![number, name])
        .collect();
    let car_rows = CARS
        .iter()
        .map(|(plate, model, gearbox)| row![plate, model, gearbox])
        .collect();
    let learner_columns = [
        ("Learner no", Kind::Text),
        ("Learner", Kind::Text),
        ("Mobile", Kind::Text),
    ];
    let instructor_columns = [("ADI no", Kind::Integer), ("Instructor", Kind::Text)];
    let car_columns = [
        ("Car", Kind::Text),
        ("Model", Kind::Text),
        ("Gearbox", Kind::Text),
    ];
    let lesson_columns = [
        ("Lesson", Kind::Integer),
        ("Date", Kind::Date),
        ("Start", Kind::Time),
        ("Learner no", Kind::Text),
        ("ADI no", Kind::Integer),
        ("Car", Kind::Text),
        ("Hours", Kind::Decimal),
        ("Charge", Kind::Decimal),
        ("Paid by", Kind::Text),
    ];
    Case::new(
        "driving-school-lessons",
        Gate::SeveralTables,
        "en",
        "A driving school exports its diary: the learner, the instructor and the car repeat in each lesson, and one learner has an old phone.",
    )
    .file("lessons.csv", text_file(&lines, Encoding::Utf8))
    .table(
        table("learners", &learner_columns)
            .key(&["Learner no"])
            .rows(learner_rows),
    )
    .table(
        table("instructors", &instructor_columns)
            .also("ADI no", Kind::Text)
            .key(&["ADI no"])
            .rows(instructor_rows),
    )
    .table(table("cars", &car_columns).key(&["Car"]).rows(car_rows))
    .table(
        table("lessons", &lesson_columns)
            .also("Lesson", Kind::Text)
            .also("ADI no", Kind::Text)
            .key(&["Lesson"])
            .relation("Learner no", "learners", "Learner no")
            .relation("ADI no", "instructors", "ADI no")
            .relation("Car", "cars", "Car")
            .rows(lesson_rows),
    )
    .counts(all_saved(read))
    .question(Question::Exception {
        column: "Mobile".into(),
        key: learners[NEW_PHONE].0.clone(),
        value: Some(learners[NEW_PHONE].2.clone()),
    })
    .canaries([mark])
}

fn science_fair(random: &mut Random) -> Case {
    const JUDGES: [(&str, &str, &str); 9] = [
        ("AK", "Anita Kerr", "Water company"),
        ("BW", "Ben Waters", "Retired teacher"),
        ("DF", "Donna Finch", "Hospital"),
        ("HT", "Hugh Tate", "Observatory"),
        ("JM", "Joan Mills", "Retired teacher"),
        ("LP", "Leo Price", "Hospital"),
        ("NR", "Nora Rush", "Botanic garden"),
        ("SV", "Sam Vale", "Engineering firm"),
        ("TY", "Tess York", "Water company"),
    ];
    const CAUSES: [&str; 7] = ["Light", "Salt", "Music", "Heat", "Soap", "Sugar", "Wind"];
    const EFFECTS: [&str; 7] = [
        "bean plants",
        "bread mould",
        "ice",
        "paper bridges",
        "rust",
        "snails",
        "yeast",
    ];
    const PROJECTS: usize = 46;
    let mark = planted(random);
    let mut judge_sheet = vec![cells(&["Initials", "Judge", "Works at"])];
    let mut judge_rows = Vec::new();
    for (initials, name, employer) in JUDGES {
        judge_sheet.push(cells(&[initials, name, employer]));
        judge_rows.push(row![initials, name, employer]);
    }
    let mut project_sheet = vec![cells(&["No", "Title", "Student", "School", "Category"])];
    let mut project_rows = Vec::new();
    let mut score_sheet = vec![cells(&[
        "Project", "Judge", "Method", "Results", "Display", "Comment",
    ])];
    let mut score_rows = Vec::new();
    for position in 0..PROJECTS {
        let number = whole(position) + 1;
        let title = format!(
            "{} and {}",
            CAUSES[position % CAUSES.len()],
            EFFECTS[position / CAUSES.len()]
        );
        let student = if position == 33 {
            format!("Ellie {mark}")
        } else {
            name_en(random)
        };
        let school = random.pick(&[
            "Elm Park Primary",
            "Holy Cross",
            "Ridgeway Middle",
            "St Anne's",
            "Weir Street",
        ]);
        let category = random.pick(&["Biology", "Chemistry", "Physics"]);
        project_sheet.push(vec![
            Cell::whole(number),
            title.as_str().into(),
            student.as_str().into(),
            school.into(),
            category.into(),
        ]);
        project_rows.push(row![number, title, student, school, category]);
        // Three different judges see each project.
        for step in [0, 2, 5] {
            let judge = JUDGES[(position + step) % JUDGES.len()].0;
            let (method, results, display) = (
                random.between(3, 10),
                random.between(2, 10),
                random.between(4, 10),
            );
            let comment = random.chance(25).then(|| {
                random.pick(&[
                    "Clear graphs",
                    "Good control",
                    "Too few trials",
                    "Well told",
                ])
            });
            score_sheet.push(vec![
                Cell::whole(number),
                judge.into(),
                Cell::whole(method),
                Cell::whole(results),
                Cell::whole(display),
                comment.map_or(Cell::Empty, Cell::from),
            ]);
            score_rows.push(row![number, judge, method, results, display, comment]);
        }
    }
    let read = judge_rows.len() + project_rows.len() + score_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Projects", project_sheet),
            Sheet::new("Judges", judge_sheet),
            Sheet::new("Scores", score_sheet),
        ],
        system_1904: false,
    };
    let judge_columns = [
        ("Initials", Kind::Text),
        ("Judge", Kind::Text),
        ("Works at", Kind::Text),
    ];
    let project_columns = [
        ("No", Kind::Integer),
        ("Title", Kind::Text),
        ("Student", Kind::Text),
        ("School", Kind::Text),
        ("Category", Kind::Text),
    ];
    let score_columns = [
        ("Project", Kind::Integer),
        ("Judge", Kind::Text),
        ("Method", Kind::Integer),
        ("Results", Kind::Integer),
        ("Display", Kind::Integer),
        ("Comment", Kind::Text),
    ];
    Case::new(
        "science-fair-scores",
        Gate::SeveralTables,
        "en",
        "The organizers of a science fair keep the projects, the judges and the scores in one workbook.",
    )
    .file("science fair.xlsx", xlsx::write(&workbook))
    .table(
        table("judges", &judge_columns)
            .key(&["Initials"])
            .rows(judge_rows),
    )
    .table(
        table("projects", &project_columns)
            .also("No", Kind::Text)
            .key(&["No"])
            .rows(project_rows),
    )
    .table(
        table("scores", &score_columns)
            .also("Project", Kind::Text)
            .key(&["Project", "Judge"])
            .relation("Project", "projects", "No")
            .relation("Judge", "judges", "Initials")
            .rows(score_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn churchyard(random: &mut Random) -> Case {
    const SECTIONS: [(&str, &str); 4] = [
        ("A", "Church side"),
        ("B", "Yew walk"),
        ("C", "Lower field"),
        ("D", "Garden of rest"),
    ];
    const PLOTS_OF_A_SECTION: usize = 30;
    /// Plots of an old section that is not in the list.
    const UNLISTED: [&str; 2] = ["E-01", "E-04"];
    const YEARS: [i64; 3] = [50, 75, 99];
    let mark = planted(random);
    let mut plot_lines = vec![line!["Plot", "Section", "Type", "Remarks"]];
    let mut plot_rows = Vec::new();
    let mut plots = Vec::new();
    for (letter, section) in SECTIONS {
        for number in 1..=PLOTS_OF_A_SECTION {
            let plot = format!("{letter}-{number:02}");
            let kind = random.pick(&["Ashes", "Double", "Single"]);
            let remarks = random
                .chance(15)
                .then(|| random.pick(&["Kerb broken", "Next to the path", "Stone leaning"]));
            plot_lines.push(line![plot, section, kind, remarks.unwrap_or_default()]);
            plot_rows.push(row![plot, section, kind, remarks]);
            plots.push(plot);
        }
    }
    let mut order: Vec<usize> = (0..plots.len()).collect();
    random.shuffle(&mut order);
    let mut deed_lines = vec![line![
        "Deed no", "Plot", "Holder", "Address", "Granted", "Years", "Fee"
    ]];
    let mut deed_rows = Vec::new();
    for number in 0..74 {
        let deed = 1_187 + whole(number);
        // The last deeds are for plots that went to another member of the family.
        let plot = &plots[order[number % 65]];
        let holder = name_en(random);
        let address = format!(
            "{} {}",
            random.between(1, 90),
            random.pick(&["Bell Lane", "Mill Cottages", "Priory Close", "West Street"])
        );
        let granted = Day::new(1971, 4, 6).plus(whole(number) * 265 + random.between(0, 200));
        let years = YEARS[random.index(YEARS.len())];
        let fee = random.between(8, 160) * 500;
        deed_lines.push(line![
            deed,
            plot,
            holder,
            address,
            granted.day_first(),
            years,
            money(fee, '.', None)
        ]);
        deed_rows.push(row![
            deed,
            plot,
            holder,
            address,
            granted,
            years,
            Cents(fee)
        ]);
    }
    let mut burial_lines = vec![line!["Entry", "Name", "Age", "Buried", "Plot", "Minister"]];
    let mut burial_rows = Vec::new();
    for number in 0..157 {
        let entry = 602 + whole(number);
        let name = if number == 88 {
            format!("Edith {mark}")
        } else {
            name_en(random)
        };
        let age = random.between(19, 101);
        let buried = Day::new(1968, 2, 13).plus(whole(number) * 134 + random.between(0, 120));
        // Nobody wrote the plot of some old burials.
        let plot = match number {
            4 | 31 => Some(UNLISTED[0]),
            17 => Some(UNLISTED[1]),
            9 | 26 | 40 => None,
            _ => Some(plots[random.index(plots.len())].as_str()),
        };
        let minister = random.pick(&["Rev. Archer", "Rev. Coombes", "Rev. Hale", "Rev. Lyle"]);
        burial_lines.push(line![
            entry,
            name,
            age,
            buried.day_first(),
            plot.unwrap_or_default(),
            minister
        ]);
        burial_rows.push(row![entry, name, age, buried, plot, minister]);
    }
    let read = plot_rows.len() + deed_rows.len() + burial_rows.len();
    // The person wants an entry for the old plots. It does not come from a row of the files.
    for plot in UNLISTED {
        plot_rows.push(row![plot, None::<String>, None::<String>, None::<String>]);
    }
    let plot_columns = [
        ("Plot", Kind::Text),
        ("Section", Kind::Text),
        ("Type", Kind::Text),
        ("Remarks", Kind::Text),
    ];
    let deed_columns = [
        ("Deed no", Kind::Integer),
        ("Plot", Kind::Text),
        ("Holder", Kind::Text),
        ("Address", Kind::Text),
        ("Granted", Kind::Date),
        ("Years", Kind::Integer),
        ("Fee", Kind::Decimal),
    ];
    let burial_columns = [
        ("Entry", Kind::Integer),
        ("Name", Kind::Text),
        ("Age", Kind::Integer),
        ("Buried", Kind::Date),
        ("Plot", Kind::Text),
        ("Minister", Kind::Text),
    ];
    Case::new(
        "churchyard-records",
        Gate::SeveralTables,
        "en",
        "A parish has lists of its plots, deeds and burials, and some old burials are in a section that is not in the list.",
    )
    .file("plots.csv", text_file(&plot_lines, Encoding::Utf8))
    .file("deeds.csv", text_file(&deed_lines, Encoding::Utf8))
    .file("burials.csv", text_file(&burial_lines, Encoding::Utf8))
    .table(
        table("plots", &plot_columns)
            .key(&["Plot"])
            .rows(plot_rows),
    )
    .table(
        table("deeds", &deed_columns)
            .also("Deed no", Kind::Text)
            .key(&["Deed no"])
            .relation("Plot", "plots", "Plot")
            .rows(deed_rows),
    )
    .table(
        table("burials", &burial_columns)
            .also("Entry", Kind::Text)
            .key(&["Entry"])
            .relation("Plot", "plots", "Plot")
            .rows(burial_rows),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner {
        column: "Plot".into(),
        choice: NoPartner::AddEntry,
    })
    .canaries([mark])
}

fn pawn_shop(random: &mut Random) -> Case {
    const CLIENTS: usize = 68;
    const TICKETS: usize = 132;
    let mark = planted(random);
    let client = |number: usize| 1_015 + whole(number) * 4;
    let ticket = |number: usize| format!("{:06}", 4_512 + number);
    let mut client_lines = vec![line!["No. cliente", "Nombre", "Teléfono", "Alta"]];
    let mut client_rows = Vec::new();
    for number in 0..CLIENTS {
        let person = persona(random, number);
        let name = if number == 51 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let since = Day::new(2019, 2, 4).plus(whole(number) * 35 + random.between(0, 30));
        client_lines.push(line![
            client(number),
            name,
            person.telefono,
            since.day_first()
        ]);
        client_rows.push(row![client(number), name, person.telefono, since]);
    }
    let mut ticket_sheet = vec![cells(&[
        "Boleta",
        "Fecha",
        "Cliente",
        "Prenda",
        "Avalúo",
        "Préstamo",
        "Vence",
    ])];
    let mut ticket_rows = Vec::new();
    for number in 0..TICKETS {
        let day = Day::new(2025, 11, 3).plus(whole(number / 2));
        let who = client(random.index(CLIENTS));
        let item = random.pick(&[
            "Anillo de oro",
            "Bicicleta",
            "Cadena de plata",
            "Consola de juegos",
            "Guitarra",
            "Laptop",
            "Taladro",
            "Televisión",
        ]);
        let value = random.between(8, 240) * 5_000;
        let loan = value / 100 * random.between(45, 70);
        let due = day.plus(random.between(1, 3) * 30);
        ticket_sheet.push(vec![
            ticket(number).into(),
            date(day, "dd/mm/yyyy"),
            Cell::whole(who),
            item.into(),
            Cell::cents(value),
            Cell::cents(loan),
            date(due, "dd/mm/yyyy"),
        ]);
        ticket_rows.push(row![
            ticket(number),
            day,
            who,
            item,
            Cents(value),
            Cents(loan),
            due
        ]);
    }
    let mut payment_lines = vec![line!["Recibo", "Fecha", "Boleta", "Concepto", "Importe"]];
    let mut payment_rows = Vec::new();
    let mut set_aside = 0;
    for number in 0..214 {
        let receipt = 30_118 + whole(number);
        let day = Day::new(2026, 1, 12).plus(whole(number / 5));
        // Three payments are for tickets of an older book, which nobody gave to the person.
        let known = number % 80 != 22;
        let shown = if known {
            ticket(random.index(TICKETS))
        } else {
            format!("{:06}", 3_906 + number)
        };
        let reason = random.pick(&["Abono", "Desempeño", "Refrendo"]);
        let amount = random.between(90, 4_800) * 100 + random.between(0, 1) * 50;
        payment_lines.push(line![
            receipt,
            day.day_first(),
            shown,
            reason,
            money(amount, '.', Some(','))
        ]);
        if known {
            payment_rows.push(row![receipt, day, shown, reason, Cents(amount)]);
        } else {
            set_aside += 1;
        }
    }
    let saved = client_rows.len() + ticket_rows.len() + payment_rows.len();
    let client_columns = [
        ("No. cliente", Kind::Integer),
        ("Nombre", Kind::Text),
        ("Teléfono", Kind::Text),
        ("Alta", Kind::Date),
    ];
    let ticket_columns = [
        ("Boleta", Kind::Text),
        ("Fecha", Kind::Date),
        ("Cliente", Kind::Integer),
        ("Prenda", Kind::Text),
        ("Avalúo", Kind::Decimal),
        ("Préstamo", Kind::Decimal),
        ("Vence", Kind::Date),
    ];
    let payment_columns = [
        ("Recibo", Kind::Integer),
        ("Fecha", Kind::Date),
        ("Boleta", Kind::Text),
        ("Concepto", Kind::Text),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "casa-de-empeno",
        Gate::SeveralTables,
        "es",
        "Una casa de empeño tiene sus clientes, sus boletas y sus pagos, y algunos pagos son de boletas anteriores.",
    )
    .file(
        "clientes.csv",
        text_file(&client_lines, Encoding::Windows1252),
    )
    .file("boletas.xlsx", one_sheet("Boletas", ticket_sheet))
    .file(
        "pagos.csv",
        text_file(&payment_lines, Encoding::Windows1252),
    )
    .table(
        table("clientes", &client_columns)
            .also("No. cliente", Kind::Text)
            .key(&["No. cliente"])
            .rows(client_rows),
    )
    .table(
        table("boletas", &ticket_columns)
            .also("Cliente", Kind::Text)
            .key(&["Boleta"])
            .relation("Cliente", "clientes", "No. cliente")
            .rows(ticket_rows),
    )
    .table(
        table("pagos", &payment_columns)
            .also("Recibo", Kind::Text)
            .key(&["Recibo"])
            .relation("Boleta", "boletas", "Boleta")
            .rows(payment_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::Identifier {
        column: "Teléfono".into(),
        text: true,
    })
    .question(Question::Identifier {
        column: "Boleta".into(),
        text: true,
    })
    .question(Question::NoPartner {
        column: "Boleta".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn nursery(random: &mut Random) -> Case {
    const SPECIES: [(&str, &str, &str, &str); 13] = [
        ("AHU", "Ahuehuete", "Taxodium mucronatum", "Ribera"),
        ("CAP", "Capulín", "Prunus serotina", "Fruto"),
        ("COL", "Colorín", "Erythrina coralloides", "Ornato"),
        ("ENC", "Encino", "Quercus rugosa", "Bosque"),
        ("FRE", "Fresno", "Fraxinus uhdei", "Sombra"),
        ("GUA", "Guaje", "Leucaena leucocephala", "Cerca viva"),
        ("HUI", "Huizache", "Vachellia farnesiana", "Suelo"),
        ("JAC", "Jacaranda", "Jacaranda mimosifolia", "Ornato"),
        ("MEZ", "Mezquite", "Prosopis laevigata", "Suelo"),
        ("PIN", "Pino", "Pinus montezumae", "Bosque"),
        ("PIR", "Pirul", "Schinus molle", "Sombra"),
        ("TEJ", "Tejocote", "Crataegus mexicana", "Fruto"),
        ("TEP", "Tepozán", "Buddleja cordata", "Suelo"),
    ];
    let mark = planted(random);
    let mut species_sheet = vec![cells(&[
        "Clave",
        "Nombre común",
        "Nombre científico",
        "Uso",
    ])];
    let mut species_rows = Vec::new();
    let mut lots: Vec<(&str, i64)> = Vec::new();
    for (number, (code, name, latin, purpose)) in SPECIES.into_iter().enumerate() {
        species_sheet.push(cells(&[code, name, latin, purpose]));
        species_rows.push(row![code, name, latin, purpose]);
        // The lots of each species start again from 1. The first species has the most.
        let last = if number == 0 { 6 } else { random.between(2, 5) };
        lots.extend((1..=last).map(|lot| (code, lot)));
    }
    let mut lot_sheet = vec![cells(&[
        "Especie",
        "Lote",
        "Siembra",
        "Semillas",
        "Germinadas",
    ])];
    let mut lot_rows = Vec::new();
    for &(code, lot) in &lots {
        let sown = Day::new(2024, 9, 2).plus(lot * 60 + random.between(0, 40));
        let seeds = random.between(16, 60) * 25;
        let sprouted = seeds * random.between(55, 92) / 100;
        lot_sheet.push(vec![
            code.into(),
            Cell::whole(lot),
            date(sown, "dd/mm/yyyy"),
            Cell::whole(seeds),
            Cell::whole(sprouted),
        ]);
        lot_rows.push(row![code, lot, sown, seeds, sprouted]);
    }
    let mut delivery_sheet = vec![cells(&[
        "Vale",
        "Fecha",
        "Especie",
        "Lote",
        "Plantas",
        "Entregado a",
    ])];
    let mut delivery_rows = Vec::new();
    for number in 0..164 {
        let voucher = format!("V-{:03}", 1 + number);
        let day = Day::new(2026, 1, 19).plus(whole(number / 2));
        let (code, lot) = lots[random.index(lots.len())];
        let plants = random.between(1, 12) * 5;
        let receiver = match number {
            73 => format!("Ejido {mark}"),
            _ if number % 4 == 1 => random
                .pick(&["Escuela primaria", "Ejido La Cañada", "Parque municipal"])
                .to_owned(),
            _ => persona(random, number).completo(),
        };
        delivery_sheet.push(vec![
            voucher.as_str().into(),
            date(day, "dd/mm/yyyy"),
            code.into(),
            Cell::whole(lot),
            Cell::whole(plants),
            receiver.as_str().into(),
        ]);
        delivery_rows.push(row![voucher, day, code, lot, plants, receiver]);
    }
    let read = species_rows.len() + lot_rows.len() + delivery_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Especies", species_sheet),
            Sheet::new("Lotes", lot_sheet),
            Sheet::new("Entregas", delivery_sheet),
        ],
        system_1904: false,
    };
    let species_columns = [
        ("Clave", Kind::Text),
        ("Nombre común", Kind::Text),
        ("Nombre científico", Kind::Text),
        ("Uso", Kind::Text),
    ];
    let lot_columns = [
        ("Especie", Kind::Text),
        ("Lote", Kind::Integer),
        ("Siembra", Kind::Date),
        ("Semillas", Kind::Integer),
        ("Germinadas", Kind::Integer),
    ];
    let delivery_columns = [
        ("Vale", Kind::Text),
        ("Fecha", Kind::Date),
        ("Especie", Kind::Text),
        ("Lote", Kind::Integer),
        ("Plantas", Kind::Integer),
        ("Entregado a", Kind::Text),
    ];
    let mut deliveries = table("entregas", &delivery_columns)
        .also("Lote", Kind::Text)
        .key(&["Vale"])
        .rows(delivery_rows);
    // The number of a lot only has a meaning together with its species.
    let both = vec!["Especie".to_owned(), "Lote".to_owned()];
    deliveries.relations.push(Relation {
        columns: both.clone(),
        to_table: "lotes".into(),
        to_columns: both,
    });
    Case::new(
        "vivero-comunitario",
        Gate::SeveralTables,
        "es",
        "Un vivero numera los lotes de cada especie desde el 1, y cada entrega dice la especie y el lote.",
    )
    .file("vivero.ods", ods::write(&workbook))
    .table(
        table("especies", &species_columns)
            .key(&["Clave"])
            .rows(species_rows),
    )
    .table(
        table("lotes", &lot_columns)
            .also("Lote", Kind::Text)
            .key(&["Especie", "Lote"])
            .relation("Especie", "especies", "Clave")
            .rows(lot_rows),
    )
    .table(deliveries)
    .counts(all_saved(read))
    .canaries([mark])
}
