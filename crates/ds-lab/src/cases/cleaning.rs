//! Files that need cleaning steps, and the files of the next month.

use super::Make;
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::random::Random;
use crate::truth::{Change, Cleaning, Gate, Kind, NextResult, Question, Table};
use crate::words::{
    CIUDADES, Day, FIRST_NAMES, LAST_NAMES, MESES, PRODUCTOS, PRODUCTS, money, persona,
};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("ventas-por-mes", months_in_columns),
    ("nombres-cinco-formas", five_spellings),
    ("double-export", exact_duplicates),
    ("latest-version-stays", duplicates_by_key),
    ("espacios-ocultos", hidden_spaces),
    ("grupos-combinados", merged_groups),
    ("printed-pages", printed_pages),
    ("next-month-same-shape", next_same_shape),
    ("mes-siguiente-columna-cambiada", next_columns),
    ("next-month-other-values", next_values),
    ("next-month-new-sheet", next_sheets),
    ("mes-siguiente-otro-programa", next_formats),
    ("next-month-quiet-formats", next_quiet_formats),
    ("next-month-other-headers", next_headers),
    ("mes-siguiente-normal", next_normal),
    ("mes-siguiente-otra-exportacion", next_exports),
    ("next-month-rare-values", next_rare),
];

fn months_in_columns(random: &mut Random) -> Case {
    let mark = planted(random);
    let months = &MESES[..6];
    let mut cells = vec![
        vec!["Ventas por producto, enero a junio de 2026".into()],
        vec![],
    ];
    let mut header: Vec<Cell> = vec!["Producto".into()];
    header.extend(months.iter().map(|&month| Cell::from(month)));
    cells.push(header);
    let mut rows = Vec::new();
    let mut totals = vec![0; months.len()];
    for (number, (product, _)) in PRODUCTOS.iter().enumerate() {
        let product = if number == 7 {
            format!("{product} {mark}")
        } else {
            (*product).to_owned()
        };
        let mut cell_row: Vec<Cell> = vec![product.as_str().into()];
        for (place, month) in months.iter().enumerate() {
            let amount = random.between(100_000, 5_000_000);
            totals[place] += amount;
            cell_row.push(Cell::cents(amount));
            rows.push(row![product, *month, Cents(amount)]);
        }
        cells.push(cell_row);
    }
    let mut last: Vec<Cell> = vec!["TOTAL".into()];
    last.extend(totals.iter().map(|&total| Cell::cents(total)));
    cells.push(last);
    let mut sheet = Sheet::new("Ventas", cells);
    sheet.merges = vec![(0, 0, 0, 6)];
    let columns = [
        ("Producto", Kind::Text),
        ("Mes", Kind::Text),
        ("Ventas", Kind::Decimal),
    ];
    Case::new(
        "ventas-por-mes",
        Gate::Cleaning,
        "es",
        "El reporte clásico: un mes en cada columna, con título arriba y totales abajo.",
    )
    .file("ventas_por_mes.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("ventas", &columns).rows(rows))
    .counts(some_removed(PRODUCTOS.len(), 1))
    .question(Question::HeaderRow {
        file: "ventas_por_mes.xlsx".into(),
        row: 3,
    })
    .cleaning(Cleaning::ColumnsIntoRows {
        columns: months.iter().map(|&month| month.to_owned()).collect(),
        name_column: "Mes".into(),
        value_column: "Ventas".into(),
    })
    .canaries([mark])
}

fn five_spellings(random: &mut Random) -> Case {
    const GROUPS: &[&[&str]] = &[
        &[
            "Distribuidora González",
            "DISTRIBUIDORA GONZALEZ",
            "Distribuidora Gonzalez",
            "distribuidora gonzález",
            "González Distribuidora",
        ],
        &[
            "Papelería El Águila",
            "Papeleria El Aguila",
            "PAPELERÍA EL ÁGUILA",
        ],
        &["Abarrotes Núñez", "Abarrotes Nuñez", "ABARROTES NÚÑEZ"],
        // Two different companies whose names look alike. They stay apart.
        &["Transportes del Norte"],
        &["Transportes del Noreste"],
    ];
    let mark = planted(random);
    let mut lines = vec![line!["Factura", "Proveedor", "Fecha", "Importe"]];
    let mut rows = Vec::new();
    for number in 0..80 {
        // The right spelling is always the most frequent one of its group.
        let group = GROUPS[random.index(GROUPS.len())];
        let (group, place) = match number {
            0..5 => (GROUPS[0], number),
            5..8 => (GROUPS[1], number - 5),
            8..11 => (GROUPS[2], number - 8),
            20..38 => (GROUPS[(number - 20) % 3], 0),
            _ => (
                group,
                if random.chance(80) {
                    0
                } else {
                    random.index(group.len())
                },
            ),
        };
        let day = Day::new(2026, 2, 3).plus(i64::try_from(number / 2).unwrap_or(0));
        let amount = random.between(10_000, 900_000);
        let invoice = if number == 50 {
            mark.clone()
        } else {
            format!("F{:04}", 100 + number)
        };
        lines.push(line![
            invoice,
            group[place],
            day.day_first(),
            money(amount, '.', None)
        ]);
        rows.push(row![invoice, group[0], day, Cents(amount)]);
    }
    let columns = [
        ("Factura", Kind::Text),
        ("Proveedor", Kind::Text),
        ("Fecha", Kind::Date),
        ("Importe", Kind::Decimal),
    ];
    let groups = GROUPS
        .iter()
        .filter(|group| group.len() > 1)
        .map(|group| group.iter().map(|&name| name.to_owned()).collect())
        .collect();
    Case::new(
        "nombres-cinco-formas",
        Gate::Cleaning,
        "es",
        "Cinco personas capturan facturas y cada una escribe el nombre del proveedor a su manera.",
    )
    .file(
        "facturas.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(table("facturas", &columns).rows(rows))
    .counts(all_saved(80))
    .cleaning(Cleaning::Spellings {
        column: "Proveedor".into(),
        groups,
    })
    .canaries([mark])
}

fn exact_duplicates(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Payment", "Received", "Payer", "Amount"]];
    let mut rows = Vec::new();
    for number in 0..60 {
        let day = Day::new(2026, 1, 10).plus(number / 3);
        let payer = if number == 25 {
            mark.clone()
        } else {
            format!("{} Inc", random.pick(LAST_NAMES))
        };
        let amount = random.between(5_000, 800_000);
        let payment = format!("PAY-{}", 9000 + number);
        let shown = line![payment, day.iso(), payer, money(amount, '.', None)];
        lines.push(shown.clone());
        if number % 9 == 2 {
            lines.push(shown);
        }
        rows.push(row![payment, day, payer, Cents(amount)]);
    }
    let columns = [
        ("Payment", Kind::Text),
        ("Received", Kind::Date),
        ("Payer", Kind::Text),
        ("Amount", Kind::Decimal),
    ];
    Case::new(
        "double-export",
        Gate::Cleaning,
        "en",
        "The export ran again while it was open, so some payments are there two times.",
    )
    .file(
        "payments.csv",
        encode(&csv(&lines, ',', DOS), Encoding::Utf8),
    )
    .table(table("payments", &columns).rows(rows))
    .counts(some_removed(60, 7))
    .cleaning(Cleaning::ExactDuplicates {})
    .canaries([mark])
}

const DOS: &str = "\r\n";

fn duplicates_by_key(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Customer ID", "Name", "City", "Updated"]];
    let mut rows = Vec::new();
    let mut old = 0;
    for number in 0..50 {
        let customer = format!("CU{:04}", 500 + number);
        let name = format!("{} {}", random.pick(FIRST_NAMES), random.pick(LAST_NAMES));
        let name = if number == 13 {
            format!("Noor {mark}")
        } else {
            name
        };
        let day = Day::new(2025, 3, 1).plus(random.between(0, 200));
        let cities = ["Leeds", "York", "Hull", "Bath"];
        let place = random.index(cities.len());
        if number % 6 == 1 {
            old += 1;
            let before = cities[(place + 1) % cities.len()];
            lines.push(line![customer, name, before, day.plus(-40 - number).iso()]);
        }
        lines.push(line![customer, name, cities[place], day.iso()]);
        rows.push(row![customer, name, cities[place], day]);
    }
    let columns = [
        ("Customer ID", Kind::Text),
        ("Name", Kind::Text),
        ("City", Kind::Text),
        ("Updated", Kind::Date),
    ];
    Case::new(
        "latest-version-stays",
        Gate::Cleaning,
        "en",
        "A customer who moved has two rows, and only the newest one is right.",
    )
    .file(
        "customers.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table("customers", &columns)
            .key(&["Customer ID"])
            .rows(rows),
    )
    .counts(some_removed(50, old))
    .cleaning(Cleaning::DuplicatesByKey {
        columns: vec!["Customer ID".into()],
        by: Some("Updated".into()),
        keep_last: true,
    })
    .canaries([mark])
}

fn hidden_spaces(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Matrícula", "Nombre", "Campus"]];
    let mut rows = Vec::new();
    for number in 0..54 {
        let person = persona(random, number);
        let name = if number == 40 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let shown = match number % 6 {
            0 => format!("{name}  "),
            1 => name.replacen(' ', "\u{a0}", 1),
            2 => name.replacen(' ', "   ", 1),
            3 => format!("\u{200b}{name}"),
            _ => name.clone(),
        };
        let campus = CIUDADES[random.index(4)].0;
        let shown_campus = if number % 5 == 0 {
            format!(" {campus}")
        } else {
            campus.to_owned()
        };
        let id = format!("{:07}", 20_260 + number);
        lines.push(line![id, shown, shown_campus]);
        rows.push(row![id, name, campus]);
    }
    let columns = [
        ("Matrícula", Kind::Text),
        ("Nombre", Kind::Text),
        ("Campus", Kind::Text),
    ];
    Case::new(
        "espacios-ocultos",
        Gate::Cleaning,
        "es",
        "Los nombres se copiaron de una página web y traen espacios dobles y caracteres que no se ven.",
    )
    .file("alumnos.csv", encode(&csv(&lines, ';', DOS), Encoding::Utf8Mark))
    .table(table("alumnos", &columns).rows(rows))
    .counts(all_saved(54))
    .cleaning(Cleaning::Spaces { column: "Nombre".into() })
    .cleaning(Cleaning::Spaces { column: "Campus".into() })
    .canaries([mark])
}

fn merged_groups(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec![
        "Región".into(),
        "Vendedor".into(),
        "Meta".into(),
        "Logrado".into(),
    ]];
    let mut rows = Vec::new();
    let mut merges = Vec::new();
    for (place, region) in ["Norte", "Centro", "Occidente", "Sureste"]
        .into_iter()
        .enumerate()
    {
        let size = 5 + place;
        merges.push((cells.len(), 0, cells.len() + size - 1, 0));
        for number in 0..size {
            let person = persona(random, number);
            let name = if (place, number) == (2, 3) {
                format!("{} {mark}", person.nombre)
            } else {
                person.completo()
            };
            let goal = random.between(10, 90) * 1_000_000;
            let reached = random.between(5_000_000, 99_000_000);
            let first = if number == 0 {
                region.into()
            } else {
                Cell::Empty
            };
            cells.push(vec![
                first,
                name.as_str().into(),
                Cell::cents(goal),
                Cell::cents(reached),
            ]);
            rows.push(row![region, name, Cents(goal), Cents(reached)]);
        }
    }
    let mut sheet = Sheet::new("Metas", cells);
    sheet.merges = merges;
    let columns = [
        ("Región", Kind::Text),
        ("Vendedor", Kind::Text),
        ("Meta", Kind::Decimal),
        ("Logrado", Kind::Decimal),
    ];
    let saved = rows.len();
    Case::new(
        "grupos-combinados",
        Gate::Cleaning,
        "es",
        "La región está en una celda combinada, así que solo la primera fila de cada grupo la tiene.",
    )
    .file("metas.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("metas", &columns).also("Meta", Kind::Integer).rows(rows))
    .counts(all_saved(saved))
    .cleaning(Cleaning::FillDown { column: "Región".into() })
    .canaries([mark])
}

fn printed_pages(random: &mut Random) -> Case {
    let mark = planted(random);
    let header = line!["Date", "Reference", "Description", "Amount"];
    let mut lines = vec![header.clone()];
    let mut rows = Vec::new();
    let mut removed = 0;
    let mut page = 0;
    for number in 0..60 {
        if number > 0 && number % 20 == 0 {
            // Each printed page ends with its subtotal, and the next one starts with the header again.
            lines.push(line!["Subtotal", "", "", money(page, '.', None)]);
            lines.push(header.clone());
            removed += 2;
            page = 0;
        }
        let day = Day::new(2026, 4, 1).plus(number / 2);
        let text = if number == 44 {
            mark.clone()
        } else {
            PRODUCTS[random.index(PRODUCTS.len())].0.to_owned()
        };
        let amount = random.between(300, 70_000);
        page += amount;
        let reference = format!("R{:05}", 77 + number);
        lines.push(line![day.iso(), reference, text, money(amount, '.', None)]);
        rows.push(row![day, reference, text, Cents(amount)]);
    }
    lines.push(line!["Subtotal", "", "", money(page, '.', None)]);
    removed += 1;
    let columns = [
        ("Date", Kind::Date),
        ("Reference", Kind::Text),
        ("Description", Kind::Text),
        ("Amount", Kind::Decimal),
    ];
    Case::new(
        "printed-pages",
        Gate::Cleaning,
        "en",
        "The export copies the printed report: each page repeats the header and ends with a subtotal.",
    )
    .file("ledger.csv", encode(&csv(&lines, ',', DOS), Encoding::Utf8))
    .table(table("ledger", &columns).rows(rows))
    .counts(some_removed(60, removed))
    .canaries([mark])
}

/// The content of a small sales file, for the cases of the next month.
struct Sale {
    order: String,
    day: Day,
    city: String,
    units: i64,
    price: i64,
}

fn sales(random: &mut Random, first: i64, count: i64, start: Day, mark: &str) -> Vec<Sale> {
    (0..count)
        .map(|number| Sale {
            order: format!("N{:05}", first + number),
            day: start.plus(number / 3),
            city: if number == 4 {
                mark.to_owned()
            } else {
                CIUDADES[random.index(CIUDADES.len())].0.to_owned()
            },
            units: random.between(1, 60),
            price: random.between(500, 95_000),
        })
        .collect()
}

fn sales_file(headers: [&str; 5], sales: &[Sale]) -> Vec<u8> {
    let mut lines = vec![headers.map(str::to_owned).to_vec()];
    lines.extend(sales.iter().map(|sale| {
        line![
            sale.order,
            sale.day.day_first(),
            sale.city,
            sale.units,
            money(sale.price, '.', None)
        ]
    }));
    encode(&csv(&lines, ',', "\n"), Encoding::Utf8)
}

fn sales_table(headers: [&str; 5], sales: &[Sale]) -> Table {
    let kinds = [
        Kind::Text,
        Kind::Date,
        Kind::Text,
        Kind::Integer,
        Kind::Decimal,
    ];
    let columns: Vec<(&str, Kind)> = headers.into_iter().zip(kinds).collect();
    table("sales", &columns).rows(
        sales
            .iter()
            .map(|sale| {
                row![
                    sale.order,
                    sale.day,
                    sale.city,
                    sale.units,
                    Cents(sale.price)
                ]
            })
            .collect(),
    )
}

fn next_same_shape(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Order", "Order date", "City", "Units", "Price"];
    let mark = planted(random);
    let base = sales(random, 1, 60, Day::new(2026, 1, 1), &mark);
    let mut more = sales(random, 61, 55, Day::new(2026, 2, 1), "Toluca");
    let grown: Vec<Sale> = base
        .iter()
        .map(|sale| Sale {
            order: sale.order.clone(),
            city: sale.city.clone(),
            ..*sale
        })
        .chain(more.drain(..))
        .collect();
    let file = sales_file(HEADERS, &base);

    // The same columns in another order, with another case and more spaces in two headers.
    let mut lines = vec![line!["CITY", "Order", "Price", "order  date", "Units"]];
    lines.extend(grown.iter().map(|sale| {
        line![
            sale.city,
            sale.order,
            money(sale.price, '.', None),
            sale.day.day_first(),
            sale.units
        ]
    }));
    let moved = encode(&csv(&lines, ',', "\n"), Encoding::Utf8);
    let continues = || NextResult::Continues {
        tables: vec![sales_table(HEADERS, &grown)],
        counts: all_saved(grown.len()),
    };
    Case::new(
        "next-month-same-shape",
        Gate::Cleaning,
        "en",
        "The file of the next month has new rows, then moved columns, and one day somebody sends the old file again.",
    )
    .file("sales.csv", file.clone())
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .next(Change::NewRows, vec![("sales.csv", sales_file(HEADERS, &grown))], continues())
    .next(Change::SameColumns, vec![("sales.csv", moved)], continues())
    .next(Change::SameFile, vec![("sales.csv", file)], NextResult::AlreadyLoaded {})
    .canaries([mark])
}

fn next_columns(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Pedido", "Fecha", "Ciudad", "Piezas", "Precio"];
    let mark = planted(random);
    let base = sales(random, 1, 60, Day::new(2026, 1, 1), &mark);
    let new = sales(random, 1, 72, Day::new(2026, 1, 1), &mark);
    let renamed = sales_file(["Pedido", "Fecha", "Plaza", "Piezas", "Precio"], &new);
    let answered = NextResult::Asks {
        same_column: Some(("Ciudad".into(), "Plaza".into())),
        tables: Some(vec![sales_table(HEADERS, &new)]),
    };
    let without: Vec<Vec<String>> = std::iter::once(line!["Pedido", "Fecha", "Ciudad", "Piezas"])
        .chain(
            new.iter()
                .map(|sale| line![sale.order, sale.day.day_first(), sale.city, sale.units]),
        )
        .collect();
    let added: Vec<Vec<String>> = std::iter::once(line![
        "Pedido", "Fecha", "Ciudad", "Piezas", "Precio", "Correo"
    ])
    .chain(new.iter().enumerate().map(|(number, sale)| {
        line![
            sale.order,
            sale.day.day_first(),
            sale.city,
            sale.units,
            money(sale.price, '.', None),
            format!("cliente{number}@example.com"),
        ]
    }))
    .collect();
    Case::new(
        "mes-siguiente-columna-cambiada",
        Gate::Cleaning,
        "es",
        "El proveedor del archivo cambia columnas sin avisar: una con otro nombre, una que falta y una nueva.",
    )
    .file("pedidos.csv", sales_file(HEADERS, &base))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .next(Change::RenamedColumn, vec![("pedidos.csv", renamed)], answered)
    .next(
        Change::MissingColumn,
        vec![("pedidos.csv", encode(&csv(&without, ',', "\n"), Encoding::Utf8))],
        NextResult::Asks { same_column: None, tables: None },
    )
    .next(
        Change::NewColumn,
        vec![("pedidos.csv", encode(&csv(&added, ',', "\n"), Encoding::Utf8))],
        NextResult::Continues { tables: vec![sales_table(HEADERS, &new)], counts: all_saved(72) },
    )
    .canaries([mark])
}

fn next_values(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Order", "Date", "City", "Units", "Price"];
    let mark = planted(random);
    let base = sales(random, 1, 90, Day::new(2026, 1, 1), &mark);
    let new = sales(random, 1, 96, Day::new(2026, 1, 1), &mark);
    let mut american = vec![HEADERS.map(str::to_owned).to_vec()];
    american.extend(new.iter().map(|sale| {
        line![
            sale.order,
            sale.day.month_first(),
            sale.city,
            sale.units,
            money(sale.price, '.', None)
        ]
    }));
    let few = &new[..6];
    Case::new(
        "next-month-other-values",
        Gate::Cleaning,
        "en",
        "The columns are the same, but one month the dates start with the month, and another month almost all is missing.",
    )
    .file("sales.csv", sales_file(HEADERS, &base))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(90))
    .next(
        Change::OtherFormat,
        vec![("sales.csv", encode(&csv(&american, ',', "\n"), Encoding::Utf8))],
        NextResult::Asks { same_column: None, tables: Some(vec![sales_table(HEADERS, &new)]) },
    )
    .next(
        Change::FarFewerRows,
        vec![("sales.csv", sales_file(HEADERS, few))],
        NextResult::Asks { same_column: None, tables: Some(vec![sales_table(HEADERS, few)]) },
    )
    .canaries([mark])
}

fn next_sheets(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Order", "Date", "City", "Units", "Price"];
    let mark = planted(random);
    let base = sales(random, 1, 60, Day::new(2026, 1, 1), &mark);
    let new = sales(random, 1, 75, Day::new(2026, 1, 1), &mark);
    let sheet = |name: &str, sales: &[Sale]| {
        let mut rows: Vec<Vec<Cell>> = vec![HEADERS.map(Cell::text).to_vec()];
        rows.extend(sales.iter().map(|sale| {
            vec![
                Cell::text(&sale.order),
                Cell::Number(sale.day.serial_1900() as f64, "dd/mm/yyyy"),
                Cell::text(&sale.city),
                Cell::general(sale.units as f64),
                Cell::cents(sale.price),
            ]
        }));
        Sheet::new(name, rows)
    };
    let book = |sheets: Vec<Sheet>| {
        xlsx::write(&Workbook {
            sheets,
            system_1904: false,
        })
    };
    let returns = sheet("Returns", &new[..12]);
    let hidden = Sheet {
        hidden: true,
        ..sheet("Old", &new[..20])
    };
    Case::new(
        "next-month-new-sheet",
        Gate::Cleaning,
        "en",
        "One month the workbook gets a sheet with the returns. Another month it only has an empty sheet and a hidden one.",
    )
    .file("sales.xlsx", book(vec![sheet("Sales", &base)]))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .next(
        Change::NewSheet,
        vec![("sales.xlsx", book(vec![returns, sheet("Sales", &new)]))],
        NextResult::Asks { same_column: None, tables: Some(vec![sales_table(HEADERS, &new)]) },
    )
    .next(
        Change::NewRows,
        vec![(
            "sales.xlsx",
            book(vec![sheet("Sales", &new), Sheet::new("Sheet2", vec![]), hidden]),
        )],
        NextResult::Continues { tables: vec![sales_table(HEADERS, &new)], counts: all_saved(75) },
    )
    .canaries([mark])
}

fn next_formats(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Pedido", "Fecha", "Ciudad", "Piezas", "Precio"];
    let mark = planted(random);
    let base = sales(random, 1, 60, Day::new(2026, 1, 1), &mark);
    let new = sales(random, 1, 72, Day::new(2026, 1, 1), &mark);
    let file = |day: fn(Day) -> String, decimal: char| {
        let mut lines = vec![HEADERS.map(str::to_owned).to_vec()];
        lines.extend(new.iter().map(|sale| {
            line![
                sale.order,
                day(sale.day),
                sale.city,
                sale.units,
                money(sale.price, decimal, None)
            ]
        }));
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8)
    };
    Case::new(
        "mes-siguiente-otro-programa",
        Gate::Cleaning,
        "es",
        "El proveedor cambia de programa: un mes todas las fechas empiezan con el año, y otro mes los precios llevan coma decimal.",
    )
    .file("pedidos.csv", sales_file(HEADERS, &base))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .next(
        Change::OtherFormat,
        vec![("pedidos.csv", file(Day::iso, '.'))],
        NextResult::Asks { same_column: None, tables: Some(vec![sales_table(HEADERS, &new)]) },
    )
    .next(
        Change::OtherFormat,
        vec![("pedidos.csv", file(Day::day_first, ','))],
        NextResult::Asks { same_column: None, tables: Some(vec![sales_table(HEADERS, &new)]) },
    )
    .canaries([mark])
}

/// The new values fit the types of the columns, but they do not mean the same.
fn next_quiet_formats(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Product code", "Date", "City", "Units", "Price"];
    let mark = planted(random);
    let coded = |random: &mut Random, count: i64, start: Day| {
        let mut made = sales(random, 1, count, start, &mark);
        for sale in &mut made {
            sale.order = format!("{:06}", random.between(100, 99_999));
        }
        made
    };
    let base = coded(random, 60, Day::new(2026, 1, 10));
    // The first twelve days of a month, so each day is also a month.
    let new = coded(random, 36, Day::new(2026, 3, 1));
    let file = |code: fn(&str) -> String, day: fn(Day) -> String, price: fn(i64) -> String| {
        let mut lines = vec![HEADERS.map(str::to_owned).to_vec()];
        lines.extend(new.iter().map(|sale| {
            line![
                code(&sale.order),
                day(sale.day),
                sale.city,
                sale.units,
                price(sale.price)
            ]
        }));
        vec![("stock.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))]
    };
    let same = |code: &str| code.to_owned();
    let without_zeros = |code: &str| code.trim_start_matches('0').to_owned();
    let with_dash = |code: &str| format!("{}-{}", &code[..3], &code[3..]);
    let point = |price: i64| money(price, '.', None);
    let asks = || NextResult::Asks {
        same_column: None,
        tables: None,
    };
    Case::new(
        "next-month-quiet-formats",
        Gate::Cleaning,
        "en",
        "The codes lose their zeros in a spreadsheet, get a dash, or the dates turn around in days that are also months.",
    )
    .file("stock.csv", sales_file(HEADERS, &base))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .next(Change::NewRows, file(same, Day::day_first, point), NextResult::Continues {
        tables: vec![sales_table(HEADERS, &new)],
        counts: all_saved(36),
    })
    .next(Change::OtherFormat, file(without_zeros, Day::day_first, point), asks())
    .next(Change::OtherFormat, file(with_dash, Day::day_first, point), asks())
    .next(Change::OtherFormat, file(same, Day::month_first, point), NextResult::Asks {
        same_column: None,
        tables: Some(vec![sales_table(HEADERS, &new)]),
    })
    .next(Change::OtherFormat, file(same, Day::day_first, |price| price.to_string()), asks())
    .canaries([mark])
}

/// The same columns with headers of another program, and columns with another name that also moved.
fn next_headers(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Order ID", "Order date", "City", "Units", "Unit price"];
    let mark = planted(random);
    let base = sales(random, 1, 60, Day::new(2026, 1, 1), &mark);
    let new = sales(random, 1, 70, Day::new(2026, 1, 1), &mark);
    // A column of the file is a header with a part of the sale. `Notes` is a column that nobody had.
    let file = |columns: &[(&str, usize)]| {
        let mut lines = vec![columns.iter().map(|(name, _)| (*name).to_owned()).collect()];
        lines.extend(new.iter().enumerate().map(|(number, sale)| {
            let cells = [
                sale.order.clone(),
                sale.day.day_first(),
                sale.city.clone(),
                sale.units.to_string(),
                money(sale.price, '.', None),
                ["sent", "waits", "sent late"][number % 3].to_owned(),
            ];
            columns
                .iter()
                .map(|(_, part)| cells[*part].clone())
                .collect::<Vec<String>>()
        }));
        vec![("sales.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))]
    };
    let continues = || NextResult::Continues {
        tables: vec![sales_table(HEADERS, &new)],
        counts: all_saved(70),
    };
    let asks = |old: &str, name: &str| NextResult::Asks {
        same_column: Some((old.to_owned(), name.to_owned())),
        tables: Some(vec![sales_table(HEADERS, &new)]),
    };
    Case::new(
        "next-month-other-headers",
        Gate::Cleaning,
        "en",
        "Another program writes the same headers with underscores or without spaces, and columns get another name and another place.",
    )
    .file("sales.csv", sales_file(HEADERS, &base))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .next(
        Change::SameColumns,
        file(&[("order_id", 0), ("order_date", 1), ("city", 2), ("units", 3), ("unit_price", 4)]),
        continues(),
    )
    .next(
        Change::SameColumns,
        file(&[("City", 2), ("OrderID", 0), ("OrderDate", 1), ("UnitPrice", 4), ("Units", 3)]),
        continues(),
    )
    .next(
        Change::RenamedColumn,
        file(&[("Cost", 4), ("Units", 3), ("Order ID", 0), ("City", 2), ("Order date", 1)]),
        asks("Unit price", "Cost"),
    )
    .next(
        Change::RenamedColumn,
        file(&[("Order ID", 0), ("Order date", 1), ("Town", 2), ("Notes", 5), ("Units", 3), ("Unit price", 4)]),
        asks("City", "Town"),
    )
    .next(
        Change::RenamedColumn,
        file(&[("Notes", 5), ("Units", 3), ("Unit price", 4), ("City of the client", 2), ("Order ID", 0), ("Order date", 1)]),
        asks("City", "City of the client"),
    )
    .next(
        Change::RenamedColumn,
        file(&[("Notes", 5), ("Units", 3), ("Unit price", 4), ("Folio", 0), ("City", 2), ("Order date", 1)]),
        asks("Order ID", "Folio"),
    )
    .canaries([mark])
}

/// Months that change as months do. Nothing here is a reason to ask, except the last file.
fn next_normal(random: &mut Random) -> Case {
    const HEADERS: [&str; 5] = ["Contrato", "Vence", "Ciudad", "Meses", "Renta"];
    let mark = planted(random);
    // A number without letters that grows, the first day of each month, and prices with and without decimals.
    let contracts = |random: &mut Random, first: i64, count: i64, month: i64| {
        let mut made = sales(random, first, count, Day::new(2026, 1, 1), &mark);
        for (number, sale) in made.iter_mut().enumerate() {
            let number = number as i64;
            sale.order = (first + number).to_string();
            sale.day = Day::new(2026, (month + number % 6) as u32, 1);
            sale.price = random.between(50, 950) * 100 + if number % 3 == 0 { 50 } else { 0 };
        }
        made
    };
    let file = |sales: &[Sale], day: fn(Day) -> String| {
        let mut lines = vec![HEADERS.map(str::to_owned).to_vec()];
        lines.extend(sales.iter().map(|sale| {
            let price = match sale.price % 100 {
                0 => (sale.price / 100).to_string(),
                _ => money(sale.price, '.', None),
            };
            line![sale.order, day(sale.day), sale.city, sale.units, price]
        }));
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8)
    };
    let continues = |sales: &[Sale]| NextResult::Continues {
        tables: vec![sales_table(HEADERS, sales)],
        counts: all_saved(sales.len()),
    };
    let base = contracts(random, 9_930, 60, 1);
    let grown = contracts(random, 9_990, 54, 7);
    let fewer = contracts(random, 10_044, 36, 3);
    // Most rents of this month have no decimals.
    let mut whole = contracts(random, 10_080, 48, 4);
    for sale in whole.iter_mut().skip(3) {
        sale.price -= sale.price % 100;
    }
    let turned = contracts(random, 10_128, 48, 1);
    Case::new(
        "mes-siguiente-normal",
        Gate::Cleaning,
        "es",
        "Los contratos vencen el primer día de cada mes, sus números ganan un dígito y casi todas las rentas de un mes no tienen decimales. Un mes las fechas llegan al revés.",
    )
    .file("contratos.csv", file(&base, Day::day_first))
    .table(sales_table(HEADERS, &base))
    .counts(all_saved(60))
    .question(Question::DateOrder { column: "Vence".into(), day_first: true })
    .next(Change::NewRows, vec![("contratos.csv", file(&grown, Day::day_first))], continues(&grown))
    .next(Change::NewRows, vec![("contratos.csv", file(&fewer, Day::day_first))], continues(&fewer))
    .next(Change::NewRows, vec![("contratos.csv", file(&whole, Day::day_first))], continues(&whole))
    .next(
        Change::OtherFormat,
        vec![("contratos.csv", file(&turned, Day::month_first))],
        NextResult::Asks { same_column: None, tables: Some(vec![sales_table(HEADERS, &turned)]) },
    )
    .canaries([mark])
}

/// A movement of an account, with its time.
struct Movement {
    folio: String,
    day: Day,
    /// The minutes since midnight.
    minute: i64,
    person: String,
    amount: i64,
}

impl Movement {
    fn time(&self) -> String {
        format!("{:02}:{:02}", self.minute / 60, self.minute % 60)
    }
}

const MOVEMENTS: [&str; 4] = ["Folio", "Momento", "Persona", "Importe"];

fn movements(random: &mut Random, first: i64, count: i64, month: u32) -> Vec<Movement> {
    let names = ["Óscar", "Lucía", "Iván", "Rocío", "Ana", "Pedro"];
    let families = ["Núñez", "Ibáñez", "García", "Ruiz", "Flores", "Gómez"];
    (0..count)
        .map(|number| Movement {
            folio: format!("M-{}", first + number),
            day: Day::new(2026, month, 1).plus(number / 3),
            minute: random.between(8 * 60, 19 * 60),
            person: format!(
                "{} {} {}",
                random.pick(&names),
                random.pick(&families),
                random.pick(&families)
            ),
            // One of seven is a return.
            amount: random.between(500, 95_000) * if number % 7 == 3 { -1 } else { 1 },
        })
        .collect()
}

fn movements_table(name: &str, headers: [&str; 4], made: &[Movement]) -> Table {
    let kinds = [Kind::Text, Kind::DateTime, Kind::Text, Kind::Decimal];
    let columns: Vec<(&str, Kind)> = headers.into_iter().zip(kinds).collect();
    let rows = made.iter().map(|one| {
        let moment = format!("{}T{}:00", one.day.iso(), one.time());
        row![one.folio, moment, one.person, Cents(one.amount)]
    });
    table(name, &columns).rows(rows.collect())
}

/// The same rows, with the time, the name and the amount as another program writes them.
fn movements_file(
    headers: [&str; 4],
    made: &[Movement],
    time: fn(&Movement) -> String,
    person: fn(&str) -> String,
    amount: fn(i64) -> i64,
) -> Vec<u8> {
    let mut lines = vec![headers.map(str::to_owned).to_vec()];
    lines.extend(made.iter().map(|one| {
        let moment = format!("{} {}", one.day.iso(), time(one));
        line![
            one.folio,
            moment,
            person(&one.person),
            money(amount(one.amount), '.', None)
        ]
    }));
    encode(&csv(&lines, ',', "\n"), Encoding::Utf8)
}

/// Each value of the next months fits, and one column of each lost something that it always had.
fn next_exports(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut base = movements(random, 1, 80, 1);
    base[4].person.clone_from(&mark);
    let new = movements(random, 81, 84, 2);
    let file =
        |time: fn(&Movement) -> String, person: fn(&str) -> String, amount: fn(i64) -> i64| {
            vec![(
                "caja.csv",
                movements_file(MOVEMENTS, &new, time, person, amount),
            )]
        };
    let twelve = |one: &Movement| {
        format!(
            "{:02}:{:02}",
            (one.minute / 60 + 11) % 12 + 1,
            one.minute % 60
        )
    };
    let misread = |name: &str| {
        let letters = name.bytes().map(|byte| match byte {
            // The only byte of these names that the old encoding of Windows has in another place.
            0x93 => '“',
            byte => char::from(byte),
        });
        letters.collect::<String>()
    };
    let plain = |name: &str| {
        let letters = name.chars().map(|letter| match letter {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'Ó' => 'O',
            'ú' => 'u',
            'ñ' => 'n',
            letter => letter,
        });
        letters.collect::<String>()
    };
    let same = str::to_owned;
    let asks = || NextResult::Asks {
        same_column: None,
        tables: None,
    };
    Case::new(
        "mes-siguiente-otra-exportacion",
        Gate::Cleaning,
        "es",
        "Otra exportación de la caja: las devoluciones sin signo, la hora de 12 horas sin marca o sin hora, y las letras dañadas o sin acentos.",
    )
    .file("caja.csv", movements_file(MOVEMENTS, &base, Movement::time, same, |amount| amount))
    .table(movements_table("caja", MOVEMENTS, &base))
    .counts(all_saved(80))
    .next(Change::NewRows, file(Movement::time, same, |amount| amount), NextResult::Continues {
        tables: vec![movements_table("caja", MOVEMENTS, &new)],
        counts: all_saved(84),
    })
    .next(Change::OtherFormat, file(Movement::time, same, i64::abs), asks())
    .next(Change::OtherFormat, file(twelve, same, |amount| amount), asks())
    .next(Change::OtherFormat, file(|_| "00:00".to_owned(), same, |amount| amount), asks())
    .next(Change::OtherFormat, file(Movement::time, misread, |amount| amount), asks())
    .next(Change::OtherFormat, file(Movement::time, plain, |amount| amount), asks())
    .canaries([mark])
}

/// Months without the few values that were special before. Nothing here is a reason to ask.
fn next_rare(random: &mut Random) -> Case {
    const HEADERS: [&str; 4] = ["Entry", "Moment", "Person", "Amount"];
    let made = |random: &mut Random, first: i64, count: i64, month: u32| {
        let mut made = movements(random, first, count, month);
        for one in &mut made {
            one.person = format!("{} {}", random.pick(FIRST_NAMES), random.pick(LAST_NAMES));
            one.amount = one.amount.abs();
        }
        made
    };
    let mark = planted(random);
    let mut base = made(random, 1, 60, 1);
    base[4].person.clone_from(&mark);
    for (number, one) in base.iter_mut().enumerate() {
        // Two returns, three names with an accent, and only some afternoons.
        if number % 30 == 7 {
            one.amount = -one.amount;
        }
        if number % 20 == 9 {
            one.person = "Zoë Brontë".to_owned();
        }
        one.minute = if number % 5 == 0 {
            15 * 60 + 20
        } else {
            9 * 60 + number as i64
        };
    }
    let mut few = made(random, 61, 57, 2);
    for (number, one) in few.iter_mut().enumerate() {
        one.minute = if number % 6 == 0 {
            16 * 60 + 5
        } else {
            10 * 60 + number as i64
        };
    }
    // A month that has only mornings.
    let mut mornings = made(random, 118, 50, 3);
    for (number, one) in mornings.iter_mut().enumerate() {
        one.minute = 8 * 60 + 5 * number as i64;
    }
    let file = |made: &[Movement]| {
        let same = str::to_owned;
        movements_file(HEADERS, made, Movement::time, same, |amount| amount)
    };
    let continues = |made: &[Movement]| NextResult::Continues {
        tables: vec![movements_table("cash", HEADERS, made)],
        counts: all_saved(made.len()),
    };
    Case::new(
        "next-month-rare-values",
        Gate::Cleaning,
        "en",
        "The first month has two returns, three names with an accent and some afternoons. The next months have none of them.",
    )
    .file("cash.csv", file(&base))
    .table(movements_table("cash", HEADERS, &base))
    .counts(all_saved(60))
    .next(Change::NewRows, vec![("cash.csv", file(&few))], continues(&few))
    .next(Change::NewRows, vec![("cash.csv", file(&mornings))], continues(&mornings))
    .canaries([mark])
}
