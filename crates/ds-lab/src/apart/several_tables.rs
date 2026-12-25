//! Files that become several tables with keys and relations.

use super::{DOS, cells, date, float, name_en, whole};
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Gate, Kind, NoPartner, Question, Relation, Table};
use crate::words::{Day, PRODUCTS, money, persona};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("equipment-and-holders", equipment),
    ("inscripciones-en-una-hoja", enrolments),
    ("condominio-tres-archivos", condominium),
    ("quarters-in-sheets", quarters),
];

fn equipment(random: &mut Random) -> Case {
    const PEOPLE: i64 = 30;
    let mark = planted(random);
    let badge = |number: i64| format!("{:04}", 107 + number);
    let mut employees = vec![line!["Employee no", "Full name", "Reports to", "Started"]];
    let mut employee_rows = Vec::new();
    for number in 0..PEOPLE {
        let name = if number == 19 {
            format!("Nora {mark}")
        } else {
            name_en(random)
        };
        // Only the first person has no manager. The others report to somebody who is above them in the list.
        let manager = (number > 0).then(|| badge(random.between(0, (number - 1).min(6))));
        let day = Day::new(2015, 3, 2).plus(random.between(0, 3_600));
        employees.push(line![
            badge(number),
            name,
            manager.as_deref().unwrap_or_default(),
            day.iso()
        ]);
        employee_rows.push(row![badge(number), name, manager, day]);
    }
    let mut assets = vec![line![
        "Asset tag",
        "Kind of asset",
        "Holder",
        "Bought",
        "Value"
    ]];
    let mut asset_rows = Vec::new();
    for number in 0..64 {
        let tag = format!("EQ-{:04}", 1 + number);
        let kind = random.pick(&["Laptop", "Phone", "Monitor", "Tablet"]);
        let day = Day::new(2023, 1, 9).plus(random.between(0, 1_000));
        let value = random.between(8_000, 240_000);
        // Some things are in the cupboard, and some still have the number of a person who left.
        let left = number % 16 == 7;
        let holder = (!left && number % 9 != 5).then(|| badge(random.between(0, PEOPLE - 1)));
        let shown = if left {
            format!("{:04}", 20 + number)
        } else {
            holder.clone().unwrap_or_default()
        };
        assets.push(line![tag, kind, shown, day.iso(), money(value, '.', None)]);
        asset_rows.push(row![tag, kind, holder, day, Cents(value)]);
    }
    let read = employee_rows.len() + asset_rows.len();
    let employee_columns = [
        ("Employee no", Kind::Text),
        ("Full name", Kind::Text),
        ("Reports to", Kind::Text),
        ("Started", Kind::Date),
    ];
    let asset_columns = [
        ("Asset tag", Kind::Text),
        ("Kind of asset", Kind::Text),
        ("Holder", Kind::Text),
        ("Bought", Kind::Date),
        ("Value", Kind::Decimal),
    ];
    Case::new(
        "equipment-and-holders",
        Gate::SeveralTables,
        "en",
        "The list of equipment names its holders by number, and some of those people do not work there any more.",
    )
    .file("employees.csv", encode(&csv(&employees, ',', DOS), Encoding::Utf8))
    .file("assets.csv", encode(&csv(&assets, ',', DOS), Encoding::Utf8))
    .table(
        table("employees", &employee_columns)
            .key(&["Employee no"])
            .relation("Reports to", "employees", "Employee no")
            .rows(employee_rows),
    )
    .table(
        table("assets", &asset_columns)
            .key(&["Asset tag"])
            .relation("Holder", "employees", "Employee no")
            .rows(asset_rows),
    )
    .counts(all_saved(read))
    .question(Question::NoPartner { column: "Holder".into(), choice: NoPartner::MakeEmpty })
    .canaries([mark])
}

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

/// Relates a table with the homes, by the tower and the number together.
fn of_a_home(mut table: Table) -> Table {
    let both = vec!["Torre".to_owned(), "Departamento".to_owned()];
    table.relations.push(Relation {
        columns: both.clone(),
        to_table: "departamentos".into(),
        to_columns: both,
    });
    table.also("Departamento", Kind::Integer)
}

fn condominium(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut homes = Vec::new();
    for tower in ["A", "B", "C"] {
        for floor in 1..=4 {
            for door in 1..=2 {
                homes.push((tower, format!("{floor}0{door}")));
            }
        }
    }
    let mut home_lines = vec![line![
        "Torre",
        "Departamento",
        "Propietario",
        "Metros",
        "Recámaras"
    ]];
    let mut home_rows = Vec::new();
    for (number, (tower, home)) in homes.iter().enumerate() {
        let person = persona(random, number);
        let owner = if number == 9 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let (meters, rooms) = (random.between(55, 140), random.between(1, 3));
        home_lines.push(line![tower, home, owner, meters, rooms]);
        home_rows.push(row![tower, home, owner, meters, rooms]);
    }

    let mut payment_lines = vec![line!["Recibo", "Torre", "Departamento", "Pagado", "Monto"]];
    let mut payment_rows = Vec::new();
    for number in 0..66 {
        let (tower, home) = &homes[random.index(homes.len())];
        let receipt = format!("R-{:05}", 881 + number);
        let day = Day::new(2026, 1, 8).plus(whole(number));
        let amount = random.between(90_000, 320_000);
        payment_lines.push(line![
            receipt,
            tower,
            home,
            day.day_first(),
            money(amount, ',', Some('.'))
        ]);
        payment_rows.push(row![receipt, tower, home, day, Cents(amount)]);
    }

    let mut car_lines = vec![line!["Placas", "Torre", "Departamento", "Nivel de cochera"]];
    let mut car_rows = Vec::new();
    for number in 0..34 {
        let letters = random.pick(&["JKL", "MNP", "RST"]);
        let plate = format!(
            "{letters}-{:03}-{}",
            104 + number * 23,
            random.pick(&["A", "C", "E"])
        );
        let level = random.between(1, 2);
        // The cars of visitors do not belong to a home.
        let home = (number % 8 != 5).then(|| &homes[random.index(homes.len())]);
        let tower = home.map(|(tower, _)| *tower);
        let door = home.map(|(_, door)| door.as_str());
        car_lines.push(line![
            plate,
            tower.unwrap_or_default(),
            door.unwrap_or_default(),
            level
        ]);
        car_rows.push(row![plate, tower, door, level]);
    }

    let read = home_rows.len() + payment_rows.len() + car_rows.len();
    let content = |lines: &[Vec<String>]| encode(&csv(lines, ';', DOS), Encoding::Windows1252);
    let home_columns = [
        ("Torre", Kind::Text),
        ("Departamento", Kind::Text),
        ("Propietario", Kind::Text),
        ("Metros", Kind::Integer),
        ("Recámaras", Kind::Integer),
    ];
    let payment_columns = [
        ("Recibo", Kind::Text),
        ("Torre", Kind::Text),
        ("Departamento", Kind::Text),
        ("Pagado", Kind::Date),
        ("Monto", Kind::Decimal),
    ];
    let car_columns = [
        ("Placas", Kind::Text),
        ("Torre", Kind::Text),
        ("Departamento", Kind::Text),
        ("Nivel de cochera", Kind::Integer),
    ];
    Case::new(
        "condominio-tres-archivos",
        Gate::SeveralTables,
        "es",
        "Cada torre repite los números de departamento, así que un departamento se conoce por la torre y el número.",
    )
    .file("departamentos.csv", content(&home_lines))
    .file("pagos.csv", content(&payment_lines))
    .file("vehiculos.csv", content(&car_lines))
    .table(
        table("departamentos", &home_columns)
            .also("Departamento", Kind::Integer)
            .key(&["Torre", "Departamento"])
            .rows(home_rows),
    )
    .table(of_a_home(table("pagos", &payment_columns).key(&["Recibo"]).rows(payment_rows)))
    .table(of_a_home(table("vehiculos", &car_columns).key(&["Placas"]).rows(car_rows)))
    .counts(all_saved(read))
    .question(Question::Identifier { column: "Departamento".into(), text: true })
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
