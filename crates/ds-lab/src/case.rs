//! A case: its files and its truth.

use crate::random::Random;
use crate::truth::{
    Change, Cleaning, Column, Counts, Gate, Kind, Next, NextResult, People, Question, Refusal,
    Relation, Table, Truth, Warning,
};
use crate::words::{Day, cents};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// Something that can be a value of the truth.
pub trait Value {
    /// The canonical text, or `None` for a missing value.
    fn value(&self) -> Option<String>;
}

impl Value for str {
    fn value(&self) -> Option<String> {
        Some(self.to_owned())
    }
}

impl Value for String {
    fn value(&self) -> Option<String> {
        Some(self.clone())
    }
}

impl<T: Value + ?Sized> Value for &T {
    fn value(&self) -> Option<String> {
        T::value(self)
    }
}

impl Value for i64 {
    fn value(&self) -> Option<String> {
        Some(self.to_string())
    }
}

impl Value for bool {
    fn value(&self) -> Option<String> {
        Some(self.to_string())
    }
}

impl Value for Day {
    fn value(&self) -> Option<String> {
        Some(self.iso())
    }
}

/// An amount in cents.
#[derive(Clone, Copy, Debug)]
pub struct Cents(pub i64);

impl Value for Cents {
    fn value(&self) -> Option<String> {
        Some(cents(self.0))
    }
}

impl<T: Value> Value for Option<T> {
    fn value(&self) -> Option<String> {
        self.as_ref().and_then(Value::value)
    }
}

/// A row of the truth.
#[macro_export]
macro_rules! row {
    ($($value:expr),* $(,)?) => {
        vec![$($crate::case::Value::value(&$value)),*]
    };
}

/// A line of a text file: every item becomes text.
#[macro_export]
macro_rules! line {
    ($($value:expr),* $(,)?) => {
        vec![$(($value).to_string()),*]
    };
}

/// Starts a table of the truth.
#[must_use]
pub fn table(name: &str, columns: &[(&str, Kind)]) -> Table {
    Table {
        name: name.to_owned(),
        columns: columns
            .iter()
            .map(|&(header, kind)| Column {
                header: header.to_owned(),
                kind,
                also: None,
            })
            .collect(),
        key: Vec::new(),
        relations: Vec::new(),
        rows: Vec::new(),
    }
}

impl Table {
    /// Sets the key.
    #[must_use]
    pub fn key(mut self, headers: &[&str]) -> Self {
        self.key = headers.iter().map(|&header| header.to_owned()).collect();
        self
    }

    /// Accepts a second type for a column.
    #[must_use]
    pub fn also(mut self, header: &str, kind: Kind) -> Self {
        for column in &mut self.columns {
            if column.header == header {
                column.also = Some(kind);
            }
        }
        self
    }

    /// Adds a relation with one column on each side.
    #[must_use]
    pub fn relation(mut self, column: &str, to_table: &str, to_column: &str) -> Self {
        self.relations.push(Relation {
            columns: vec![column.to_owned()],
            to_table: to_table.to_owned(),
            to_columns: vec![to_column.to_owned()],
        });
        self
    }

    /// Sets the rows.
    #[must_use]
    pub fn rows(mut self, rows: Vec<Vec<Option<String>>>) -> Self {
        self.rows = rows;
        self
    }
}

/// Counts where every row was saved.
#[must_use]
pub fn all_saved(rows: usize) -> Counts {
    Counts {
        read: rows,
        saved: rows,
        ..Counts::default()
    }
}

/// Counts where some rows were removed.
#[must_use]
pub fn some_removed(saved: usize, removed: usize) -> Counts {
    Counts {
        read: saved + removed,
        saved,
        removed,
        ..Counts::default()
    }
}

/// A case with its files in memory.
#[derive(Clone, Debug)]
pub struct Case {
    /// The known answer.
    pub truth: Truth,
    /// Every file, with its path inside the folder of the case.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Case {
    /// Starts a case.
    #[must_use]
    pub fn new(id: &str, gate: Gate, language: &str, story: &str) -> Self {
        Self {
            truth: Truth {
                id: id.to_owned(),
                story: story.to_owned(),
                gate,
                language: language.to_owned(),
                files: Vec::new(),
                tables: Vec::new(),
                counts: Counts::default(),
                questions: Vec::new(),
                cleaning: Vec::new(),
                warnings: Vec::new(),
                refusal: None,
                next: Vec::new(),
                people: None,
                canaries: Vec::new(),
            },
            files: BTreeMap::new(),
        }
    }

    /// Adds a file that the person gives to the app.
    #[must_use]
    pub fn file(mut self, name: &str, content: Vec<u8>) -> Self {
        self.truth.files.push(name.to_owned());
        self.files.insert(format!("files/{name}"), content);
        self
    }

    /// Adds a table of the finished database.
    #[must_use]
    pub fn table(mut self, table: Table) -> Self {
        self.truth.tables.push(table);
        self
    }

    /// Sets where the rows ended.
    #[must_use]
    pub fn counts(mut self, counts: Counts) -> Self {
        self.truth.counts = counts;
        self
    }

    /// Adds a fair question.
    #[must_use]
    pub fn question(mut self, question: Question) -> Self {
        self.truth.questions.push(question);
        self
    }

    /// Adds a cleaning that the app must offer.
    #[must_use]
    pub fn cleaning(mut self, cleaning: Cleaning) -> Self {
        self.truth.cleaning.push(cleaning);
        self
    }

    /// Adds something that the app must say.
    #[must_use]
    pub fn warning(mut self, warning: Warning) -> Self {
        self.truth.warnings.push(warning);
        self
    }

    /// Says that the only right answer is to refuse.
    #[must_use]
    pub fn refused(mut self, reason: Refusal) -> Self {
        self.truth.refusal = Some(reason);
        self
    }

    /// Adds the files of a next month.
    #[must_use]
    pub fn next(mut self, change: Change, files: Vec<(&str, Vec<u8>)>, result: NextResult) -> Self {
        let folder = format!("next-{}", self.truth.next.len() + 1);
        for (name, content) in files {
            self.files.insert(format!("{folder}/{name}"), content);
        }
        self.truth.next.push(Next {
            folder,
            change,
            result,
        });
        self
    }

    /// Says what is known about the people.
    #[must_use]
    pub fn people(mut self, people: People) -> Self {
        self.truth.people = Some(people);
        self
    }

    /// Adds the file before its failed protection. The person never gives it to the app.
    #[must_use]
    pub fn original(mut self, name: &str, content: Vec<u8>) -> Self {
        self.files.insert(format!("original/{name}"), content);
        self
    }

    /// Adds values that are easy to search.
    #[must_use]
    pub fn canaries(mut self, values: impl IntoIterator<Item = String>) -> Self {
        self.truth.canaries.extend(values);
        self
    }

    /// Writes the case into its own folder.
    ///
    /// # Errors
    ///
    /// Returns the error of the file system.
    pub fn save(&self, folder: &Path) -> io::Result<()> {
        let folder = folder.join(&self.truth.id);
        for (name, content) in &self.files {
            let path = folder.join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, content)?;
        }
        let truth = serde_json::to_string_pretty(&self.truth).map_err(io::Error::other)?;
        std::fs::write(folder.join("truth.json"), truth + "\n")
    }

    /// Finds mistakes in the case itself, as sentences.
    #[must_use]
    pub fn mistakes(&self) -> Vec<String> {
        let truth = &self.truth;
        let mut found = Vec::new();
        if !truth.counts.balances() {
            found.push("the count does not balance".to_owned());
        }
        if truth.refusal.is_none() && (truth.tables.is_empty() || truth.canaries.is_empty()) {
            found.push("a table or a planted value is missing".to_owned());
        }
        if truth.refusal.is_some() && !truth.tables.is_empty() {
            found.push("a refused case has no tables".to_owned());
        }
        for next in &truth.next {
            let tables = match &next.result {
                NextResult::Continues { tables, counts } => {
                    if !counts.balances() {
                        found.push(format!("the count of {} does not balance", next.folder));
                    }
                    tables.as_slice()
                }
                NextResult::Asks {
                    tables: Some(tables),
                    ..
                } => tables.as_slice(),
                _ => &[],
            };
            found.extend(
                tables
                    .iter()
                    .flat_map(|table| table_mistakes(table, tables)),
            );
        }
        for table in &truth.tables {
            found.extend(table_mistakes(table, &truth.tables));
        }
        for canary in &truth.canaries {
            let known = truth
                .tables
                .iter()
                .flat_map(|table| table.rows.iter().flatten().flatten())
                .any(|value| value.contains(canary));
            if !known {
                found.push(format!("the planted value {canary} is not in the truth"));
            }
        }
        found
    }
}

fn table_mistakes(table: &Table, all: &[Table]) -> Vec<String> {
    let mut found = Vec::new();
    let name = &table.name;
    let position = |header: &String| {
        table
            .columns
            .iter()
            .position(|column| &column.header == header)
    };
    if table
        .rows
        .iter()
        .any(|row| row.len() != table.columns.len())
    {
        found.push(format!("a row of {name} has another number of values"));
        return found;
    }
    for (index, column) in table.columns.iter().enumerate() {
        for value in table.rows.iter().filter_map(|row| row[index].as_deref()) {
            if !fits(value, column.kind) {
                found.push(format!(
                    "{value} in {name}.{} is not canonical",
                    column.header
                ));
                break;
            }
        }
    }
    let values = |table: &Table, headers: &[String]| -> Option<Vec<Vec<Option<String>>>> {
        let places: Option<Vec<usize>> = headers
            .iter()
            .map(|header| {
                table
                    .columns
                    .iter()
                    .position(|column| &column.header == header)
            })
            .collect();
        let places = places?;
        Some(
            table
                .rows
                .iter()
                .map(|row| places.iter().map(|&place| row[place].clone()).collect())
                .collect(),
        )
    };
    if !table.key.is_empty() {
        match values(table, &table.key) {
            None => found.push(format!("the key of {name} has an unknown column")),
            Some(mut keys) => {
                let rows = keys.len();
                keys.sort();
                keys.dedup();
                if keys.len() != rows || keys.iter().flatten().any(Option::is_none) {
                    found.push(format!("the key of {name} is not a key"));
                }
            }
        }
    }
    for relation in &table.relations {
        let other = all.iter().find(|other| other.name == relation.to_table);
        let there = other.and_then(|other| values(other, &relation.to_columns));
        let here = values(table, &relation.columns);
        if let (Some(here), Some(there)) = (here, there) {
            if here
                .iter()
                .any(|value| value.iter().all(Option::is_some) && !there.contains(value))
            {
                found.push(format!(
                    "a relation of {name} has a value without a partner"
                ));
            }
        } else {
            found.push(format!("a relation of {name} has an unknown side"));
        }
    }
    if table
        .columns
        .iter()
        .any(|column| position(&column.header).is_none())
    {
        found.push(format!("{name} has a column without a place"));
    }
    found
}

fn fits(value: &str, kind: Kind) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let shape = |text: &str, shape: &str| {
        text.len() == shape.len()
            && text
                .bytes()
                .zip(shape.bytes())
                .all(|(byte, model)| match model {
                    b'0' => byte.is_ascii_digit(),
                    other => byte == other,
                })
    };
    let number = value.strip_prefix('-').unwrap_or(value);
    match kind {
        Kind::Text => true,
        Kind::Integer => digits(number),
        Kind::Decimal => match number.split_once('.') {
            None => digits(number),
            Some((whole, rest)) => digits(whole) && digits(rest) && !rest.ends_with('0'),
        },
        Kind::Date => shape(value, "0000-00-00"),
        Kind::DateTime => shape(value, "0000-00-00T00:00:00"),
        Kind::Time => shape(value, "00:00:00"),
        Kind::Boolean => matches!(value, "true" | "false"),
    }
}

/// Invents a word that exists nowhere else, so that a search can find it.
pub fn planted(random: &mut Random) -> String {
    const PARTS: &[&str] = &[
        "zor", "vak", "quim", "lex", "bru", "tef", "gal", "nux", "pir", "dov",
    ];
    let mut word: String = (0..3).map(|_| random.pick(PARTS)).collect();
    word[..1].make_ascii_uppercase();
    format!("{word}{}", random.between(1000, 9999))
}
