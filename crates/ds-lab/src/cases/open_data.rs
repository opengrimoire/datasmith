//! Kinds of mess that public files of open data portals have. The content is invented.

use super::Make;
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::random::Random;
use crate::truth::{Gate, Kind};
use crate::words::{CIUDADES, Day, LAST_NAMES};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("horarios-autobuses", timetable),
    ("readings-with-time-zone", readings),
    ("contracts-long-notes", wide_contracts),
    ("payments-binary-noise", binary_noise),
    ("un-solo-renglon", one_row),
    ("rainfall-grid", rainfall),
];

/// Writes a whole number with a decimal point before its last `digits`, without zeros at the end.
fn scaled(value: i64, digits: u32) -> String {
    let unit = 10_i64.pow(digits);
    let sign = if value < 0 { "-" } else { "" };
    let rest = format!("{:0width$}", (value % unit).abs(), width = digits as usize);
    let rest = rest.trim_end_matches('0');
    let point = if rest.is_empty() { "" } else { "." };
    format!("{sign}{}{point}{rest}", (value / unit).abs())
}

/// Lists such as `1,3` look like decimals, but a few of them have three items.
fn timetable(random: &mut Random) -> Case {
    const ROUTES: [&str; 5] = ["1,3", "3,1", "1,5", "3,5", "5,1"];
    const DAYS: [&str; 4] = ["Lu,Ma,Mi,Ju,Vi", "Sa,Do", "Vi", "Lu,Ma,Mi,Ju,Vi,Sa,Do,Fe"];
    let mark = planted(random);
    let mut lines = vec![line![
        "Turno",
        "Origen",
        "Destino",
        "H.Salida",
        "H.Llegada",
        "Recorrido",
        "Días",
        "F.Inicio"
    ]];
    let mut rows = Vec::new();
    for number in 0..90 {
        let shift = format!("T{:04}", 2000 + number);
        let from = CIUDADES[random.index(CIUDADES.len())].0;
        let to = CIUDADES[random.index(CIUDADES.len())].0;
        let to = if number == 17 {
            format!("{to} {mark}")
        } else {
            to.to_owned()
        };
        let leaves = format!(
            "{:02}:{:02}",
            random.between(0, 23),
            random.pick(&["00", "15", "30", "45"])
        );
        let arrives = format!(
            "{:02}:{:02}",
            random.between(0, 23),
            random.pick(&["00", "10", "20", "50"])
        );
        let route = if number % 23 == 20 {
            "1,3,5"
        } else {
            ROUTES[random.index(ROUTES.len())]
        };
        let days = DAYS[random.index(DAYS.len())];
        let start = Day::new(2026, 6, 1).plus(random.between(0, 60));
        lines.push(line![
            shift,
            from,
            to,
            leaves,
            arrives,
            route,
            days,
            start.iso()
        ]);
        rows.push(row![
            shift,
            from,
            to,
            format!("{leaves}:00"),
            format!("{arrives}:00"),
            route,
            days,
            start
        ]);
    }
    let columns = [
        ("Turno", Kind::Text),
        ("Origen", Kind::Text),
        ("Destino", Kind::Text),
        ("H.Salida", Kind::Time),
        ("H.Llegada", Kind::Time),
        ("Recorrido", Kind::Text),
        ("Días", Kind::Text),
        ("F.Inicio", Kind::Date),
    ];
    Case::new(
        "horarios-autobuses",
        Gate::OneTable,
        "es",
        "Horarios de autobuses, con horas y con listas en una celda.",
    )
    .file(
        "horarios.csv",
        encode(&csv(&lines, ';', "\r\n"), Encoding::Utf8),
    )
    .table(table("horarios", &columns).rows(rows))
    .counts(all_saved(90))
    .canaries([mark])
}

/// The hour repeats when summer time ends, and only the time zone tells both values apart. So the time stays text.
fn readings(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["measured_at", "meter", "load_kwh"]];
    let mut rows = Vec::new();
    for number in 0..72 {
        let hour = number % 24;
        let day = Day::new(2025, 10, 25).plus(number / 24);
        // The second day is the last Sunday of October. Its hour 2 comes two times.
        let (hour, zone) = match number {
            0..=26 => (hour, "+02:00"),
            27..=47 => (hour - 1, "+01:00"),
            _ => (hour, "+01:00"),
        };
        let time = format!("{}T{hour:02}:00:00{zone}", day.iso());
        let meter = if number == 40 {
            format!("North {mark}")
        } else {
            "North".to_owned()
        };
        let load = scaled(random.between(39_000_000, 58_000_000), 3);
        lines.push(line![time, meter, load]);
        rows.push(row![time, meter, load]);
    }
    let columns = [
        ("measured_at", Kind::Text),
        ("meter", Kind::Text),
        ("load_kwh", Kind::Decimal),
    ];
    Case::new(
        "readings-with-time-zone",
        Gate::OneTable,
        "en",
        "A power company exports one value per hour with its time zone.",
    )
    .file("load.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("load", &columns).rows(rows))
    .counts(all_saved(72))
    .canaries([mark])
}

/// Many columns with few values, and notes with several lines inside one cell.
fn wide_contracts(random: &mut Random) -> Case {
    const ITEMS: usize = 24;
    let mark = planted(random);
    let mut header = line!["uri", "published", "title", "description", "amount"];
    for item in 0..ITEMS {
        header.push(format!("items/{item}/id"));
        header.push(format!("items/{item}/name"));
    }
    let mut lines = vec![header.clone()];
    let mut rows = Vec::new();
    for number in 0..45 {
        let uri = format!("https://example.com/contracts/{:05}", 300 + number);
        let day = Day::new(2026, 3, 1).plus(random.between(0, 27));
        let title = format!(
            "Supply for {} \"{}\"",
            random.pick(LAST_NAMES),
            random.pick(&["North", "South", "Main"])
        );
        let secret = if number == 9 { mark.as_str() } else { "none" };
        let text = format!(
            "Tenders received:\nNumber of tenders = {}\n\nRemarks, if any: {secret}",
            number % 7
        );
        let amount = random.between(100_000, 90_000_000);
        // Two contracts do not say the amount.
        let shown = if number % 20 == 11 {
            "N/A".to_owned()
        } else {
            scaled(amount, 2)
        };
        let mut cells = line![uri, day.iso(), title, text, shown];
        let mut values = row![
            uri,
            day,
            title,
            text,
            (number % 20 != 11).then_some(Cents(amount))
        ];
        // The first contract has every item, so that no column is empty.
        let items = if number == 0 {
            ITEMS
        } else {
            random.index(4) + 1
        };
        for item in 0..ITEMS {
            let filled = item < items;
            let id = format!(
                "CPV-{:03}",
                number * 7 % 90 + i64::try_from(item).unwrap_or_default()
            );
            let name = random.pick(&[
                "Paper",
                "Cleaning service",
                "Health service",
                "Repair of roofs",
            ]);
            cells.push(if filled { id.clone() } else { String::new() });
            cells.push(if filled {
                name.to_owned()
            } else {
                String::new()
            });
            values.extend(row![
                filled.then_some(id),
                filled.then_some(name.to_owned())
            ]);
        }
        lines.push(cells);
        rows.push(values);
    }
    let columns: Vec<(&str, Kind)> = header
        .iter()
        .map(|name| match name.as_str() {
            "published" => (name.as_str(), Kind::Date),
            "amount" => (name.as_str(), Kind::Decimal),
            _ => (name.as_str(), Kind::Text),
        })
        .collect();
    Case::new(
        "contracts-long-notes",
        Gate::OneTable,
        "en",
        "A portal of contracts exports a wide file with long notes.",
    )
    .file(
        "contracts.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(table("contracts", &columns).rows(rows))
    .counts(all_saved(45))
    .canaries([mark])
}

/// A sum of binary numbers has noise after the digit 15. The sheet shows two decimals.
fn binary_noise(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells: Vec<Vec<Cell>> = vec![vec![
        "Date".into(),
        "Supplier".into(),
        "Transaction".into(),
        "Amount".into(),
        "Tax number".into(),
    ]];
    let mut rows = Vec::new();
    for number in 0..55 {
        let day = Day::new(2026, 1, 2).plus(number);
        let supplier = if number == 21 {
            format!("Service {mark}")
        } else {
            format!("{} Ltd", random.pick(LAST_NAMES))
        };
        let transaction = format!("{}", 473_700 + number * 3);
        let (net, tax) = (random.between(1_000_000, 9_000_000), random.between(1, 99));
        let amount = Cell::Number(net as f64 / 100.0 + tax as f64 / 100.0, "#,##0.00");
        let mut line = vec![
            Cell::Number(day.serial_1900() as f64, "dd/mm/yyyy"),
            supplier.as_str().into(),
            transaction.as_str().into(),
            amount,
        ];
        // The last cell does not exist when it has no value, so the rows have different lengths.
        let number_of_tax =
            (number % 5 == 1).then(|| format!("GB{:09}", random.between(1_000_000, 999_999_999)));
        line.extend(number_of_tax.iter().map(|text| Cell::text(text.as_str())));
        cells.push(line);
        rows.push(row![
            day,
            supplier,
            transaction,
            Cents(net + tax),
            number_of_tax
        ]);
    }
    let columns = [
        ("Date", Kind::Date),
        ("Supplier", Kind::Text),
        ("Transaction", Kind::Text),
        ("Amount", Kind::Decimal),
        ("Tax number", Kind::Text),
    ];
    Case::new(
        "payments-binary-noise",
        Gate::OneTable,
        "en",
        "A list of payments whose amounts were added by a spreadsheet.",
    )
    .file(
        "payments.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Payments", cells))),
    )
    .table(table("payments", &columns).rows(rows))
    .counts(all_saved(55))
    .canaries([mark])
}

fn one_row(random: &mut Random) -> Case {
    let mark = planted(random);
    let place = format!("Oficina {mark}");
    let (people, budget) = (
        random.between(300, 2_000),
        random.between(100_000_001, 900_000_000),
    );
    let budget = budget - budget % 100 + 55;
    let day = Day::new(2026, 3, 31);
    let lines = [
        line![
            "Organismo",
            "Personal",
            "Presupuesto anual",
            "Proporción",
            "Corte"
        ],
        line![place, people, scaled(budget, 2), "0.041", day.iso()],
    ];
    let columns = [
        ("Organismo", Kind::Text),
        ("Personal", Kind::Integer),
        ("Presupuesto anual", Kind::Decimal),
        ("Proporción", Kind::Decimal),
        ("Corte", Kind::Date),
    ];
    Case::new(
        "un-solo-renglon",
        Gate::OneTable,
        "es",
        "Un informe anual que solo tiene un renglón de datos.",
    )
    .file(
        "informe.csv",
        encode(&csv(&lines, ',', "\r\n"), Encoding::Utf8),
    )
    .table(table("informe", &columns).rows(vec![row![place, people, Cents(budget), "0.041", day]]))
    .counts(all_saved(1))
    .canaries([mark])
}

/// Headers that start with a digit, and numbers with many decimals.
fn rainfall(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut header = line!["Station", "Longitude", "Latitude"];
    header.extend(
        (1..=12).flat_map(|month| (1..=3).map(move |part| format!("2025_{month:02}{part}"))),
    );
    let mut lines = vec![header.clone()];
    let mut rows = Vec::new();
    for number in 0..40 {
        let station = if number == 33 {
            format!("S-{number:02} {mark}")
        } else {
            format!("S-{number:02}")
        };
        let mut cells = vec![
            station,
            scaled(-random.between(560_001, 579_999), 4),
            scaled(-random.between(300_001, 349_999), 4),
        ];
        for column in 3..header.len() {
            // Some numbers have more digits than others, as a program writes them.
            let digits = if (column + rows.len()) % 13 == 0 {
                14
            } else {
                8
            };
            cells.push(scaled(
                random.between(10_i64.pow(digits + 1), 10_i64.pow(digits + 2) - 1),
                digits,
            ));
        }
        rows.push(cells.iter().cloned().map(Some).collect());
        lines.push(cells);
    }
    let columns: Vec<(&str, Kind)> = header
        .iter()
        .map(|name| {
            (
                name.as_str(),
                if name == "Station" {
                    Kind::Text
                } else {
                    Kind::Decimal
                },
            )
        })
        .collect();
    Case::new(
        "rainfall-grid",
        Gate::OneTable,
        "en",
        "A research institute exports rain for points on a map.",
    )
    .file("rain.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("rain", &columns).rows(rows))
    .counts(all_saved(40))
    .canaries([mark])
}
