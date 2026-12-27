//! Files that become several tables with keys and relations.

use super::{DOS, cells, date, float, name_en, whole};
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Counts, Gate, Kind, NoPartner, Question};
use crate::words::{CIUDADES, Day, PRODUCTOS, Persona, money, persona};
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
    ("swimming-gala", gala),
    ("boiler-services", boilers),
    ("translation-jobs", translations),
    ("analisis-de-suelo", soil),
    ("radio-comunitaria", radio),
    ("estimaciones-de-obra", public_works),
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

fn gala(random: &mut Random) -> Case {
    const CLUBS: [(&str, &str); 5] = [
        ("ASH", "Ashford Dolphins"),
        ("BRK", "Brook Lane Swimmers"),
        ("KNG", "Kingsmead Otters"),
        ("RIV", "Riverside Juniors"),
        ("WTN", "Weston Marlins"),
    ];
    /// Each event with its session and its fastest possible time in hundredths of a second.
    const EVENTS: [(&str, &str, i64); 10] = [
        ("50 m Freestyle", "Morning", 2_810),
        ("50 m Backstroke", "Morning", 3_240),
        ("100 m Breaststroke", "Morning", 7_650),
        ("50 m Butterfly", "Morning", 3_020),
        ("100 m Freestyle", "Morning", 6_180),
        ("50 m Breaststroke", "Afternoon", 3_590),
        ("100 m Backstroke", "Afternoon", 6_940),
        ("100 m Butterfly", "Afternoon", 6_710),
        ("100 m Medley", "Afternoon", 7_030),
        ("200 m Freestyle", "Afternoon", 13_260),
    ];
    const SWIMMERS: usize = 48;
    let mark = planted(random);
    let swimmers: Vec<(i64, String, i64, usize)> = (0..SWIMMERS)
        .map(|number| {
            let name = if number == 17 {
                format!("Robin {mark}")
            } else {
                name_en(random)
            };
            // Every club has a swimmer.
            let club = if number < CLUBS.len() {
                number
            } else {
                random.index(CLUBS.len())
            };
            let born = random.between(2009, 2015);
            (104 + whole(number) * 3, name, born, club)
        })
        .collect();
    let mut lines = vec![line![
        "Event no",
        "Event",
        "Session",
        "Heat",
        "Swimmer no",
        "Name",
        "Born",
        "Club",
        "Club name",
        "Time (s)",
        "Place",
        "Status"
    ]];
    let mut results = Vec::new();
    for (number, (event, session, fastest)) in EVENTS.into_iter().enumerate() {
        let event_number = 101 + whole(number);
        // Every swimmer is in three events.
        let mut entries: Vec<usize> = (0..SWIMMERS)
            .filter(|swimmer| [0, 3, 7].contains(&((number + SWIMMERS * 10 - swimmer) % 10)))
            .collect();
        random.shuffle(&mut entries);
        let mut time = fastest;
        for (position, &swimmer) in entries.iter().enumerate() {
            let (swimmer_number, name, born, club) = &swimmers[swimmer];
            let (club, club_name) = CLUBS[*club];
            let heat = random.between(1, 3);
            time += random.between(4, 130);
            let status = match number % 4 {
                1 if position + 1 == entries.len() => Some("DQ"),
                2 if position + 1 == entries.len() => Some("DNS"),
                _ => None,
            };
            let finished = status.is_none().then_some((time, whole(position) + 1));
            let (shown_time, shown_place) = finished
                .map(|(time, place)| (money(time, '.', None), place.to_string()))
                .unwrap_or_default();
            lines.push(line![
                event_number,
                event,
                session,
                heat,
                swimmer_number,
                name,
                born,
                club,
                club_name,
                shown_time,
                shown_place,
                status.unwrap_or_default()
            ]);
            results.push(row![
                event_number,
                heat,
                swimmer_number,
                finished.map(|(time, _)| Cents(time)),
                finished.map(|(_, place)| place),
                status
            ]);
        }
    }
    let club_rows = CLUBS.iter().map(|(club, name)| row![club, name]).collect();
    let event_rows = EVENTS
        .iter()
        .enumerate()
        .map(|(number, (event, session, _))| row![101 + whole(number), event, session])
        .collect();
    let swimmer_rows = swimmers
        .iter()
        .map(|(number, name, born, club)| row![number, name, born, CLUBS[*club].0])
        .collect();
    let read = results.len();
    let event_columns = [
        ("Event no", Kind::Integer),
        ("Event", Kind::Text),
        ("Session", Kind::Text),
    ];
    let swimmer_columns = [
        ("Swimmer no", Kind::Integer),
        ("Name", Kind::Text),
        ("Born", Kind::Integer),
        ("Club", Kind::Text),
    ];
    let result_columns = [
        ("Event no", Kind::Integer),
        ("Heat", Kind::Integer),
        ("Swimmer no", Kind::Integer),
        ("Time (s)", Kind::Decimal),
        ("Place", Kind::Integer),
        ("Status", Kind::Text),
    ];
    Case::new(
        "swimming-gala",
        Gate::SeveralTables,
        "en",
        "The results of a swimming gala repeat the event, the swimmer and the club in each line.",
    )
    .file("gala results.csv", text_file(&lines, Encoding::Utf8Mark))
    .table(
        table("clubs", &[("Club", Kind::Text), ("Club name", Kind::Text)])
            .key(&["Club"])
            .rows(club_rows),
    )
    .table(
        table("events", &event_columns)
            .also("Event no", Kind::Text)
            .key(&["Event no"])
            .rows(event_rows),
    )
    .table(
        table("swimmers", &swimmer_columns)
            .also("Swimmer no", Kind::Text)
            .key(&["Swimmer no"])
            .relation("Club", "clubs", "Club")
            .rows(swimmer_rows),
    )
    .table(
        table("results", &result_columns)
            .also("Event no", Kind::Text)
            .also("Heat", Kind::Text)
            .also("Swimmer no", Kind::Text)
            .key(&["Event no", "Swimmer no"])
            .relation("Event no", "events", "Event no")
            .relation("Swimmer no", "swimmers", "Swimmer no")
            .rows(results),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn boilers(random: &mut Random) -> Case {
    const CUSTOMERS: usize = 64;
    const BOILERS: usize = 78;
    const POWERS: [i64; 4] = [24, 28, 30, 35];
    /// Two boilers that were serviced and are not in the register.
    const UNLISTED: [&str; 2] = ["1538900113", "1907900871"];
    let mark = planted(random);
    let mut customer_lines = vec![line!["Account", "Customer", "Address", "Postcode", "Phone"]];
    let mut customer_rows = Vec::new();
    let mut accounts = Vec::new();
    for number in 0..CUSTOMERS {
        let name = if number == 41 {
            format!("Pat {mark}")
        } else {
            name_en(random)
        };
        let family = name.rsplit(' ').next().unwrap_or_default();
        let letters: String = family
            .chars()
            .filter(char::is_ascii_alphabetic)
            .take(4)
            .collect();
        let account = format!("{}{:03}", letters.to_uppercase(), 8 + number * 3);
        let street = random.pick(&["Alder Road", "Station Street", "Hill View", "The Crescent"]);
        let address = format!("{} {street}", random.between(1, 140));
        let postcode = format!(
            "QX{} {}{}",
            random.between(1, 9),
            random.between(1, 9),
            random.pick(&["AB", "DH", "LN", "PT"])
        );
        let phone = format!("01632 960{:03}", 100 + number * 11);
        customer_lines.push(line![account, name, address, postcode, phone]);
        customer_rows.push(row![account, name, address, postcode, phone]);
        accounts.push(account);
    }
    let mut boiler_lines = vec![line!["Serial no", "Account", "Make", "kW", "Installed"]];
    let mut boiler_rows = Vec::new();
    let mut serials = Vec::new();
    for number in 0..BOILERS {
        let owner = if number < CUSTOMERS {
            number
        } else {
            random.index(CUSTOMERS)
        };
        let installed = Day::new(2008, 3, 3).plus(whole(number * 74));
        // The year and the week of the factory, and then a number.
        let serial = format!(
            "{:02}{:02}{:06}",
            installed.year - 2000,
            random.between(1, 52),
            4_019 + number * 137
        );
        let make = random.pick(&["Calor", "Heatwell", "Norburn", "Tharm"]);
        let power = POWERS[random.index(POWERS.len())];
        boiler_lines.push(line![
            serial,
            accounts[owner],
            make,
            power,
            installed.day_first()
        ]);
        boiler_rows.push(row![serial, accounts[owner], make, power, installed]);
        serials.push(serial);
    }
    let mut visits: Vec<(Day, String)> = Vec::new();
    for number in 0..BOILERS + UNLISTED.len() {
        let (serial, times) = if number < BOILERS {
            (serials[number].clone(), random.between(1, 3))
        } else {
            (UNLISTED[number - BOILERS].to_owned(), 2)
        };
        let mut day = Day::new(2024, 1, 8).plus(random.between(0, 300));
        for _ in 0..times {
            visits.push((day, serial.clone()));
            day = day.plus(180 + random.between(0, 40));
        }
    }
    visits.sort();
    let mut visit_lines = vec![line![
        "Serial no",
        "Date",
        "Engineer",
        "Pressure (bar)",
        "Passed",
        "Fee",
        "Comment"
    ]];
    let mut visit_rows = Vec::new();
    for (position, (day, serial)) in visits.iter().enumerate() {
        let engineer = random.pick(&["Dave", "Mo", "Sheila", "Tom P"]);
        let pressure = random.between(80, 210);
        let passed = position % 40 != 9 && !random.chance(8);
        let fee = 8_500 + random.between(0, 6) * 1_250;
        let comment = random.chance(30).then(|| {
            random.pick(&[
                "Filter changed",
                "New valve",
                "Flue cleaned",
                "Dog in garden",
            ])
        });
        visit_lines.push(line![
            serial,
            day.day_first(),
            engineer,
            money(pressure, '.', None),
            if passed { "Y" } else { "N" },
            money(fee, '.', None),
            comment.unwrap_or_default()
        ]);
        visit_rows.push(row![
            serial,
            day,
            engineer,
            Cents(pressure),
            passed,
            Cents(fee),
            comment
        ]);
    }
    let read = customer_rows.len() + boiler_rows.len() + visit_rows.len();
    // The person wants an entry for these boilers. It does not come from a row of the files.
    for serial in UNLISTED {
        boiler_rows.push(row![
            serial,
            None::<String>,
            None::<String>,
            None::<i64>,
            None::<Day>
        ]);
    }
    let customer_columns = [
        ("Account", Kind::Text),
        ("Customer", Kind::Text),
        ("Address", Kind::Text),
        ("Postcode", Kind::Text),
        ("Phone", Kind::Text),
    ];
    let boiler_columns = [
        ("Serial no", Kind::Text),
        ("Account", Kind::Text),
        ("Make", Kind::Text),
        ("kW", Kind::Integer),
        ("Installed", Kind::Date),
    ];
    let visit_columns = [
        ("Serial no", Kind::Text),
        ("Date", Kind::Date),
        ("Engineer", Kind::Text),
        ("Pressure (bar)", Kind::Decimal),
        ("Passed", Kind::Boolean),
        ("Fee", Kind::Decimal),
        ("Comment", Kind::Text),
    ];
    Case::new(
        "boiler-services",
        Gate::SeveralTables,
        "en",
        "A heating company has its customers, their boilers and the services, and two boilers are not in the register.",
    )
    .file("customers.csv", text_file(&customer_lines, Encoding::Utf8))
    .file("boilers.csv", text_file(&boiler_lines, Encoding::Utf8))
    .file("services.csv", text_file(&visit_lines, Encoding::Utf8))
    .table(
        table("customers", &customer_columns)
            .key(&["Account"])
            .rows(customer_rows),
    )
    .table(
        table("boilers", &boiler_columns)
            .key(&["Serial no"])
            .relation("Account", "customers", "Account")
            .rows(boiler_rows),
    )
    .table(
        table("services", &visit_columns)
            .key(&["Serial no", "Date"])
            .relation("Serial no", "boilers", "Serial no")
            .rows(visit_rows),
    )
    .counts(all_saved(read))
    .question(Question::Identifier {
        column: "Serial no".into(),
        text: true,
    })
    .question(Question::YesNo {
        column: "Passed".into(),
        yes: Some("Y".into()),
    })
    .question(Question::NoPartner {
        column: "Serial no".into(),
        choice: NoPartner::AddEntry,
    })
    .canaries([mark])
}

fn translations(random: &mut Random) -> Case {
    const LANGUAGES: [(&str, &str); 10] = [
        ("ar", "Arabic"),
        ("de", "German"),
        ("en", "English"),
        ("es", "Spanish"),
        ("fr", "French"),
        ("it", "Italian"),
        ("nl", "Dutch"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("ro", "Romanian"),
    ];
    const TRANSLATORS: usize = 14;
    let mark = planted(random);
    let mut language_sheet = vec![cells(&["Code", "Language"])];
    let mut language_rows = Vec::new();
    for (code, language) in LANGUAGES {
        language_sheet.push(cells(&[code, language]));
        language_rows.push(row![code, language]);
    }
    let mut translator_sheet = vec![cells(&["Email", "Name", "Native", "Rate per word"])];
    let mut translator_rows = Vec::new();
    let mut emails = Vec::new();
    for number in 0..TRANSLATORS {
        let name = name_en(random);
        let user = name.to_lowercase().replace(' ', ".").replace('\'', "");
        let email = format!("{user}{}@example.com", number + 1);
        let native = LANGUAGES[random.index(LANGUAGES.len())].0;
        let rate = random.between(7, 16);
        translator_sheet.push(vec![
            email.as_str().into(),
            name.as_str().into(),
            native.into(),
            Cell::cents(rate),
        ]);
        translator_rows.push(row![email, name, native, Cents(rate)]);
        emails.push(email);
    }
    let mut job_sheet = vec![cells(&[
        "Job no",
        "Received",
        "Client",
        "From",
        "To",
        "Words",
        "Translator",
        "Due",
    ])];
    let mut job_rows = Vec::new();
    let mut invoice_sheet = vec![cells(&["Invoice", "Job", "Date", "Amount", "Paid on"])];
    let mut invoice_rows = Vec::new();
    for number in 0..96 {
        let job = format!("J26-{:03}", number + 1);
        let received = Day::new(2026, 1, 5).plus(whole(number * 3 / 2));
        let due = received.plus(random.between(3, 14));
        let client = if number == 26 {
            format!("{mark} Ltd")
        } else {
            random
                .pick(&[
                    "Bright Legal",
                    "City Museum",
                    "Fenwick Pumps",
                    "Green Harbour",
                    "Oak Clinic",
                    "Sunny Travel",
                ])
                .to_owned()
        };
        let from = random.index(LANGUAGES.len());
        let to = (from + 1 + random.index(LANGUAGES.len() - 1)) % LANGUAGES.len();
        let (from, to) = (LANGUAGES[from].0, LANGUAGES[to].0);
        let words = random.between(180, 9_400);
        // The office does some jobs itself.
        let translator = (number % 13 != 4).then(|| emails[random.index(TRANSLATORS)].as_str());
        job_sheet.push(vec![
            job.as_str().into(),
            date(received, "dd/mm/yyyy"),
            client.as_str().into(),
            from.into(),
            to.into(),
            Cell::whole(words),
            translator.map_or(Cell::Empty, Cell::from),
            date(due, "dd/mm/yyyy"),
        ]);
        job_rows.push(row![
            job, received, client, from, to, words, translator, due
        ]);
        // Some jobs have no invoice yet, and some have two.
        let invoices = match number {
            _ if number % 9 == 7 => 0,
            _ if number % 8 == 3 => 2,
            _ => 1,
        };
        for part in 0..invoices {
            let invoice = format!("INV-{:04}", 311 + invoice_rows.len());
            let day = due.plus(part * 14 + random.between(0, 4));
            let amount = words * random.between(11, 19) + 2_500;
            let paid = random.chance(80).then(|| day.plus(random.between(4, 40)));
            invoice_sheet.push(vec![
                invoice.as_str().into(),
                job.as_str().into(),
                date(day, "dd/mm/yyyy"),
                Cell::cents(amount),
                paid.map_or(Cell::Empty, |paid| date(paid, "dd/mm/yyyy")),
            ]);
            invoice_rows.push(row![invoice, job, day, Cents(amount), paid]);
        }
    }
    let read = language_rows.len() + translator_rows.len() + job_rows.len() + invoice_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Jobs", job_sheet),
            Sheet::new("Invoices", invoice_sheet),
            Sheet::new("Translators", translator_sheet),
            Sheet::new("Languages", language_sheet),
        ],
        system_1904: false,
    };
    let translator_columns = [
        ("Email", Kind::Text),
        ("Name", Kind::Text),
        ("Native", Kind::Text),
        ("Rate per word", Kind::Decimal),
    ];
    let job_columns = [
        ("Job no", Kind::Text),
        ("Received", Kind::Date),
        ("Client", Kind::Text),
        ("From", Kind::Text),
        ("To", Kind::Text),
        ("Words", Kind::Integer),
        ("Translator", Kind::Text),
        ("Due", Kind::Date),
    ];
    let invoice_columns = [
        ("Invoice", Kind::Text),
        ("Job", Kind::Text),
        ("Date", Kind::Date),
        ("Amount", Kind::Decimal),
        ("Paid on", Kind::Date),
    ];
    Case::new(
        "translation-jobs",
        Gate::SeveralTables,
        "en",
        "A translation agency keeps its jobs, invoices, translators and languages in one workbook.",
    )
    .file("agency.xlsx", xlsx::write(&workbook))
    .table(
        table(
            "languages",
            &[("Code", Kind::Text), ("Language", Kind::Text)],
        )
        .key(&["Code"])
        .rows(language_rows),
    )
    .table(
        table("translators", &translator_columns)
            .key(&["Email"])
            .relation("Native", "languages", "Code")
            .rows(translator_rows),
    )
    .table(
        table("jobs", &job_columns)
            .key(&["Job no"])
            .relation("From", "languages", "Code")
            .relation("To", "languages", "Code")
            .relation("Translator", "translators", "Email")
            .rows(job_rows),
    )
    .table(
        table("invoices", &invoice_columns)
            .key(&["Invoice"])
            .relation("Job", "jobs", "Job no")
            .rows(invoice_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn soil(random: &mut Random) -> Case {
    /// Each test with its unit, and its lowest and highest value in hundredths.
    const TESTS: [(&str, &str, Option<&str>, i64, i64); 8] = [
        ("PH", "pH en agua", None, 550, 860),
        ("CE", "Conductividad eléctrica", Some("dS/m"), 12, 340),
        ("MO", "Materia orgánica", Some("%"), 80, 420),
        ("P", "Fósforo Olsen", Some("mg/kg"), 400, 6_200),
        ("K", "Potasio asimilable", Some("mg/kg"), 9_000, 42_000),
        ("N", "Nitrógeno total", Some("%"), 6, 38),
        ("CAL", "Caliza activa", Some("%"), 50, 1_900),
        ("ARC", "Arcilla", Some("%"), 800, 5_200),
    ];
    /// The tests of the cheap package: the first ones of the list.
    const BASIC: usize = 5;
    const SAMPLES: usize = 57;
    /// Samples of the last year. They are not in the list of this year.
    const OLD: [&str; 2] = ["S25-0388", "S25-0391"];
    let mark = planted(random);
    let mut test_lines = vec![line!["Clave", "Parámetro", "Unidad"]];
    let mut test_rows = Vec::new();
    for (code, name, unit, _, _) in TESTS {
        test_lines.push(line![code, name, unit.unwrap_or_default()]);
        test_rows.push(row![code, name, unit]);
    }
    let mut growers: Vec<String> = (0..19)
        .map(|number| persona(random, number).completo())
        .collect();
    growers[6] = format!("Finca {mark}");
    let mut sample_lines = vec![line![
        "Muestra",
        "Recibida",
        "Cliente",
        "Parcela",
        "Cultivo",
        "Profundidad"
    ]];
    let mut sample_rows = Vec::new();
    // Each sample with its number of tests. The old ones only have the cheap package.
    let mut packages: Vec<(String, usize)> =
        OLD.iter().map(|&old| (old.to_owned(), BASIC)).collect();
    for number in 0..SAMPLES {
        let sample = format!("S26-{:04}", 31 + number * 4);
        let received = Day::new(2026, 1, 12).plus(whole(number * 2) + random.between(0, 1));
        let grower = if number < growers.len() {
            &growers[number]
        } else {
            &growers[random.index(growers.len())]
        };
        let plot = format!(
            "Pol. {} parc. {}",
            random.between(1, 24),
            random.between(3, 310)
        );
        let crop = random.pick(&["Olivar", "Viñedo", "Trigo", "Almendro", "Cebada"]);
        let depth = random.pick(&["0-20 cm", "0-30 cm", "30-60 cm"]);
        sample_lines.push(line![
            sample,
            received.day_first(),
            grower,
            plot,
            crop,
            depth
        ]);
        sample_rows.push(row![sample, received, grower, plot, crop, depth]);
        packages.push((
            sample,
            if number.is_multiple_of(3) {
                TESTS.len()
            } else {
                BASIC
            },
        ));
    }
    let mut result_lines = vec![line!["Muestra", "Determinación", "Valor", "Analista"]];
    let mut result_rows = Vec::new();
    let mut set_aside = 0;
    for (number, (sample, tests)) in packages.iter().enumerate() {
        for &(code, _, _, low, high) in &TESTS[..*tests] {
            // A few results are pending.
            let value = (!random.chance(4)).then(|| random.between(low, high));
            let analyst = random.pick(&["CGM", "JRP", "LTS"]);
            let shown = value
                .map(|value| money(value, ',', None))
                .unwrap_or_default();
            result_lines.push(line![sample, code, shown, analyst]);
            if number < OLD.len() {
                set_aside += 1;
            } else {
                result_rows.push(row![sample, code, value.map(Cents), analyst]);
            }
        }
    }
    let saved = test_rows.len() + sample_rows.len() + result_rows.len();
    let file = |lines: &[Vec<String>]| encode(&csv(lines, ';', DOS), Encoding::Windows1252);
    let test_columns = [
        ("Clave", Kind::Text),
        ("Parámetro", Kind::Text),
        ("Unidad", Kind::Text),
    ];
    let sample_columns = [
        ("Muestra", Kind::Text),
        ("Recibida", Kind::Date),
        ("Cliente", Kind::Text),
        ("Parcela", Kind::Text),
        ("Cultivo", Kind::Text),
        ("Profundidad", Kind::Text),
    ];
    let result_columns = [
        ("Muestra", Kind::Text),
        ("Determinación", Kind::Text),
        ("Valor", Kind::Decimal),
        ("Analista", Kind::Text),
    ];
    Case::new(
        "analisis-de-suelo",
        Gate::SeveralTables,
        "es",
        "Un laboratorio de España exporta sus muestras, sus parámetros y un renglón por resultado, con dos muestras del año anterior.",
    )
    .file("muestras.csv", file(&sample_lines))
    .file("resultados.csv", file(&result_lines))
    .file("parametros.csv", file(&test_lines))
    .table(
        table("parámetros", &test_columns)
            .key(&["Clave"])
            .rows(test_rows),
    )
    .table(
        table("muestras", &sample_columns)
            .key(&["Muestra"])
            .rows(sample_rows),
    )
    .table(
        table("resultados", &result_columns)
            .key(&["Muestra", "Determinación"])
            .relation("Muestra", "muestras", "Muestra")
            .relation("Determinación", "parámetros", "Clave")
            .rows(result_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::NoPartner {
        column: "Muestra".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn radio(random: &mut Random) -> Case {
    const HOSTS: usize = 7;
    const PROGRAMS: [(&str, &str, &str); 11] = [
        ("Amanecer en el valle", "06:00 a 08:00", "Lun a vie"),
        ("Café con noticias", "08:00 a 10:00", "Lun a vie"),
        ("Cuentos de la abuela", "17:00 a 18:00", "Lun a vie"),
        ("Domingo ranchero", "09:00 a 12:00", "Domingo"),
        ("El huerto en casa", "10:00 a 11:00", "Sábado"),
        ("La hora de la salud", "11:00 a 12:00", "Lun a vie"),
        ("Mercado abierto", "12:00 a 13:00", "Lun a vie"),
        ("Rock de cochera", "20:00 a 22:00", "Sábado"),
        ("Sones y jarabes", "18:00 a 20:00", "Lun a vie"),
        ("Tarea en vivo", "16:00 a 17:00", "Lun a vie"),
        ("Voces jóvenes", "12:00 a 14:00", "Sábado"),
    ];
    const ADVERTISERS: usize = 16;
    const SECONDS: [i64; 4] = [20, 30, 40, 60];
    let mark = planted(random);
    let mut host_sheet = vec![cells(&["No.", "Nombre", "Ingresó"])];
    let mut host_rows = Vec::new();
    for number in 0..HOSTS {
        let name = persona(random, number).completo();
        let joined = Day::new(2014, 5, 2).plus(random.between(0, 3_900));
        host_sheet.push(vec![
            Cell::whole(whole(number) + 1),
            name.as_str().into(),
            date(joined, "dd/mm/yyyy"),
        ]);
        host_rows.push(row![whole(number) + 1, name, joined]);
    }
    let mut program_sheet = vec![cells(&["Programa", "Horario", "Días", "Locutor"])];
    let mut program_rows = Vec::new();
    for (number, (program, hours, days)) in PROGRAMS.into_iter().enumerate() {
        let host = whole(number * 3 % HOSTS) + 1;
        program_sheet.push(vec![
            program.into(),
            hours.into(),
            days.into(),
            Cell::whole(host),
        ]);
        program_rows.push(row![program, hours, days, host]);
    }
    let mut owners: Vec<Persona> = Vec::new();
    while owners.len() < ADVERTISERS {
        let owner = persona(random, owners.len());
        if owners.iter().all(|known| known.rfc != owner.rfc) {
            owners.push(owner);
        }
    }
    let mut advertiser_sheet = vec![cells(&["RFC", "Negocio", "Contacto", "Teléfono"])];
    let mut advertiser_rows = Vec::new();
    for (number, owner) in owners.iter().enumerate() {
        let shop = if number == 9 {
            format!("Comercial {mark}")
        } else {
            let kind = random.pick(&["Abarrotes", "Farmacia", "Ferretería", "Taller", "Zapatería"]);
            format!("{kind} {}", owner.paterno)
        };
        advertiser_sheet.push(vec![
            owner.rfc.as_str().into(),
            shop.as_str().into(),
            owner.completo().into(),
            owner.telefono.as_str().into(),
        ]);
        advertiser_rows.push(row![owner.rfc, shop, owner.completo(), owner.telefono]);
    }
    let mut spot_sheet = vec![cells(&[
        "Folio", "Fecha", "Programa", "RFC", "Segundos", "Importe",
    ])];
    let mut spot_rows = Vec::new();
    for number in 0..243 {
        let folio = 5_012 + whole(number);
        let day = Day::new(2026, 2, 2).plus(whole(number / 4));
        let program = PROGRAMS[random.index(PROGRAMS.len())].0;
        let seconds = SECONDS[random.index(SECONDS.len())];
        // The messages of the community have no advertiser and no price.
        let sold = (number % 11 != 6).then(|| {
            let owner = &owners[random.index(ADVERTISERS)];
            (owner.rfc.as_str(), seconds * random.between(6, 18) * 50)
        });
        spot_sheet.push(vec![
            Cell::whole(folio),
            date(day, "dd/mm/yyyy"),
            program.into(),
            sold.map_or(Cell::Empty, |(rfc, _)| rfc.into()),
            Cell::whole(seconds),
            sold.map_or(Cell::Empty, |(_, amount)| Cell::cents(amount)),
        ]);
        spot_rows.push(row![
            folio,
            day,
            program,
            sold.map(|(rfc, _)| rfc),
            seconds,
            sold.map(|(_, amount)| Cents(amount))
        ]);
    }
    let read = host_rows.len() + program_rows.len() + advertiser_rows.len() + spot_rows.len();
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Locutores", host_sheet),
            Sheet::new("Programas", program_sheet),
            Sheet::new("Anunciantes", advertiser_sheet),
            Sheet::new("Spots", spot_sheet),
        ],
        system_1904: false,
    };
    let host_columns = [
        ("No.", Kind::Integer),
        ("Nombre", Kind::Text),
        ("Ingresó", Kind::Date),
    ];
    let program_columns = [
        ("Programa", Kind::Text),
        ("Horario", Kind::Text),
        ("Días", Kind::Text),
        ("Locutor", Kind::Integer),
    ];
    let advertiser_columns = [
        ("RFC", Kind::Text),
        ("Negocio", Kind::Text),
        ("Contacto", Kind::Text),
        ("Teléfono", Kind::Text),
    ];
    let spot_columns = [
        ("Folio", Kind::Integer),
        ("Fecha", Kind::Date),
        ("Programa", Kind::Text),
        ("RFC", Kind::Text),
        ("Segundos", Kind::Integer),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "radio-comunitaria",
        Gate::SeveralTables,
        "es",
        "Una radio comunitaria lleva en un libro sus locutores, programas, anunciantes y los anuncios que salieron al aire.",
    )
    .file("radio.xlsx", xlsx::write(&workbook))
    .table(
        table("locutores", &host_columns)
            .also("No.", Kind::Text)
            .key(&["No."])
            .rows(host_rows),
    )
    .table(
        table("programas", &program_columns)
            .also("Locutor", Kind::Text)
            .key(&["Programa"])
            .relation("Locutor", "locutores", "No.")
            .rows(program_rows),
    )
    .table(
        table("anunciantes", &advertiser_columns)
            .key(&["RFC"])
            .rows(advertiser_rows),
    )
    .table(
        table("spots", &spot_columns)
            .also("Folio", Kind::Text)
            .key(&["Folio"])
            .relation("Programa", "programas", "Programa")
            .relation("RFC", "anunciantes", "RFC")
            .rows(spot_rows),
    )
    .counts(all_saved(read))
    .question(Question::Identifier {
        column: "Teléfono".into(),
        text: true,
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
