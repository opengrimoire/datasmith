//! Files that become several tables with keys and relations.

use super::{DOS, cells, date, float, name_en, whole};
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Gate, Kind, NoPartner, Question};
use crate::words::{Day, PRODUCTOS, PRODUCTS, money, persona};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("inscripciones-en-una-hoja", enrolments),
    ("quarters-in-sheets", quarters),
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

fn quarters(random: &mut Random) -> Case {
    const FILE: &str = "sales.xlsx";
    const QUARTERS: [(&str, u32); 3] = [("Q1", 1), ("Q2", 4), ("Q3", 7)];
    const ROWS: i64 = 26;
    /// A product that somebody removed from the list.
    const REMOVED: &str = "P-099";
    let mark = planted(random);
    let mut sheets = Vec::new();
    let mut sales = Vec::new();
    let mut sale_number = 0;
    for (name, month) in QUARTERS {
        let last = name == "Q3";
        let header = if last {
            ["Sold", "Sale no", "Units", "Amount", "Product code"]
        } else {
            ["Sale no", "Sold", "Product code", "Units", "Amount"]
        };
        let mut sheet_rows = vec![cells(&header)];
        for number in 0..ROWS {
            sale_number += 1;
            let sale = format!("SL-{sale_number:05}");
            let day = Day::new(2025, month, 2).plus(number * 3);
            let code = if number == 11 && name != "Q1" {
                REMOVED.to_owned()
            } else {
                format!("P-{:03}", random.between(1, whole(PRODUCTS.len())))
            };
            let units = random.between(1, 40);
            let amount = random.between(900, 480_000);
            let sold = date(day, "yyyy-mm-dd");
            sheet_rows.push(if last {
                vec![
                    sold,
                    sale.as_str().into(),
                    Cell::whole(units),
                    Cell::cents(amount),
                    code.as_str().into(),
                ]
            } else {
                vec![
                    sale.as_str().into(),
                    sold,
                    code.as_str().into(),
                    Cell::whole(units),
                    Cell::cents(amount),
                ]
            });
            sales.push(row![sale, day, code, units, Cents(amount)]);
        }
        sheets.push(Sheet::new(name, sheet_rows));
    }
    let mut sheet_rows = vec![cells(&["Product code", "Product", "List price"])];
    let mut products = Vec::new();
    for (number, &(name, price)) in PRODUCTS.iter().enumerate() {
        let code = format!("P-{:03}", number + 1);
        let name = if number == 6 {
            format!("{name} {mark}")
        } else {
            name.to_owned()
        };
        sheet_rows.push(vec![
            code.as_str().into(),
            name.as_str().into(),
            Cell::cents(price),
        ]);
        products.push(row![code, name, Cents(price)]);
    }
    sheets.push(Sheet::new("Products", sheet_rows));
    let read = sales.len() + products.len();
    // The person wants an entry for the removed product. It does not come from a row of the files.
    products.push(row![REMOVED, None::<String>, None::<String>]);

    let product_columns = [
        ("Product code", Kind::Text),
        ("Product", Kind::Text),
        ("List price", Kind::Decimal),
    ];
    let sale_columns = [
        ("Sale no", Kind::Text),
        ("Sold", Kind::Date),
        ("Product code", Kind::Text),
        ("Units", Kind::Integer),
        ("Amount", Kind::Decimal),
    ];
    let mut case = Case::new(
        "quarters-in-sheets",
        Gate::SeveralTables,
        "en",
        "One sheet for each quarter, the last one with its columns in another order, and a list of products.",
    )
    .file(FILE, xlsx::write(&Workbook { sheets, system_1904: false }));
    for name in ["Q2", "Q3"] {
        case = case.question(Question::SameTable {
            file: format!("{FILE}#{name}"),
            with: Some(format!("{FILE}#Q1")),
        });
    }
    case.table(
        table("products", &product_columns)
            .key(&["Product code"])
            .rows(products),
    )
    .table(
        table("sales", &sale_columns)
            .key(&["Sale no"])
            .relation("Product code", "products", "Product code")
            .rows(sales),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner {
        column: "Product code".into(),
        choice: NoPartner::AddEntry,
    })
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
