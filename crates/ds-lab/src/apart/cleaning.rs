//! Cleaning steps, and the files of the next month.

use super::{DOS, cells, date, name_en};
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::cases::Make;
use crate::random::Random;
use crate::truth::{Change, Cleaning, Gate, Kind, NextResult, Question, Table};
use crate::words::{Day, PRODUCTOS, money};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("presupuesto-por-area", budget),
    ("donations-typed-twice", donations),
    ("attendance-printout", attendance),
    ("almacen-mes-siguiente", stock_next),
    ("deliveries-report-next", deliveries_next),
];

fn budget(random: &mut Random) -> Case {
    const MONTHS: [&str; 4] = ["Ene 2026", "Feb 2026", "Mar 2026", "Abr 2026"];
    const AREAS: [(&str, &[&str]); 3] = [
        (
            "Operación",
            &["Renta", "Energía", "Mantenimiento", "Fletes"],
        ),
        ("Ventas", &["Comisiones", "Publicidad", "Viáticos"]),
        (
            "Administración",
            &[
                "Papelería",
                "Internet",
                "Honorarios",
                "Seguros",
                "Capacitación",
            ],
        ),
    ];
    let mark = planted(random);
    let mut header = cells(&["Área", "Cuenta"]);
    header.extend(MONTHS.map(Cell::from));
    let mut sheet_rows = vec![
        cells(&["Presupuesto por área"]),
        cells(&["Cifras en pesos, primer cuatrimestre"]),
        vec![],
        header,
    ];
    let mut merges = vec![(0, 0, 0, 5), (1, 0, 1, 5)];
    let mut rows = Vec::new();
    let mut read = 0;
    let mut complete = [0; 4];
    for (area, accounts) in AREAS {
        let first = sheet_rows.len();
        merges.push((first, 0, first + accounts.len() - 1, 0));
        let mut subtotal = [0; 4];
        for (place, account) in accounts.iter().enumerate() {
            let account = if *account == "Honorarios" {
                format!("{account} {mark}")
            } else {
                (*account).to_owned()
            };
            let mut cell_row = cells(&[if place == 0 { area } else { "" }, &account]);
            for (month, name) in MONTHS.iter().enumerate() {
                let amount = random.between(150_000, 6_000_000);
                subtotal[month] += amount;
                complete[month] += amount;
                cell_row.push(Cell::cents(amount));
                rows.push(row![area, account, *name, Cents(amount)]);
            }
            sheet_rows.push(cell_row);
            read += 1;
        }
        let mut last = cells(&[&format!("Total {area}"), ""]);
        last.extend(subtotal.map(Cell::cents));
        sheet_rows.push(last);
    }
    let mut last = cells(&["Total general", ""]);
    last.extend(complete.map(Cell::cents));
    sheet_rows.push(last);
    let mut sheet = Sheet::new("Presupuesto", sheet_rows);
    sheet.merges = merges;
    let columns = [
        ("Área", Kind::Text),
        ("Cuenta", Kind::Text),
        ("Mes", Kind::Text),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "presupuesto-por-area",
        Gate::Cleaning,
        "es",
        "El presupuesto tiene un mes en cada columna, el área en una celda combinada y un total después de cada área.",
    )
    .file("presupuesto.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("presupuesto", &columns).rows(rows))
    .counts(some_removed(read, AREAS.len() + 1))
    .question(Question::HeaderRow { file: "presupuesto.xlsx".into(), row: 4 })
    .cleaning(Cleaning::FillDown { column: "Área".into() })
    .cleaning(Cleaning::ColumnsIntoRows {
        columns: MONTHS.map(str::to_owned).to_vec(),
        name_column: "Mes".into(),
        value_column: "Importe".into(),
    })
    .canaries([mark])
}

fn donations(random: &mut Random) -> Case {
    const GROUPS: &[&[&str]] = &[
        &[
            "Riverside Community Center",
            "RIVERSIDE COMMUNITY CENTER",
            "Riverside Comunity Center",
            "Community Center Riverside",
        ],
        &["Harlow & Sons", "HARLOW & SONS", "Harlow and Sons"],
        &["St. Mark's School", "St Marks School", "ST. MARK'S SCHOOL"],
        // Two different places whose names look alike. They stay apart.
        &["Lakeside Dental Clinic"],
        &["Lakewood Public Library"],
    ];
    let mark = planted(random);
    // Every spelling is there one time, and the other rows have the right one, so it is always the most frequent.
    let mut donors: Vec<(usize, usize)> = GROUPS
        .iter()
        .enumerate()
        .flat_map(|(group, names)| (0..names.len()).map(move |place| (group, place)))
        .collect();
    donors.extend((donors.len()..70).map(|number| (number % GROUPS.len(), 0)));
    random.shuffle(&mut donors);

    let mut lines = vec![line!["Receipt", "Donor", "Received", "Amount", "Method"]];
    let mut rows = Vec::new();
    let mut repeated = 0;
    for (number, &(group, place)) in (0..).zip(&donors) {
        let names = GROUPS[group];
        let receipt = if number == 35 {
            mark.clone()
        } else {
            format!("D-{}", 2001 + number)
        };
        let day = Day::new(2026, 2, 10).plus(number / 2);
        let amount = random.between(1_000, 250_000);
        let method = random.pick(&["Cash", "Card", "Bank transfer"]);
        let shown = match number % 7 {
            2 => format!("{}  ", names[place]),
            5 => names[place].replacen(' ', "   ", 1),
            _ => names[place].to_owned(),
        };
        lines.push(line![
            receipt,
            shown,
            day.iso(),
            money(amount, '.', None),
            method
        ]);
        if number % 11 == 3 {
            // A second person typed the same receipt again, with another spelling or an extra space.
            repeated += 1;
            let again = names
                .get(1)
                .map_or_else(|| format!(" {}", names[0]), |&name| name.to_owned());
            lines.push(line![
                receipt,
                again,
                day.iso(),
                money(amount, '.', None),
                method
            ]);
        }
        rows.push(row![receipt, names[0], day, Cents(amount), method]);
    }
    let columns = [
        ("Receipt", Kind::Text),
        ("Donor", Kind::Text),
        ("Received", Kind::Date),
        ("Amount", Kind::Decimal),
        ("Method", Kind::Text),
    ];
    let groups = GROUPS
        .iter()
        .filter(|names| names.len() > 1)
        .map(|names| names.iter().map(|&name| name.to_owned()).collect())
        .collect();
    let saved = rows.len();
    Case::new(
        "donations-typed-twice",
        Gate::Cleaning,
        "en",
        "Two volunteers typed the same pile of receipts, each one with their own spelling of the donors.",
    )
    .file("donations.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("donations", &columns).rows(rows))
    .counts(some_removed(saved, repeated))
    .cleaning(Cleaning::Spaces { column: "Donor".into() })
    .cleaning(Cleaning::Spellings { column: "Donor".into(), groups })
    .cleaning(Cleaning::ExactDuplicates {})
    .canaries([mark])
}

fn attendance(random: &mut Random) -> Case {
    const PAGE: usize = 18;
    let mark = planted(random);
    let header = line!["Team", "Name", "Day", "Hours", "Remarks"];
    let mut lines = vec![header.clone()];
    let mut rows = Vec::new();
    let mut headers = 0;
    for team in ["Kitchen", "Reception", "Laundry", "Garden"] {
        for number in 0..14 {
            if !rows.is_empty() && rows.len().is_multiple_of(PAGE) {
                // Each printed page starts with the header again.
                lines.push(header.clone());
                headers += 1;
            }
            let name = if rows.len() == 40 {
                format!("Zoë {mark}")
            } else {
                name_en(random)
            };
            let shown = match rows.len() % 6 {
                1 => format!("{name}  "),
                3 => name.replacen(' ', "  ", 1),
                5 => name.replacen(' ', "\u{a0}", 1),
                _ => name.clone(),
            };
            let day = Day::new(2026, 5, 4).plus(number);
            let hours = random.between(6, 20) * 50;
            let tenths = hours / 10;
            // Only the first row of each team has its name.
            let shown_team = if number == 0 { team } else { "" };
            lines.push(line![
                shown_team,
                shown,
                day.day_first(),
                format!("{}.{}", tenths / 10, tenths % 10),
                ""
            ]);
            rows.push(row![team, name, day, Cents(hours)]);
        }
    }
    let columns = [
        ("Team", Kind::Text),
        ("Name", Kind::Text),
        ("Day", Kind::Date),
        ("Hours", Kind::Decimal),
    ];
    let saved = rows.len();
    Case::new(
        "attendance-printout",
        Gate::Cleaning,
        "en",
        "A printed attendance list saved as text: the header repeats on each page, and only one row has the team.",
    )
    .file("attendance.csv", encode(&csv(&lines, ',', DOS), Encoding::Windows1252))
    .table(table("attendance", &columns).rows(rows))
    .counts(some_removed(saved, headers))
    .cleaning(Cleaning::FillDown { column: "Team".into() })
    .cleaning(Cleaning::Spaces { column: "Name".into() })
    .cleaning(Cleaning::EmptyColumns {})
    .canaries([mark])
}

/// One article of a warehouse.
#[derive(Clone)]
struct Article {
    code: String,
    name: String,
    day: Day,
    pieces: i64,
    cost: i64,
}

const STOCK_HEADERS: [&str; 5] = [
    "Código",
    "Descripción",
    "Última entrada",
    "Existencia",
    "Costo",
];

fn articles(random: &mut Random, first: i64, count: i64, mark: &str) -> Vec<Article> {
    (0..count)
        .map(|number| Article {
            code: format!("{:06}", 700 + first + number),
            name: if first + number == 4 {
                format!("Mermelada {mark}")
            } else {
                PRODUCTOS[random.index(PRODUCTOS.len())].0.to_owned()
            },
            day: Day::new(2026, 1, 3).plus(first + number),
            pieces: random.between(0, 900),
            cost: random.between(1_500, 480_000),
        })
        .collect()
}

fn stock_table(articles: &[Article]) -> Table {
    let kinds = [
        Kind::Text,
        Kind::Text,
        Kind::Date,
        Kind::Integer,
        Kind::Decimal,
    ];
    let columns: Vec<(&str, Kind)> = STOCK_HEADERS.into_iter().zip(kinds).collect();
    table("almacen", &columns).rows(
        articles
            .iter()
            .map(|article| {
                row![
                    article.code,
                    article.name,
                    article.day,
                    article.pieces,
                    Cents(article.cost)
                ]
            })
            .collect(),
    )
}

/// Writes a file of the warehouse. The header comes first, and `cells` gives the cells of each article.
fn stock_file(
    header: Vec<String>,
    articles: &[Article],
    cells: impl Fn(&Article) -> Vec<String>,
) -> Vec<u8> {
    let mut lines = vec![header];
    lines.extend(articles.iter().map(cells));
    encode(&csv(&lines, ',', DOS), Encoding::Utf8Mark)
}

fn stock_next(random: &mut Random) -> Case {
    const FILE: &str = "almacen.csv";
    let mark = planted(random);
    let base = articles(random, 0, 60, &mark);
    let grown = [base.clone(), articles(random, 60, 14, &mark)].concat();
    let new = articles(random, 0, 67, &mark);
    let header = || STOCK_HEADERS.map(str::to_owned).to_vec();
    let usual = |article: &Article| {
        line![
            article.code,
            article.name,
            article.day.day_first(),
            article.pieces,
            money(article.cost, '.', None)
        ]
    };
    let file = stock_file(header(), &base, usual);

    let moved = stock_file(
        line![
            "COSTO",
            "codigo",
            "Existencia ",
            "descripcion",
            "ULTIMA ENTRADA"
        ],
        &grown,
        |article| {
            line![
                money(article.cost, '.', None),
                article.code,
                article.pieces,
                article.name,
                article.day.day_first(),
            ]
        },
    );
    let added = stock_file(
        line![
            "Código",
            "Descripción",
            "Pasillo",
            "Última entrada",
            "Existencia",
            "Costo"
        ],
        &new,
        |article| {
            let mut cells = usual(article);
            cells.insert(2, format!("Pasillo {}", 1 + article.pieces % 7));
            cells
        },
    );
    let commas = stock_file(header(), &new, |article| {
        let mut cells = usual(article);
        cells[4] = money(article.cost, ',', Some('.'));
        cells
    });
    Case::new(
        "almacen-mes-siguiente",
        Gate::Cleaning,
        "es",
        "El almacén manda su lista cada mes: con encabezados distintos, con una columna más o con otra marca decimal.",
    )
    .file(FILE, file.clone())
    .table(stock_table(&base))
    .counts(all_saved(base.len()))
    .next(
        Change::SameColumns,
        vec![(FILE, moved)],
        NextResult::Continues { tables: vec![stock_table(&grown)], counts: all_saved(grown.len()) },
    )
    .next(
        Change::NewColumn,
        vec![(FILE, added)],
        NextResult::Continues { tables: vec![stock_table(&new)], counts: all_saved(new.len()) },
    )
    .next(
        Change::OtherFormat,
        vec![(FILE, commas)],
        NextResult::Asks { same_column: None, tables: Some(vec![stock_table(&new)]) },
    )
    .next(Change::SameFile, vec![(FILE, file)], NextResult::AlreadyLoaded {})
    .canaries([mark])
}

/// One delivery of a carrier.
#[derive(Clone)]
struct Delivery {
    number: String,
    day: Day,
    warehouse: String,
    pallets: i64,
    charge: i64,
}

/// The columns of a report of deliveries.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Report {
    /// As in the first month.
    Usual,
    /// The warehouse has another header, and there is one more column.
    Renamed,
    /// The number of pallets is not there.
    WithoutPallets,
}

fn deliveries(random: &mut Random, first: i64, count: i64, mark: &str) -> Vec<Delivery> {
    let old_mill = format!("Old Mill {mark}");
    let warehouses = ["North Dock", "South Dock", "Airport", old_mill.as_str()];
    (0..count)
        .map(|number| Delivery {
            number: format!("DV{:05}", 300 + first + number),
            day: Day::new(2026, 3, 1).plus((first + number) / 2),
            // The first deliveries use every warehouse.
            warehouse: usize::try_from(number)
                .ok()
                .and_then(|place| warehouses.get(place).copied())
                .unwrap_or_else(|| random.pick(&warehouses))
                .to_owned(),
            pallets: random.between(1, 33),
            charge: random.between(4_000, 380_000),
        })
        .collect()
}

fn deliveries_table(deliveries: &[Delivery]) -> Table {
    let columns = [
        ("Delivery", Kind::Text),
        ("Arrived", Kind::Date),
        ("Warehouse", Kind::Text),
        ("Pallets", Kind::Integer),
        ("Charge", Kind::Decimal),
    ];
    table("deliveries", &columns).rows(
        deliveries
            .iter()
            .map(|one| {
                row![
                    one.number,
                    one.day,
                    one.warehouse,
                    one.pallets,
                    Cents(one.charge)
                ]
            })
            .collect(),
    )
}

/// Writes the report: a title, the header in the third row, the deliveries and a total.
fn deliveries_file(deliveries: &[Delivery], report: Report) -> Vec<u8> {
    const CHECKERS: [&str; 5] = ["Alice", "Brian", "Clara", "Daniel", "Emma"];
    let place = if report == Report::Renamed {
        "Site"
    } else {
        "Warehouse"
    };
    let mut table_rows = vec![cells(&["Delivery", "Arrived", place, "Pallets", "Charge"])];
    table_rows.extend(deliveries.iter().map(|one| {
        vec![
            one.number.as_str().into(),
            date(one.day, "dd/mm/yyyy"),
            one.warehouse.as_str().into(),
            Cell::whole(one.pallets),
            Cell::cents(one.charge),
        ]
    }));
    table_rows.push(vec![
        "Total".into(),
        Cell::Empty,
        Cell::Empty,
        Cell::whole(deliveries.iter().map(|one| one.pallets).sum()),
        Cell::cents(deliveries.iter().map(|one| one.charge).sum()),
    ]);
    let last = table_rows.len() - 1;
    for (position, cell_row) in table_rows.iter_mut().enumerate() {
        match report {
            Report::Usual => {}
            Report::Renamed if position == 0 => cell_row.push("Checked by".into()),
            Report::Renamed if position == last => {}
            Report::Renamed => cell_row.push(CHECKERS[position % CHECKERS.len()].into()),
            Report::WithoutPallets => {
                cell_row.remove(3);
            }
        }
    }
    let mut sheet_rows = vec![cells(&["Monthly report of deliveries"]), vec![]];
    sheet_rows.extend(table_rows);
    let mut sheet = Sheet::new("Report", sheet_rows);
    sheet.merges = vec![(0, 0, 0, 4)];
    xlsx::write(&Workbook::one(sheet))
}

fn deliveries_next(random: &mut Random) -> Case {
    const FILE: &str = "deliveries.xlsx";
    let mark = planted(random);
    let base = deliveries(random, 0, 80, &mark);
    let grown = [base.clone(), deliveries(random, 80, 41, &mark)].concat();
    let new = deliveries(random, 0, 86, &mark);
    let few = &new[..5];
    Case::new(
        "deliveries-report-next",
        Gate::Cleaning,
        "en",
        "A carrier sends a report with a title and a total every month, and one day it changes without a word.",
    )
    .file(FILE, deliveries_file(&base, Report::Usual))
    .table(deliveries_table(&base))
    .counts(some_removed(base.len(), 1))
    .question(Question::HeaderRow { file: FILE.into(), row: 3 })
    .next(
        Change::NewRows,
        vec![(FILE, deliveries_file(&grown, Report::Usual))],
        NextResult::Continues { tables: vec![deliveries_table(&grown)], counts: some_removed(grown.len(), 1) },
    )
    .next(
        Change::RenamedColumn,
        vec![(FILE, deliveries_file(&new, Report::Renamed))],
        NextResult::Asks {
            same_column: Some(("Warehouse".into(), "Site".into())),
            tables: Some(vec![deliveries_table(&new)]),
        },
    )
    .next(
        Change::MissingColumn,
        vec![(FILE, deliveries_file(&new, Report::WithoutPallets))],
        NextResult::Asks { same_column: None, tables: None },
    )
    .next(
        Change::FarFewerRows,
        vec![(FILE, deliveries_file(few, Report::Usual))],
        NextResult::Asks { same_column: None, tables: Some(vec![deliveries_table(few)]) },
    )
    .canaries([mark])
}
