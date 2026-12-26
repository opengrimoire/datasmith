//! The files of the next month, for one file that is one table.

use super::{DOS, cells, date, name_en};
use crate::case::{Case, Cents, Value, all_saved, planted, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Change, Gate, Kind, NextResult, Question, Table};
use crate::words::{Day, money, persona};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;

pub(super) const CASES: &[(&str, Make)] = &[
    ("cobros-del-gimnasio", gym_payments),
    ("guesthouse-bookings", bookings),
    ("becas-por-grupo", scholarships),
    ("fuel-card-statement", fuel_card),
    ("reportes-de-mantenimiento", repairs),
    ("clinic-supplies-order", supplies),
    ("box-office-takings", takings),
];

/// One value of a record, before a file gives it a form.
#[derive(Clone)]
enum Field {
    Empty,
    Text(String),
    Day(Day),
    Whole(i64),
    /// A number with two decimals, in hundredths.
    Hundredths(i64),
}

impl Value for Field {
    fn value(&self) -> Option<String> {
        match self {
            Self::Empty => None,
            Self::Text(text) => Some(text.clone()),
            Self::Day(day) => day.value(),
            Self::Whole(number) => number.value(),
            Self::Hundredths(number) => Cents(*number).value(),
        }
    }
}

impl From<&str> for Field {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Field {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

type Record = Vec<Field>;
type Columns = [(&'static str, Kind)];

/// How a text file writes its days and its numbers with decimals.
#[derive(Clone, Copy)]
struct Form {
    day: fn(Day) -> String,
    number: fn(i64) -> String,
}

/// Days such as `31/01/2026` and numbers such as `1250.50`.
const BRITISH: Form = Form {
    day: Day::day_first,
    number: |value| money(value, '.', None),
};

fn headers(columns: &Columns) -> Vec<&'static str> {
    columns.iter().map(|&(header, _)| header).collect()
}

fn result(columns: &Columns, records: &[Record]) -> Table {
    table("data", columns).rows(
        records
            .iter()
            .map(|record| record.iter().map(Value::value).collect())
            .collect(),
    )
}

/// The run continues, and every row of the new file is saved.
fn continues(columns: &Columns, records: &[Record]) -> NextResult {
    NextResult::Continues {
        tables: vec![result(columns, records)],
        counts: all_saved(records.len()),
    }
}

/// The run asks, and the answer yes gives these records.
fn asks(columns: &Columns, records: &[Record]) -> NextResult {
    NextResult::Asks {
        same_column: None,
        tables: Some(vec![result(columns, records)]),
    }
}

/// The run asks, and no answer makes the file usable.
fn stops() -> NextResult {
    NextResult::Asks {
        same_column: None,
        tables: None,
    }
}

/// The columns of the records in another order. A column whose position is not in `order` is left out.
fn arranged(records: &[Record], order: &[usize]) -> Vec<Record> {
    records
        .iter()
        .map(|record| order.iter().map(|&place| record[place].clone()).collect())
        .collect()
}

/// The records with one more column at a position.
fn with_column(
    records: &[Record],
    place: usize,
    mut field: impl FnMut(usize) -> Field,
) -> Vec<Record> {
    records
        .iter()
        .enumerate()
        .map(|(number, record)| {
            let mut record = record.clone();
            record.insert(place, field(number));
            record
        })
        .collect()
}

/// The records with another value in one column.
fn changed(
    records: &[Record],
    place: usize,
    mut change: impl FnMut(&Field) -> Field,
) -> Vec<Record> {
    records
        .iter()
        .map(|record| {
            let mut record = record.clone();
            record[place] = change(&record[place]);
            record
        })
        .collect()
}

/// The lines of a text file, with the header first.
fn lines(header: &[&str], records: &[Record], form: Form) -> Vec<Vec<String>> {
    let mut lines: Vec<Vec<String>> = vec![header.iter().map(|&name| name.to_owned()).collect()];
    lines.extend(records.iter().map(|record| {
        record
            .iter()
            .map(|field| match field {
                Field::Empty => String::new(),
                Field::Text(text) => text.clone(),
                Field::Day(day) => (form.day)(*day),
                Field::Whole(number) => number.to_string(),
                Field::Hundredths(number) => (form.number)(*number),
            })
            .collect::<Vec<String>>()
    }));
    lines
}

/// The rows of a sheet, with the header first.
fn sheet_rows(header: &[&str], records: &[Record]) -> Vec<Vec<Cell>> {
    let mut rows = vec![cells(header)];
    rows.extend(records.iter().map(|record| {
        record
            .iter()
            .map(|field| match field {
                Field::Empty => Cell::Empty,
                Field::Text(text) => Cell::from(text.as_str()),
                Field::Day(day) => date(*day, "dd/mm/yyyy"),
                Field::Whole(number) => Cell::whole(*number),
                Field::Hundredths(number) => Cell::cents(*number),
            })
            .collect::<Vec<Cell>>()
    }));
    rows
}

fn workbook(name: &str, rows: Vec<Vec<Cell>>) -> Vec<u8> {
    xlsx::write(&Workbook::one(Sheet::new(name, rows)))
}

fn gym_payments(random: &mut Random) -> Case {
    const FILE: &str = "cobros.csv";
    const COLUMNS: &Columns = &[
        ("Recibo", Kind::Text),
        ("Socio", Kind::Text),
        ("Fecha de pago", Kind::Date),
        ("Cuota", Kind::Decimal),
        ("Forma de pago", Kind::Text),
    ];
    const FORM: Form = Form {
        day: Day::day_first,
        number: |value| money(value, ',', Some('.')),
    };
    let mark = planted(random);
    let mut payments = |first: usize, count: usize| -> Vec<Record> {
        (first..first + count)
            .zip(0..)
            .map(|(number, place)| {
                let member = if number == 7 {
                    format!("Gimnasta {mark}")
                } else {
                    persona(random, number).completo()
                };
                // The first month has no payment by transfer and no empty cell.
                let method = match number {
                    66 | 81 => Field::Empty,
                    70 | 74 | 88 => "Transferencia".into(),
                    _ => random.pick(&["Efectivo", "Tarjeta"]).into(),
                };
                let start = if first == 0 {
                    Day::new(2026, 1, 2)
                } else {
                    Day::new(2026, 2, 2)
                };
                vec![
                    format!("G-{:04}", 412 + number).into(),
                    member.into(),
                    Field::Day(start.plus(place / 3)),
                    Field::Hundredths(random.between(35_000, 240_000)),
                    method,
                ]
            })
            .collect()
    };
    let base = payments(0, 64);
    let grown = [base.clone(), payments(64, 30)].concat();
    let usual = |records: &[Record]| lines(&headers(COLUMNS), records, FORM);
    let write = |lines: &[Vec<String>]| encode(&csv(lines, ';', DOS), Encoding::Windows1252);

    // Somebody deleted the content of the last rows, and the program still writes their separators.
    let mut with_blank_rows = usual(&grown);
    with_blank_rows.extend(vec![vec![String::new(); COLUMNS.len()]; 4]);
    let moved = lines(
        &[
            "FORMA DE PAGO",
            "recibo",
            "Fecha  de pago",
            "Socio ",
            "CUOTA",
        ],
        &arranged(&grown, &[4, 0, 2, 1, 3]),
        FORM,
    );
    let ended = with_column(&grown, 3, |number| {
        if number % 19 == 5 {
            Field::Day(Day::new(2026, 3, 31))
        } else {
            Field::Empty
        }
    });
    let ended = lines(
        &[
            "Recibo",
            "Socio",
            "Fecha de pago",
            "Fecha de baja",
            "Cuota",
            "Forma de pago",
        ],
        &ended,
        FORM,
    );
    Case::new(
        "cobros-del-gimnasio",
        Gate::Cleaning,
        "es",
        "Un gimnasio exporta sus cobros cada mes, y después cambia de programa y agrega la fecha de baja.",
    )
    .file(FILE, write(&usual(&base)))
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .next(
        Change::NewRows,
        vec![(FILE, write(&with_blank_rows))],
        continues(COLUMNS, &grown),
    )
    .next(
        Change::SameColumns,
        vec![(FILE, encode(&csv(&moved, ',', "\n"), Encoding::Utf8Mark))],
        continues(COLUMNS, &grown),
    )
    .next(
        Change::NewColumn,
        vec![(FILE, write(&ended))],
        continues(COLUMNS, &grown),
    )
    .canaries([mark])
}

fn bookings(random: &mut Random) -> Case {
    const FILE: &str = "bookings.xlsx";
    const COLUMNS: &Columns = &[
        ("Booking", Kind::Text),
        ("Check in", Kind::Date),
        ("Nights", Kind::Integer),
        ("Guest", Kind::Text),
        ("Paid", Kind::Decimal),
    ];
    let mark = planted(random);
    let mut stays = |first: i64, count: i64, start: Day| -> Vec<Record> {
        (0..count)
            .map(|number| {
                let guest = if number == 11 {
                    format!("Alex {mark}")
                } else {
                    name_en(random)
                };
                vec![
                    format!("B-{}", first + number).into(),
                    Field::Day(start.plus(number / 2)),
                    Field::Whole(random.between(1, 14)),
                    guest.into(),
                    Field::Hundredths(random.between(6_500, 190_000)),
                ]
            })
            .collect()
    };
    let base = stays(1_201, 84, Day::new(2026, 1, 3));
    // A calmer season, with one guest who did not pay yet.
    let mut calm = stays(1_285, 70, Day::new(2026, 2, 14));
    calm[23][4] = Field::Empty;
    let new = stays(1_285, 92, Day::new(2026, 2, 14));

    let deposits = with_column(&new, 4, |_| Field::Hundredths(random.between(20, 60) * 100));
    let typed = changed(&new, 1, |field| match field {
        Field::Day(day) => day.month_first().into(),
        other => other.clone(),
    });
    let write =
        |header: &[&str], records: &[Record]| workbook("Bookings", sheet_rows(header, records));
    Case::new(
        "guesthouse-bookings",
        Gate::Cleaning,
        "en",
        "A guesthouse keeps its bookings in a workbook, and a new receptionist changes how the sheet is filled in.",
    )
    .file(FILE, write(&headers(COLUMNS), &base))
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .next(
        Change::NewRows,
        vec![(FILE, write(&headers(COLUMNS), &calm))],
        continues(COLUMNS, &calm),
    )
    .next(
        Change::RenamedColumn,
        vec![(
            FILE,
            write(
                &["Booking", "Check in", "Nights", "Guest", "Deposit", "Total paid"],
                &deposits,
            ),
        )],
        NextResult::Asks {
            same_column: Some(("Paid".into(), "Total paid".into())),
            tables: Some(vec![result(COLUMNS, &new)]),
        },
    )
    .next(
        Change::OtherFormat,
        vec![(FILE, write(&headers(COLUMNS), &typed))],
        asks(COLUMNS, &new),
    )
    .canaries([mark])
}

fn scholarships(random: &mut Random) -> Case {
    const FILE: &str = "becas.xlsx";
    const COLUMNS: &Columns = &[
        ("Matrícula", Kind::Text),
        ("Alumno", Kind::Text),
        ("Grupo", Kind::Text),
        ("Promedio", Kind::Decimal),
        ("Ingreso", Kind::Date),
    ];
    let mark = planted(random);
    let mut students = |count: usize| -> Vec<Record> {
        (0..count)
            .zip(0..)
            .map(|(number, place)| {
                let name = if number == 2 {
                    format!("Alumno {mark}")
                } else {
                    persona(random, number).completo()
                };
                let group = format!("{}{}", random.between(1, 6), random.pick(&["A", "B", "C"]));
                vec![
                    format!("{:07}", 24_513 + 3 * place).into(),
                    name.into(),
                    group.into(),
                    Field::Hundredths(random.between(801, 999)),
                    Field::Day(Day::new(2025, 8, 4).plus(place)),
                ]
            })
            .collect()
    };
    let base = students(75);
    let new = students(79);
    let few = &new[..4];
    let notes = with_column(&arranged(&new, &[0, 1, 2, 4]), 4, |number| {
        if number % 9 == 4 {
            "Entregó sus documentos tarde".into()
        } else {
            Field::Empty
        }
    });
    let write =
        |header: &[&str], records: &[Record]| workbook("Becas", sheet_rows(header, records));
    let file = write(&headers(COLUMNS), &base);
    Case::new(
        "becas-por-grupo",
        Gate::Cleaning,
        "es",
        "Una escuela manda su lista de becas: una vez sin una columna, una vez casi vacía y una vez la misma lista.",
    )
    .file(FILE, file.clone())
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .next(
        Change::MissingColumn,
        vec![(
            FILE,
            write(
                &["Matrícula", "Alumno", "Grupo", "Ingreso", "Observaciones"],
                &notes,
            ),
        )],
        stops(),
    )
    .next(
        Change::FarFewerRows,
        vec![(FILE, write(&headers(COLUMNS), few))],
        asks(COLUMNS, few),
    )
    .next(
        Change::SameFile,
        vec![(FILE, file)],
        NextResult::AlreadyLoaded {},
    )
    .canaries([mark])
}

fn fuel_card(random: &mut Random) -> Case {
    const FILE: &str = "fuel_card.csv";
    const COLUMNS: &Columns = &[
        ("Card", Kind::Text),
        ("Filled on", Kind::Date),
        ("Site", Kind::Text),
        ("Litres", Kind::Decimal),
        ("Total", Kind::Decimal),
    ];
    let mark = planted(random);
    let site = format!("Services {mark}");
    let mut fills = |count: i64, day: fn(i64) -> Day| -> Vec<Record> {
        (0..count)
            .map(|number| {
                let place = if number == 5 {
                    site.as_str()
                } else {
                    random.pick(&["Harbour Road", "Mill Lane", "Station Street"])
                };
                // The card has a price for each litre that changes a little, so both numbers belong together.
                let litres = random.between(1_801, 7_499);
                let price = random.between(138, 156);
                vec![
                    format!("0071 44{:02}", random.between(10, 24)).into(),
                    Field::Day(day(number)),
                    place.into(),
                    Field::Hundredths(litres),
                    Field::Hundredths(litres * price / 100),
                ]
            })
            .collect()
    };
    let base = fills(72, |number| Day::new(2026, 1, 5).plus(number / 2));
    // An early statement, whose days all could be a month too. The first file already showed the order.
    let early = fills(66, |number| Day::new(2026, 4, 1).plus(number * 12 / 66));
    let new = fills(78, |number| Day::new(2026, 2, 10).plus(number / 2));
    // The supplier now writes the total in pence, under the same header.
    let pence = changed(&new, 4, |field| match field {
        Field::Hundredths(number) => Field::Whole(*number),
        other => other.clone(),
    });
    let write = |records: &[Record]| {
        encode(
            &csv(&lines(&headers(COLUMNS), records, BRITISH), ',', DOS),
            Encoding::Utf8,
        )
    };
    Case::new(
        "fuel-card-statement",
        Gate::Cleaning,
        "en",
        "The supplier of a fuel card sends one early statement, and later writes its totals in pence and not in pounds.",
    )
    .file(FILE, write(&base))
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .next(
        Change::NewRows,
        vec![(FILE, write(&early))],
        continues(COLUMNS, &early),
    )
    .next(Change::OtherFormat, vec![(FILE, write(&pence))], stops())
    .canaries([mark])
}

fn repairs(random: &mut Random) -> Case {
    const FILE: &str = "reportes.csv";
    const COLUMNS: &Columns = &[
        ("Folio", Kind::Text),
        ("Fecha de reporte", Kind::Date),
        ("Edificio", Kind::Text),
        ("Horas", Kind::Decimal),
        ("Costo", Kind::Decimal),
    ];
    let mark = planted(random);
    let hall = format!("Nave {mark}");
    let mut reports = |first: i64, count: i64, start: Day| -> Vec<Record> {
        (0..count)
            .map(|number| {
                let building = if number == 9 {
                    hall.as_str()
                } else {
                    random.pick(&["Torre Norte", "Torre Sur", "Almacén", "Comedor"])
                };
                vec![
                    format!("MT-{:05}", first + number).into(),
                    Field::Day(start.plus(number / 2)),
                    building.into(),
                    Field::Hundredths(random.between(2, 38) * 25),
                    Field::Hundredths(random.between(12_000, 980_000)),
                ]
            })
            .collect()
    };
    let base = reports(140, 68, Day::new(2026, 1, 8));
    let new = reports(208, 73, Day::new(2026, 2, 11));
    let write = |header: &[&str], records: &[Record], form: Form| {
        encode(
            &csv(&lines(header, records, form), ',', "\n"),
            Encoding::Utf8,
        )
    };
    let technicians = with_column(&new, 3, |number| {
        ["Ramiro", "Elsa", "Tomás", "Nadia"][number % 4].into()
    });
    let iso = Form {
        day: Day::iso,
        ..BRITISH
    };
    Case::new(
        "reportes-de-mantenimiento",
        Gate::Cleaning,
        "es",
        "Mantenimiento cambia su sistema de reportes: otro nombre para el edificio, otras fechas y un reporte incompleto.",
    )
    .file(FILE, write(&headers(COLUMNS), &base, BRITISH))
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .next(
        Change::RenamedColumn,
        vec![(
            FILE,
            write(
                &["Folio", "Fecha de reporte", "Inmueble", "Técnico", "Horas", "Costo"],
                &technicians,
                BRITISH,
            ),
        )],
        NextResult::Asks {
            same_column: Some(("Edificio".into(), "Inmueble".into())),
            tables: Some(vec![result(COLUMNS, &new)]),
        },
    )
    // A day that starts with its year can only be read in one way.
    .next(
        Change::OtherFormat,
        vec![(FILE, write(&headers(COLUMNS), &new, iso))],
        continues(COLUMNS, &new),
    )
    .next(
        Change::MissingColumn,
        vec![(
            FILE,
            write(
                &["Folio", "Edificio", "Horas", "Costo"],
                &arranged(&new, &[0, 2, 3, 4]),
                BRITISH,
            ),
        )],
        stops(),
    )
    .canaries([mark])
}

fn supplies(random: &mut Random) -> Case {
    const FILE: &str = "supplies.xlsx";
    const COLUMNS: &Columns = &[
        ("Item code", Kind::Text),
        ("Item", Kind::Text),
        ("Ordered on", Kind::Date),
        ("Packs", Kind::Integer),
        ("Unit price", Kind::Decimal),
    ];
    const ITEMS: &[&str] = &[
        "Cotton swabs",
        "Paper gowns",
        "Nitrile gloves",
        "Face masks",
        "Elastic bandage",
        "Saline solution",
    ];
    let mark = planted(random);
    let mut orders = |first: i64, count: i64| -> Vec<Record> {
        (first..first + count)
            .map(|number| {
                let item = if number == 13 {
                    format!("Cold pack {mark}")
                } else {
                    random.pick(ITEMS).to_owned()
                };
                vec![
                    format!("{:05}", 418 + number).into(),
                    item.into(),
                    Field::Day(Day::new(2026, 1, 6).plus(number / 2)),
                    Field::Whole(random.between(1, 48)),
                    Field::Hundredths(random.between(215, 8_900)),
                ]
            })
            .collect()
    };
    let base = orders(0, 58);
    let grown = [base.clone(), orders(58, 21)].concat();
    let report = |notes: &[&str], header: &[&str], records: &[Record]| {
        let mut rows = vec![cells(&["Orders of medical supplies"])];
        rows.extend(notes.iter().map(|&note| cells(&[note])));
        rows.push(vec![]);
        rows.extend(sheet_rows(header, records));
        Sheet::new("Orders", rows)
    };
    let one = |sheet: Sheet| xlsx::write(&Workbook::one(sheet));

    // The notes under the title push the header two rows down.
    let notes = [
        "Prepared by the front desk",
        "Prices do not include delivery",
    ];
    let lower = report(&notes, &headers(COLUMNS), &grown);
    let cover = Sheet::new(
        "Read me",
        vec![
            cells(&["The orders are in the next sheet."]),
            cells(&["Ask the front desk before you change them."]),
        ],
    );
    let covered = Workbook {
        sheets: vec![
            cover,
            report(
                &[],
                &["ITEM CODE", "ITEM", "UNIT PRICE", "PACKS", "ORDERED ON"],
                &arranged(&grown, &[0, 1, 4, 3, 2]),
            ),
        ],
        ..Workbook::default()
    };
    let received = with_column(&grown, 3, |_| Field::Whole(random.between(0, 48)));
    let received = report(
        &[],
        &[
            "Item code",
            "Item",
            "Ordered on",
            "Packs received",
            "Packs",
            "Unit price",
        ],
        &received,
    );
    Case::new(
        "clinic-supplies-order",
        Gate::Cleaning,
        "en",
        "A clinic reports its orders under a title, and each month somebody adds something around the same table.",
    )
    .file(FILE, one(report(&[], &headers(COLUMNS), &base)))
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .question(Question::HeaderRow {
        file: FILE.into(),
        row: 3,
    })
    .next(
        Change::NewRows,
        vec![(FILE, one(lower))],
        continues(COLUMNS, &grown),
    )
    .next(
        Change::SameColumns,
        vec![(FILE, xlsx::write(&covered))],
        continues(COLUMNS, &grown),
    )
    .next(
        Change::NewColumn,
        vec![(FILE, one(received))],
        continues(COLUMNS, &grown),
    )
    .canaries([mark])
}

fn takings(random: &mut Random) -> Case {
    const FILE: &str = "takings.txt";
    const COLUMNS: &Columns = &[
        ("Batch", Kind::Text),
        ("Sold on", Kind::Date),
        ("Show", Kind::Text),
        ("Seats", Kind::Integer),
        ("Takings", Kind::Decimal),
    ];
    let mark = planted(random);
    let premiere = format!("The {mark} mystery");
    let mut batches = |first: i64, count: i64, start: Day| -> Vec<Record> {
        (0..count)
            .map(|number| {
                let show = if number == 3 {
                    premiere.as_str()
                } else {
                    random.pick(&["Winter songs", "The lost umbrella", "Puppets, part 2"])
                };
                vec![
                    format!("TK{:04}", first + number).into(),
                    Field::Day(start.plus(number / 3)),
                    show.into(),
                    Field::Whole(random.between(1, 180)),
                    Field::Hundredths(random.between(1_250, 410_000)),
                ]
            })
            .collect()
    };
    let base = batches(301, 96, Day::new(2026, 1, 9));
    let new = batches(397, 101, Day::new(2026, 2, 10));
    let few = &new[..6];
    // The header is there, but the program did not export any amount.
    let unpaid = changed(&new, 4, |_| Field::Empty);
    let write = |records: &[Record]| {
        encode(
            &csv(&lines(&headers(COLUMNS), records, BRITISH), '\t', DOS),
            Encoding::Utf16,
        )
    };
    let file = write(&base);
    Case::new(
        "box-office-takings",
        Gate::Cleaning,
        "en",
        "A theatre saves its takings as Unicode text: one export stops early, one has no amounts and one is an old file.",
    )
    .file(FILE, file.clone())
    .table(result(COLUMNS, &base))
    .counts(all_saved(base.len()))
    .next(
        Change::FarFewerRows,
        vec![(FILE, write(few))],
        asks(COLUMNS, few),
    )
    .next(
        Change::OtherFormat,
        vec![(FILE, write(&unpaid))],
        asks(COLUMNS, &unpaid),
    )
    .next(
        Change::SameFile,
        vec![(FILE, file)],
        NextResult::AlreadyLoaded {},
    )
    .canaries([mark])
}
