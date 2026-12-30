//! One file becomes one table (or two, when one sheet has two tables). Only reading and types.

use super::Make;
use crate::case::{Case, Cents, all_saved, planted, some_removed, table};
use crate::random::Random;
use crate::truth::{Gate, Kind, Question, Refusal, Warning};
use crate::words::{
    CIUDADES, Day, FIRST_NAMES, LAST_NAMES, MESES, PRODUCTOS, PRODUCTS, clabe, money, persona,
    with_wrong_digit,
};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::{ods, xls, xlsx};
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("ventas-sencillas", simple_sales),
    ("windows-1252-coma-decimal", windows_1252),
    ("utf16-with-tabs", utf16),
    ("mixed-line-ends", mixed_line_ends),
    ("broken-quote", broken_quote),
    ("dates-two-readings", ambiguous_dates),
    ("fechas-dos-formatos", two_date_formats),
    ("excel-dates", excel_dates),
    ("excel-1904", excel_1904),
    ("empleados-ceros", leading_zeros),
    ("cuentas-danadas", damaged_numbers),
    ("curp-rfc-clabe", check_digits),
    ("titulo-y-notas", title_and_notes),
    ("encabezado-doble", double_header),
    ("two-tables-one-sheet", two_tables),
    ("filas-ocultas", hidden_rows),
    ("columnas-vacias", empty_columns),
    ("missing-words", missing_words),
    ("weights-one-mark", ambiguous_mark),
    ("excel-97", old_excel),
    ("libreoffice", libre_office),
    ("texto-danado", damaged_text),
    ("money-with-symbols", money_symbols),
    ("si-y-no", yes_and_no),
    ("web-page-as-excel", web_page),
    ("empty-export", empty_file),
    ("pesos-mezclados", mixed_kinds),
];

pub(super) const DOS: &str = "\r\n";

pub(super) fn name_en(random: &mut Random) -> String {
    format!("{} {}", random.pick(FIRST_NAMES), random.pick(LAST_NAMES))
}

fn simple_sales(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Folio", "Fecha", "Producto", "Cantidad", "Precio"]];
    let mut rows = Vec::new();
    for number in 0..80 {
        let folio = format!("{:06}", 1200 + number);
        let day = Day::new(2026, 1, 5).plus(number / 2);
        let (product, price) = PRODUCTOS[random.index(PRODUCTOS.len())];
        let product = if number == 31 {
            format!("{product} {mark}")
        } else {
            product.to_owned()
        };
        let amount = random.between(1, 40);
        lines.push(line![
            folio,
            day.day_first(),
            product,
            amount,
            money(price, '.', None)
        ]);
        rows.push(row![folio, day, product, amount, Cents(price)]);
    }
    let columns = [
        ("Folio", Kind::Text),
        ("Fecha", Kind::Date),
        ("Producto", Kind::Text),
        ("Cantidad", Kind::Integer),
        ("Precio", Kind::Decimal),
    ];
    Case::new(
        "ventas-sencillas",
        Gate::OneTable,
        "es",
        "Una tienda exporta sus ventas de dos meses, sin problemas.",
    )
    .file(
        "ventas.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(table("ventas", &columns).rows(rows))
    .counts(all_saved(80))
    .canaries([mark])
}

fn windows_1252(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line![
        "Año",
        "Población",
        "Artículo",
        "Importe",
        "Fecha de pago"
    ]];
    let mut rows = Vec::new();
    for number in 0..65 {
        let day = Day::new(2025, 11, 3).plus(number);
        let city = CIUDADES[random.index(CIUDADES.len())].0;
        let product = PRODUCTOS[random.index(PRODUCTOS.len())].0;
        let product = if number == 12 {
            format!("{product} {mark}")
        } else {
            product.to_owned()
        };
        // The first amounts have thousands and decimals, so the column has only one reading.
        let amount = if number < 3 {
            random.between(200_000, 9_000_000)
        } else {
            random.between(900, 900_000)
        };
        let amount = if number % 17 == 5 { -amount } else { amount };
        lines.push(line![
            day.year,
            city,
            product,
            money(amount, ',', Some('.')),
            day.day_first()
        ]);
        rows.push(row![i64::from(day.year), city, product, Cents(amount), day]);
    }
    let columns = [
        ("Año", Kind::Integer),
        ("Población", Kind::Text),
        ("Artículo", Kind::Text),
        ("Importe", Kind::Decimal),
        ("Fecha de pago", Kind::Date),
    ];
    Case::new(
        "windows-1252-coma-decimal",
        Gate::OneTable,
        "es",
        "Un programa de contabilidad viejo exporta con punto y coma, coma decimal y letras de Windows.",
    )
    .file("pagos.csv", encode(&csv(&lines, ';', DOS), Encoding::Windows1252))
    .table(table("pagos", &columns).also("Año", Kind::Text).rows(rows))
    .counts(all_saved(65))
    .canaries([mark])
}

fn utf16(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Ticket", "Customer", "Opened", "Minutes", "Topic"]];
    let mut rows = Vec::new();
    for number in 0..50 {
        let day = Day::new(2026, 2, 1).plus(number);
        let customer = if number == 20 {
            format!("Zoë {mark}")
        } else {
            name_en(random)
        };
        let minutes = random.between(2, 240);
        let topic = random.pick(&["Billing", "Delivery", "Refund", "Résumé upload", "Password"]);
        let ticket = format!("T-{}", 5000 + number);
        lines.push(line![ticket, customer, day.iso(), minutes, topic]);
        rows.push(row![ticket, customer, day, minutes, topic]);
    }
    let columns = [
        ("Ticket", Kind::Text),
        ("Customer", Kind::Text),
        ("Opened", Kind::Date),
        ("Minutes", Kind::Integer),
        ("Topic", Kind::Text),
    ];
    Case::new(
        "utf16-with-tabs",
        Gate::OneTable,
        "en",
        "Excel saved the sheet as Unicode text.",
    )
    .file(
        "tickets.txt",
        encode(&csv(&lines, '\t', DOS), Encoding::Utf16),
    )
    .table(table("tickets", &columns).rows(rows))
    .counts(all_saved(50))
    .canaries([mark])
}

fn mixed_line_ends(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut content = String::from("Order,Buyer,Address,Total\r\n");
    let mut rows = Vec::new();
    for number in 0..45 {
        let order = format!("A{:04}", 310 + number);
        let buyer = name_en(random);
        let street = format!(
            "{} {} Street",
            random.between(1, 400),
            random.pick(LAST_NAMES)
        );
        let address = match number % 5 {
            0 => format!("{street}, Floor {}", random.between(1, 9)),
            1 => format!("{street}\nBack door {mark}"),
            2 => format!("{street}, \"The Old Mill\""),
            _ => street,
        };
        let total = random.between(500, 90_000);
        let cells = line![order, buyer, address, money(total, '.', None)];
        content += &crate::write::text::line(&cells, ',');
        content += if number % 3 == 0 { "\n" } else { "\r\n" };
        rows.push(row![order, buyer, address, Cents(total)]);
    }
    // The last line has no end, as many programs write it.
    let content = content.trim_end().to_owned();
    let columns = [
        ("Order", Kind::Text),
        ("Buyer", Kind::Text),
        ("Address", Kind::Text),
        ("Total", Kind::Decimal),
    ];
    Case::new(
        "mixed-line-ends",
        Gate::OneTable,
        "en",
        "Two exports were pasted together: the ends of line are mixed, and addresses have commas, quotes and lines.",
    )
    .file("orders.csv", encode(&content, Encoding::Utf8Mark))
    .table(table("orders", &columns).rows(rows))
    .counts(all_saved(45))
    .canaries([mark])
}

fn broken_quote(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut content = String::from("SKU,Description,Stock\n");
    let mut rows = Vec::new();
    for number in 0..40 {
        let sku = format!("SKU-{:03}", number + 1);
        let stock = random.between(0, 300);
        let product = PRODUCTS[random.index(PRODUCTS.len())].0;
        if number == 17 {
            // The quote opens and never closes. Nobody can know where this value ends.
            content += &format!("{sku},\"Shelf 40 cm,{stock}\n");
            continue;
        }
        let text = match number {
            8 => format!("Monitor 24\" {mark}"),
            25 => "Pipe 3\" steel".to_owned(),
            _ => product.replace(',', ""),
        };
        content += &format!("{sku},{text},{stock}\n");
        rows.push(row![sku, text, stock]);
    }
    let columns = [
        ("SKU", Kind::Text),
        ("Description", Kind::Text),
        ("Stock", Kind::Integer),
    ];
    Case::new(
        "broken-quote",
        Gate::OneTable,
        "en",
        "Somebody typed inches with a quote, and one description starts with a quote that never closes.",
    )
    .file("stock.csv", encode(&content, Encoding::Utf8))
    .table(table("stock", &columns).rows(rows))
    .counts(crate::truth::Counts { read: 40, saved: 39, set_aside: 1, ..Default::default() })
    .canaries([mark])
}

fn ambiguous_dates(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Invoice", "Date", "Client", "Amount"]];
    let mut rows = Vec::new();
    for number in 0..30 {
        // Every day is under 13, so nothing in the file decides.
        let day = Day::new(
            2026,
            1 + u32::try_from(number / 6).unwrap_or(0),
            2 + u32::try_from(number % 6).unwrap_or(0) * 2,
        );
        let client = if number == 9 {
            format!("{mark} Ltd")
        } else {
            format!("{} Ltd", random.pick(LAST_NAMES))
        };
        let amount = random.between(1000, 500_000);
        let invoice = format!("INV-{}", 700 + number);
        lines.push(line![
            invoice,
            day.day_first(),
            client,
            money(amount, '.', None)
        ]);
        rows.push(row![invoice, day, client, Cents(amount)]);
    }
    let columns = [
        ("Invoice", Kind::Text),
        ("Date", Kind::Date),
        ("Client", Kind::Text),
        ("Amount", Kind::Decimal),
    ];
    Case::new(
        "dates-two-readings",
        Gate::OneTable,
        "en",
        "A British office sends invoices of the first days of each month, so 03/04/2026 has two readings.",
    )
    .file("invoices.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("invoices", &columns).rows(rows))
    .counts(all_saved(30))
    .question(Question::DateOrder { column: "Date".into(), day_first: true })
    .canaries([mark])
}

fn two_date_formats(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Solicitud", "Recibida", "Ciudad"]];
    let mut rows = Vec::new();
    for number in 0..60 {
        let day = Day::new(2026, 1, 8).plus(number);
        let city = CIUDADES[random.index(CIUDADES.len())].0;
        let city = if number == 40 {
            format!("{city} {mark}")
        } else {
            city.to_owned()
        };
        let shown = if number < 38 {
            day.iso()
        } else {
            day.day_first()
        };
        let request = format!("S{:05}", 90 + number);
        lines.push(line![request, shown, city]);
        rows.push(row![request, day, city]);
    }
    let columns = [
        ("Solicitud", Kind::Text),
        ("Recibida", Kind::Date),
        ("Ciudad", Kind::Text),
    ];
    Case::new(
        "fechas-dos-formatos",
        Gate::OneTable,
        "es",
        "El sistema cambió a mitad del trimestre y desde entonces escribe las fechas de otra forma.",
    )
    .file("solicitudes.csv", encode(&csv(&lines, ',', DOS), Encoding::Utf8))
    .table(table("solicitudes", &columns).rows(rows))
    .counts(all_saved(60))
    .question(Question::MixedFormats { column: "Recibida".into(), day_first: Some(true) })
    .canaries([mark])
}

fn excel_dates(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec![
        "Date".into(),
        "Item".into(),
        "Units".into(),
        "Unit price".into(),
        "Total".into(),
    ]];
    let mut rows = Vec::new();
    for number in 0..70 {
        let day = Day::new(2025, 12, 20).plus(number);
        let (item, price) = PRODUCTS[random.index(PRODUCTS.len())];
        let item = if number == 5 {
            format!("{item} {mark}")
        } else {
            item.to_owned()
        };
        let units = random.between(1, 25);
        let total = Cell::Formula(
            format!("C{0}*D{0}", number + 2),
            Box::new(Cell::cents(units * price)),
        );
        cells.push(vec![
            date(day, "m/d/yyyy"),
            item.as_str().into(),
            Cell::whole(units),
            Cell::cents(price),
            total,
        ]);
        rows.push(row![day, item, units, Cents(price), Cents(units * price)]);
    }
    let columns = [
        ("Date", Kind::Date),
        ("Item", Kind::Text),
        ("Units", Kind::Integer),
        ("Unit price", Kind::Decimal),
        ("Total", Kind::Decimal),
    ];
    Case::new(
        "excel-dates",
        Gate::OneTable,
        "en",
        "A normal workbook with real dates, prices and a formula.",
    )
    .file(
        "sales.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Sales", cells))),
    )
    .table(table("sales", &columns).rows(rows))
    .counts(all_saved(70))
    .canaries([mark])
}

fn date(day: Day, format: &'static str) -> Cell {
    Cell::Number(day.serial_1900() as f64, format)
}

fn excel_1904(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec!["Visit".into(), "Day".into(), "Notes".into()]];
    let mut rows = Vec::new();
    for number in 0..35 {
        let day = Day::new(2026, 3, 1).plus(number);
        let note = if number == 30 {
            format!("Follow up {mark}")
        } else {
            random.pick(&["First", "Follow up"]).to_owned()
        };
        let visit = format!("V{:03}", number + 1);
        cells.push(vec![
            visit.as_str().into(),
            Cell::Number(day.serial_1904() as f64, "yyyy-mm-dd"),
            note.as_str().into(),
        ]);
        rows.push(row![visit, day, note]);
    }
    let columns = [
        ("Visit", Kind::Text),
        ("Day", Kind::Date),
        ("Notes", Kind::Text),
    ];
    let workbook = Workbook {
        sheets: vec![Sheet::new("Visits", cells)],
        system_1904: true,
    };
    Case::new(
        "excel-1904",
        Gate::OneTable,
        "en",
        "An old Mac saved this workbook, so its dates start in 1904. A wrong reading moves each date by four years.",
    )
    .file("visits.xlsx", xlsx::write(&workbook))
    .table(table("visits", &columns).rows(rows))
    .counts(all_saved(35))
    .canaries([mark])
}

fn leading_zeros(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec![
        "No. empleado".into(),
        "Nombre".into(),
        "C.P.".into(),
        "Teléfono".into(),
        "Extensión".into(),
    ]];
    let mut rows = Vec::new();
    for number in 0..55 {
        let person = persona(random, usize::try_from(number).unwrap_or(0));
        let name = if number == 3 {
            format!("{} {mark}", person.completo())
        } else {
            person.completo()
        };
        let postal = CIUDADES[person.ciudad].2;
        let extension = random.between(1, 999);
        cells.push(vec![
            // The cell has the number 42, and the person sees 00042.
            Cell::Number(int(42 + number), "00000"),
            name.as_str().into(),
            postal.into(),
            person.telefono.as_str().into(),
            Cell::Number(int(extension), "0000"),
        ]);
        rows.push(row![
            format!("{:05}", 42 + number),
            name,
            postal,
            person.telefono,
            format!("{extension:04}")
        ]);
    }
    let columns = [
        ("No. empleado", Kind::Text),
        ("Nombre", Kind::Text),
        ("C.P.", Kind::Text),
        ("Teléfono", Kind::Text),
        ("Extensión", Kind::Text),
    ];
    Case::new(
        "empleados-ceros",
        Gate::OneTable,
        "es",
        "Recursos humanos muestra 00042 con un formato de celda, pero la celda guarda 42.",
    )
    .file(
        "empleados.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Plantilla", cells))),
    )
    .table(table("empleados", &columns).rows(rows))
    .counts(all_saved(55))
    .canaries([mark])
}

const fn int(value: i64) -> f64 {
    value as f64
}

fn damaged_numbers(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Cuenta", "Titular", "Saldo"]];
    let mut rows = Vec::new();
    let mut damaged = 0;
    for number in 0..50 {
        let account = if number % 4 == 1 {
            damaged += 1;
            format!(
                "{}.{:05}E+15",
                random.between(1, 9),
                random.between(10_000, 99_999)
            )
        } else {
            random
                .between(1_000_000_000_000_000, 9_999_999_999_999_999)
                .to_string()
        };
        let person = persona(random, number);
        let name = if number == 22 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let balance = random.between(-50_000, 8_000_000);
        lines.push(line![account, name, money(balance, '.', None)]);
        rows.push(row![account, name, Cents(balance)]);
    }
    let columns = [
        ("Cuenta", Kind::Text),
        ("Titular", Kind::Text),
        ("Saldo", Kind::Decimal),
    ];
    Case::new(
        "cuentas-danadas",
        Gate::OneTable,
        "es",
        "Alguien abrió el archivo en Excel y lo guardó: algunas cuentas de 16 dígitos ya perdieron sus últimos números.",
    )
    .file("cuentas.csv", encode(&csv(&lines, ',', DOS), Encoding::Utf8))
    .table(table("cuentas", &columns).rows(rows))
    .counts(all_saved(50))
    .warning(Warning::DamagedNumbers { column: "Cuenta".into(), count: damaged })
    .canaries([mark])
}

fn check_digits(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Nombre", "CURP", "RFC", "CLABE", "Alta"]];
    let mut rows = Vec::new();
    for number in 0..48 {
        let person = persona(random, number);
        let name = if number == 11 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let curp = if number % 16 == 7 {
            with_wrong_digit(&person.curp)
        } else {
            person.curp
        };
        let bank = clabe(random);
        let bank = if number % 12 == 2 {
            with_wrong_digit(&bank)
        } else {
            bank
        };
        let day = Day::new(2024, 5, 9).plus(random.between(0, 600));
        lines.push(line![name, curp, person.rfc, bank, day.iso()]);
        rows.push(row![name, curp, person.rfc, bank, day]);
    }
    let columns = [
        ("Nombre", Kind::Text),
        ("CURP", Kind::Text),
        ("RFC", Kind::Text),
        ("CLABE", Kind::Text),
        ("Alta", Kind::Date),
    ];
    Case::new(
        "curp-rfc-clabe",
        Gate::OneTable,
        "es",
        "Una lista de proveedores escrita a mano: algunas claves tienen un dígito equivocado.",
    )
    .file(
        "proveedores.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(table("proveedores", &columns).rows(rows))
    .counts(all_saved(48))
    .warning(Warning::WrongCheckDigits {
        column: "CURP".into(),
        count: 3,
    })
    .warning(Warning::WrongCheckDigits {
        column: "CLABE".into(),
        count: 4,
    })
    .canaries([mark])
}

fn title_and_notes(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![
        vec!["Comercializadora del Valle, S.A. de C.V.".into()],
        vec!["Reporte de gastos del primer bimestre".into()],
        vec![],
        vec![
            "Fecha".into(),
            "Concepto".into(),
            "Área".into(),
            "Importe".into(),
        ],
    ];
    let mut rows = Vec::new();
    let mut total = 0;
    for number in 0..42 {
        let day = Day::new(2026, 1, 2).plus(number);
        let concept = if number == 14 {
            format!("Mantenimiento {mark}")
        } else {
            random
                .pick(&["Papelería", "Gasolina", "Viáticos", "Internet", "Limpieza"])
                .to_owned()
        };
        let area = random.pick(&["Ventas", "Almacén", "Dirección"]);
        let amount = random.between(8_000, 950_000);
        total += amount;
        cells.push(vec![
            date(day, "dd/mm/yyyy"),
            concept.as_str().into(),
            area.into(),
            Cell::cents(amount),
        ]);
        rows.push(row![day, concept, area, Cents(amount)]);
    }
    cells.push(vec![
        "Total".into(),
        Cell::Empty,
        Cell::Empty,
        Cell::Formula("SUM(D5:D46)".into(), Box::new(Cell::cents(total))),
    ]);
    cells.push(vec![]);
    cells.push(vec!["Nota: cifras sin auditar.".into()]);
    let mut sheet = Sheet::new("Gastos", cells);
    sheet.merges = vec![(0, 0, 0, 3), (1, 0, 1, 3)];
    let columns = [
        ("Fecha", Kind::Date),
        ("Concepto", Kind::Text),
        ("Área", Kind::Text),
        ("Importe", Kind::Decimal),
    ];
    Case::new(
        "titulo-y-notas",
        Gate::OneTable,
        "es",
        "Un reporte para imprimir: título arriba, total abajo y una nota al final.",
    )
    .file("gastos.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("gastos", &columns).rows(rows))
    .counts(some_removed(42, 1))
    .question(Question::HeaderRow {
        file: "gastos.xlsx".into(),
        row: 4,
    })
    .canaries([mark])
}

fn double_header(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![
        vec![
            "Sucursal".into(),
            "Presupuesto".into(),
            Cell::Empty,
            "Real".into(),
            Cell::Empty,
        ],
        vec![
            Cell::Empty,
            "Unidades".into(),
            "Importe".into(),
            "Unidades".into(),
            "Importe".into(),
        ],
    ];
    let mut rows = Vec::new();
    for (number, city) in CIUDADES.iter().enumerate() {
        let branch = if number == 4 {
            format!("{} {mark}", city.0)
        } else {
            format!("{} Centro", city.0)
        };
        let (units, amount) = (
            random.between(100, 900),
            random.between(1_000_000, 9_000_000),
        );
        let (real_units, real_amount) =
            (random.between(80, 950), random.between(900_000, 9_500_000));
        cells.push(vec![
            branch.as_str().into(),
            Cell::whole(units),
            Cell::cents(amount),
            Cell::whole(real_units),
            Cell::cents(real_amount),
        ]);
        rows.push(row![
            branch,
            units,
            Cents(amount),
            real_units,
            Cents(real_amount)
        ]);
    }
    let mut sheet = Sheet::new("Comparativo", cells);
    sheet.merges = vec![(0, 0, 1, 0), (0, 1, 0, 2), (0, 3, 0, 4)];
    let columns = [
        ("Sucursal", Kind::Text),
        ("Presupuesto Unidades", Kind::Integer),
        ("Presupuesto Importe", Kind::Decimal),
        ("Real Unidades", Kind::Integer),
        ("Real Importe", Kind::Decimal),
    ];
    let saved = rows.len();
    Case::new(
        "encabezado-doble",
        Gate::OneTable,
        "es",
        "El encabezado usa dos filas con celdas combinadas, así que Unidades e Importe aparecen dos veces.",
    )
    .file("comparativo.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("comparativo", &columns).rows(rows))
    .counts(all_saved(saved))
    .question(Question::HeaderRow { file: "comparativo.xlsx".into(), row: 1 })
    .canaries([mark])
}

fn two_tables(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut cells = vec![vec![
        "Employee".into(),
        "Hours".into(),
        Cell::Empty,
        "Room".into(),
        "Seats".into(),
        "Building".into(),
    ]];
    for number in 0..24 {
        let name = if number == 2 {
            format!("Dana {mark}")
        } else {
            name_en(random)
        };
        let hours = random.between(10, 45);
        let mut cell_row = vec![name.as_str().into(), Cell::whole(hours), Cell::Empty];
        left.push(row![name, hours]);
        if number < 10 {
            let room = format!("R-{}", 101 + number);
            let seats = random.between(4, 60);
            let building = random.pick(&["North", "South"]);
            cell_row.extend([room.as_str().into(), Cell::whole(seats), building.into()]);
            right.push(row![room, seats, building]);
        }
        cells.push(cell_row);
    }
    Case::new(
        "two-tables-one-sheet",
        Gate::OneTable,
        "en",
        "One sheet has two lists side by side, with an empty column between them.",
    )
    .file(
        "office.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Sheet1", cells))),
    )
    .table(
        table(
            "hours",
            &[("Employee", Kind::Text), ("Hours", Kind::Integer)],
        )
        .rows(left),
    )
    .table(
        table(
            "rooms",
            &[
                ("Room", Kind::Text),
                ("Seats", Kind::Integer),
                ("Building", Kind::Text),
            ],
        )
        .rows(right),
    )
    .counts(all_saved(34))
    .canaries([mark])
}

fn hidden_rows(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec![
        "Pedido".into(),
        "Cliente".into(),
        "Estado".into(),
        "Monto".into(),
    ]];
    let mut rows = Vec::new();
    let mut hidden = Vec::new();
    for number in 0..36 {
        let person = persona(random, number);
        let name = if number == 6 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let amount = random.between(5_000, 700_000);
        let order = format!("P-{:03}", number + 1);
        let state = if number % 9 == 4 {
            "Cancelado"
        } else {
            "Entregado"
        };
        cells.push(vec![
            order.as_str().into(),
            name.as_str().into(),
            state.into(),
            Cell::cents(amount),
        ]);
        if number % 9 == 4 {
            hidden.push(number + 1);
        } else {
            rows.push(row![order, name, state, Cents(amount)]);
        }
    }
    let mut sheet = Sheet::new("Pedidos", cells);
    sheet.hidden_rows = hidden;
    let columns = [
        ("Pedido", Kind::Text),
        ("Cliente", Kind::Text),
        ("Estado", Kind::Text),
        ("Monto", Kind::Decimal),
    ];
    Case::new(
        "filas-ocultas",
        Gate::OneTable,
        "es",
        "Alguien ocultó los pedidos cancelados en lugar de borrarlos. Quien recibe el archivo no los ve.",
    )
    .file("pedidos.xlsx", xlsx::write(&Workbook::one(sheet)))
    .table(table("pedidos", &columns).rows(rows))
    .counts(some_removed(32, 4))
    .question(Question::HiddenRows { file: "pedidos.xlsx".into(), keep: false })
    .canaries([mark])
}

fn empty_columns(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Clave", "", "Mes", "Kilos", "", ""]];
    let mut rows = Vec::new();
    for number in 0..40 {
        if number % 10 == 6 {
            lines.push(line!["", "", "", "", "", ""]);
        }
        let key = if number == 28 {
            mark.clone()
        } else {
            format!("K{:02}", number + 1)
        };
        let month = MESES[random.index(MESES.len())];
        let kilos = random.between(1, 80_000);
        lines.push(line![key, "", month, money(kilos, '.', None), "", ""]);
        rows.push(row![key, month, Cents(kilos)]);
    }
    let columns = [
        ("Clave", Kind::Text),
        ("Mes", Kind::Text),
        ("Kilos", Kind::Decimal),
    ];
    Case::new(
        "columnas-vacias",
        Gate::OneTable,
        "es",
        "La hoja tenía columnas de adorno, y al exportar quedaron columnas y filas sin nada.",
    )
    .file(
        "cosecha.csv",
        encode(&csv(&lines, ',', DOS), Encoding::Utf8Mark),
    )
    .table(table("cosecha", &columns).rows(rows))
    .counts(all_saved(40))
    .canaries([mark])
}

fn missing_words(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Site", "Country code", "Opened", "Staff", "Rent"]];
    let mut rows = Vec::new();
    for number in 0..60 {
        let site = if number == 33 {
            mark.clone()
        } else {
            format!("Site {}", number + 1)
        };
        // NA is Namibia here, a real value.
        let country = random.pick(&["ZA", "BW", "NA", "ZM", "AO"]);
        let country = if number == 0 { "NA" } else { country };
        let day = Day::new(2019, 6, 14).plus(random.between(0, 2000));
        let staff = random.between(3, 90);
        let rent = random.between(20_000, 900_000);
        let opened = if number % 13 == 4 {
            "0000-00-00".to_owned()
        } else {
            day.iso()
        };
        let staff_shown = if number % 11 == 3 {
            "-".to_owned()
        } else {
            staff.to_string()
        };
        let rent_shown = match number % 10 {
            2 => "N/A".to_owned(),
            7 => "NULL".to_owned(),
            9 => String::new(),
            _ => money(rent, '.', None),
        };
        lines.push(line![site, country, opened, staff_shown, rent_shown]);
        rows.push(row![
            site,
            country,
            (number % 13 != 4).then_some(day),
            (number % 11 != 3).then_some(staff),
            (![2, 7, 9].contains(&(number % 10))).then_some(Cents(rent)),
        ]);
    }
    let columns = [
        ("Site", Kind::Text),
        ("Country code", Kind::Text),
        ("Opened", Kind::Date),
        ("Staff", Kind::Integer),
        ("Rent", Kind::Decimal),
    ];
    Case::new(
        "missing-words",
        Gate::OneTable,
        "en",
        "Each office writes a missing value in its own way, and NA is also the code of Namibia.",
    )
    .file("sites.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("sites", &columns).rows(rows))
    .counts(all_saved(60))
    .question(Question::MissingWord {
        column: "Country code".into(),
        word: "NA".into(),
        missing: false,
    })
    .canaries([mark])
}

fn ambiguous_mark(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Parcel", "Weight"]];
    let mut rows = Vec::new();
    for number in 0..32 {
        let parcel = if number == 1 {
            mark.clone()
        } else {
            format!("PX{:04}", 2000 + number)
        };
        // Three digits after the point, and at most three before it: 1.250 can be 1250 or 1.25.
        let grams = random.between(1_001, 40_999);
        let shown = format!("{}.{:03}", grams / 1000, grams % 1000);
        let exact = shown.trim_end_matches('0').trim_end_matches('.').to_owned();
        lines.push(line![parcel, shown]);
        rows.push(row![parcel, exact]);
    }
    Case::new(
        "weights-one-mark",
        Gate::OneTable,
        "en",
        "Weights in kilograms with three decimals. Every value can also be read as thousands.",
    )
    .file(
        "parcels.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table(
            "parcels",
            &[("Parcel", Kind::Text), ("Weight", Kind::Decimal)],
        )
        .rows(rows),
    )
    .counts(all_saved(32))
    .question(Question::DecimalMark {
        column: "Weight".into(),
        mark: '.',
    })
    .canaries([mark])
}

fn old_excel(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec![
        "Póliza".into(),
        "Fecha".into(),
        "Cargo".into(),
        "Abono".into(),
        "Glosa".into(),
    ]];
    let mut rows = Vec::new();
    for number in 0..90 {
        let day = Day::new(2025, 9, 1).plus(number);
        let amount = random.between(1_000, 2_000_000);
        let charge = number % 2 == 0;
        let text = if number == 71 {
            format!("Ajuste {mark}")
        } else {
            random.pick(&["Nómina", "Pago", "Depósito"]).to_owned()
        };
        let entry = format!("{:04}", number + 1);
        let (left, right) = if charge {
            (Cell::cents(amount), Cell::Empty)
        } else {
            (Cell::Empty, Cell::cents(amount))
        };
        cells.push(vec![
            entry.as_str().into(),
            date(day, "dd/mm/yyyy"),
            left,
            right,
            text.as_str().into(),
        ]);
        rows.push(row![
            entry,
            day,
            charge.then_some(Cents(amount)),
            (!charge).then_some(Cents(amount)),
            text
        ]);
    }
    let columns = [
        ("Póliza", Kind::Text),
        ("Fecha", Kind::Date),
        ("Cargo", Kind::Decimal),
        ("Abono", Kind::Decimal),
        ("Glosa", Kind::Text),
    ];
    Case::new(
        "excel-97",
        Gate::OneTable,
        "es",
        "El contador todavía guarda en el formato viejo de Excel.",
    )
    .file(
        "polizas.xls",
        xls::write(&Workbook::one(Sheet::new("Pólizas", cells))),
    )
    .table(table("polizas", &columns).rows(rows))
    .counts(all_saved(90))
    .canaries([mark])
}

fn libre_office(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec![
        "Member".into(),
        "Joined".into(),
        "Fee".into(),
        "Active".into(),
    ]];
    let mut rows = Vec::new();
    for number in 0..44 {
        let name = if number == 19 {
            format!("Ulrich {mark}")
        } else {
            name_en(random)
        };
        let day = Day::new(2023, 4, 11).plus(random.between(0, 900));
        let fee = random.between(500, 6_000);
        let active = random.chance(70) || number == 0;
        let active = active && number != 1;
        cells.push(vec![
            name.as_str().into(),
            date(day, "dd/mm/yy"),
            Cell::cents(fee),
            Cell::Boolean(active),
        ]);
        rows.push(row![name, day, Cents(fee), active]);
    }
    let columns = [
        ("Member", Kind::Text),
        ("Joined", Kind::Date),
        ("Fee", Kind::Decimal),
        ("Active", Kind::Boolean),
    ];
    Case::new(
        "libreoffice",
        Gate::OneTable,
        "en",
        "A club keeps its members in LibreOffice.",
    )
    .file(
        "members.ods",
        ods::write(&Workbook::one(Sheet::new("Members", cells))),
    )
    .table(table("members", &columns).rows(rows))
    .counts(all_saved(44))
    .canaries([mark])
}

fn damaged_text(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Alumno", "Grupo", "Promedio"]];
    let mut rows = Vec::new();
    let mut damaged = 0;
    for number in 0..52 {
        let person = persona(random, number);
        let name = if number == 45 {
            mark.clone()
        } else {
            person.completo()
        };
        // Another program already replaced these letters. The original letter does not exist any more.
        let name = if number % 3 == 0 {
            name.replace(['á', 'é', 'í', 'ó', 'ú', 'ñ'], "\u{fffd}")
        } else {
            name
        };
        damaged += usize::from(name.contains('\u{fffd}'));
        let group = format!("{}{}", random.between(1, 3), random.pick(&["A", "B"]));
        let average = random.between(60, 100);
        let shown = format!("{}.{}", average / 10, average % 10);
        lines.push(line![name, group, shown]);
        rows.push(row![name, group, Cents(average * 10)]);
    }
    let columns = [
        ("Alumno", Kind::Text),
        ("Grupo", Kind::Text),
        ("Promedio", Kind::Decimal),
    ];
    Case::new(
        "texto-danado",
        Gate::OneTable,
        "es",
        "Otro programa ya destruyó algunas letras con acento antes de guardar el archivo.",
    )
    .file(
        "alumnos.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(table("alumnos", &columns).rows(rows))
    .counts(all_saved(52))
    .warning(Warning::DamagedText {
        column: "Alumno".into(),
        count: damaged,
    })
    .canaries([mark])
}

fn money_symbols(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Ref", "Vendor", "Charge", "Tax rate"]];
    let mut rows = Vec::new();
    for number in 0..48 {
        let vendor = if number == 10 {
            mark.clone()
        } else {
            format!("{} & Co", random.pick(LAST_NAMES))
        };
        let amount = random.between(100, 3_000_000);
        // Accountants write a negative amount in parentheses.
        let (shown, amount) = if number % 8 == 3 {
            (format!("(${})", money(amount, '.', Some(','))), -amount)
        } else {
            (format!("${}", money(amount, '.', Some(','))), amount)
        };
        let rate = random.pick(&["0%", "8%", "16%"]);
        let reference = format!("C{:03}", number + 1);
        lines.push(line![reference, vendor, shown, rate]);
        rows.push(row![reference, vendor, Cents(amount), rate]);
    }
    let columns = [
        ("Ref", Kind::Text),
        ("Vendor", Kind::Text),
        ("Charge", Kind::Decimal),
        ("Tax rate", Kind::Text),
    ];
    Case::new(
        "money-with-symbols",
        Gate::OneTable,
        "en",
        "Amounts have a currency sign, thousands with commas, and negatives in parentheses.",
    )
    .file(
        "charges.csv",
        encode(&csv(&lines, ',', DOS), Encoding::Utf8),
    )
    .table(table("charges", &columns).rows(rows))
    .counts(all_saved(48))
    .canaries([mark])
}

fn yes_and_no(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut lines = vec![line!["Código", "Activo", "Factura", "Talla"]];
    let mut rows = Vec::new();
    for number in 0..46 {
        let code = if number == 8 {
            mark.clone()
        } else {
            format!("C-{:03}", number + 1)
        };
        let active = number == 0 || (number != 1 && random.chance(60));
        let invoice = number == 1 || (number != 0 && random.chance(30));
        // Two values that are not a yes or no.
        let size = if number == 2 || (number != 3 && random.chance(50)) {
            "CH"
        } else {
            "G"
        };
        lines.push(line![
            code,
            if active { "Sí" } else { "No" },
            i64::from(invoice),
            size
        ]);
        rows.push(row![code, active, invoice, size]);
    }
    let columns = [
        ("Código", Kind::Text),
        ("Activo", Kind::Boolean),
        ("Factura", Kind::Boolean),
        ("Talla", Kind::Text),
    ];
    Case::new(
        "si-y-no",
        Gate::OneTable,
        "es",
        "Dos columnas dicen sí o no de formas distintas, y otra también tiene solo dos valores pero es una talla.",
    )
    .file("clientes.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(table("clientes", &columns).also("Factura", Kind::Integer).rows(rows))
    .counts(all_saved(46))
    .question(Question::YesNo { column: "Factura".into(), yes: Some("1".into()) })
    .question(Question::YesNo { column: "Talla".into(), yes: None })
    .canaries([mark])
}

fn web_page(_random: &mut Random) -> Case {
    let page = "<html><head><title>Session expired</title></head><body><p>Please sign in again.</p></body></html>\n";
    Case::new(
        "web-page-as-excel",
        Gate::OneTable,
        "en",
        "The download failed: the file has the name of a workbook, but its content is a web page.",
    )
    .file("report.xlsx", page.as_bytes().to_vec())
    .refused(Refusal::Broken)
}

fn empty_file(_random: &mut Random) -> Case {
    Case::new(
        "empty-export",
        Gate::OneTable,
        "en",
        "The export stopped before it wrote anything.",
    )
    .file("export.csv", Vec::new())
    .refused(Refusal::NoTable)
}

fn mixed_kinds(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut cells = vec![vec!["Bulto".into(), "Peso".into()]];
    let mut rows = Vec::new();
    for number in 0..40 {
        let parcel = if number == 3 {
            mark.clone()
        } else {
            format!("BX-{:04}", 310 + number)
        };
        let grams = random.between(1_001, 2_400_999);
        let (whole, rest) = (grams / 1000, grams % 1000);
        // Somebody typed some weights as text, with a decimal comma. The others are numbers of the spreadsheet.
        let shown = if number % 5 == 2 {
            let whole = if whole > 999 {
                format!("{}.{:03}", whole / 1000, whole % 1000)
            } else {
                whole.to_string()
            };
            Cell::text(format!("{whole},{rest:03}"))
        } else {
            Cell::Number(grams as f64 / 1000.0, "0.000")
        };
        let exact = format!("{whole}.{rest:03}");
        let exact = exact.trim_end_matches('0').trim_end_matches('.').to_owned();
        cells.push(vec![Cell::text(parcel.clone()), shown]);
        rows.push(row![parcel, exact]);
    }
    Case::new(
        "pesos-mezclados",
        Gate::OneTable,
        "es",
        "Una columna tiene números guardados y números escritos como texto con coma decimal.",
    )
    .file(
        "bultos.xlsx",
        xlsx::write(&Workbook::one(Sheet::new("Bultos", cells))),
    )
    .table(table("bultos", &[("Bulto", Kind::Text), ("Peso", Kind::Decimal)]).rows(rows))
    .counts(all_saved(40))
    .canaries([mark])
}
