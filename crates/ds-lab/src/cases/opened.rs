//! Cases that were held out until a milestone closed. The app is corrected with them now, like with the others.

use super::Make;
use super::one_table::{DOS, name_en};
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::random::Random;
use crate::truth::{Counts, Gate, Kind, NoPartner, Question, Relation, Table};
use crate::words::{APELLIDOS, CIUDADES, Day, LAST_NAMES, PRODUCTS, clabe, money, persona};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("estado-de-cuenta", bank_statement),
    ("night-shift-clock", night_shift),
    ("encuesta-con-codigos", survey_codes),
    ("equipment-and-holders", equipment),
    ("condominio-tres-archivos", condominium),
    ("payees-for-the-bank", payees),
    ("socios-veteranos", veteran_members),
    ("compras-de-limpieza", cleaning_purchases),
    ("quarters-in-sheets", quarters),
    ("animal-clinic-visits", animal_visits),
    ("comite-de-vecinos", neighbours),
    ("projects-and-expenses", projects),
];

/// A position as a number of the truth.
fn whole(position: usize) -> i64 {
    i64::try_from(position).unwrap_or(0)
}

/// A date cell of the 1900 system.
fn date(day: Day, format: &'static str) -> Cell {
    let number = i32::try_from(day.serial_1900()).unwrap_or(0);
    Cell::Number(f64::from(number), format)
}

/// Text cells.
fn cells(texts: &[&str]) -> Vec<Cell> {
    texts.iter().map(|&text| Cell::from(text)).collect()
}

fn bank_statement(random: &mut Random) -> Case {
    const SHORT_MONTHS: [&str; 2] = ["ene", "feb"];
    let mark = planted(random);
    let holder = persona(random, 0);
    let mut lines = vec![
        line!["Estado de cuenta"],
        line!["Titular", holder.completo()],
        line!["CLABE", clabe(random)],
        line!["Periodo", "01/01/2026 al 28/02/2026"],
        line![""],
        line!["Fecha", "Concepto", "Referencia", "Cargo", "Abono", "Saldo"],
    ];
    let mut rows = Vec::new();
    let mut balance = 50_000_000;
    let (mut charges, mut deposits) = (0, 0);
    for number in 0..56 {
        let day = Day::new(2026, 1, 2).plus(number);
        let month = SHORT_MONTHS[usize::from(day.month == 2)];
        let shown_day = format!("{:02}-{month}-{}", day.day, day.year);
        let is_charge = number % 3 != 1;
        let concept = if number == 23 {
            format!("Pago {mark}")
        } else if is_charge {
            random
                .pick(&[
                    "Pago de servicios",
                    "Transferencia enviada",
                    "Comisión",
                    "Retiro",
                ])
                .to_owned()
        } else {
            random
                .pick(&["Depósito en efectivo", "Transferencia recibida"])
                .to_owned()
        };
        let reference = format!("{:07}", random.between(1_200, 99_999));
        let amount = random.between(5_000, 800_000);
        let (charge, deposit) = if is_charge {
            charges += amount;
            balance -= amount;
            (money(amount, ',', Some('.')), String::new())
        } else {
            deposits += amount;
            balance += amount;
            (String::new(), money(amount, ',', Some('.')))
        };
        lines.push(line![
            shown_day,
            concept,
            reference,
            charge,
            deposit,
            money(balance, ',', Some('.'))
        ]);
        rows.push(row![
            day,
            concept,
            reference,
            is_charge.then_some(Cents(amount)),
            (!is_charge).then_some(Cents(amount)),
            Cents(balance),
        ]);
    }
    lines.push(line![
        "Totales",
        "",
        "",
        money(charges, ',', Some('.')),
        money(deposits, ',', Some('.')),
        "",
    ]);
    let columns = [
        ("Fecha", Kind::Date),
        ("Concepto", Kind::Text),
        ("Referencia", Kind::Text),
        ("Cargo", Kind::Decimal),
        ("Abono", Kind::Decimal),
        ("Saldo", Kind::Decimal),
    ];
    Case::new(
        "estado-de-cuenta",
        Gate::OneTable,
        "es",
        "El banco entrega los movimientos con los datos de la cuenta arriba, meses con letras y totales abajo.",
    )
    .file("estado_de_cuenta.csv", encode(&csv(&lines, ';', DOS), Encoding::Windows1252))
    .table(table("movimientos", &columns).rows(rows))
    .counts(some_removed(56, 1))
    .question(Question::HeaderRow { file: "estado_de_cuenta.csv".into(), row: 6 })
    .canaries([mark])
}

/// A time of the day as an American clock shows it, from the minutes after midnight.
fn american_time(minutes: i64) -> String {
    let hour = match minutes / 60 % 12 {
        0 => 12,
        hour => hour,
    };
    let half = if minutes / 60 % 24 < 12 { "AM" } else { "PM" };
    format!("{hour}:{:02} {half}", minutes % 60)
}

/// A time of the day as the truth writes it, from the minutes after midnight.
fn exact_time(minutes: i64) -> String {
    format!("{:02}:{:02}:00", minutes / 60 % 24, minutes % 60)
}

fn night_shift(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Badge",
        "Clock in",
        "Clock out",
        "Break minutes",
        "Gate"
    ]];
    let mut rows = Vec::new();
    for number in 0..64 {
        // The days go from the 2nd of March to the 2nd of April, so many are above 12.
        let day = Day::new(2026, 3, 2).plus(number / 2);
        let start = match number % 9 {
            4 => random.between(1, 55),
            7 => 12 * 60 + random.between(0, 50),
            _ => random.between(5 * 60, 22 * 60),
        };
        let end = start + random.between(4 * 60, 9 * 60);
        let badge = format!("{:04}", random.between(3, 85));
        let pause = 15 * random.between(1, 4);
        let gate = if number == 37 {
            format!("Dock {mark}")
        } else {
            random.pick(&["Main", "Dock 2", "Parking"]).to_owned()
        };
        let shown_day = format!("{}/{}/{}", day.month, day.day, day.year);
        lines.push(line![
            badge,
            format!("{shown_day} {}", american_time(start)),
            american_time(end),
            pause,
            gate,
        ]);
        rows.push(row![
            badge,
            format!("{}T{}", day.iso(), exact_time(start)),
            exact_time(end),
            pause,
            gate
        ]);
    }
    let columns = [
        ("Badge", Kind::Text),
        ("Clock in", Kind::DateTime),
        ("Clock out", Kind::Time),
        ("Break minutes", Kind::Integer),
        ("Gate", Kind::Text),
    ];
    Case::new(
        "night-shift-clock",
        Gate::OneTable,
        "en",
        "The clock at the door exports American dates with AM and PM, and some shifts start just after midnight.",
    )
    .file("clock.csv", encode(&csv(&lines, ',', DOS), Encoding::Utf8Mark))
    .table(table("clock", &columns).rows(rows))
    .counts(all_saved(64))
    .canaries([mark])
}

fn survey_codes(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Encuesta",
        "Municipio",
        "Edad",
        "Satisfacción",
        "Visitas"
    ]];
    let mut rows = Vec::new();
    for number in 0..72 {
        let survey = if number == 60 {
            mark.clone()
        } else {
            format!("E-{:04}", number + 1)
        };
        let city = CIUDADES[random.index(CIUDADES.len())].0;
        let age = if number % 8 == 3 {
            None
        } else {
            Some(random.between(18, 84))
        };
        // A grade of 0 is a real answer: not satisfied at all.
        let grade = if number % 9 == 2 {
            0
        } else {
            random.between(1, 10)
        };
        let visits = if number % 10 == 6 {
            None
        } else {
            Some(random.between(1, 30))
        };
        let shown_age = age.map_or_else(|| "99".to_owned(), |age| age.to_string());
        let shown_visits = visits.map_or_else(|| "s/d".to_owned(), |visits| visits.to_string());
        lines.push(line![survey, city, shown_age, grade, shown_visits]);
        rows.push(row![survey, city, age, grade, visits]);
    }
    let columns = [
        ("Encuesta", Kind::Text),
        ("Municipio", Kind::Text),
        ("Edad", Kind::Integer),
        ("Satisfacción", Kind::Integer),
        ("Visitas", Kind::Integer),
    ];
    Case::new(
        "encuesta-con-codigos",
        Gate::OneTable,
        "es",
        "En la encuesta, 99 quiere decir que la persona no dio su edad, pero 0 es una calificación de verdad.",
    )
    .file("encuesta.csv", encode(&csv(&lines, ';', DOS), Encoding::Utf8Mark))
    .table(table("encuesta", &columns).rows(rows))
    .counts(all_saved(72))
    .question(Question::MissingWord { column: "Edad".into(), word: "99".into(), missing: true })
    .question(Question::MissingWord { column: "Satisfacción".into(), word: "0".into(), missing: false })
    .canaries([mark])
}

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

fn payees(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Payee",
        "Sort code",
        "Account",
        "Reference",
        "Pay on",
        "Amount"
    ]];
    let mut rows = Vec::new();
    for number in 0..54 {
        let payee = match number {
            31 => format!("{mark} Ltd"),
            _ if number % 4 == 1 => format!("{} Ltd", random.pick(LAST_NAMES)),
            _ => name_en(random),
        };
        // Every sort code can also be read as a day, with the year at the start or at the end.
        let sort_code = format!(
            "{:02}-{:02}-{:02}",
            random.between(10, 28),
            random.between(1, 12),
            random.between(10, 28)
        );
        let account = if number % 5 == 2 {
            random.between(102_030, 9_899_999)
        } else {
            random.between(10_000_000, 98_999_999)
        };
        let account = format!("{account:08}");
        let reference = format!("INV {:04}", 231 + number);
        let day = Day::new(2026, 2, 3).plus(number);
        // The first amounts have both marks, so the column has only one reading.
        let amount = if number < 3 {
            random.between(100_000, 900_000)
        } else {
            random.between(1_500, 900_000)
        };
        lines.push(line![
            payee,
            sort_code,
            account,
            reference,
            day.day_first(),
            money(amount, '.', Some(','))
        ]);
        rows.push(row![
            payee,
            sort_code,
            account,
            reference,
            day,
            Cents(amount)
        ]);
    }
    let columns = [
        ("Payee", Kind::Text),
        ("Sort code", Kind::Text),
        ("Account", Kind::Text),
        ("Reference", Kind::Text),
        ("Pay on", Kind::Date),
        ("Amount", Kind::Decimal),
    ];
    Case::new(
        "payees-for-the-bank",
        Gate::OneTable,
        "en",
        "A British office prepares its payments, and every sort code looks like a short date.",
    )
    .file("payees.csv", encode(&csv(&lines, ',', DOS), Encoding::Utf8))
    .table(table("payees", &columns).rows(rows))
    .counts(all_saved(54))
    .question(Question::Identifier {
        column: "Sort code".into(),
        text: true,
    })
    .question(Question::Identifier {
        column: "Account".into(),
        text: true,
    })
    .canaries([mark])
}

/// A day with only two digits of its year: `27/04/38`.
fn short_day(day: Day) -> String {
    format!(
        "{:02}/{:02}/{:02}",
        day.day,
        day.month,
        day.year.rem_euclid(100)
    )
}

fn veteran_members(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Socio",
        "Nombre",
        "Nacimiento",
        "Alta",
        "Cuota anual"
    ]];
    let mut rows = Vec::new();
    for number in 0..52 {
        let member = format!("{:04}", 7 + number * 6);
        let person = persona(random, number);
        let name = if number == 40 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        // The first row has days above 12, so the order of the day and the month is clear. Everybody joined after
        // 1994, so a year such as 38 can only be 1938.
        let (born, joined) = if number == 0 {
            (Day::new(1938, 4, 27), Day::new(1998, 9, 14))
        } else {
            (
                Day::new(1931, 1, 1).plus(random.between(0, 10_500)),
                Day::new(1995, 1, 1).plus(random.between(0, 10_900)),
            )
        };
        let fee = random.between(2_000, 18_000);
        lines.push(line![
            member,
            name,
            short_day(born),
            short_day(joined),
            money(fee, ',', None)
        ]);
        rows.push(row![member, name, born, joined, Cents(fee)]);
    }
    let columns = [
        ("Socio", Kind::Text),
        ("Nombre", Kind::Text),
        ("Nacimiento", Kind::Date),
        ("Alta", Kind::Date),
        ("Cuota anual", Kind::Decimal),
    ];
    // The first line only tells a spreadsheet which separator the file has.
    let text = format!("sep=;{DOS}{}", csv(&lines, ';', DOS));
    Case::new(
        "socios-veteranos",
        Gate::OneTable,
        "es",
        "Una asociación de jubilados de España escribe los años con dos dígitos, y su programa pone sep=; al principio.",
    )
    .file("socios.csv", encode(&text, Encoding::Windows1252))
    .table(table("socios", &columns).rows(rows))
    .counts(all_saved(52))
    .question(Question::HeaderRow {
        file: "socios.csv".into(),
        row: 2,
    })
    .canaries([mark])
}

fn cleaning_purchases(random: &mut Random) -> Case {
    /// A supplier whose name starts like a row of totals.
    const TOTAL: &str = "Total Limpieza del Bajío";
    const ROWS: i64 = 53;
    let mark = planted(random);
    let mut sheet_rows = vec![cells(&[
        "Proveedor",
        "Factura",
        "Fecha",
        "Artículo",
        "Contenido",
        "Importe",
    ])];
    let mut rows = Vec::new();
    for number in 0..ROWS {
        // The last row of the file is a purchase too.
        let supplier = if number % 9 == 4 || number == ROWS - 1 {
            TOTAL.to_owned()
        } else if number == 20 {
            format!("Grupo {mark}")
        } else {
            format!("Comercial {}", random.pick(APELLIDOS))
        };
        let invoice = format!("B-{:05}", 1_420 + number * 3);
        let day = Day::new(2026, 1, 7).plus(number);
        let item = random.pick(&[
            "Cloro",
            "Jabón líquido",
            "Desengrasante",
            "Limpiador de pisos",
        ]);
        let content = random.pick(&["500 ml", "750 ml", "1 L", "1.5 L", "5 L", "20 L"]);
        let amount = random.between(3_500, 480_000);
        sheet_rows.push(vec![
            supplier.as_str().into(),
            invoice.as_str().into(),
            date(day, "dd/mm/yyyy"),
            item.into(),
            content.into(),
            Cell::cents(amount),
        ]);
        rows.push(row![supplier, invoice, day, item, content, Cents(amount)]);
    }
    let read = rows.len();
    let columns = [
        ("Proveedor", Kind::Text),
        ("Factura", Kind::Text),
        ("Fecha", Kind::Date),
        ("Artículo", Kind::Text),
        ("Contenido", Kind::Text),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "compras-de-limpieza",
        Gate::OneTable,
        "es",
        "Un proveedor se llama Total Limpieza, y sus compras no son renglones de totales.",
    )
    .file(
        "compras.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Compras", sheet_rows))),
    )
    .table(table("compras", &columns).rows(rows))
    .counts(all_saved(read))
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

fn animal_visits(random: &mut Random) -> Case {
    const OWNERS: usize = 15;
    const PETS: usize = 26;
    /// The pet whose owner has an old phone in one row.
    const MOVED: usize = 3;
    let mark = planted(random);
    let mut owners: Vec<(i64, String, String)> = (0..OWNERS)
        .map(|number| {
            (
                301 + whole(number),
                name_en(random),
                format!("020 7946 0{}", 110 + number * 37),
            )
        })
        .collect();
    // Two owners have the same name.
    owners[11].1 = owners[6].1.clone();
    let pets: Vec<(String, String, &str, usize)> = (0..PETS)
        .map(|number| {
            let name = random.pick(&["Bella", "Coco", "Max", "Luna", "Rocky", "Daisy", "Oscar"]);
            let name = if number == 8 {
                format!("{name} {mark}")
            } else {
                name.to_owned()
            };
            let owner = if number < OWNERS {
                number
            } else {
                random.index(OWNERS)
            };
            let species = random.pick(&["Dog", "Cat", "Rabbit"]);
            (format!("PT-{:03}", 41 + number), name, species, owner)
        })
        .collect();
    let mut lines = vec![line![
        "Visit",
        "Visit date",
        "Pet ID",
        "Pet",
        "Species",
        "Owner no",
        "Owner",
        "Owner phone",
        "Reason",
        "Fee"
    ]];
    let mut visits = Vec::new();
    for number in 0..104 {
        // Every pet has two visits or more, and the pet with the old phone has many.
        let place = match number {
            0..52 => number % PETS,
            52..62 => MOVED,
            _ => random.index(PETS),
        };
        let (pet, pet_name, species, owner) = &pets[place];
        let (owner_number, owner_name, phone) = &owners[*owner];
        let shown_phone = if number == MOVED {
            "020 7946 0055"
        } else {
            phone.as_str()
        };
        let visit = format!("V{:05}", 1_830 + number);
        let day = Day::new(2026, 1, 5).plus(whole(number / 3));
        let reason = random.pick(&["Vaccine", "Check-up", "Surgery", "Dental", "Skin"]);
        let fee = random.between(2_500, 38_000);
        lines.push(line![
            visit,
            day.day_first(),
            pet,
            pet_name,
            species,
            owner_number,
            owner_name,
            shown_phone,
            reason,
            money(fee, '.', None)
        ]);
        visits.push(row![visit, day, pet, reason, Cents(fee)]);
    }
    let read = visits.len();
    let owner_rows = owners
        .iter()
        .map(|(number, name, phone)| row![number, name, phone])
        .collect();
    let pet_rows = pets
        .iter()
        .map(|(id, name, species, owner)| row![id, name, species, owners[*owner].0])
        .collect();
    let moved = &owners[pets[MOVED].3];
    let owner_columns = [
        ("Owner no", Kind::Integer),
        ("Owner", Kind::Text),
        ("Owner phone", Kind::Text),
    ];
    let pet_columns = [
        ("Pet ID", Kind::Text),
        ("Pet", Kind::Text),
        ("Species", Kind::Text),
        ("Owner no", Kind::Integer),
    ];
    let visit_columns = [
        ("Visit", Kind::Text),
        ("Visit date", Kind::Date),
        ("Pet ID", Kind::Text),
        ("Reason", Kind::Text),
        ("Fee", Kind::Decimal),
    ];
    Case::new(
        "animal-clinic-visits",
        Gate::SeveralTables,
        "en",
        "Each visit repeats the pet and the owner of the pet, and one visit still has the old phone of an owner.",
    )
    .file(
        "visits.csv",
        encode(&csv(&lines, ',', DOS), Encoding::Utf8),
    )
    .table(
        table("owners", &owner_columns)
            .also("Owner no", Kind::Text)
            .key(&["Owner no"])
            .rows(owner_rows),
    )
    .table(
        table("pets", &pet_columns)
            .also("Owner no", Kind::Text)
            .key(&["Pet ID"])
            .relation("Owner no", "owners", "Owner no")
            .rows(pet_rows),
    )
    .table(
        table("visits", &visit_columns)
            .key(&["Visit"])
            .relation("Pet ID", "pets", "Pet ID")
            .rows(visits),
    )
    .counts(all_saved(read))
    .question(Question::Exception {
        column: "Owner phone".into(),
        key: moved.0.to_string(),
        value: Some(moved.2.clone()),
    })
    .canaries([mark])
}

fn neighbours(random: &mut Random) -> Case {
    let mark = planted(random);
    // Two of the lists count their rows from 1 under the same header, but they count different things.
    let mut event_lines = vec![line!["Número", "Evento", "Fecha", "Asistentes"]];
    let mut event_rows = Vec::new();
    for number in 1..=34_i64 {
        let event = random.pick(&[
            "Asamblea",
            "Kermés",
            "Limpieza del parque",
            "Taller",
            "Cine",
        ]);
        let day = Day::new(2025, 1, 11).plus(number * 10);
        let people = random.between(12, 140);
        event_lines.push(line![number, event, day.day_first(), people]);
        event_rows.push(row![number, event, day, people]);
    }
    let mut item_sheet = vec![cells(&["Número", "Artículo", "Cantidad", "Estado"])];
    let mut item_rows = Vec::new();
    for number in 1..=52_i64 {
        let item = if number == 19 {
            format!("Lona {mark}")
        } else {
            format!(
                "{} {}",
                random.pick(&["Silla", "Mesa", "Carpa", "Bocina", "Escoba"]),
                random.pick(&["azul", "blanca", "chica", "grande", "plegable"])
            )
        };
        let units = random.between(1, 20);
        let state = random.pick(&["Bueno", "Regular", "Por reparar"]);
        item_sheet.push(vec![
            Cell::whole(number),
            item.as_str().into(),
            Cell::whole(units),
            state.into(),
        ]);
        item_rows.push(row![number, item, units, state]);
    }
    let mut gift_lines = vec![line!["Recibo", "Donante", "Recibido", "Monto"]];
    let mut gift_rows = Vec::new();
    for number in 0..45 {
        let receipt = format!("D-{:04}", 77 + number);
        let giver = persona(random, number).completo();
        let day = Day::new(2025, 1, 6).plus(whole(number) * 7);
        let amount = random.between(5_000, 350_000);
        gift_lines.push(line![
            receipt,
            giver,
            day.day_first(),
            money(amount, '.', Some(','))
        ]);
        gift_rows.push(row![receipt, giver, day, Cents(amount)]);
    }
    let read = event_rows.len() + item_rows.len() + gift_rows.len();
    let event_columns = [
        ("Número", Kind::Integer),
        ("Evento", Kind::Text),
        ("Fecha", Kind::Date),
        ("Asistentes", Kind::Integer),
    ];
    let item_columns = [
        ("Número", Kind::Integer),
        ("Artículo", Kind::Text),
        ("Cantidad", Kind::Integer),
        ("Estado", Kind::Text),
    ];
    let gift_columns = [
        ("Recibo", Kind::Text),
        ("Donante", Kind::Text),
        ("Recibido", Kind::Date),
        ("Monto", Kind::Decimal),
    ];
    let content = |lines: &[Vec<String>]| encode(&csv(lines, ',', DOS), Encoding::Windows1252);
    Case::new(
        "comite-de-vecinos",
        Gate::SeveralTables,
        "es",
        "Un comité junta sus eventos, su inventario y sus donativos, que no tienen nada que ver entre sí.",
    )
    .file("eventos.csv", content(&event_lines))
    .file(
        "inventario.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Inventario", item_sheet))),
    )
    .file("donativos.csv", content(&gift_lines))
    .table(
        table("eventos", &event_columns)
            .also("Número", Kind::Text)
            .key(&["Número"])
            .rows(event_rows),
    )
    .table(
        table("inventario", &item_columns)
            .also("Número", Kind::Text)
            .key(&["Número"])
            .rows(item_rows),
    )
    .table(
        table("donativos", &gift_columns)
            .key(&["Recibo"])
            .rows(gift_rows),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn projects(random: &mut Random) -> Case {
    const STAFF: usize = 24;
    const PROJECTS: usize = 12;
    /// The first people of the list approve the expenses of the others.
    const MANAGERS: usize = 3;
    let mark = planted(random);
    let employee = |number: usize| format!("{:05}", 417 + number * 13);
    let project = |number: usize| format!("J-{}", 2_041 + number * 4);
    let mut staff_sheet = vec![cells(&["Employee no", "Name", "Role", "Started"])];
    let mut staff_rows = Vec::new();
    for number in 0..STAFF {
        let (id, name) = (employee(number), name_en(random));
        let role = if number < MANAGERS {
            "Manager"
        } else {
            random.pick(&["Fitter", "Designer", "Electrician"])
        };
        let started = Day::new(2016, 3, 1).plus(random.between(0, 3_200));
        staff_sheet.push(vec![
            id.as_str().into(),
            name.as_str().into(),
            role.into(),
            date(started, "dd/mm/yyyy"),
        ]);
        staff_rows.push(row![id, name, role, started]);
    }
    let mut project_lines = vec![line![
        "Code",
        "Title",
        "Customer",
        "Purchase order",
        "Budget"
    ]];
    let mut project_rows = Vec::new();
    for number in 0..PROJECTS {
        let code = project(number);
        let title = if number == 7 {
            format!("Extension {mark}")
        } else {
            let work = random.pick(&["Kitchen", "Loft", "Shop front", "Office"]);
            format!("{work} {}", random.pick(&["refit", "repair", "design"]))
        };
        let customer = format!("{} & Sons", random.pick(LAST_NAMES));
        // The number of the customer's order looks like the number of an employee.
        let order = format!("{:05}", 402 + number * 29);
        let budget = random.between(400_000, 9_500_000);
        project_lines.push(line![
            code,
            title,
            customer,
            order,
            money(budget, '.', None)
        ]);
        project_rows.push(row![code, title, customer, order, Cents(budget)]);
    }
    let mut hour_lines = vec![line!["Week ending", "Emp no", "Project code", "Hours"]];
    let mut hour_rows = Vec::new();
    for week in 0..4 {
        let day = Day::new(2026, 3, 6).plus(week * 7);
        for number in 0..STAFF {
            let first = random.index(PROJECTS);
            for place in 0..=random.index(2) {
                let (id, code) = (employee(number), project((first + place * 5) % PROJECTS));
                let hours = random.between(4, 40) * 50;
                hour_lines.push(line![day.iso(), id, code, money(hours, '.', None)]);
                hour_rows.push(row![day, id, code, Cents(hours)]);
            }
        }
    }
    let mut claim_lines = vec![line![
        "Claim",
        "Claimed by",
        "Approved by",
        "Project",
        "Spent on",
        "Amount"
    ]];
    let mut claim_rows = Vec::new();
    let mut set_aside = 0;
    for number in 0..58 {
        let claim = format!("EX-{}", 301 + number);
        let by = employee(MANAGERS + random.index(STAFF - MANAGERS));
        let approver = employee(random.index(MANAGERS));
        // Three claims are for projects that the list does not have.
        let known = number % 19 != 6;
        let code = if known {
            project(random.index(PROJECTS))
        } else {
            format!("J-{}", 1_900 + number)
        };
        let day = Day::new(2026, 3, 2).plus(whole(number / 2));
        let amount = random.between(450, 62_000);
        claim_lines.push(line![
            claim,
            by,
            approver,
            code,
            day.iso(),
            money(amount, '.', None)
        ]);
        if known {
            claim_rows.push(row![claim, by, approver, code, day, Cents(amount)]);
        } else {
            set_aside += 1;
        }
    }
    let saved = staff_rows.len() + project_rows.len() + hour_rows.len() + claim_rows.len();
    let staff_columns = [
        ("Employee no", Kind::Text),
        ("Name", Kind::Text),
        ("Role", Kind::Text),
        ("Started", Kind::Date),
    ];
    let project_columns = [
        ("Code", Kind::Text),
        ("Title", Kind::Text),
        ("Customer", Kind::Text),
        ("Purchase order", Kind::Text),
        ("Budget", Kind::Decimal),
    ];
    let hour_columns = [
        ("Week ending", Kind::Date),
        ("Emp no", Kind::Text),
        ("Project code", Kind::Text),
        ("Hours", Kind::Decimal),
    ];
    let claim_columns = [
        ("Claim", Kind::Text),
        ("Claimed by", Kind::Text),
        ("Approved by", Kind::Text),
        ("Project", Kind::Text),
        ("Spent on", Kind::Date),
        ("Amount", Kind::Decimal),
    ];
    let content = |lines: &[Vec<String>]| encode(&csv(lines, ',', DOS), Encoding::Utf8Mark);
    Case::new(
        "projects-and-expenses",
        Gate::SeveralTables,
        "en",
        "A company has its staff, projects, hours and expenses in four files, and each one has its own headers.",
    )
    .file(
        "staff.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Staff", staff_sheet))),
    )
    .file("projects.csv", content(&project_lines))
    .file("timesheets.csv", content(&hour_lines))
    .file("expenses.csv", content(&claim_lines))
    .table(
        table("staff", &staff_columns)
            .key(&["Employee no"])
            .rows(staff_rows),
    )
    .table(
        table("projects", &project_columns)
            .key(&["Code"])
            .rows(project_rows),
    )
    .table(
        table("timesheets", &hour_columns)
            .key(&["Week ending", "Emp no", "Project code"])
            .relation("Emp no", "staff", "Employee no")
            .relation("Project code", "projects", "Code")
            .rows(hour_rows),
    )
    .table(
        table("expenses", &claim_columns)
            .key(&["Claim"])
            .relation("Claimed by", "staff", "Employee no")
            .relation("Approved by", "staff", "Employee no")
            .relation("Project", "projects", "Code")
            .rows(claim_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::NoPartner {
        column: "Project".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}
