//! Reading and types, without cleaning.

use super::{DOS, cells, date, float, locked, name_en};
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Gate, Kind, Question, Refusal, Warning};
use crate::words::{
    APELLIDOS, CIUDADES, Day, LAST_NAMES, PRODUCTOS, PRODUCTS, clabe, money, persona,
    rfc_check_digit, with_wrong_digit,
};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::{ods, xls, xlsx};
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("estado-de-cuenta", bank_statement),
    ("night-shift-clock", night_shift),
    ("mileage-old-mac", mileage),
    ("padron-de-socios", club_register),
    ("facturas-numeros-como-texto", numbers_as_text),
    ("movimientos-de-material", stock_movements),
    ("encuesta-con-codigos", survey_codes),
    ("proveedores-mixtos", mixed_suppliers),
    ("lists-one-below-the-other", stacked_lists),
    ("barcodes-through-excel", barcodes),
    ("filter-left-on", filter_left_on),
    ("workbook-with-password", password),
    ("mes-sin-movimientos", nothing_to_report),
];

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

fn mileage(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut sheet_rows = vec![
        cells(&["Mileage of the delivery van"]),
        vec![],
        cells(&["Trip", "Driven", "Distance", "", "Money", ""]),
        cells(&["", "", "Miles", "Stops", "Cost", "Cost per mile"]),
    ];
    let mut rows = Vec::new();
    for number in 0..46 {
        let trip = if number == 17 {
            mark.clone()
        } else {
            format!("T-{:03}", number + 1)
        };
        let day = Day::new(2025, 10, 6).plus(number);
        // Some days the van did not leave, and the division by zero gives an error.
        let parked = number % 14 == 6;
        let miles = if parked { 0 } else { random.between(12, 340) };
        let stops = if parked { 0 } else { random.between(1, 15) };
        let rate = random.between(45, 98);
        let cost = if parked {
            random.between(800, 2_500)
        } else {
            miles * rate
        };
        let result = if parked {
            Cell::Error("#DIV/0!")
        } else {
            Cell::cents(rate)
        };
        sheet_rows.push(vec![
            trip.as_str().into(),
            Cell::Number(float(day.serial_1904()), "m/d/yyyy"),
            Cell::whole(miles),
            Cell::whole(stops),
            Cell::cents(cost),
            Cell::Formula(format!("E{0}/C{0}", number + 5), Box::new(result)),
        ]);
        rows.push(row![
            trip,
            day,
            miles,
            stops,
            Cents(cost),
            (!parked).then_some(Cents(rate))
        ]);
    }
    let mut sheet = Sheet::new("Van", sheet_rows);
    sheet.merges = vec![
        (0, 0, 0, 5),
        (2, 0, 3, 0),
        (2, 1, 3, 1),
        (2, 2, 2, 3),
        (2, 4, 2, 5),
    ];
    let columns = [
        ("Trip", Kind::Text),
        ("Driven", Kind::Date),
        ("Distance Miles", Kind::Integer),
        ("Distance Stops", Kind::Integer),
        ("Money Cost", Kind::Decimal),
        ("Money Cost per mile", Kind::Decimal),
    ];
    Case::new(
        "mileage-old-mac",
        Gate::OneTable,
        "en",
        "An old workbook of a Mac: dates since 1904, a title, a header in two rows and errors of a formula.",
    )
    .file("mileage.xls", xls::write(&Workbook { sheets: vec![sheet], system_1904: true }))
    .table(table("mileage", &columns).rows(rows))
    .counts(all_saved(46))
    .question(Question::HeaderRow { file: "mileage.xls".into(), row: 3 })
    .question(Question::MissingWord {
        column: "Money Cost per mile".into(),
        word: "#DIV/0!".into(),
        missing: true,
    })
    .canaries([mark])
}

fn club_register(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "No. de socio",
        "Nombre",
        "Domicilio",
        "C.P.",
        "Vigente",
        "Cuota"
    ]];
    let mut rows = Vec::new();
    for number in 0..58 {
        let person = persona(random, number);
        let name = if number == 26 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let member = format!("{:06}", 118 + number * 3);
        let street = format!(
            "Calle {} {}",
            random.pick(APELLIDOS),
            random.between(1, 900)
        );
        let address = match number % 6 {
            1 => format!("{street}\nInt. {}", random.between(1, 40)),
            3 => format!("{street}, local \"B\""),
            4 => format!("{street}; entre semana"),
            _ => street,
        };
        let active = number == 0 || (number != 1 && random.chance(70));
        let fee = random.between(15_000, 95_000);
        let postal = CIUDADES[person.ciudad].2;
        let shown = if active { "S" } else { "N" };
        lines.push(line![
            member,
            name,
            address,
            postal,
            shown,
            money(fee, '.', None)
        ]);
        rows.push(row![member, name, address, postal, active, Cents(fee)]);
    }
    let columns = [
        ("No. de socio", Kind::Text),
        ("Nombre", Kind::Text),
        ("Domicilio", Kind::Text),
        ("C.P.", Kind::Text),
        ("Vigente", Kind::Boolean),
        ("Cuota", Kind::Decimal),
    ];
    Case::new(
        "padron-de-socios",
        Gate::OneTable,
        "es",
        "Un club guardó su padrón como texto Unicode, y algunos domicilios ocupan dos líneas dentro de la celda.",
    )
    .file("padron.txt", encode(&csv(&lines, '\t', DOS), Encoding::Utf16))
    .table(table("socios", &columns).rows(rows))
    .counts(all_saved(58))
    .question(Question::YesNo { column: "Vigente".into(), yes: Some("S".into()) })
    .canaries([mark])
}

fn numbers_as_text(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut sheet_rows = vec![cells(&[
        "Factura",
        "Emitida",
        "Proveedor",
        "Subtotal",
        "IVA",
    ])];
    let mut rows = Vec::new();
    for number in 0..54 {
        let invoice = format!("FA-{:04}", 310 + number);
        let day = Day::new(2026, 1, 5).plus(number);
        let supplier = if number == 33 {
            format!("{mark} y Asociados")
        } else {
            format!("{} y Asociados", random.pick(APELLIDOS))
        };
        let amount = random.between(100_000, 9_000_000);
        let tax = (amount * 16 + 50) / 100;
        // Rows that somebody pasted from an email are text, and the others are real dates and numbers.
        let pasted = number % 3 == 1;
        let (shown_day, shown_amount) = if pasted {
            (
                Cell::text(day.day_first()),
                Cell::text(money(amount, '.', Some(','))),
            )
        } else {
            (date(day, "dd/mm/yyyy"), Cell::cents(amount))
        };
        sheet_rows.push(vec![
            invoice.as_str().into(),
            shown_day,
            supplier.as_str().into(),
            shown_amount,
            Cell::cents(tax),
        ]);
        rows.push(row![invoice, day, supplier, Cents(amount), Cents(tax)]);
    }
    let columns = [
        ("Factura", Kind::Text),
        ("Emitida", Kind::Date),
        ("Proveedor", Kind::Text),
        ("Subtotal", Kind::Decimal),
        ("IVA", Kind::Decimal),
    ];
    Case::new(
        "facturas-numeros-como-texto",
        Gate::OneTable,
        "es",
        "Una parte de las facturas se pegó desde un correo, así que sus fechas y sus importes son texto.",
    )
    .file("facturas_recibidas.xlsx", xlsx::write(&Workbook::one(Sheet::new("Facturas", sheet_rows))))
    .table(table("facturas", &columns).rows(rows))
    .counts(all_saved(54))
    .question(Question::MixedFormats { column: "Emitida".into(), day_first: Some(true) })
    .canaries([mark])
}

/// Three decimals with a comma, and thousands with a point: `1.250,500`.
fn shown_thousandths(value: i64) -> String {
    let whole = money(value / 1000 * 100, ',', Some('.'));
    format!("{},{:03}", whole.trim_end_matches(",00"), value % 1000)
}

/// Thousandths as the truth writes them: `1250.5`.
fn exact_thousandths(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.abs();
    let text = format!("{sign}{}.{:03}", value / 1000, value % 1000);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn stock_movements(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Material",
        "Descripción",
        "Fecha contab.",
        "Cantidad",
        "Importe",
        "Moneda"
    ]];
    let mut rows = Vec::new();
    for number in 0..62 {
        let material = format!("{:018}", 4_000_100 + random.between(0, 899));
        let product = PRODUCTOS[random.index(PRODUCTOS.len())].0;
        let product = if number == 48 {
            format!("{product} {mark}")
        } else {
            product.to_owned()
        };
        let day = Day::new(2026, 2, 2).plus(number);
        // The first quantities have thousands and decimals, so the column has only one reading.
        let quantity = if number < 4 {
            random.between(1_000, 9_000) * 1000 + 500
        } else {
            random.between(250, 900_000)
        };
        let amount = random.between(2_000, 40_000_000);
        let currency = match number {
            0 => "MXN",
            1 => "USD",
            2 => "EUR",
            _ => random.pick(&["MXN", "MXN", "USD", "EUR"]),
        };
        // This program writes the minus sign after the number.
        let (sign, minus) = if number % 7 == 3 { (-1, "-") } else { (1, "") };
        lines.push(line![
            material,
            product,
            format!("{:02}.{:02}.{}", day.day, day.month, day.year),
            format!("{}{minus}", shown_thousandths(quantity)),
            format!("{}{minus}", money(amount, ',', Some('.'))),
            currency,
        ]);
        rows.push(row![
            material,
            product,
            day,
            exact_thousandths(sign * quantity),
            Cents(sign * amount),
            currency
        ]);
    }
    let columns = [
        ("Material", Kind::Text),
        ("Descripción", Kind::Text),
        ("Fecha contab.", Kind::Date),
        ("Cantidad", Kind::Decimal),
        ("Importe", Kind::Decimal),
        ("Moneda", Kind::Text),
    ];
    Case::new(
        "movimientos-de-material",
        Gate::OneTable,
        "es",
        "El sistema de la empresa separa con barras, usa puntos en las fechas y escribe el signo menos al final.",
    )
    .file("movimientos.txt", encode(&csv(&lines, '|', DOS), Encoding::Windows1252))
    .table(table("movimientos", &columns).rows(rows))
    .counts(all_saved(62))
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

/// Invents a valid RFC of a company: 12 characters. Its check digit uses a space in the first place.
fn company_rfc(random: &mut Random) -> String {
    const LETTERS: &[&str] = &["A", "C", "D", "G", "H", "L", "M", "N", "P", "R", "S", "T"];
    let day = Day::new(1990, 1, 1).plus(random.between(0, 10_000));
    let mut text: String = (0..3).map(|_| random.pick(LETTERS)).collect();
    text += &format!(
        "{:02}{:02}{:02}",
        day.year.rem_euclid(100),
        day.month,
        day.day
    );
    text += random.pick(LETTERS);
    text += &random.between(1, 9).to_string();
    let digit = rfc_check_digit(&format!(" {text}"));
    text.push(digit);
    text
}

fn mixed_suppliers(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut sheet_rows = vec![
        cells(&["Catálogo de proveedores"]),
        vec![],
        cells(&["Clave", "Razón social", "RFC", "CURP", "CLABE", "Correo"]),
    ];
    let mut rows = Vec::new();
    let (mut wrong_rfc, mut wrong_curp, mut wrong_clabe) = (0, 0, 0);
    for number in 0..48_usize {
        let code = format!("PV-{:03}", number + 1);
        let person = persona(random, number);
        // One of three is a company: its RFC has 12 characters, and it has no CURP.
        let company = number.is_multiple_of(3);
        let name = match (number, company) {
            (21, _) => format!("Grupo {mark} S.A. de C.V."),
            (_, true) => {
                format!(
                    "{} {} S.A. de C.V.",
                    random.pick(&["Comercial", "Servicios", "Grupo"]),
                    person.paterno
                )
            }
            _ => person.completo(),
        };
        let rfc = if company {
            company_rfc(random)
        } else {
            person.rfc
        };
        let rfc = if number % 13 == 4 {
            wrong_rfc += 1;
            with_wrong_digit(&rfc)
        } else {
            rfc
        };
        let curp = if number % 11 == 5 && !company {
            wrong_curp += 1;
            with_wrong_digit(&person.curp)
        } else {
            person.curp
        };
        let curp = (!company).then_some(curp);
        let account = clabe(random);
        let account = if number % 10 == 7 {
            wrong_clabe += 1;
            with_wrong_digit(&account)
        } else {
            account
        };
        sheet_rows.push(cells(&[
            &code,
            &name,
            &rfc,
            curp.as_deref().unwrap_or_default(),
            &account,
            &person.correo,
        ]));
        rows.push(row![code, name, rfc, curp, account, person.correo]);
    }
    let mut sheet = Sheet::new("Proveedores", sheet_rows);
    sheet.merges = vec![(0, 0, 0, 5)];
    let columns = [
        ("Clave", Kind::Text),
        ("Razón social", Kind::Text),
        ("RFC", Kind::Text),
        ("CURP", Kind::Text),
        ("CLABE", Kind::Text),
        ("Correo", Kind::Text),
    ];
    Case::new(
        "proveedores-mixtos",
        Gate::OneTable,
        "es",
        "El catálogo mezcla empresas y personas, y algunas claves tienen un dígito equivocado.",
    )
    .file(
        "catalogo_proveedores.xlsx",
        xlsx::write(&Workbook::one(sheet)),
    )
    .table(table("proveedores", &columns).rows(rows))
    .counts(all_saved(48))
    .question(Question::HeaderRow {
        file: "catalogo_proveedores.xlsx".into(),
        row: 3,
    })
    .warning(Warning::WrongCheckDigits {
        column: "RFC".into(),
        count: wrong_rfc,
    })
    .warning(Warning::WrongCheckDigits {
        column: "CURP".into(),
        count: wrong_curp,
    })
    .warning(Warning::WrongCheckDigits {
        column: "CLABE".into(),
        count: wrong_clabe,
    })
    .canaries([mark])
}

fn stacked_lists(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut sheet_rows = vec![cells(&["Cabin", "Beds", "Nightly rate"])];
    let mut cabins = Vec::new();
    for number in 0..9 {
        let cabin = format!(
            "{} cabin",
            [
                "Oak", "Pine", "Birch", "Maple", "Cedar", "Elm", "Ash", "Fir", "Yew"
            ][number]
        );
        let beds = random.between(2, 8);
        let rate = random.between(40, 150) * 100 + 50;
        sheet_rows.push(vec![
            cabin.as_str().into(),
            Cell::whole(beds),
            Cell::cents(rate),
        ]);
        cabins.push(row![cabin, beds, Cents(rate)]);
    }
    sheet_rows.extend([vec![], vec![]]);
    sheet_rows.push(cells(&["Volunteer", "Phone", "Since", "Shifts"]));
    let mut volunteers = Vec::new();
    for number in 0..26 {
        let name = if number == 11 {
            format!("Nadia {mark}")
        } else {
            name_en(random)
        };
        let phone = format!("020 7946 {:04}", 120 + number * 7);
        let day = Day::new(2022, 5, 14).plus(random.between(0, 1200));
        let shifts = random.between(1, 60);
        sheet_rows.push(vec![
            name.as_str().into(),
            phone.as_str().into(),
            date(day, "dd/mm/yyyy"),
            Cell::whole(shifts),
        ]);
        volunteers.push(row![name, phone, day, shifts]);
    }
    let cabin_columns = [
        ("Cabin", Kind::Text),
        ("Beds", Kind::Integer),
        ("Nightly rate", Kind::Decimal),
    ];
    let volunteer_columns = [
        ("Volunteer", Kind::Text),
        ("Phone", Kind::Text),
        ("Since", Kind::Date),
        ("Shifts", Kind::Integer),
    ];
    Case::new(
        "lists-one-below-the-other",
        Gate::OneTable,
        "en",
        "A camp keeps two lists on one sheet, one below the other, and each list has its own header.",
    )
    .file("camp.ods", ods::write(&Workbook::one(Sheet::new("Camp", sheet_rows))))
    .table(table("cabins", &cabin_columns).rows(cabins))
    .table(table("volunteers", &volunteer_columns).rows(volunteers))
    .counts(all_saved(35))
    .canaries([mark])
}

/// Invents a barcode for use inside a shop, with a correct check digit.
fn barcode(random: &mut Random) -> String {
    let first = format!("20{:010}", random.between(1_000_000, 9_999_999_999));
    let sum: u32 = first
        .chars()
        .zip([1, 3].into_iter().cycle())
        .map(|(digit, weight)| digit.to_digit(10).unwrap_or(0) * weight)
        .sum();
    format!("{first}{}", (10 - sum % 10) % 10)
}

fn barcodes(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Barcode",
        "Description",
        "Units sold",
        "Last counted",
        "Unit cost"
    ]];
    let mut rows = Vec::new();
    let mut damaged = 0;
    for number in 0..48 {
        let code = if number % 6 == 2 {
            damaged += 1;
            format!(
                "2.0{:03}{}E+12",
                random.between(0, 999),
                random.between(1, 9)
            )
        } else {
            barcode(random)
        };
        let description = match number {
            5 => format!("Frame 8\" x 10\", {mark}"),
            14 | 29 => "Ruler 12\" steel".to_owned(),
            _ => PRODUCTS[random.index(PRODUCTS.len())].0.to_owned(),
        };
        // The first numbers have two marks, so a mark can only group thousands.
        let units = if number < 3 {
            random.between(1_000_000, 4_000_000)
        } else {
            random.between(5, 90_000)
        };
        let shown_units = money(units * 100, '.', Some(','));
        // Every day is under 13, so nothing in the file decides which part is the month.
        let month = u32::try_from(1 + number / 8).unwrap_or(1);
        let day = Day::new(2026, month, u32::try_from(1 + number * 5 % 12).unwrap_or(1));
        let cost = random.between(120, 45_000);
        lines.push(line![
            code,
            description,
            shown_units.trim_end_matches(".00"),
            day.month_first(),
            money(cost, '.', None),
        ]);
        rows.push(row![code, description, units, day, Cents(cost)]);
    }
    let columns = [
        ("Barcode", Kind::Text),
        ("Description", Kind::Text),
        ("Units sold", Kind::Integer),
        ("Last counted", Kind::Date),
        ("Unit cost", Kind::Decimal),
    ];
    Case::new(
        "barcodes-through-excel",
        Gate::OneTable,
        "en",
        "An American shop opened its stock list in Excel and saved it, so some barcodes lost their last digits.",
    )
    .file("stock_count.csv", encode(&csv(&lines, ',', DOS), Encoding::Utf8))
    .table(table("stock", &columns).rows(rows))
    .counts(all_saved(48))
    .question(Question::DateOrder { column: "Last counted".into(), day_first: false })
    .warning(Warning::DamagedNumbers { column: "Barcode".into(), count: damaged })
    .canaries([mark])
}

fn filter_left_on(random: &mut Random) -> Case {
    let mark = planted(random);
    // The table does not start in the first cell: there is an empty row and an empty column before it.
    let mut sheet_rows = vec![
        vec![],
        cells(&["", "Case", "Reported", "Site", "Status", "Hours"]),
    ];
    let mut rows = Vec::new();
    let mut hidden = Vec::new();
    for number in 0..50 {
        let id = format!("CS-{}", 2400 + number);
        let day = Day::new(2026, 1, 9).plus(number);
        let site = if number == 13 {
            format!("{mark} House")
        } else {
            format!("{} House", random.pick(LAST_NAMES))
        };
        let status = match number % 5 {
            0 | 3 => "Open",
            2 => "Waiting",
            _ => "Closed",
        };
        // Nobody has worked on a case that waits.
        let tenths = (status != "Waiting").then(|| random.between(3, 95));
        let hours = tenths.map_or(Cell::Empty, |tenths| {
            Cell::Number(float(tenths) / 10.0, "0.0")
        });
        if status == "Closed" {
            hidden.push(sheet_rows.len());
        }
        sheet_rows.push(vec![
            Cell::Empty,
            id.as_str().into(),
            date(day, "d mmm yyyy"),
            site.as_str().into(),
            status.into(),
            hours,
        ]);
        rows.push(row![
            id,
            day,
            site,
            status,
            tenths.map(|tenths| Cents(tenths * 10))
        ]);
    }
    let mut sheet = Sheet::new("Cases", sheet_rows);
    sheet.hidden_rows = hidden;
    let columns = [
        ("Case", Kind::Text),
        ("Reported", Kind::Date),
        ("Site", Kind::Text),
        ("Status", Kind::Text),
        ("Hours", Kind::Decimal),
    ];
    Case::new(
        "filter-left-on",
        Gate::OneTable,
        "en",
        "Somebody saved the workbook with a filter on. The closed cases are hidden, but they belong to the data.",
    )
    .file("cases.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("cases", &columns).rows(rows))
    .counts(all_saved(50))
    .question(Question::HiddenRows { file: "cases.xlsx".into(), keep: true })
    .canaries([mark])
}

fn password(random: &mut Random) -> Case {
    Case::new(
        "workbook-with-password",
        Gate::OneTable,
        "en",
        "The accountant protected the workbook with a password and forgot to send it.",
    )
    .file("salaries.xlsx", locked::workbook(random))
    .refused(Refusal::Password)
}

fn nothing_to_report(_random: &mut Random) -> Case {
    let mut sheet = Sheet::new(
        "Reporte",
        vec![
            cells(&["Reporte de devoluciones"]),
            vec![],
            cells(&["No hubo devoluciones en marzo de 2026."]),
        ],
    );
    sheet.merges = vec![(0, 0, 0, 4)];
    Case::new(
        "mes-sin-movimientos",
        Gate::OneTable,
        "es",
        "El reporte del mes no tiene datos: solo un título y una frase.",
    )
    .file("devoluciones.xlsx", xlsx::write(&Workbook::one(sheet)))
    .refused(Refusal::NoTable)
}
