//! The files of a small company that does not exist, and what is true about them.

use ds_lab::random::Random;
use ds_lab::words::{Day, FIRST_NAMES, LAST_NAMES, PRODUCTS, cents, money};
use ds_lab::write::sheet::{Cell, Sheet, Workbook};
use ds_lab::write::text::{Encoding, encode};
use ds_lab::write::xlsx;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Every value comes from this number, so each run has the same files.
const SEED: u64 = 20_261_001;
/// Orders of each month.
const ORDERS: usize = 90;
const CITIES: &[&str] = &["Aveiro", "Bergen", "Cuenca", "Dundee", "Évora"];
/// The months in the order in which their files arrive.
pub const MONTHS: [(&str, i32, u32); 5] = [
    ("September", 2026, 9),
    ("October", 2026, 10),
    ("November", 2026, 11),
    ("December", 2026, 12),
    ("January", 2027, 1),
];

/// A client. The name, the mail and the phone are easy to search, and nothing else has them.
struct Client {
    code: String,
    name: String,
    mail: String,
    phone: String,
    city: &'static str,
}

struct Order {
    month: usize,
    code: String,
    day: Day,
    client: usize,
    seller: usize,
    product: usize,
    units: i64,
    price: i64,
}

/// The company, with the orders of all months.
pub struct Company {
    clients: Vec<Client>,
    sellers: Vec<String>,
    orders: Vec<Order>,
}

pub fn code(letter: char, number: usize) -> String {
    format!("{letter}-{:03}", number + 1)
}

/// People with a name that nobody else of the list has.
fn people(random: &mut Random, count: usize) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    while names.len() < count {
        let name = format!("{} {}", random.pick(FIRST_NAMES), random.pick(LAST_NAMES));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

impl Company {
    /// Makes the company.
    pub fn new() -> Self {
        let mut random = Random::new(SEED, "company");
        let names = people(&mut random, 30);
        let clients = names[..24].iter().enumerate().map(|(place, name)| Client {
            code: code('C', place),
            name: name.clone(),
            mail: format!(
                "{}{}@mail.example",
                name.to_lowercase().replace(' ', "."),
                random.between(10, 99)
            ),
            phone: format!(
                "555 {:03} {:04}",
                random.between(100, 999),
                random.between(0, 9_999)
            ),
            city: random.pick(CITIES),
        });
        let clients: Vec<Client> = clients.collect();
        let mut orders = Vec::new();
        for (place, (_, year, month)) in MONTHS.iter().enumerate() {
            for _ in 0..ORDERS {
                let product = random.index(PRODUCTS.len());
                orders.push(Order {
                    month: place,
                    code: code('A', orders.len()),
                    day: Day::new(
                        *year,
                        *month,
                        u32::try_from(random.between(1, 28)).unwrap_or(1),
                    ),
                    client: random.index(clients.len()),
                    seller: random.index(6),
                    product,
                    units: random.between(1, 40),
                    price: PRODUCTS[product].1 - random.between(0, 9) * 10,
                });
            }
        }
        Self {
            clients,
            sellers: names[24..].to_vec(),
            orders,
        }
    }

    /// The orders of one month: a title, all about the client and the seller in each row, and a total at the end.
    pub fn orders(&self, month: usize, units: &str) -> Vec<u8> {
        let mut text = format!(
            "Northfield Supplies;;;;;;;;;;\nOrders of {} {};;;;;;;;;;\n;;;;;;;;;;\n\
             Order;Order date;Client code;Client name;Client mail;Client phone;Client city;\
             Seller code;Product code;{units};Unit price\n",
            MONTHS[month].0, MONTHS[month].1
        );
        let mut total = 0;
        for order in self.orders.iter().filter(|order| order.month == month) {
            let client = &self.clients[order.client];
            let price = money(order.price, ',', Some('.'));
            total += order.units;
            let _ = writeln!(
                text,
                "{};{};{};{};{};{};{};{};{};{};{price}",
                order.code,
                order.day.day_first(),
                client.code,
                client.name,
                client.mail,
                client.phone,
                client.city,
                code('S', order.seller),
                code('P', order.product),
                order.units,
            );
        }
        let _ = writeln!(text, "Total;;;;;;;;;{total};");
        encode(&text, Encoding::Windows1252)
    }

    /// The price list, with a title that covers several cells.
    pub fn products() -> Vec<u8> {
        let words = |words: &[&str]| words.iter().map(|word| Cell::text(*word)).collect();
        let mut rows: Vec<Vec<Cell>> = vec![
            words(&["Price list 2026"]),
            Vec::new(),
            words(&["Product code", "Description", "List price"]),
        ];
        for (place, (name, price)) in PRODUCTS.iter().enumerate() {
            rows.push(vec![
                code('P', place).into(),
                Cell::text(*name),
                Cell::cents(*price),
            ]);
        }
        let mut sheet = Sheet::new("Prices", rows);
        sheet.merges.push((0, 0, 0, 2));
        xlsx::write(&Workbook::one(sheet))
    }

    /// The sellers, with tabs and spaces that nobody sees.
    pub fn sellers(&self) -> String {
        let mut text = "Seller code\tFull name\tSince\n".to_owned();
        for (place, name) in self.sellers.iter().enumerate() {
            let since = Day::new(2015, 3, 9).plus(i64::try_from(place).unwrap_or(0) * 211);
            let _ = writeln!(text, "{} \t {name}\t{}", code('S', place), since.iso());
        }
        text
    }

    /// The payments until a month, one record in each line. Each fourth order has no payment.
    pub fn payments(&self, last: usize) -> String {
        let mut text = String::new();
        for order in self.paid(last) {
            let method = if order.client % 3 == 0 {
                "card"
            } else {
                "transfer"
            };
            let _ = writeln!(
                text,
                r#"{{"payment":"PAY{}","order":"{}","paid on":"{}","amount":{},"method":"{method}"}}"#,
                &order.code[1..],
                order.code,
                order.day.plus(4).iso(),
                cents(order.units * order.price),
            );
        }
        text
    }

    fn paid(&self, last: usize) -> impl Iterator<Item = &Order> {
        let orders = self.orders.iter().enumerate();
        orders
            .filter(move |(place, order)| order.month <= last && place % 4 != 3)
            .map(|(_, order)| order)
    }

    /// The stock, with one column for each month.
    pub fn stock(last: usize) -> String {
        let mut random = Random::new(SEED, "stock");
        let months: Vec<&str> = MONTHS[..=last].iter().map(|(name, ..)| *name).collect();
        let mut text = format!("Product code,{}\n", months.join(","));
        for place in 0..PRODUCTS.len() {
            let line: Vec<String> = MONTHS
                .iter()
                .map(|_| random.between(0, 400).to_string())
                .collect();
            let _ = writeln!(text, "{},{}", code('P', place), line[..=last].join(","));
        }
        text
    }

    /// The file with the orders of a month, from the folder of the company.
    pub fn file(month: usize) -> String {
        let (_, year, number) = MONTHS[month];
        format!("orders/{year}-{number:02}.csv")
    }

    /// Writes the files as they are at the end of a month.
    pub fn write(&self, folder: &Path, month: usize) -> std::io::Result<()> {
        std::fs::create_dir_all(folder.join("orders"))?;
        for place in 0..=month {
            std::fs::write(folder.join(Self::file(place)), self.orders(place, "Units"))?;
        }
        std::fs::write(folder.join("products.xlsx"), Self::products())?;
        std::fs::write(folder.join("sellers.tsv"), self.sellers())?;
        std::fs::write(folder.join("payments.json"), self.payments(month))?;
        std::fs::write(folder.join("stock.csv"), Self::stock(month))
    }

    /// What each client bought until a month, in cents: "C-001|Aveiro|123456".
    pub fn sales(&self, last: usize) -> Vec<String> {
        let mut sales = BTreeMap::new();
        for order in self.orders.iter().filter(|order| order.month <= last) {
            *sales.entry(order.client).or_insert(0) += order.units * order.price;
        }
        let line = |(client, total): (&usize, &i64)| {
            let client = &self.clients[*client];
            format!("{}|{}|{total}", client.code, client.city)
        };
        sales.iter().map(line).collect()
    }

    /// How many orders there are until a month.
    pub fn until(&self, last: usize) -> usize {
        let orders = self.orders.iter();
        orders.filter(|order| order.month <= last).count()
    }

    /// Texts about people that a protected copy must not have.
    pub fn planted(&self) -> Vec<String> {
        let clients = self.clients.iter().flat_map(|client| {
            [&client.code, &client.name, &client.mail, &client.phone].map(Clone::clone)
        });
        clients.chain(self.sellers.iter().cloned()).collect()
    }

    /// What was paid until a month: the number of payments and their sum in cents.
    pub fn received(&self, last: usize) -> String {
        let (count, sum) = self.paid(last).fold((0, 0), |(count, sum), order| {
            (count + 1, sum + order.units * order.price)
        });
        format!("{count}|{sum}")
    }
}
