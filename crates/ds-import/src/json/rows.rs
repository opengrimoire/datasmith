//! The rows of one table of a JSON file.

use super::scan::{Scanner, Token};
use super::shape::{Origin, Seen, Shape};
use crate::cell::{Cell, Row, Stored};
use crate::error::ReadError;
use crate::limits::Limits;
use ds_recipe::reading::RowName;
use std::borrow::Cow;
use std::io::Read;
use std::ops::ControlFlow;

/// The most zeros that an exponent becomes. The largest number that programs write as JSON has 308.
const MOST_ZEROS: usize = 400;

/// Writes a number without an exponent, with the same value: `1.5e3` is `1500`. A number that would be longer than any
/// real one stays as it is.
fn without_exponent(text: &str) -> Cow<'_, str> {
    let Some((digits, exponent)) = text.split_once(['e', 'E']) else {
        return Cow::Borrowed(text);
    };
    let (back, exponent) = match exponent.strip_prefix('-') {
        Some(exponent) => (true, exponent),
        None => (false, exponent.trim_start_matches('+')),
    };
    let places = exponent.parse::<usize>().ok();
    let Some(places) = places.filter(|places| *places <= MOST_ZEROS) else {
        return Cow::Borrowed(text);
    };
    let (sign, digits) = match digits.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", digits),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let (whole, part) = if back {
        let whole = format!("{whole:0>width$}", width = places + 1);
        let (whole, moved) = whole.split_at(whole.len() - places);
        (whole.to_owned(), format!("{moved}{part}"))
    } else {
        let part = format!("{part:0<places$}");
        let (moved, part) = part.split_at(places);
        (format!("{whole}{moved}"), part.to_owned())
    };
    let whole = match whole.trim_start_matches('0') {
        "" => "0",
        whole => whole,
    };
    let point = if part.is_empty() { "" } else { "." };
    Cow::Owned(format!("{sign}{whole}{point}{part}"))
}

/// Why the reading ends before the end of the file.
enum End {
    /// Nobody wants more rows.
    Enough,
    Problem(ReadError),
}

impl From<ReadError> for End {
    fn from(error: ReadError) -> Self {
        Self::Problem(error)
    }
}

/// What a place has to do with the table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Nothing.
    None,
    /// The table is inside it.
    Way,
    /// Its rows have the lists of the table.
    Parent,
    /// The value that names a row of the parent.
    Name,
    /// The rows of the table.
    Table,
    /// Values of the table.
    Inside,
}

/// Which file is read, and which table of it.
pub(super) struct Wanted<'a> {
    pub(super) shape: &'a Shape,
    pub(super) table: usize,
    /// Text that no other file has, for the positions of rows.
    pub(super) mark: &'a str,
    /// True when the file has several values one after another.
    pub(super) is_many: bool,
}

/// Reads the rows of a table. The first one has the headers.
pub(super) fn rows<R: Read>(
    scanner: Scanner<R>,
    wanted: &Wanted<'_>,
    limits: &Limits,
    mut sink: impl FnMut(Row) -> ControlFlow<()>,
) -> Result<(), ReadError> {
    let table = &wanted.shape.tables[wanted.table];
    let header = Row {
        number: 1,
        cells: table.headers.iter().map(Cell::text).collect(),
        ..Row::default()
    };
    if sink(header).is_break() {
        return Ok(());
    }
    let mut reader = Reader::new(scanner, wanted, limits, sink);
    match reader.read() {
        Ok(()) | Err(End::Enough) => Ok(()),
        Err(End::Problem(error)) => Err(error),
    }
}

struct Reader<'a, R, S> {
    scanner: Scanner<R>,
    wanted: &'a Wanted<'a>,
    limits: &'a Limits,
    sink: S,
    roles: Vec<Role>,
    /// The column of each place.
    columns: Vec<Option<usize>>,
    /// The column of the first item of a list in the list.
    items: usize,
    /// The columns that say where a row is.
    row: Option<usize>,
    link: Option<usize>,
    place_column: Option<usize>,
    has_position: bool,
    seen: Seen,
    instance: u64,
    /// Rows of the parent and of the table until now.
    parents: u64,
    count: u64,
    /// The place in the present list.
    place: u64,
    cells: Vec<Cell>,
    /// Bytes of the present row, and of the rows that wait.
    bytes: usize,
    /// The value that names the present row of the parent.
    name: Option<Cell>,
    waiting: Vec<Vec<Cell>>,
    number: u64,
}

impl<'a, R: Read, S: FnMut(Row) -> ControlFlow<()>> Reader<'a, R, S> {
    fn new(scanner: Scanner<R>, wanted: &'a Wanted<'a>, limits: &'a Limits, sink: S) -> Self {
        let shape = wanted.shape;
        let table = &shape.tables[wanted.table];
        let mut roles = vec![Role::None; shape.nodes.len()];
        let mut columns = vec![None; shape.nodes.len()];
        let find = |origin: Origin| table.origins.iter().position(|one| *one == origin);
        for (column, origin) in table.origins.iter().enumerate() {
            let Origin::Node(place) = *origin else {
                continue;
            };
            columns[place] = Some(column);
            let mut place = place;
            while place != table.node {
                roles[place] = Role::Inside;
                place = shape.nodes[place].parent;
            }
        }
        let mut place = table.node;
        while place != 0 {
            place = shape.nodes[place].parent;
            roles[place] = Role::Way;
        }
        roles[table.node] = Role::Table;
        let parent = table.parent.map(|parent| &shape.tables[parent]);
        if let Some(parent) = parent {
            roles[parent.node] = Role::Parent;
            if let RowName::Column { column } = &parent.name {
                let children = shape.nodes[parent.node].children.iter();
                let mut named = children.filter(|child| shape.nodes[**child].label == *column);
                if let Some(&place) = named.next()
                    && roles[place] == Role::None
                {
                    roles[place] = Role::Name;
                }
            }
        }
        Self {
            scanner,
            wanted,
            limits,
            sink,
            roles,
            columns,
            items: find(Origin::Item(0)).unwrap_or(table.origins.len()),
            row: find(Origin::Row),
            link: find(Origin::Link),
            place_column: find(Origin::Place),
            has_position: parent.is_some_and(|parent| parent.name == RowName::Position {}),
            seen: Seen::default(),
            instance: 0,
            parents: 0,
            count: 0,
            place: 0,
            cells: Vec::new(),
            bytes: 0,
            name: None,
            waiting: Vec::new(),
            number: 1,
        }
    }

    fn read(&mut self) -> Result<(), End> {
        loop {
            let token = self.scanner.next()?;
            match token {
                Token::End => return Ok(()),
                _ if self.wanted.is_many => self.item(0, token, self.limits.depth)?,
                _ => self.value(0, token, self.limits.depth)?,
            }
        }
    }

    fn value(&mut self, node: usize, token: Token, depth: usize) -> Result<(), End> {
        match self.roles[node] {
            Role::None => return Ok(self.scanner.skip(token, depth)?),
            Role::Name => {
                if matches!(token, Token::Text | Token::Number) {
                    self.name = Some(self.plain(token)?);
                    return self.give();
                }
                return Ok(self.scanner.skip(token, depth)?);
            }
            Role::Table => self.place = 0,
            Role::Way | Role::Parent | Role::Inside => {}
        }
        if !self.wanted.shape.nodes[node].is_list {
            return self.one(node, token, depth);
        }
        match token {
            Token::Null => Ok(()),
            Token::List => {
                let inner = depth.checked_sub(1).ok_or(ReadError::TooLarge)?;
                let mut is_first = true;
                while let Some(token) = self.scanner.item(is_first)? {
                    is_first = false;
                    self.item(node, token, inner)?;
                }
                Ok(())
            }
            _ => self.item(node, token, depth),
        }
    }

    /// One row of a list.
    fn item(&mut self, node: usize, token: Token, depth: usize) -> Result<(), End> {
        match self.roles[node] {
            Role::Table => {
                self.start();
                self.one(node, token, depth)?;
                self.finish()
            }
            Role::Parent => {
                self.parents += 1;
                self.name = self.has_position.then(|| self.position(self.parents));
                self.one(node, token, depth)?;
                // A row that has no name leaves its lists without one. The recipe decides about them.
                self.name.get_or_insert_default();
                self.give()?;
                self.name = None;
                Ok(())
            }
            _ => self.one(node, token, depth),
        }
    }

    fn one(&mut self, node: usize, token: Token, depth: usize) -> Result<(), End> {
        match token {
            Token::Object => {
                let inner = depth.checked_sub(1).ok_or(ReadError::TooLarge)?;
                self.object(node, inner)
            }
            Token::List if self.roles[node] == Role::Table => {
                let mut count = 0;
                while let Some(token) = self.scanner.item(count == 0)? {
                    let cell = self.plain(token)?;
                    self.put(self.items + count, cell)?;
                    count += 1;
                }
                Ok(())
            }
            Token::List => Ok(self.scanner.skip(token, depth)?),
            _ => {
                let cell = self.plain(token)?;
                match self.columns[node] {
                    Some(column) => self.put(column, cell),
                    None => Ok(()),
                }
            }
        }
    }

    fn object(&mut self, node: usize, depth: usize) -> Result<(), End> {
        self.instance += 1;
        let instance = self.instance;
        let mut is_first = true;
        while self.scanner.key(is_first)? {
            is_first = false;
            let shape = self.wanted.shape;
            let key = self.scanner.value();
            let child = shape.child(node, key, &mut self.seen, instance);
            // The first pass saw every key.
            let child = child.ok_or(ReadError::Changed)?;
            let token = self.scanner.next()?;
            self.value(child, token, depth)?;
        }
        Ok(())
    }

    fn plain(&self, token: Token) -> Result<Cell, ReadError> {
        match token {
            Token::Null => Ok(Cell::default()),
            Token::Text => Ok(Cell::text(self.scanner.value())),
            Token::Number => Ok(Cell::new(
                without_exponent(self.scanner.value()),
                Stored::Number,
            )),
            Token::True => Ok(Cell::new("true", Stored::Boolean)),
            Token::False => Ok(Cell::new("false", Stored::Boolean)),
            Token::Object | Token::List => Err(ReadError::Changed),
            _ => Err(ReadError::Broken),
        }
    }

    fn put(&mut self, column: usize, cell: Cell) -> Result<(), End> {
        self.bytes += cell.text.len();
        if self.bytes > self.limits.row_bytes {
            return Err(ReadError::TooLarge.into());
        }
        *self.cells.get_mut(column).ok_or(ReadError::Changed)? = cell;
        Ok(())
    }

    /// The position of a row. Two files never have the same one.
    fn position(&self, count: u64) -> Cell {
        Cell::text(format!("{}-{count}", self.wanted.mark))
    }

    fn start(&mut self) {
        self.count += 1;
        self.place += 1;
        let table = &self.wanted.shape.tables[self.wanted.table];
        self.cells = vec![Cell::default(); table.origins.len()];
        if let Some(column) = self.row {
            self.cells[column] = self.position(self.count);
        }
        if let Some(column) = self.place_column {
            self.cells[column] = Cell::new(self.place.to_string(), Stored::Number);
        }
    }

    /// Gives the present row, or lets it wait for the name of its parent.
    fn finish(&mut self) -> Result<(), End> {
        let cells = std::mem::take(&mut self.cells);
        self.bytes += cells.len() * size_of::<Cell>();
        if self.bytes > self.limits.row_bytes {
            return Err(ReadError::TooLarge.into());
        }
        if self.link.is_some() && self.name.is_none() {
            self.waiting.push(cells);
            return Ok(());
        }
        self.bytes = 0;
        self.send(cells)
    }

    /// Gives the rows that waited for the name of their parent.
    fn give(&mut self) -> Result<(), End> {
        self.bytes = 0;
        for cells in std::mem::take(&mut self.waiting) {
            self.send(cells)?;
        }
        Ok(())
    }

    fn send(&mut self, mut cells: Vec<Cell>) -> Result<(), End> {
        if let (Some(column), Some(name)) = (self.link, &self.name) {
            cells[column] = name.clone();
        }
        self.number += 1;
        let row = Row {
            number: self.number,
            cells,
            ..Row::default()
        };
        self.limits.check(self.number - 1, &row)?;
        if (self.sink)(row).is_break() {
            return Err(End::Enough);
        }
        Ok(())
    }
}
