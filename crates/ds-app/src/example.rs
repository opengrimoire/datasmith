//! The files of "Try with an example": sales and customers of a small shop, with the usual problems.
//!
//! Every person, place and number is invented here. The files have a title above the table, a total below it, missing
//! values, a quantity with a unit, a date that does not exist, and a customer that is not in the other file.

use crate::Problem;
use serde::Deserialize;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Sales in the example.
const SALES: usize = 160;
/// Customers in the example.
const CUSTOMERS: usize = 24;

/// The language of the example.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// English.
    En,
    /// Spanish.
    Es,
}

/// Everything that depends on the language.
struct Words {
    folder: &'static str,
    sales: &'static str,
    customers: &'static str,
    title: &'static str,
    sales_header: &'static str,
    customers_header: &'static str,
    total: &'static str,
    missing: &'static str,
    unit: &'static str,
    paid: [&'static str; 3],
    /// A name and a price in cents.
    products: [(&'static str, usize); 8],
    first_names: [&'static str; 8],
    last_names: [&'static str; 7],
    cities: [&'static str; 5],
    day_first: bool,
}

const ENGLISH: Words = Words {
    folder: "en",
    sales: "sales.csv",
    customers: "customers.csv",
    title: "Corner Shop: sales of the first quarter",
    sales_header: "Order,Date,Customer,Product,Quantity,Price,Payment",
    customers_header: "Customer,Name,Email,Phone,City,Date of birth",
    total: "Total",
    missing: "N/A",
    unit: "pcs",
    paid: ["Card", "Cash", "Transfer"],
    products: [
        ("Desk lamp", 3_499),
        ("Office chair", 112_900),
        ("Notebook", 425),
        ("Stapler", 899),
        ("Monitor stand", 4_550),
        ("Whiteboard", 7_825),
        ("Filing cabinet", 218_999),
        ("Wall clock", 2_175),
    ],
    first_names: [
        "Alice", "Brian", "Clara", "David", "Emma", "Frank", "Grace", "Henry",
    ],
    last_names: [
        "Adler", "Brooks", "Carver", "Dalton", "Ellis", "Foster", "Grant",
    ],
    cities: [
        "Springfield",
        "Riverton",
        "Lakeside",
        "Fairview",
        "Hillcrest",
    ],
    day_first: false,
};

const SPANISH: Words = Words {
    folder: "es",
    sales: "ventas.csv",
    customers: "clientes.csv",
    title: "Tienda La Esquina: ventas del primer trimestre",
    sales_header: "Pedido,Fecha,Cliente,Producto,Cantidad,Precio,Pago",
    customers_header: "Cliente,Nombre,Correo,Teléfono,Ciudad,Fecha de nacimiento",
    total: "Total",
    missing: "N/D",
    unit: "pzas",
    paid: ["Tarjeta", "Efectivo", "Transferencia"],
    products: [
        ("Café molido 500 g", 14_950),
        ("Azúcar 1 kg", 3_250),
        ("Aceite de oliva 750 ml", 121_900),
        ("Té de manzanilla", 4_590),
        ("Galletas de avena", 3_875),
        ("Miel de abeja 1 L", 118_000),
        ("Chocolate de mesa", 6_625),
        ("Vainilla 250 ml", 9_990),
    ],
    first_names: [
        "Ana", "Bruno", "Cecilia", "Diego", "Elena", "Félix", "Gloria", "Hugo",
    ],
    last_names: [
        "Aguilar", "Benítez", "Campos", "Durán", "Espinoza", "Flores", "Guzmán",
    ],
    cities: ["Puebla", "Mérida", "Toluca", "Querétaro", "Oaxaca"],
    day_first: true,
};

/// A number that looks random and is always the same.
const fn mix(seed: usize, size: usize) -> usize {
    (seed * 7_919 + seed / 3 * 104_729 + 31) % 65_537 % size
}

fn date(words: &Words, year: usize, month: usize, day: usize) -> String {
    if words.day_first {
        format!("{day:02}/{month:02}/{year}")
    } else {
        format!("{month:02}/{day:02}/{year}")
    }
}

/// An amount with groups. It needs quotes when it has one, like a real export.
fn money(cents: usize) -> String {
    let (whole, rest) = (cents / 100, cents % 100);
    if whole < 1_000 {
        format!("{whole}.{rest:02}")
    } else {
        format!("\"{},{:03}.{rest:02}\"", whole / 1_000, whole % 1_000)
    }
}

fn sales(words: &Words) -> String {
    let mut text = format!("{}\r\n\r\n{}\r\n", words.title, words.sales_header);
    let mut total = 0;
    for number in 0..SALES {
        // Two sales each day, so the days go over the twelfth and the order of day and month is sure.
        let place = number * 80 / SALES;
        let day = match number {
            47 => date(words, 2026, 2, 31),
            _ => date(words, 2026, place / 28 + 1, place % 28 + 1),
        };
        let customer = if number == 90 {
            99
        } else {
            mix(number, CUSTOMERS) + 1
        };
        let (product, price) = words.products[mix(number + 5, words.products.len())];
        let count = mix(number + 11, 9) + 1;
        let quantity = match number {
            22 | 101 => format!("{count} {}", words.unit),
            _ => count.to_string(),
        };
        let amount = match number {
            35 | 76 | 128 => words.missing.to_owned(),
            _ => {
                total += price;
                money(price)
            }
        };
        let paid = words.paid[mix(number + 3, words.paid.len())];
        // Writing to a text does not fail.
        let _ = write!(
            text,
            "{:05},{day},C{customer:03},{product},{quantity},{amount},{paid}\r\n",
            number + 1
        );
    }
    let _ = write!(text, "{},,,,,{},\r\n", words.total, money(total));
    text
}

fn customers(words: &Words) -> String {
    let mut text = format!("{}\r\n", words.customers_header);
    for number in 0..CUSTOMERS {
        let first = words.first_names[number % words.first_names.len()];
        let last = words.last_names[number % words.last_names.len()];
        let phone = if number == 9 {
            String::new()
        } else {
            format!("55 5550 {:04}", 1_000 + mix(number + 2, 8_999))
        };
        let born = date(
            words,
            1950 + mix(number + 7, 55),
            mix(number, 12) + 1,
            mix(number + 13, 28) + 1,
        );
        let _ = write!(
            text,
            "C{:03},{first} {last},customer{}@example.com,{phone},{},{born}\r\n",
            number + 1,
            number + 1,
            words.cities[mix(number, words.cities.len())]
        );
    }
    text
}

/// The old Western encoding of many exports. All letters of the example are in it.
fn western(text: &str) -> Vec<u8> {
    text.chars()
        .map(|letter| u8::try_from(u32::from(letter)).unwrap_or(b'?'))
        .collect()
}

/// Writes the files, and gives their places. Files that are there stay, because a person can change them to see what
/// happens.
pub(crate) fn write(data: &Path, language: Language) -> Result<Vec<PathBuf>, Problem> {
    let words = match language {
        Language::En => &ENGLISH,
        Language::Es => &SPANISH,
    };
    let folder = data.join("examples").join(words.folder);
    std::fs::create_dir_all(&folder).map_err(|_| Problem::Folder)?;
    let files = [
        (words.sales, western(&sales(words))),
        (words.customers, customers(words).into_bytes()),
    ];
    files
        .into_iter()
        .map(|(name, bytes)| {
            let path = folder.join(name);
            if !path.exists() {
                std::fs::write(&path, bytes).map_err(|_| Problem::Folder)?;
            }
            Ok(path)
        })
        .collect()
}
