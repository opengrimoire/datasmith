//! Cases that were held out until a milestone closed. The app is corrected with them now, like with the others.

use super::Make;
use super::one_table::{DOS, name_en};
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::random::Random;
use crate::truth::{Counts, Gate, Kind, NoPartner, Question, Relation, Table};
use crate::words::{
    APELLIDOS, CIUDADES, Day, LAST_NAMES, PRODUCTS, Persona, clabe, money, persona,
};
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
    ("cuotas-del-club", club_fees),
    ("grants-and-instalments", grants),
    ("uniformes-del-personal", uniforms),
    ("allotment-rents", allotments),
    ("facilities-folder", facilities),
    ("viajes-de-la-flotilla", fleet),
    ("youth-league-seasons", league),
    ("school-trip-consents", school_trips),
    ("predial-por-manzana", land_tax),
    ("food-bank-parcels", food_bank),
    ("swimming-gala", gala),
    ("boiler-services", boilers),
    ("translation-jobs", translations),
    ("analisis-de-suelo", soil),
    ("radio-comunitaria", radio),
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

/// Adds a relation of two columns.
fn related(mut table: Table, columns: [&str; 2], to_table: &str, to_columns: [&str; 2]) -> Table {
    table.relations.push(Relation {
        columns: columns.map(str::to_owned).to_vec(),
        to_table: to_table.to_owned(),
        to_columns: to_columns.map(str::to_owned).to_vec(),
    });
    table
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

fn school_trips(random: &mut Random) -> Case {
    const PUPILS: usize = 62;
    const TRIPS: [(&str, &str, u32, i64); 5] = [
        ("MUS1", "Science museum", 3, 1_850),
        ("FARM", "City farm", 4, 925),
        ("COAST", "Coast path", 5, 2_400),
        ("THEA", "Theatre matinee", 5, 1_575),
        ("CAMP", "Summer camp", 6, 14_500),
    ];
    let mark = planted(random);
    let pupil = |number: usize| 4_021 + whole(number) * 2;
    let mut pupil_lines = vec![line!["Adm no", "Surname", "Forename", "Form", "Born"]];
    let mut pupil_rows = Vec::new();
    for number in 0..PUPILS {
        let name = name_en(random);
        let (forename, surname) = name.split_once(' ').unwrap_or((name.as_str(), ""));
        let surname = if number == 26 { mark.as_str() } else { surname };
        let form = random.pick(&["7A", "7B", "8A", "8B"]);
        let born = Day::new(2012, 9, 3).plus(random.between(0, 700));
        pupil_lines.push(line![
            pupil(number),
            surname,
            forename,
            form,
            born.day_first()
        ]);
        pupil_rows.push(row![pupil(number), surname, forename, form, born]);
    }
    let mut trip_lines = vec![line!["Code", "Trip", "Leaves", "Cost"]];
    let mut trip_rows = Vec::new();
    let mut reply_sheet = vec![cells(&[
        "Trip code",
        "Pupil",
        "Slip returned",
        "Paid so far",
    ])];
    let mut reply_rows = Vec::new();
    let mut set_aside = 0;
    for (place, (code, title, month, cost)) in TRIPS.into_iter().enumerate() {
        let leaves = Day::new(2026, month, 16).plus(whole(place));
        trip_lines.push(line![
            code,
            title,
            leaves.day_first(),
            money(cost, '.', None)
        ]);
        trip_rows.push(row![code, title, leaves, Cents(cost)]);
        for number in 0..=PUPILS {
            // The last number is a pupil who left the school. Three trips still have the slip.
            let known = number < PUPILS;
            let answered = if known {
                random.chance(45)
            } else {
                place % 2 == 0
            };
            if !answered {
                continue;
            }
            let id = if known { pupil(number) } else { 3_876 };
            let returned = Day::new(2026, 1, 12).plus(random.between(0, 40));
            let paid = cost * random.between(1, 5) / 5;
            reply_sheet.push(vec![
                code.into(),
                Cell::whole(id),
                date(returned, "dd/mm/yyyy"),
                Cell::cents(paid),
            ]);
            if known {
                reply_rows.push(row![code, id, returned, Cents(paid)]);
            } else {
                set_aside += 1;
            }
        }
    }
    let saved = pupil_rows.len() + trip_rows.len() + reply_rows.len();
    let pupil_columns = [
        ("Adm no", Kind::Integer),
        ("Surname", Kind::Text),
        ("Forename", Kind::Text),
        ("Form", Kind::Text),
        ("Born", Kind::Date),
    ];
    let trip_columns = [
        ("Code", Kind::Text),
        ("Trip", Kind::Text),
        ("Leaves", Kind::Date),
        ("Cost", Kind::Decimal),
    ];
    let reply_columns = [
        ("Trip code", Kind::Text),
        ("Pupil", Kind::Integer),
        ("Slip returned", Kind::Date),
        ("Paid so far", Kind::Decimal),
    ];
    Case::new(
        "school-trip-consents",
        Gate::SeveralTables,
        "en",
        "A school has its pupils and its trips in two files, and a workbook says which pupil goes on which trip.",
    )
    .file("pupils.csv", text_file(&pupil_lines, Encoding::Utf8))
    .file("trips.csv", text_file(&trip_lines, Encoding::Utf8))
    .file("consents.xlsx", one_sheet("Consents", reply_sheet))
    .table(
        table("pupils", &pupil_columns)
            .also("Adm no", Kind::Text)
            .key(&["Adm no"])
            .rows(pupil_rows),
    )
    .table(
        table("trips", &trip_columns)
            .key(&["Code"])
            .rows(trip_rows),
    )
    .table(
        table("consents", &reply_columns)
            .also("Pupil", Kind::Text)
            .key(&["Trip code", "Pupil"])
            .relation("Trip code", "trips", "Code")
            .relation("Pupil", "pupils", "Adm no")
            .rows(reply_rows),
    )
    .counts(Counts {
        read: saved + set_aside,
        saved,
        set_aside,
        ..Counts::default()
    })
    .question(Question::NoPartner {
        column: "Pupil".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn land_tax(random: &mut Random) -> Case {
    /// How many lots each block has.
    const BLOCKS: [i64; 8] = [9, 6, 11, 8, 5, 12, 7, 10];
    let mark = planted(random);
    let mut lot_sheet = vec![cells(&[
        "Manzana",
        "Lote",
        "Propietario",
        "Superficie m2",
        "Uso",
    ])];
    let mut lot_rows = Vec::new();
    let mut lots = Vec::new();
    for (place, count) in BLOCKS.into_iter().enumerate() {
        let block = whole(place) + 1;
        for lot in 1..=count {
            let owner = persona(random, lots.len());
            let owner = if (block, lot) == (3, 7) {
                format!("{} {mark}", owner.nombre)
            } else {
                owner.completo()
            };
            let area = random.between(9_000, 48_000);
            let usage = random.pick(&["Habitacional", "Comercial", "Baldío"]);
            lot_sheet.push(vec![
                Cell::whole(block),
                Cell::whole(lot),
                owner.as_str().into(),
                Cell::cents(area),
                usage.into(),
            ]);
            lot_rows.push(row![block, lot, owner, Cents(area), usage]);
            lots.push((block, lot));
        }
    }
    let mut paid_lines = vec![line![
        "Recibo",
        "Mza.",
        "Lte.",
        "Año",
        "Pagado el",
        "Importe"
    ]];
    let mut paid_rows = Vec::new();
    for year in 2023..=2025 {
        random.shuffle(&mut lots);
        let mut day = Day::new(year, 1, 9);
        for &(block, lot) in &lots {
            // Some owners do not pay every year.
            if random.chance(14) {
                continue;
            }
            day = day.plus(random.between(0, 2));
            let receipt = format!("P{:06}", 50_233 + paid_rows.len());
            let amount = random.between(42_000, 610_000);
            paid_lines.push(line![
                receipt,
                block,
                lot,
                year,
                day.day_first(),
                money(amount, '.', Some(','))
            ]);
            paid_rows.push(row![
                receipt,
                block,
                lot,
                i64::from(year),
                day,
                Cents(amount)
            ]);
        }
    }
    let read = lot_rows.len() + paid_rows.len();
    let lot_columns = [
        ("Manzana", Kind::Integer),
        ("Lote", Kind::Integer),
        ("Propietario", Kind::Text),
        ("Superficie m2", Kind::Decimal),
        ("Uso", Kind::Text),
    ];
    let paid_columns = [
        ("Recibo", Kind::Text),
        ("Mza.", Kind::Integer),
        ("Lte.", Kind::Integer),
        ("Año", Kind::Integer),
        ("Pagado el", Kind::Date),
        ("Importe", Kind::Decimal),
    ];
    let payments = table("pagos", &paid_columns)
        .also("Mza.", Kind::Text)
        .also("Lte.", Kind::Text)
        .also("Año", Kind::Text)
        .key(&["Recibo"])
        .rows(paid_rows);
    Case::new(
        "predial-por-manzana",
        Gate::SeveralTables,
        "es",
        "Un municipio identifica cada predio con su manzana y su lote, y los pagos abrevian esos dos encabezados.",
    )
    .file("predios.xlsx", one_sheet("Predios", lot_sheet))
    .file("pagos.csv", text_file(&paid_lines, Encoding::Utf8Mark))
    .table(
        table("predios", &lot_columns)
            .also("Manzana", Kind::Text)
            .also("Lote", Kind::Text)
            .key(&["Manzana", "Lote"])
            .rows(lot_rows),
    )
    .table(related(
        payments,
        ["Mza.", "Lte."],
        "predios",
        ["Manzana", "Lote"],
    ))
    .counts(all_saved(read))
    .canaries([mark])
}

fn food_bank(random: &mut Random) -> Case {
    const AGENCIES: [(&str, &str, &str); 8] = [
        ("CAB", "Citizens Desk", "Advice"),
        ("CHU", "Church Lane Mission", "Faith group"),
        ("GPN", "North Surgery", "Health"),
        ("GPS", "South Surgery", "Health"),
        ("HOU", "Housing Office", "Council"),
        ("SCH1", "Mill Road Primary", "School"),
        ("SCH2", "Hillside Academy", "School"),
        ("SOC", "Family Support", "Council"),
    ];
    /// An agency that sends people but is not in the list.
    const UNLISTED: &str = "SCH3";
    const HOUSEHOLDS: usize = 38;
    /// The household with another area in one row.
    const MISTYPED: usize = 9;
    let mark = planted(random);
    let mut agency_lines = vec![line!["Code", "Agency", "Kind", "Contact"]];
    let mut agency_rows = Vec::new();
    for (code, agency, kind) in AGENCIES {
        let contact = name_en(random);
        agency_lines.push(line![code, agency, kind, contact]);
        agency_rows.push(row![code, agency, kind, contact]);
    }
    let households: Vec<(String, &str, i64, i64, &str)> = (0..HOUSEHOLDS)
        .map(|number| {
            let area = if number == MISTYPED {
                "Westgate"
            } else {
                random.pick(&["Eastfield", "Harbour", "Millside", "Westgate"])
            };
            let (adults, children) = (random.between(1, 3), random.between(0, 5));
            let agency = if number % 17 == 5 {
                UNLISTED
            } else {
                AGENCIES[random.index(AGENCIES.len())].0
            };
            let household = format!("H{:04}", 118 + number * 5);
            (household, area, adults, children, agency)
        })
        .collect();
    let mut lines = vec![line![
        "Parcel",
        "Date",
        "Household",
        "Area",
        "Adults",
        "Children",
        "Referred by",
        "Bags",
        "Weight kg",
        "Notes"
    ]];
    let mut parcels = Vec::new();
    for number in 0..214 {
        let parcel = 7_340 + whole(number);
        let day = Day::new(2026, 1, 6).plus(whole(number / 9) * 7 + random.between(0, 2));
        // Every household comes two times or more.
        let place = match number {
            0..76 => number % HOUSEHOLDS,
            76..80 => MISTYPED,
            _ => random.index(HOUSEHOLDS),
        };
        let (household, area, adults, children, agency) = &households[place];
        let shown = if number == HOUSEHOLDS + MISTYPED {
            "Eastfield"
        } else {
            area
        };
        let bags = random.between(1, 6);
        let weight = bags * 450 + random.between(0, 390);
        let note = if number == 131 {
            Some(format!("Collected by {mark}"))
        } else {
            random
                .chance(20)
                .then(|| random.pick(&["No nuts", "Halal", "Baby milk", "Delivered"]))
                .map(str::to_owned)
        };
        lines.push(line![
            parcel,
            day.day_first(),
            household,
            shown,
            adults,
            children,
            agency,
            bags,
            money(weight, '.', None),
            note.as_deref().unwrap_or_default()
        ]);
        parcels.push(row![parcel, day, household, bags, Cents(weight), note]);
    }
    let read = agency_rows.len() + parcels.len();
    // The person wants an entry for the agency. It does not come from a row of the files.
    agency_rows.push(row![
        UNLISTED,
        None::<String>,
        None::<String>,
        None::<String>
    ]);
    let household_rows = households
        .iter()
        .map(|(household, area, adults, children, agency)| {
            row![household, area, adults, children, agency]
        })
        .collect();
    let agency_columns = [
        ("Code", Kind::Text),
        ("Agency", Kind::Text),
        ("Kind", Kind::Text),
        ("Contact", Kind::Text),
    ];
    let household_columns = [
        ("Household", Kind::Text),
        ("Area", Kind::Text),
        ("Adults", Kind::Integer),
        ("Children", Kind::Integer),
        ("Referred by", Kind::Text),
    ];
    let parcel_columns = [
        ("Parcel", Kind::Integer),
        ("Date", Kind::Date),
        ("Household", Kind::Text),
        ("Bags", Kind::Integer),
        ("Weight kg", Kind::Decimal),
        ("Notes", Kind::Text),
    ];
    Case::new(
        "food-bank-parcels",
        Gate::SeveralTables,
        "en",
        "A food bank writes the household again with each parcel, and one agency that sends people is not in its list.",
    )
    .file("agencies.csv", text_file(&agency_lines, Encoding::Utf8))
    .file("parcels.csv", text_file(&lines, Encoding::Utf8))
    .table(
        table("agencies", &agency_columns)
            .key(&["Code"])
            .rows(agency_rows),
    )
    .table(
        table("households", &household_columns)
            .key(&["Household"])
            .relation("Referred by", "agencies", "Code")
            .rows(household_rows),
    )
    .table(
        table("parcels", &parcel_columns)
            .also("Parcel", Kind::Text)
            .key(&["Parcel"])
            .relation("Household", "households", "Household")
            .rows(parcels),
    )
    .counts(all_saved(read))
    .question(Question::Exception {
        column: "Area".into(),
        key: households[MISTYPED].0.clone(),
        value: Some(households[MISTYPED].1.into()),
    })
    .question(Question::NoPartner {
        column: "Referred by".into(),
        choice: NoPartner::AddEntry,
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
