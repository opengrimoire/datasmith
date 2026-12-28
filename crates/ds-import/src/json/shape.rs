//! What tables a JSON file has. A list is a table, and the lists inside its items are tables that belong to it.

use super::scan::{Scanner, Token};
use crate::database::{LeftOut, Link, Links, WhyOut};
use crate::error::ReadError;
use crate::limits::Limits;
use ds_recipe::reading::{JsonTable, RowName};
use ds_recipe::words;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;

/// The column with the position of a row in the file.
pub const ROW: &str = "(row)";

/// The column with the place of a row in its list, from 1.
pub const PLACE: &str = "(place)";

/// The column with a value that is no object.
pub const VALUE: &str = "(value)";

/// Items of a list in a list that become columns. A longer one is no row of a table.
const MOST_ITEMS: usize = 100;

/// Values that are in memory to find the column that names each row.
const MOST_NAMES: usize = 5_000_000;

/// Bytes between the start of an object and the value that names it. The rows inside it wait for that value.
const LONGEST_WAIT: u64 = 16 * 1024 * 1024;

/// The longest value that can name a row.
const LONGEST_NAME: usize = 200;

/// Bytes of the keys that lead to a place.
const LONGEST_PATH: usize = 4_000;

/// Words of a key that names its object.
const NAMES: &[&str] = &[
    "id", "uuid", "guid", "key", "code", "codigo", "cod", "clave", "cve", "folio",
];

/// A place in the objects of the file, such as `customer` and `customer.name`. The items of a list are at the same
/// place as the list.
#[derive(Default)]
pub(super) struct Node {
    pub(super) parent: usize,
    /// The key as a header writes it.
    pub(super) label: String,
    /// The places of its keys. A key that an object has two times has two places.
    keys: HashMap<String, Vec<usize>>,
    /// The same places, in the order of the file.
    pub(super) children: Vec<usize>,
    pub(super) is_list: bool,
    /// Values that would be rows if it is a list.
    rows: u64,
    has_objects: bool,
    has_plain: bool,
    has_nulls: bool,
    /// The longest list in its list, when it only has plain values.
    items: usize,
    /// True when a list in its list has other lists or objects, or too many values.
    is_deep: bool,
    /// The values, while they can name the object that has them.
    names: Option<HashSet<u64>>,
}

/// Which places the present object already used.
#[derive(Default)]
pub(super) struct Seen(Vec<(u64, usize)>);

impl Seen {
    /// The number of times that the object `instance` had the key of this place, with this one.
    fn times(&mut self, node: usize, instance: u64) -> usize {
        if self.0.len() <= node {
            self.0.resize(node + 1, (0, 0));
        }
        let (last, times) = &mut self.0[node];
        if *last != instance {
            (*last, *times) = (instance, 0);
        }
        *times += 1;
        *times
    }
}

/// Where the values of a column come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// The position of the row in the file.
    Row,
    /// The value that names the row that has the list.
    Link,
    /// The place in the list.
    Place,
    /// The value at a place.
    Node(usize),
    /// An item of a list in the list, from 0.
    Item(usize),
}

/// A table of the file.
pub(super) struct Table {
    /// Its path from the start of the file. The first list has none.
    pub(super) path: String,
    pub(super) node: usize,
    /// The table whose rows have its lists.
    pub(super) parent: Option<usize>,
    pub(super) name: RowName,
    pub(super) headers: Vec<String>,
    pub(super) origins: Vec<Origin>,
    pub(super) rows: u64,
    pub(super) links: Links,
}

/// The tables of a file, with all that is necessary to read their rows.
pub(super) struct Shape {
    pub(super) nodes: Vec<Node>,
    pub(super) tables: Vec<Table>,
    pub(super) left_out: Vec<LeftOut>,
}

impl Shape {
    /// The place of a key in an object. `None` when no object had it before.
    pub(super) fn child(
        &self,
        node: usize,
        key: &str,
        seen: &mut Seen,
        instance: u64,
    ) -> Option<usize> {
        let places = self.nodes[node].keys.get(key)?;
        let times = seen.times(*places.first()?, instance);
        places.get(times - 1).copied()
    }
}

/// Reads a file one time to find its tables. `is_many` says that it has several values one after another, which are
/// the rows of its first table. `known` are the tables that the recipe has.
pub(super) fn shape<R: Read>(
    scanner: Scanner<R>,
    is_many: bool,
    known: &[JsonTable],
    limits: &Limits,
) -> Result<Shape, ReadError> {
    let root = Node {
        is_list: true,
        ..Node::default()
    };
    let mut look = Look {
        scanner,
        nodes: vec![root],
        seen: Seen::default(),
        instance: 0,
        names: MOST_NAMES,
        letters: 0,
        limits,
    };
    let depth = limits.depth;
    let mut is_one = false;
    loop {
        let token = look.scanner.next()?;
        is_one |= !is_many && token == Token::Object;
        match token {
            Token::End => break,
            _ if is_many => look.item(0, token, depth)?,
            _ => look.value(0, token, depth, 0)?,
        }
    }
    Finder {
        nodes: look.nodes,
        known,
        limits,
        tables: Vec::new(),
        left_out: Vec::new(),
    }
    .find(is_one)
}

struct Look<'a, R> {
    scanner: Scanner<R>,
    nodes: Vec<Node>,
    seen: Seen,
    /// The number of the object that is open.
    instance: u64,
    /// Values that can still come to memory.
    names: usize,
    /// Letters of all keys.
    letters: usize,
    limits: &'a Limits,
}

impl<R: Read> Look<'_, R> {
    /// A value of an object, or the only one of the file. `started` is where the object starts.
    fn value(
        &mut self,
        node: usize,
        token: Token,
        depth: usize,
        started: u64,
    ) -> Result<(), ReadError> {
        match token {
            Token::List => {
                let inner = depth.checked_sub(1).ok_or(ReadError::TooLarge)?;
                self.nodes[node].is_list = true;
                let mut is_first = true;
                while let Some(token) = self.scanner.item(is_first)? {
                    is_first = false;
                    self.item(node, token, inner)?;
                }
                Ok(())
            }
            Token::Null => {
                self.nodes[node].has_nulls = true;
                Ok(())
            }
            _ => {
                self.nodes[node].rows += 1;
                if matches!(token, Token::Text | Token::Number) {
                    self.name(node, started);
                }
                self.one(node, token, depth)
            }
        }
    }

    /// Remembers a value that perhaps names its object.
    fn name(&mut self, node: usize, started: u64) {
        let is_late = self.scanner.read() - started > LONGEST_WAIT;
        let one = &mut self.nodes[node];
        let Some(names) = &mut one.names else {
            return;
        };
        let value = self.scanner.value();
        let mut hash = DefaultHasher::new();
        value.hash(&mut hash);
        let is_name = !is_late
            && self.names > 0
            && value.len() <= LONGEST_NAME
            && !words::is_blank(value)
            && names.insert(hash.finish());
        if is_name {
            self.names -= 1;
        } else {
            self.names += names.len();
            one.names = None;
        }
    }

    /// An item of a list. Each one is a row, also without a value.
    fn item(&mut self, node: usize, token: Token, depth: usize) -> Result<(), ReadError> {
        self.nodes[node].rows += 1;
        match token {
            Token::Null => {
                self.nodes[node].has_nulls = true;
                Ok(())
            }
            Token::List => self.inner(node, depth),
            _ => self.one(node, token, depth),
        }
    }

    fn one(&mut self, node: usize, token: Token, depth: usize) -> Result<(), ReadError> {
        match token {
            Token::Object => {
                let inner = depth.checked_sub(1).ok_or(ReadError::TooLarge)?;
                self.nodes[node].has_objects = true;
                self.object(node, inner)
            }
            Token::Text | Token::Number | Token::True | Token::False => {
                self.nodes[node].has_plain = true;
                Ok(())
            }
            _ => Err(ReadError::Broken),
        }
    }

    /// A list in a list.
    fn inner(&mut self, node: usize, depth: usize) -> Result<(), ReadError> {
        let inner = depth.checked_sub(1).ok_or(ReadError::TooLarge)?;
        let mut count = 0;
        while let Some(token) = self.scanner.item(count == 0)? {
            count += 1;
            self.nodes[node].is_deep |= matches!(token, Token::Object | Token::List);
            self.scanner.skip(token, inner)?;
        }
        let one = &mut self.nodes[node];
        one.is_deep |= count > MOST_ITEMS;
        one.items = one.items.max(count);
        Ok(())
    }

    fn object(&mut self, node: usize, depth: usize) -> Result<(), ReadError> {
        self.instance += 1;
        let (instance, started) = (self.instance, self.scanner.read());
        let mut is_first = true;
        while self.scanner.key(is_first)? {
            is_first = false;
            let child = self.child(node, instance)?;
            let token = self.scanner.next()?;
            self.value(child, token, depth, started)?;
        }
        Ok(())
    }

    /// The place of the key that the scanner has.
    fn child(&mut self, node: usize, instance: u64) -> Result<usize, ReadError> {
        let key = self.scanner.value();
        let places = self.nodes[node].keys.get(key);
        let first = places.and_then(|places| places.first().copied());
        let times = first.map_or(1, |first| self.seen.times(first, instance));
        if let Some(place) = places.and_then(|places| places.get(times - 1)) {
            return Ok(*place);
        }
        let label = label(key, times);
        self.letters += label.len();
        let place = self.nodes.len();
        if place > self.limits.places || self.letters > self.limits.cell_bytes {
            return Err(ReadError::TooLarge);
        }
        let can_name = times == 1 && words::words(key).last().is_some_and(|word| is_name(word));
        let child = Node {
            parent: node,
            label,
            names: can_name.then(HashSet::new),
            ..Node::default()
        };
        let key = key.to_owned();
        self.nodes.push(child);
        if times == 1 {
            self.seen.times(place, instance);
        }
        let parent = &mut self.nodes[node];
        parent.keys.entry(key).or_default().push(place);
        parent.children.push(place);
        Ok(place)
    }
}

fn is_name(word: &str) -> bool {
    NAMES.contains(&word)
}

/// The key as a header writes it. Two places never have the same header: what this program adds starts with a
/// parenthesis, a point goes between two keys, and a key that has one of them is in quotes.
fn label(key: &str, times: usize) -> String {
    let is_plain = !words::is_blank(key) && !key.starts_with('(') && !key.contains(['.', '"']);
    let key = if is_plain {
        key.to_owned()
    } else {
        format!("\"{}\"", key.replace('\\', "\\\\").replace('"', "\\\""))
    };
    if times == 1 {
        key
    } else {
        format!("({times}) {key}")
    }
}

/// Finds the tables among the places.
struct Finder<'a> {
    nodes: Vec<Node>,
    known: &'a [JsonTable],
    limits: &'a Limits,
    tables: Vec<Table>,
    left_out: Vec<LeftOut>,
}

impl Finder<'_> {
    /// `is_one` says that the file is one object. Then it is only a row when it has values of its own.
    fn find(mut self, is_one: bool) -> Result<Shape, ReadError> {
        self.visit(0, "", None, is_one)?;
        if self.tables.is_empty() {
            return Err(ReadError::NoTable);
        }
        for place in 0..self.tables.len() {
            let has_lists = self.tables.iter().any(|table| table.parent == Some(place));
            self.tables[place].name = self.name(place, has_lists);
        }
        for place in 0..self.tables.len() {
            self.finish(place)?;
        }
        Ok(Shape {
            nodes: self.nodes,
            tables: self.tables,
            left_out: self.left_out,
        })
    }

    /// Adds the tables from a place on, each one before the tables that belong to it.
    fn visit(
        &mut self,
        node: usize,
        path: &str,
        parent: Option<usize>,
        is_one: bool,
    ) -> Result<(), ReadError> {
        let is_known = self.known.iter().any(|table| table.path == path);
        let one = &mut self.nodes[node];
        one.is_list |= is_known;
        let mut parent = parent;
        if one.is_list {
            let why = if one.is_deep {
                Some(WhyOut::Lists)
            } else {
                (one.rows == 0 && node > 0).then_some(WhyOut::Empty)
            };
            if let Some(why) = why {
                self.left_out.push(LeftOut {
                    table: path.to_owned(),
                    column: None,
                    why,
                });
                return Ok(());
            }
            let rows = one.rows;
            let (headers, origins) = self.values(node, path)?;
            let is_table = if is_one && !is_known {
                !headers.is_empty()
            } else {
                rows > 0
            };
            if is_table {
                self.tables.push(Table {
                    path: path.to_owned(),
                    node,
                    parent,
                    name: RowName::None {},
                    headers,
                    origins,
                    rows,
                    links: Links::default(),
                });
                parent = Some(self.tables.len() - 1);
                if self.tables.len() > self.limits.tables {
                    return Err(ReadError::TooLarge);
                }
            }
        }
        for child in self.nodes[node].children.clone() {
            let path = joined(path, &self.nodes[child].label)?;
            self.visit(child, &path, parent, false)?;
        }
        Ok(())
    }

    /// The columns with the values of a table.
    fn values(&self, node: usize, path: &str) -> Result<(Vec<String>, Vec<Origin>), ReadError> {
        let one = &self.nodes[node];
        let (mut headers, mut origins) = (Vec::new(), Vec::new());
        let is_empty = !one.has_objects && one.items == 0;
        if one.has_plain || is_empty && one.has_nulls {
            headers.push(VALUE.to_owned());
            origins.push(Origin::Node(node));
        }
        for item in 0..one.items {
            headers.push(format!("({})", item + 1));
            origins.push(Origin::Item(item));
        }
        let mut open: Vec<(usize, String)> = Vec::new();
        let add = |open: &mut Vec<(usize, String)>, node: usize, header: &str| {
            for &child in self.nodes[node].children.iter().rev() {
                open.push((child, joined(header, &self.nodes[child].label)?));
            }
            Ok::<_, ReadError>(())
        };
        add(&mut open, node, "")?;
        while let Some((place, header)) = open.pop() {
            let one = &self.nodes[place];
            let full = joined(path, &header)?;
            if one.is_list || self.known.iter().any(|table| table.path == full) {
                continue;
            }
            add(&mut open, place, &header)?;
            if one.has_plain || one.has_nulls && !one.has_objects {
                headers.push(header);
                origins.push(Origin::Node(place));
            }
            if headers.len() > self.limits.columns {
                return Err(ReadError::TooLarge);
            }
        }
        Ok((headers, origins))
    }

    /// What names the rows of a table. The recipe knows it for the tables that it has.
    fn name(&self, place: usize, has_lists: bool) -> RowName {
        let table = &self.tables[place];
        let known = self.known.iter().find(|known| known.path == table.path);
        if let Some(known) = known.filter(|known| !has_lists || known.name != RowName::None {}) {
            return known.name.clone();
        }
        match self.own_name(table) {
            Some(column) => RowName::Column { column },
            None if has_lists => RowName::Position {},
            None => RowName::None {},
        }
    }

    /// The key that names each row: `id`, or `order_id` in the table `orders`. The first list has no name, so there
    /// the only key of that kind is enough.
    fn own_name(&self, table: &Table) -> Option<String> {
        let one = &self.nodes[table.node];
        let label = words::joined(&one.label);
        let children = one.children.iter().map(|&child| &self.nodes[child]);
        let children: Vec<&Node> = children.filter(|child| !child.is_list).collect();
        let is_unique = |child: &&&Node| {
            let names = child.names.as_ref();
            names.is_some_and(|names| names.len() as u64 == table.rows) && table.rows > 0
        };
        let named = |child: &&&Node| {
            let words = words::words(&child.label);
            words.last().is_some_and(|word| is_name(word))
        };
        let is_exact = |child: &&&Node| {
            let words = words::words(&child.label);
            let Some((last, before)) = words.split_last() else {
                return false;
            };
            is_name(last) && (before.is_empty() || is_same_thing(&label, &before.concat()))
        };
        let exact = children.iter().filter(is_exact).find(is_unique);
        let only = || {
            let mut all = children.iter().filter(named);
            let first = all
                .next()
                .filter(|_| table.node == 0 && all.next().is_none());
            first.filter(is_unique)
        };
        exact.or_else(only).map(|child| child.label.clone())
    }

    /// Adds the columns that say where a row is, and what they mean.
    fn finish(&mut self, place: usize) -> Result<(), ReadError> {
        let table = &self.tables[place];
        let own = name_column(&table.name);
        let has_place = !matches!(table.name, RowName::Column { .. });
        let mut added = Vec::new();
        let mut links = Links::default();
        if table.name == (RowName::Position {}) {
            added.push((ROW.to_owned(), Origin::Row));
            links.positions.push(ROW.to_owned());
        }
        links.key.extend(own);
        if let Some(parent) = table.parent {
            let other = &self.tables[parent];
            let header = if other.path.is_empty() {
                "(of)".to_owned()
            } else {
                format!("(of) {}", other.path)
            };
            links
                .references
                .extend(name_column(&other.name).map(|to| Link {
                    columns: vec![header.clone()],
                    table: other.path.clone(),
                    to: vec![to],
                }));
            if other.name == (RowName::Position {}) {
                links.positions.push(header.clone());
            }
            added.push((header.clone(), Origin::Link));
            if has_place {
                added.push((PLACE.to_owned(), Origin::Place));
                if links.key.is_empty() {
                    links.key = vec![header, PLACE.to_owned()];
                }
            }
        }
        let table = &mut self.tables[place];
        let (headers, origins): (Vec<String>, Vec<Origin>) = added.into_iter().unzip();
        table.headers.splice(0..0, headers);
        table.origins.splice(0..0, origins);
        table.links = links;
        if table.headers.len() > self.limits.columns {
            return Err(ReadError::TooLarge);
        }
        Ok(())
    }
}

/// The column that names the rows of a table.
fn name_column(name: &RowName) -> Option<String> {
    match name {
        RowName::None {} => None,
        RowName::Column { column } => Some(column.clone()),
        RowName::Position {} => Some(ROW.to_owned()),
    }
}

/// The way to a key. Each place has its own, so a file with long keys could otherwise need all the memory.
fn joined(path: &str, label: &str) -> Result<String, ReadError> {
    if path.len() + label.len() > LONGEST_PATH {
        return Err(ReadError::TooLarge);
    }
    Ok(if path.is_empty() {
        label.to_owned()
    } else {
        format!("{path}.{label}")
    })
}

/// True for the name of a list and the name of one of its items: `orders` and `order`, `categories` and `category`.
fn is_same_thing(list: &str, item: &str) -> bool {
    let same = list.chars().zip(item.chars());
    let same = same.take_while(|(one, other)| one == other).count();
    let (list, item) = (list.chars().count(), item.chars().count());
    same == item && list <= item + 2 || item > 3 && same + 1 == item && list <= item + 2
}
