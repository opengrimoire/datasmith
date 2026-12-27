//! JSON files: answers of an interface with lists inside, and one object in each line.

use super::Make;
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::random::Random;
use crate::row;
use crate::truth::{Change, Gate, Kind, NextResult, Table};
use crate::words::{Day, PRODUCTS, cents, persona};
use serde_json::Value;

pub(super) const CASES: &[(&str, Make)] = &[
    ("pedidos-de-la-tienda", shop),
    ("greenhouse-readings", readings),
];

/// The rows of the orders, their lines and their labels, and the file that has them.
fn orders(
    random: &mut Random,
    (first, count): (usize, usize),
    mark: &str,
) -> (String, [Vec<Vec<Option<String>>>; 3]) {
    const LABELS: [&str; 4] = ["regalo", "urgente", "mayoreo", "recoge en tienda"];
    let mut rows: [Vec<Vec<Option<String>>>; 3] = Default::default();
    let mut items = Vec::new();
    for number in first..first + count {
        let person = persona(random, number);
        let order = format!("P-{:05}", 7100 + number);
        let day = Day::new(2026, 4, 1).plus(i64::try_from(number / 3).unwrap_or(0));
        let name = if number == first + 9 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let city = (number % 6 != 2).then(|| format!("Zona {}", number % 4 + 1));
        rows[0].push(row![order, day, name, person.correo, city]);
        let start = random.index(PRODUCTS.len());
        let mut lines = Vec::new();
        for place in 1..=random.between(1, 4) {
            let what = (start + lines.len()) % PRODUCTS.len();
            let units = random.between(1, 9);
            let (label, price) = PRODUCTS[what];
            // The price of a sale is not always the price of the list.
            let price = price * random.between(90, 100) / 100;
            lines.push(format!(
                r#"{{"producto": {}, "piezas": {units}, "precio": {}}}"#,
                Value::from(label),
                cents(price)
            ));
            rows[1].push(row![order, place, label, units, Cents(price)]);
        }
        let mut labels = LABELS;
        random.shuffle(&mut labels);
        let labels: Vec<&str> = labels[..random.index(LABELS.len())].to_vec();
        for (place, label) in (1..).zip(&labels) {
            rows[2].push(row![order, i64::from(place), *label]);
        }
        // A key without a value is absent, as many programs write it.
        let city = city.map(|city| format!(r#", "zona": {}"#, Value::from(city)));
        items.push(format!(
            r#"  {{"id": "{order}", "fecha": "{}", "cliente": {{"nombre": {}, "correo": {}{}}}, "renglones": [{}], "etiquetas": {}}}"#,
            day.iso(),
            Value::from(name),
            Value::from(person.correo),
            city.unwrap_or_default(),
            lines.join(", "),
            Value::from(labels),
        ));
    }
    let file = format!("{{\"pedidos\": [\n{}\n]}}\n", items.join(",\n"));
    (file, rows)
}

fn shop_tables([orders, lines, labels]: [Vec<Vec<Option<String>>>; 3]) -> Vec<Table> {
    vec![
        table(
            "pedidos",
            &[
                ("id", Kind::Text),
                ("fecha", Kind::Date),
                ("cliente.nombre", Kind::Text),
                ("cliente.correo", Kind::Text),
                ("cliente.zona", Kind::Text),
            ],
        )
        .key(&["id"])
        .rows(orders),
        table(
            "renglones",
            &[
                ("(of) pedidos", Kind::Text),
                ("(place)", Kind::Integer),
                ("producto", Kind::Text),
                ("piezas", Kind::Integer),
                ("precio", Kind::Decimal),
            ],
        )
        .key(&["(of) pedidos", "(place)"])
        .relation("(of) pedidos", "pedidos", "id")
        .rows(lines),
        table(
            "etiquetas",
            &[
                ("(of) pedidos", Kind::Text),
                ("(place)", Kind::Integer),
                ("(value)", Kind::Text),
            ],
        )
        .key(&["(of) pedidos", "(place)"])
        .relation("(of) pedidos", "pedidos", "id")
        .rows(labels),
    ]
}

fn shop(random: &mut Random) -> Case {
    let mark = planted(random);
    let (file, rows) = orders(random, (0, 45), &mark);
    let (next, later) = orders(random, (45, 52), &mark);
    let read = |rows: &[Vec<Vec<Option<String>>>; 3]| rows.iter().map(Vec::len).sum();
    let continues = NextResult::Continues {
        counts: all_saved(read(&later)),
        tables: shop_tables(later),
    };
    let counts = all_saved(read(&rows));
    let case = Case::new(
        "pedidos-de-la-tienda",
        Gate::SeveralTables,
        "es",
        "La respuesta de una tienda en línea: cada pedido tiene dentro su cliente, sus renglones y sus etiquetas.",
    )
    .file("pedidos.json", file.into_bytes());
    shop_tables(rows)
        .into_iter()
        .fold(case, Case::table)
        .counts(counts)
        .next(
            Change::NewRows,
            vec![("pedidos.json", next.into_bytes())],
            continues,
        )
        .canaries([mark])
}

type Reading = (String, String, i64, i64, bool, String);

fn readings_table(readings: &[Reading]) -> Table {
    let rows = readings
        .iter()
        .map(|(probe, at, heat, light, is_open, note)| {
            let note = (!note.is_empty()).then(|| note.clone());
            row![probe, at, Cents(*heat), light, is_open, note]
        });
    table(
        "readings",
        &[
            ("probe", Kind::Text),
            ("at", Kind::DateTime),
            ("air.heat", Kind::Decimal),
            ("light", Kind::Integer),
            ("open", Kind::Boolean),
            ("note", Kind::Text),
        ],
    )
    .rows(rows.collect())
}

/// Every object in one line. The last keys can come in another order, or have another name.
fn readings_file(readings: &[Reading], is_moved: bool, light: &str) -> Vec<u8> {
    let lines = readings
        .iter()
        .map(|(probe, at, heat, amount, is_open, note)| {
            let heat = cents(*heat);
            // A program writes a large number with an exponent.
            let amount = if amount % 1000 == 0 {
                format!("{}e3", amount / 1000)
            } else {
                amount.to_string()
            };
            let first = format!(r#""probe": "{probe}", "at": "{at}""#);
            let last = format!(r#""air": {{"heat": {heat}}}, "{light}": {amount}"#);
            let (first, last) = if is_moved {
                (last, first)
            } else {
                (first, last)
            };
            let note = match note.as_str() {
                "" => "null".to_owned(),
                note => Value::from(note).to_string(),
            };
            format!("{{{first}, {last}, \"open\": {is_open}, \"note\": {note}}}\n")
        });
    lines.collect::<String>().into_bytes()
}

fn readings(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut made = |first: i64, count: i64| -> Vec<Reading> {
        (first..first + count)
            .map(|number| {
                let day = Day::new(2026, 5, 1).plus(number / 24).iso();
                let note = match number - first {
                    5 => format!("Door \"north\" stuck,\nsaid {mark}"),
                    11 => "Lamp changed".to_owned(),
                    _ => String::new(),
                };
                (
                    format!("{:03}", number % 5 + 1),
                    format!("{day}T{:02}:30:00", number % 24),
                    random.between(1650, 3199),
                    random.between(4, 90) * if number % 4 == 0 { 1000 } else { 10 },
                    number % 7 == 3,
                    note,
                )
            })
            .collect()
    };
    let readings = made(0, 96);
    let later = made(96, 110);
    let continues = NextResult::Continues {
        tables: vec![readings_table(&later)],
        counts: all_saved(later.len()),
    };
    let renamed = NextResult::Asks {
        same_column: Some(("light".into(), "lux".into())),
        tables: Some(vec![readings_table(&later)]),
    };
    Case::new(
        "greenhouse-readings",
        Gate::Cleaning,
        "en",
        "The probes of a greenhouse write one JSON object in each line, with large numbers as 45e3.",
    )
    .file("readings.ndjson", readings_file(&readings, false, "light"))
    .table(readings_table(&readings))
    .counts(all_saved(readings.len()))
    .next(
        Change::SameColumns,
        vec![("readings.ndjson", readings_file(&later, true, "light"))],
        continues,
    )
    .next(
        Change::RenamedColumn,
        vec![("readings.ndjson", readings_file(&later, false, "lux"))],
        renamed,
    )
    .canaries([mark])
}
