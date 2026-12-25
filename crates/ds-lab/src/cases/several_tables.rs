//! Files that become several tables with keys and relations.

use super::Make;
use crate::case::{Case, Cents, all_saved, planted, table};
use crate::random::Random;
use crate::truth::{Counts, Gate, Kind, NoPartner, Question, Relation};
use crate::words::{
    CIUDADES, Day, FIRST_NAMES, LAST_NAMES, MESES, PRODUCTOS, PRODUCTS, Persona, money, persona,
};
use crate::write::sheet::{Cell, Sheet, Workbook};
use crate::write::text::{Encoding, csv, encode};
use crate::write::xlsx;
use crate::{line, row};

pub(super) const CASES: &[(&str, Make)] = &[
    ("pedidos-todo-junto", wide_orders),
    ("wide-with-exception", wide_with_exception),
    ("cinco-archivos", five_files),
    ("orders-without-customer", no_partner),
    ("folios-por-sucursal", key_of_two),
    ("false-relations", false_relations),
    ("tres-meses", three_months),
    ("workbook-with-sheets", sheets),
];

fn wide_orders(random: &mut Random) -> Case {
    let mark = planted(random);
    let people: Vec<Persona> = (0..14).map(|number| persona(random, number)).collect();
    let mut lines = vec![line![
        "Pedido", "Fecha", "Cliente", "Nombre", "Correo", "Ciudad", "Clave", "Producto", "Precio",
        "Cantidad"
    ]];
    let mut orders = Vec::new();
    let mut entries = Vec::new();
    let customer = |number: usize| format!("C{:03}", number + 1);
    let product = |number: usize| format!("PR-{:02}", number + 1);
    let mut line_number: usize = 0;
    for number in 0..60_usize {
        let who = if number < people.len() {
            number
        } else {
            random.index(people.len())
        };
        let person = &people[who];
        let day = Day::new(2026, 1, 15).plus(i64::try_from(number).unwrap_or(0));
        let order = format!("{:06}", 4000 + number);
        orders.push(row![order, day, customer(who)]);
        let first = random.index(PRODUCTOS.len());
        for place in 0..=random.index(3) {
            // The first rows use every product, so the table of products is complete.
            let what = if line_number < PRODUCTOS.len() {
                line_number
            } else {
                (first + place) % PRODUCTOS.len()
            };
            line_number += 1;
            let units = random.between(1, 12);
            let (name, price) = PRODUCTOS[what];
            lines.push(line![
                order,
                day.day_first(),
                customer(who),
                person.completo(),
                person.correo,
                CIUDADES[person.ciudad].0,
                product(what),
                name,
                money(price, '.', None),
                units,
            ]);
            entries.push(row![order, product(what), units]);
        }
    }
    // The planted value is the name of a product that every row repeats.
    for cells in &mut lines {
        if cells[6] == product(3) {
            cells[7] = format!("{} {mark}", PRODUCTOS[3].0);
        }
    }
    let customers = people
        .iter()
        .enumerate()
        .map(|(number, person)| {
            row![
                customer(number),
                person.completo(),
                person.correo,
                CIUDADES[person.ciudad].0
            ]
        })
        .collect();
    let products = PRODUCTOS
        .iter()
        .enumerate()
        .map(|(number, (name, price))| {
            let name = if number == 3 {
                format!("{name} {mark}")
            } else {
                (*name).to_owned()
            };
            row![product(number), name, Cents(*price)]
        })
        .collect();
    let saved = lines.len() - 1;
    Case::new(
        "pedidos-todo-junto",
        Gate::SeveralTables,
        "es",
        "Una sola hoja repite los datos del cliente y del producto en cada renglón de cada pedido.",
    )
    .file(
        "pedidos.csv",
        encode(&csv(&lines, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table(
            "clientes",
            &[
                ("Cliente", Kind::Text),
                ("Nombre", Kind::Text),
                ("Correo", Kind::Text),
                ("Ciudad", Kind::Text),
            ],
        )
        .key(&["Cliente"])
        .rows(customers),
    )
    .table(
        table(
            "productos",
            &[
                ("Clave", Kind::Text),
                ("Producto", Kind::Text),
                ("Precio", Kind::Decimal),
            ],
        )
        .key(&["Clave"])
        .rows(products),
    )
    .table(
        table(
            "pedidos",
            &[
                ("Pedido", Kind::Text),
                ("Fecha", Kind::Date),
                ("Cliente", Kind::Text),
            ],
        )
        .key(&["Pedido"])
        .relation("Cliente", "clientes", "Cliente")
        .rows(orders),
    )
    .table(
        table(
            "renglones",
            &[
                ("Pedido", Kind::Text),
                ("Clave", Kind::Text),
                ("Cantidad", Kind::Integer),
            ],
        )
        .relation("Pedido", "pedidos", "Pedido")
        .relation("Clave", "productos", "Clave")
        .rows(entries),
    )
    .counts(all_saved(saved))
    .canaries([mark])
}

fn wide_with_exception(random: &mut Random) -> Case {
    let mark = planted(random);
    let doctors: Vec<(String, String, String)> = (0..9)
        .map(|number| {
            let name = format!("Dr. {} {}", FIRST_NAMES[number], random.pick(LAST_NAMES));
            let name = if number == 5 {
                format!("{name} {mark}")
            } else {
                name
            };
            (
                format!("D{:02}", number + 1),
                name,
                format!("020 7946 {:04}", random.between(100, 999)),
            )
        })
        .collect();
    let mut lines = vec![line![
        "Visit",
        "Day",
        "Doctor ID",
        "Doctor",
        "Phone",
        "Room"
    ]];
    let mut visits = Vec::new();
    for number in 0..90 {
        let (id, name, phone) = &doctors[if number < 9 { number } else { random.index(9) }];
        let visit = format!("V{:04}", number + 1);
        let day = Day::new(2026, 3, 2).plus(i64::try_from(number / 4).unwrap_or(0));
        let room = random.pick(&["Blue", "Green", "Red"]);
        // One row of the third doctor has an old phone number.
        let shown = if number == 2 {
            "020 7946 0001"
        } else {
            phone.as_str()
        };
        lines.push(line![visit, day.iso(), id, name, shown, room]);
        visits.push(row![visit, day, id, room]);
    }
    // The third doctor has at least two rows with the right number.
    for number in 90..92 {
        let (id, name, phone) = &doctors[2];
        let visit = format!("V{:04}", number + 1);
        let day = Day::new(2026, 3, 30);
        lines.push(line![visit, day.iso(), id, name, phone, "Red"]);
        visits.push(row![visit, day, id, "Red"]);
    }
    let list = doctors
        .iter()
        .map(|(id, name, phone)| row![id, name, phone])
        .collect();
    Case::new(
        "wide-with-exception",
        Gate::SeveralTables,
        "en",
        "The name and phone of a doctor repeat in each visit, and one visit still has an old phone number.",
    )
    .file("visits.csv", encode(&csv(&lines, ',', "\n"), Encoding::Utf8))
    .table(
        table("doctors", &[("Doctor ID", Kind::Text), ("Doctor", Kind::Text), ("Phone", Kind::Text)])
            .key(&["Doctor ID"])
            .rows(list),
    )
    .table(
        table(
            "visits",
            &[("Visit", Kind::Text), ("Day", Kind::Date), ("Doctor ID", Kind::Text), ("Room", Kind::Text)],
        )
        .key(&["Visit"])
        .relation("Doctor ID", "doctors", "Doctor ID")
        .rows(visits),
    )
    .counts(all_saved(92))
    .question(Question::Exception {
        column: "Phone".into(),
        key: doctors[2].0.clone(),
        value: Some(doctors[2].2.clone()),
    })
    .canaries([mark])
}

fn five_files(random: &mut Random) -> Case {
    let mark = planted(random);
    let customer = |number: usize| format!("CL{:04}", 100 + number);
    let product = |number: usize| format!("A{:03}", 10 + number);
    let mut files: [Vec<Vec<String>>; 5] = [
        vec![line!["Cliente", "Nombre", "RFC", "C.P."]],
        vec![line!["Artículo", "Descripción", "Precio de lista"]],
        vec![line!["Pedido", "Cliente", "Fecha"]],
        vec![line!["Pedido", "Artículo", "Cantidad", "Precio"]],
        vec![line!["Pago", "Pedido", "Fecha de pago", "Monto"]],
    ];
    let mut rows: [Vec<Vec<Option<String>>>; 5] = Default::default();
    for number in 0..25 {
        let person = persona(random, number);
        let name = if number == 17 {
            format!("{} {mark}", person.nombre)
        } else {
            person.completo()
        };
        let postal = CIUDADES[person.ciudad].2;
        files[0].push(line![customer(number), name, person.rfc, postal]);
        rows[0].push(row![customer(number), name, person.rfc, postal]);
    }
    for (number, (name, price)) in PRODUCTOS.iter().enumerate() {
        files[1].push(line![product(number), name, money(*price, '.', None)]);
        rows[1].push(row![product(number), *name, Cents(*price)]);
    }
    for number in 0..70 {
        let order = format!("PED-{:05}", number + 1);
        let who = customer(random.index(25));
        let day = Day::new(2026, 2, 1).plus(number / 2);
        files[2].push(line![order, who, day.day_first()]);
        rows[2].push(row![order, who, day]);
        let first = random.index(PRODUCTOS.len());
        let mut total = 0;
        for place in 0..=random.index(3) {
            let what = (first + place) % PRODUCTOS.len();
            let units = random.between(1, 20);
            // The price of a sale is not always the price of the list.
            let price = PRODUCTOS[what].1 * random.between(90, 100) / 100;
            total += units * price;
            files[3].push(line![order, product(what), units, money(price, '.', None)]);
            rows[3].push(row![order, product(what), units, Cents(price)]);
        }
        if number % 5 != 0 {
            let payment = format!("{:08}", 31_000 + number);
            let paid = day.plus(random.between(1, 20));
            files[4].push(line![
                payment,
                order,
                paid.day_first(),
                money(total, '.', None)
            ]);
            rows[4].push(row![payment, order, paid, Cents(total)]);
        }
    }
    let read = rows.iter().map(Vec::len).sum();
    let [clients, articles, orders, entries, payments] = rows;
    let content = |place: usize| encode(&csv(&files[place], ',', "\n"), Encoding::Utf8);
    Case::new(
        "cinco-archivos",
        Gate::SeveralTables,
        "es",
        "Cinco exportaciones del mismo sistema que se pertenecen: clientes, artículos, pedidos, renglones y pagos.",
    )
    .file("clientes.csv", content(0))
    .file("articulos.csv", content(1))
    .file("pedidos.csv", content(2))
    .file("renglones.csv", content(3))
    .file("pagos.csv", content(4))
    .table(
        table(
            "clientes",
            &[("Cliente", Kind::Text), ("Nombre", Kind::Text), ("RFC", Kind::Text), ("C.P.", Kind::Text)],
        )
        .key(&["Cliente"])
        .rows(clients),
    )
    .table(
        table(
            "articulos",
            &[("Artículo", Kind::Text), ("Descripción", Kind::Text), ("Precio de lista", Kind::Decimal)],
        )
        .key(&["Artículo"])
        .rows(articles),
    )
    .table(
        table("pedidos", &[("Pedido", Kind::Text), ("Cliente", Kind::Text), ("Fecha", Kind::Date)])
            .key(&["Pedido"])
            .relation("Cliente", "clientes", "Cliente")
            .rows(orders),
    )
    .table(
        table(
            "renglones",
            &[
                ("Pedido", Kind::Text),
                ("Artículo", Kind::Text),
                ("Cantidad", Kind::Integer),
                ("Precio", Kind::Decimal),
            ],
        )
        .key(&["Pedido", "Artículo"])
        .relation("Pedido", "pedidos", "Pedido")
        .relation("Artículo", "articulos", "Artículo")
        .rows(entries),
    )
    .table(
        table(
            "pagos",
            &[
                ("Pago", Kind::Text),
                ("Pedido", Kind::Text),
                ("Fecha de pago", Kind::Date),
                ("Monto", Kind::Decimal),
            ],
        )
        .key(&["Pago"])
        .relation("Pedido", "pedidos", "Pedido")
        .rows(payments),
    )
    .counts(all_saved(read))
    .canaries([mark])
}

fn no_partner(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut customers = vec![line!["Customer ID", "Customer name", "Region"]];
    let mut list = Vec::new();
    for number in 0..30 {
        let name = if number == 21 {
            mark.clone()
        } else {
            format!("{} Stores", random.pick(LAST_NAMES))
        };
        let region = random.pick(&["North", "South", "East", "West"]);
        let id = format!("K-{}", 1000 + number);
        customers.push(line![id, name, region]);
        list.push(row![id, name, region]);
    }
    let mut orders = vec![line!["Order", "Customer ID", "Ordered", "Amount"]];
    let mut good = Vec::new();
    for number in 0..100 {
        let order = format!("OR{:05}", number + 1);
        let day = Day::new(2026, 1, 3).plus(number / 2);
        let amount = random.between(1_000, 400_000);
        // Four orders belong to customers that somebody deleted from the other file.
        let lost = number % 25 == 12;
        let who = if lost {
            format!("K-{}", 2000 + number)
        } else {
            format!("K-{}", 1000 + random.between(0, 29))
        };
        orders.push(line![order, who, day.iso(), money(amount, '.', None)]);
        if !lost {
            good.push(row![order, who, day, Cents(amount)]);
        }
    }
    Case::new(
        "orders-without-customer",
        Gate::SeveralTables,
        "en",
        "Somebody deleted old customers, but their orders are still there.",
    )
    .file(
        "customers.csv",
        encode(&csv(&customers, ',', "\n"), Encoding::Utf8),
    )
    .file(
        "orders.csv",
        encode(&csv(&orders, ',', "\n"), Encoding::Utf8),
    )
    .table(
        table(
            "customers",
            &[
                ("Customer ID", Kind::Text),
                ("Customer name", Kind::Text),
                ("Region", Kind::Text),
            ],
        )
        .key(&["Customer ID"])
        .rows(list),
    )
    .table(
        table(
            "orders",
            &[
                ("Order", Kind::Text),
                ("Customer ID", Kind::Text),
                ("Ordered", Kind::Date),
                ("Amount", Kind::Decimal),
            ],
        )
        .key(&["Order"])
        .relation("Customer ID", "customers", "Customer ID")
        .rows(good),
    )
    .counts(Counts {
        read: 130,
        saved: 126,
        set_aside: 4,
        ..Counts::default()
    })
    .question(Question::NoPartner {
        column: "Customer ID".into(),
        choice: NoPartner::SetAside,
    })
    .canaries([mark])
}

fn key_of_two(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut tickets = vec![line!["Sucursal", "Folio", "Fecha", "Cajero"]];
    let mut entries = vec![line!["Sucursal", "Folio", "Renglón", "Producto", "Piezas"]];
    let mut ticket_rows = Vec::new();
    let mut entry_rows = Vec::new();
    for branch in ["CEN", "NTE", "SUR"] {
        // Each branch starts its own folios at 1, so the folio alone is not a key.
        for number in 1..=22 {
            let folio = format!("{number:04}");
            let day = Day::new(2026, 5, 1).plus(number);
            let cashier = random.pick(&["Itzel", "Raúl", "Paola"]);
            tickets.push(line![branch, folio, day.day_first(), cashier]);
            ticket_rows.push(row![branch, folio, day, cashier]);
            for place in 1..=random.between(1, 3) {
                let product = PRODUCTOS[random.index(PRODUCTOS.len())].0;
                let product = if (branch, number, place) == ("NTE", 9, 1) {
                    mark.as_str()
                } else {
                    product
                };
                let pieces = random.between(1, 9);
                entries.push(line![branch, folio, place, product, pieces]);
                entry_rows.push(row![branch, folio, place, product, pieces]);
            }
        }
    }
    let read = ticket_rows.len() + entry_rows.len();
    let mut detail = table(
        "renglones",
        &[
            ("Sucursal", Kind::Text),
            ("Folio", Kind::Text),
            ("Renglón", Kind::Integer),
            ("Producto", Kind::Text),
            ("Piezas", Kind::Integer),
        ],
    )
    .key(&["Sucursal", "Folio", "Renglón"])
    .rows(entry_rows);
    let both = vec!["Sucursal".to_owned(), "Folio".to_owned()];
    detail.relations.push(Relation {
        columns: both.clone(),
        to_table: "tickets".into(),
        to_columns: both,
    });
    Case::new(
        "folios-por-sucursal",
        Gate::SeveralTables,
        "es",
        "Cada sucursal numera sus tickets desde 1, así que un ticket se conoce por la sucursal y el folio juntos.",
    )
    .file("tickets.csv", encode(&csv(&tickets, ';', "\r\n"), Encoding::Windows1252))
    .file("renglones.csv", encode(&csv(&entries, ';', "\r\n"), Encoding::Windows1252))
    .table(
        table(
            "tickets",
            &[("Sucursal", Kind::Text), ("Folio", Kind::Text), ("Fecha", Kind::Date), ("Cajero", Kind::Text)],
        )
        .key(&["Sucursal", "Folio"])
        .rows(ticket_rows),
    )
    .table(detail)
    .counts(all_saved(read))
    .canaries([mark])
}

fn false_relations(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut machines = vec![line!["Machine", "Model", "Floor"]];
    let mut machine_rows = Vec::new();
    for number in 1..=20_i64 {
        let model = if number == 6 {
            mark.clone()
        } else {
            format!(
                "{} {}",
                random.pick(&["Press", "Lathe", "Saw"]),
                random.between(100, 900)
            )
        };
        let floor = random.between(1, 4);
        machines.push(line![number, model, floor]);
        machine_rows.push(row![number, model, floor]);
    }
    let mut surveys = vec![line!["Survey", "Food", "Noise", "Visits per month"]];
    let mut survey_rows = Vec::new();
    for number in 1..=75_i64 {
        let (food, noise, visits) = (
            random.between(1, 5),
            random.between(1, 5),
            random.between(1, 20),
        );
        surveys.push(line![number, food, noise, visits]);
        survey_rows.push(row![number, food, noise, visits]);
    }
    Case::new(
        "false-relations",
        Gate::SeveralTables,
        "en",
        "Grades from 1 to 5 also exist as machine numbers, but a survey has nothing to do with a machine.",
    )
    .file("machines.csv", encode(&csv(&machines, ',', "\n"), Encoding::Utf8))
    .file("surveys.csv", encode(&csv(&surveys, ',', "\n"), Encoding::Utf8))
    .table(
        table("machines", &[("Machine", Kind::Integer), ("Model", Kind::Text), ("Floor", Kind::Integer)])
            .also("Machine", Kind::Text)
            .key(&["Machine"])
            .rows(machine_rows),
    )
    .table(
        table(
            "surveys",
            &[
                ("Survey", Kind::Integer),
                ("Food", Kind::Integer),
                ("Noise", Kind::Integer),
                ("Visits per month", Kind::Integer),
            ],
        )
        .also("Survey", Kind::Text)
        .key(&["Survey"])
        .rows(survey_rows),
    )
    .counts(all_saved(95))
    .canaries([mark])
}

fn three_months(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut case = Case::new(
        "tres-meses",
        Gate::SeveralTables,
        "es",
        "Un archivo por mes con las mismas columnas: es una sola tabla, no tres.",
    );
    let mut rows = Vec::new();
    let names = [0, 1, 2].map(|month: usize| format!("gastos_{}.csv", MESES[month].to_lowercase()));
    for (month, name) in names.iter().enumerate() {
        let mut lines = vec![line!["Comprobante", "Fecha", "Concepto", "Importe"]];
        for number in 0..28 {
            let day = Day::new(2026, 1 + u32::try_from(month).unwrap_or(0), 1 + number);
            let voucher = format!("CB-{}{:03}", month + 1, number + 1);
            let concept = random.pick(&["Renta", "Luz", "Agua", "Teléfono", "Papelería"]);
            let concept = if (month, number) == (1, 20) {
                mark.as_str()
            } else {
                concept
            };
            let amount = random.between(9_000, 990_000);
            lines.push(line![
                voucher,
                day.day_first(),
                concept,
                money(amount, '.', None)
            ]);
            rows.push(row![voucher, day, concept, Cents(amount)]);
        }
        case = case.file(name, encode(&csv(&lines, ',', "\n"), Encoding::Utf8));
    }
    for name in &names[1..] {
        case = case.question(Question::SameTable {
            file: name.clone(),
            with: Some(names[0].clone()),
        });
    }
    let columns = [
        ("Comprobante", Kind::Text),
        ("Fecha", Kind::Date),
        ("Concepto", Kind::Text),
        ("Importe", Kind::Decimal),
    ];
    case.table(table("gastos", &columns).key(&["Comprobante"]).rows(rows))
        .counts(all_saved(84))
        .canaries([mark])
}

fn sheets(random: &mut Random) -> Case {
    let mark = planted(random);
    let mut suppliers = vec![vec![
        "Supplier no".into(),
        "Supplier".into(),
        "Country".into(),
    ]];
    let mut supplier_rows = Vec::new();
    for (number, family) in LAST_NAMES.iter().enumerate().take(12) {
        let name = if number == 4 {
            mark.clone()
        } else {
            format!("{family} Ltd")
        };
        let id = format!("S-{:03}", number + 1);
        let country = random.pick(&["Ireland", "Spain", "Mexico"]);
        suppliers.push(vec![
            id.as_str().into(),
            name.as_str().into(),
            country.into(),
        ]);
        supplier_rows.push(row![id, name, country]);
    }
    let mut items = vec![vec![
        "Item code".into(),
        "Item".into(),
        "Supplier no".into(),
        "Cost".into(),
    ]];
    let mut item_rows = Vec::new();
    for (number, (name, price)) in PRODUCTS.iter().enumerate() {
        let id = format!("IT{:03}", number + 1);
        let supplier = (number != 8).then(|| format!("S-{:03}", random.between(1, 12)));
        let shown = supplier.clone().map_or(Cell::Empty, Cell::Text);
        items.push(vec![
            id.as_str().into(),
            (*name).into(),
            shown,
            Cell::cents(*price),
        ]);
        item_rows.push(row![id, *name, supplier, Cents(*price)]);
    }
    let mut deliveries = vec![vec![
        "Delivery".into(),
        "Item code".into(),
        "Arrived".into(),
        "Boxes".into(),
    ]];
    let mut delivery_rows = Vec::new();
    for number in 0..64 {
        let id = format!("DL-{:04}", number + 1);
        let item = format!("IT{:03}", random.between(1, 12));
        let day = Day::new(2026, 2, 9).plus(number);
        let boxes = random.between(1, 30);
        let arrived = Cell::Number(day.serial_1900() as f64, "yyyy-mm-dd");
        deliveries.push(vec![
            id.as_str().into(),
            item.as_str().into(),
            arrived,
            Cell::whole(boxes),
        ]);
        delivery_rows.push(row![id, item, day, boxes]);
    }
    // A sheet with only a sentence is not a table.
    let readme = vec![vec![
        "Ask the warehouse before you change this file.".into(),
    ]];
    let workbook = Workbook {
        sheets: vec![
            Sheet::new("Read me", readme),
            Sheet::new("Suppliers", suppliers),
            Sheet::new("Items", items),
            Sheet::new("Deliveries", deliveries),
        ],
        system_1904: false,
    };
    Case::new(
        "workbook-with-sheets",
        Gate::SeveralTables,
        "en",
        "A warehouse keeps its small database in one workbook, with one sheet for each table and a note.",
    )
    .file("warehouse.xlsx", xlsx::write(&workbook))
    .table(
        table("suppliers", &[("Supplier no", Kind::Text), ("Supplier", Kind::Text), ("Country", Kind::Text)])
            .key(&["Supplier no"])
            .rows(supplier_rows),
    )
    .table(
        table(
            "items",
            &[
                ("Item code", Kind::Text),
                ("Item", Kind::Text),
                ("Supplier no", Kind::Text),
                ("Cost", Kind::Decimal),
            ],
        )
        .key(&["Item code"])
        .relation("Supplier no", "suppliers", "Supplier no")
        .rows(item_rows),
    )
    .table(
        table(
            "deliveries",
            &[
                ("Delivery", Kind::Text),
                ("Item code", Kind::Text),
                ("Arrived", Kind::Date),
                ("Boxes", Kind::Integer),
            ],
        )
        .key(&["Delivery"])
        .relation("Item code", "items", "Item code")
        .rows(delivery_rows),
    )
    .counts(all_saved(88))
    .canaries([mark])
}
