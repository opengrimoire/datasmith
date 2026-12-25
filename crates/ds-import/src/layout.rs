//! Finding the tables of a sheet: the header, the columns, and the rows that are not data.
//!
//! One pass over the rows keeps a small outline: the first rows of each segment, and counts for each column. A
//! segment is a run of rows without an empty row between them. A second pass asks [`Table::kind`] what each row is.

use crate::cell::{Cell, Row};
use crate::sheet::Merge;
use ds_recipe::reading::{Stored, date, number};
pub use ds_recipe::rows::RowKind;
use ds_recipe::words::plain;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Rows that are kept from the start of the first segments, and of the later ones.
const FIRST_HEAD: usize = 40;
const LATER_HEAD: usize = 8;
const FIRST_SEGMENTS: usize = 4;
/// More segments than this are read as one, because then the empty rows mean nothing.
const MOST_SEGMENTS: usize = 200;
/// Rows with a label such as "Total" that are kept.
const MOST_LABELLED: usize = 10_000;
/// Single rows that are kept, because they can be notes.
const MOST_SINGLE: usize = 1_000;

/// Something that the outline cannot decide alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// The header can be in another row, or can have another number of rows.
    HeaderRow,
    /// No row looks like a header, so the names are numbers.
    NoHeader,
    /// Some rows of the table are hidden.
    HiddenRows(u64),
    /// This row has the label of a total, but its numbers are not the sum of the others.
    TotalRow(u64),
    /// Some rows inside the table only have one value.
    SingleCells(u64),
}

/// A column of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Place in the row, from 0.
    pub place: usize,
    /// The header, or a number when there is none.
    pub name: String,
}

/// A table that was found in a sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    /// First and last row of the header, or `None` without one.
    pub header: Option<(u64, u64)>,
    /// First and last row that can be data.
    pub rows: (u64, u64),
    /// The columns.
    pub columns: Vec<Column>,
    /// What needs a person.
    pub doubts: Vec<Doubt>,
    /// The text of the header without case and accents, to find it again.
    repeated: Vec<String>,
    totals: HashSet<u64>,
    /// Rows with the label of a total, whose numbers are not the sum of the others.
    doubtful: HashSet<u64>,
    outside: HashSet<u64>,
    /// True with more than one usual column. Then a row with one value is strange.
    wide: bool,
    /// Places without a column between or after the columns. A value there does not belong to the table.
    strange: Vec<usize>,
}

impl Table {
    /// Says what a row is.
    #[must_use]
    pub fn kind(&self, row: &Row) -> RowKind {
        let (first, last) = self.rows;
        if row.number < first || row.number > last || self.outside.contains(&row.number) {
            return RowKind::Outside;
        }
        let filled = |place: usize| row.cells.get(place).is_some_and(|cell| !cell.is_blank());
        if row.broken || self.strange.iter().any(|&place| filled(place)) {
            return RowKind::Broken;
        }
        if !self.columns.iter().any(|column| filled(column.place)) {
            return RowKind::Outside;
        }
        if self.totals.contains(&row.number) {
            return RowKind::Total;
        }
        if self.doubtful.contains(&row.number) {
            return RowKind::DoubtfulTotal;
        }
        let same = !self.repeated.is_empty()
            && self
                .columns
                .iter()
                .zip(&self.repeated)
                .all(|(column, header)| {
                    row.cells
                        .get(column.place)
                        .map(|cell| plain(&cell.text))
                        .unwrap_or_default()
                        == *header
                });
        // The same rule as the count of the outline, which looks at the complete row.
        let is_single = || row.cells.iter().filter(|cell| !cell.is_blank()).count() == 1;
        if same {
            RowKind::RepeatedHeader
        } else if self.wide && is_single() {
            RowKind::Single
        } else {
            RowKind::Data
        }
    }
}

/// Counts of one column in one segment.
#[derive(Clone, Copy, Debug, Default)]
struct Counts {
    /// Rows with a value here.
    filled: u64,
    /// The same, without the rows that only have one value.
    beside_others: u64,
    first: u64,
    last: u64,
    /// Sums, for both decimal marks. They only confirm a total, so they do not need to be exact.
    sums: (f64, f64),
}

#[derive(Clone, Debug, Default)]
struct Segment {
    first: u64,
    last: u64,
    rows: u64,
    most_filled: usize,
    hidden: u64,
    head: Vec<Row>,
    columns: Vec<Counts>,
}

/// Where a table starts, when a person or the headers of an earlier file say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// The first row of the header, or of the data when there is no header.
    pub row: u64,
    /// Rows of the header, at most two.
    pub header_rows: u8,
}

/// The outline of a sheet, built row by row.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    segments: Vec<Segment>,
    labelled: Vec<Row>,
    single: Vec<(u64, usize)>,
    many_single: bool,
    after_blank: bool,
    /// The first row, when it is known.
    start: Option<Start>,
}

impl Outline {
    /// An outline for a table whose start is known. It does not look at the rows above.
    #[must_use]
    pub fn starting_at(start: Start) -> Self {
        Self {
            start: Some(start),
            ..Self::default()
        }
    }

    /// Adds the next row.
    pub fn add(&mut self, row: &Row) {
        if self.start.is_some_and(|start| row.number < start.row) {
            return;
        }
        let filled = row.cells.iter().filter(|cell| !cell.is_blank()).count();
        if filled == 0 {
            self.after_blank = true;
            return;
        }
        let gap = self
            .segments
            .last()
            .is_none_or(|segment| row.number > segment.last + 1);
        if self.segments.is_empty()
            || ((gap || self.after_blank) && self.segments.len() < MOST_SEGMENTS)
        {
            self.segments.push(Segment {
                first: row.number,
                ..Segment::default()
            });
        }
        self.after_blank = false;
        let head = if self.segments.len() <= FIRST_SEGMENTS {
            FIRST_HEAD
        } else {
            LATER_HEAD
        };
        let Some(segment) = self.segments.last_mut() else {
            return;
        };
        segment.last = row.number;
        segment.rows += 1;
        segment.most_filled = segment.most_filled.max(filled);
        segment.hidden += u64::from(row.hidden);
        if segment.head.len() < head {
            segment.head.push(row.clone());
        }
        if segment.columns.len() < row.cells.len() {
            segment.columns.resize(row.cells.len(), Counts::default());
        }
        for (place, cell) in row
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| !cell.is_blank())
        {
            let Some(counts) = segment.columns.get_mut(place) else {
                continue;
            };
            if counts.filled == 0 {
                counts.first = row.number;
            }
            counts.filled += 1;
            counts.beside_others += u64::from(filled > 1);
            counts.last = row.number;
            let (point, comma) = amounts(&cell.text);
            counts.sums.0 += point.unwrap_or(0.0);
            counts.sums.1 += comma.unwrap_or(0.0);
            if filled == 1 {
                if self.single.len() < MOST_SINGLE {
                    self.single.push((row.number, place));
                } else {
                    self.many_single = true;
                }
            }
        }
        let first = row.cells.iter().filter(|cell| !cell.is_blank()).take(3);
        if self.labelled.len() < MOST_LABELLED
            && (is_average(row) || first.into_iter().any(|cell| label(&cell.text).is_some()))
        {
            self.labelled.push(row.clone());
        }
    }

    /// Finds the tables. A sheet that only has notes gives none.
    #[must_use]
    pub fn tables(&self, merges: &[Merge]) -> Vec<Table> {
        let blocks = self.blocks();
        let mut tables = Vec::new();
        for block in &blocks {
            let groups = self.groups(block);
            // A known start is the start of one table. Other tables below it are not a part of it.
            let most = if self.start.is_some() {
                1
            } else {
                groups.len()
            };
            for group in groups.iter().take(most) {
                tables.extend(self.table(block, group, merges));
            }
        }
        tables
    }

    /// Splits the columns where two tables stand side by side.
    fn blocks(&self) -> Vec<Vec<usize>> {
        let wide = self.segments.iter().any(|segment| segment.most_filled > 1);
        let width = self
            .segments
            .iter()
            .map(|segment| segment.columns.len())
            .max()
            .unwrap_or(0);
        let mut blocks: Vec<Vec<usize>> = Vec::new();
        let mut open = false;
        for place in 0..width {
            let mut counts = self
                .segments
                .iter()
                .filter_map(|segment| segment.columns.get(place));
            if !counts.any(|counts| {
                if wide {
                    counts.beside_others > 0
                } else {
                    counts.filled > 0
                }
            }) {
                open = false;
                continue;
            }
            match blocks.last_mut() {
                Some(block) if open => block.push(place),
                _ => blocks.push(vec![place]),
            }
            open = true;
        }
        let dense = |block: &[usize]| {
            let (first, last, most) = self.extent(block);
            // Two tables can only be told apart when each one has its rows together.
            (last, most * 10 >= (last + 1).saturating_sub(first) * 9)
        };
        let ends: Vec<(u64, bool)> = blocks.iter().map(|block| dense(block)).collect();
        let lowest = ends.iter().map(|end| end.0).min().unwrap_or(0);
        let highest = ends.iter().map(|end| end.0).max().unwrap_or(0);
        if highest >= lowest + 2 && ends.iter().all(|end| end.1) {
            return blocks;
        }
        let all: Vec<usize> = blocks.concat();
        if all.is_empty() {
            Vec::new()
        } else {
            vec![all]
        }
    }

    /// First row, last row, and the rows of the fullest column.
    fn extent(&self, block: &[usize]) -> (u64, u64, u64) {
        let mut extent = (u64::MAX, 0, 0);
        for &place in block {
            let mut filled = 0;
            let used = self
                .segments
                .iter()
                .filter_map(|segment| segment.columns.get(place));
            for counts in used.filter(|counts| counts.beside_others > 0) {
                extent.0 = extent.0.min(counts.first);
                extent.1 = extent.1.max(counts.last);
                filled += counts.beside_others;
            }
            extent.2 = extent.2.max(filled);
        }
        extent
    }

    /// Splits the segments where one table stands below another.
    fn groups(&self, block: &[usize]) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut header: Option<Vec<String>> = self.start.and_then(|start| {
            let place = usize::from(start.header_rows).checked_sub(1)?;
            Some(texts(self.segments.first()?.head.get(place), block))
        });
        for (index, segment) in self.segments.iter().enumerate() {
            let shape = Shape::find(&segment.head, block);
            let names = shape.as_ref().and_then(|shape| {
                shape
                    .header
                    .map(|place| texts(segment.head.get(place), block))
            });
            let numbers = shape.as_ref().is_some_and(|shape| !shape.values.is_empty());
            let new = match (&header, &names) {
                (_, None) => false,
                (None, Some(_)) => true,
                (Some(old), Some(new)) => {
                    !groups.is_empty() && old != new && segment.rows > 1 && numbers
                }
            };
            if new && header.is_some() {
                groups.push(vec![index]);
            } else if let Some(group) = groups.last_mut() {
                group.push(index);
            } else {
                groups.push(vec![index]);
            }
            if new {
                header = names;
            }
        }
        groups
    }

    fn table(&self, block: &[usize], group: &[usize], merges: &[Merge]) -> Option<Table> {
        let segments: Vec<&Segment> = group
            .iter()
            .filter_map(|&index| self.segments.get(index))
            .collect();
        let mut counts: BTreeMap<usize, Counts> = BTreeMap::new();
        for (&place, segment) in block
            .iter()
            .flat_map(|place| segments.iter().map(move |segment| (place, segment)))
        {
            let Some(found) = segment.columns.get(place) else {
                continue;
            };
            let total = counts.entry(place).or_default();
            total.filled += found.filled;
            total.beside_others += found.beside_others;
            total.sums.0 += found.sums.0;
            total.sums.1 += found.sums.1;
            total.last = total.last.max(found.last);
        }
        let fullest = counts.values().map(|counts| counts.beside_others).max()?;
        let usual: Vec<usize> = counts
            .iter()
            .filter(|(_, counts)| counts.beside_others * 2 >= fullest)
            .map(|(&place, _)| place)
            .collect();
        let wide = usual.len() > 1;
        if !wide && block.len() == 1 && segments.iter().map(|segment| segment.rows).sum::<u64>() < 3
        {
            return None;
        }
        if wide && fullest < 2 {
            return None;
        }
        let head: Vec<&Row> = segments.iter().flat_map(|segment| &segment.head).collect();
        let shape = match self.start {
            Some(start) => Shape {
                row: 0,
                header: (start.header_rows > 0).then_some(0),
                values: Vec::new(),
                usual,
            },
            None => Shape::find_wide(&head, block, &usual)?,
        };
        let mut doubts = Vec::new();
        let names = shape.names(
            &head,
            block,
            merges,
            self.start.map(|start| start.header_rows),
        );
        match &names {
            None if self.start.is_none() => doubts.push(Doubt::NoHeader),
            Some(names) if !names.sure => doubts.push(Doubt::HeaderRow),
            _ => {}
        }
        let first_data = match &names {
            Some(names) => names.rows.1 + 1,
            None => head.get(shape.row)?.number,
        };
        let mut table = Table {
            header: names.as_ref().map(|names| names.rows),
            ..Table::default()
        };

        // Rows with only one value: after the last complete row they are notes.
        let last_wide = if wide {
            block
                .iter()
                .filter_map(|place| self.last_beside_others(*place, group))
                .max()?
        } else {
            segments.last()?.last
        };
        table.rows = (first_data, last_wide);
        table.wide = wide;
        if wide {
            let inside = |row: u64| row >= first_data && row <= last_wide;
            let single = self
                .single
                .iter()
                .filter(|(row, place)| inside(*row) && block.contains(place));
            let mut loose = 0;
            for &(row, _) in single {
                let alone = segments.iter().any(|segment| {
                    segment.first <= row && row <= segment.last && segment.most_filled == 1
                });
                if alone && !self.many_single {
                    table.outside.insert(row);
                } else {
                    loose += 1;
                }
            }
            if loose > 0 {
                doubts.push(Doubt::SingleCells(loose));
            }
        }

        let labelled: Vec<&Row> = self
            .labelled
            .iter()
            .filter(|row| row.number >= first_data && row.number <= last_wide)
            .collect();
        let before = segments
            .iter()
            .flat_map(|segment| &segment.head)
            .filter(|row| row.number < first_data)
            .count();
        let rows = segments
            .iter()
            .map(|segment| segment.rows)
            .sum::<u64>()
            .saturating_sub(before as u64);
        let ordinary = rows.saturating_sub(labelled.len() as u64);
        let always: Vec<usize> = counts
            .iter()
            .filter(|(place, found)| {
                let labelled_here = labelled
                    .iter()
                    .filter(|row| is_filled(row, **place))
                    .count() as u64;
                let header_here = u64::from(names.is_some());
                let here = found.filled.saturating_sub(labelled_here + header_here);
                ordinary > 0 && here * 20 >= ordinary * 19
            })
            .map(|(&place, _)| place)
            .collect();
        for row in &labelled {
            let strong = row
                .cells
                .iter()
                .filter_map(|cell| label(&cell.text))
                .any(|strong| strong);
            let blank = always.iter().any(|&place| !is_filled(row, place));
            if strong || (blank && !is_average(row)) {
                table.totals.insert(row.number);
            }
        }
        // The last rows can be totals and averages, one below the other.
        let mut end = last_wide;
        for row in labelled.iter().rev().take_while(|row| {
            let is_end = row.number == end;
            end = row.number.saturating_sub(1);
            is_end
        }) {
            if table.totals.contains(&row.number) {
                continue;
            }
            let not_data = |row: u64| table.totals.contains(&row) || table.doubtful.contains(&row);
            let others: Vec<&&Row> = labelled
                .iter()
                .filter(|other| other.number != row.number && not_data(other.number))
                .collect();
            if adds_up(row, &others, &counts) {
                table.totals.insert(row.number);
            } else {
                table.doubtful.insert(row.number);
                doubts.push(Doubt::TotalRow(row.number));
            }
        }

        let hidden = segments.iter().map(|segment| segment.hidden).sum();
        if hidden > 0 {
            doubts.push(Doubt::HiddenRows(hidden));
        }
        for (index, &place) in block.iter().enumerate() {
            let name = names
                .as_ref()
                .and_then(|names| names.columns.get(index))
                .cloned()
                .unwrap_or_default();
            let filled = counts.get(&place).map_or(0, |counts| counts.beside_others);
            if name.is_empty() && names.is_some() && filled * 20 <= rows.max(20) {
                table.strange.push(place);
                continue;
            }
            table.columns.push(Column { place, name });
        }
        name_columns(&mut table.columns);
        if let Some(names) = &names {
            let row = head.iter().find(|row| row.number == names.rows.1);
            let places: Vec<usize> = table.columns.iter().map(|column| column.place).collect();
            table.repeated = texts(row.copied(), &places);
        }
        table.doubts = doubts;
        Some(table)
    }

    fn last_beside_others(&self, place: usize, group: &[usize]) -> Option<u64> {
        let segments = group.iter().filter_map(|&index| self.segments.get(index));
        let counts = segments.filter_map(|segment| Some((segment, segment.columns.get(place)?)));
        counts
            .filter(|(_, counts)| counts.beside_others > 0)
            .map(|(segment, counts)| {
                // The last value of the column can be a note below it.
                let mut last = counts.last;
                while last > segment.first && self.single.contains(&(last, place)) {
                    last -= 1;
                }
                last
            })
            .max()
    }
}

/// Where a table starts in the first rows of a segment.
struct Shape {
    /// Place of the first wide row.
    row: usize,
    /// Place of the row with the header.
    header: Option<usize>,
    /// Columns whose values are numbers or dates.
    values: Vec<usize>,
    /// Columns that most rows fill.
    usual: Vec<usize>,
}

struct Names {
    rows: (u64, u64),
    columns: Vec<String>,
    sure: bool,
}

impl Shape {
    fn find(head: &[Row], block: &[usize]) -> Option<Self> {
        let head: Vec<&Row> = head.iter().collect();
        let filled = |place: usize| head.iter().filter(|row| is_filled(row, place)).count();
        let fullest = block.iter().map(|&place| filled(place)).max()?;
        let usual: Vec<usize> = block
            .iter()
            .copied()
            .filter(|&place| filled(place) * 2 >= fullest.max(1))
            .collect();
        if usual.len() < 2 && block.len() > 1 {
            return None;
        }
        Self::find_wide(&head, block, &usual)
    }

    /// Finds the header, when `usual` are the columns that most rows fill.
    fn find_wide(head: &[&Row], block: &[usize], usual: &[usize]) -> Option<Self> {
        let count = usual.len();
        let enough = if count > 1 {
            (count * 3).div_ceil(5).max(2)
        } else {
            1
        };
        let row = head.iter().position(|row| width(row, block) >= enough)?;
        let found = |header, values| {
            Some(Self {
                row,
                header,
                values,
                usual: usual.to_vec(),
            })
        };
        for (place, candidate) in head.iter().enumerate().skip(row).take(20) {
            if width(candidate, block) * 5 < count * 4 && place > row {
                continue;
            }
            let values = value_columns(head.get(place + 1..).unwrap_or_default(), usual);
            // Only the first wide row can be a header above columns of text.
            if is_header(candidate, block, &values) && (place == row || !values.is_empty()) {
                return found(Some(place), values);
            }
        }
        let values = value_columns(head.get(row..).unwrap_or_default(), usual);
        found(None, values)
    }

    /// Joins the rows of the header.
    fn names(
        &self,
        head: &[&Row],
        block: &[usize],
        merges: &[Merge],
        lines: Option<u8>,
    ) -> Option<Names> {
        let place = self.header?;
        let row = *head.get(place)?;
        let beside = |number: u64| {
            merges.iter().any(|merge| {
                let (first, last) = merge.columns;
                let part = block
                    .iter()
                    .filter(|&&column| column >= first && column <= last)
                    .count();
                merge.rows.0 <= number && number <= merge.rows.1 && part > 1 && part < block.len()
            })
        };
        let next = head
            .get(place + 1)
            .filter(|next| next.number == row.number + 1);
        let below = next.filter(|next| {
            let values = value_columns(head.get(place + 2..).unwrap_or_default(), &self.usual);
            let texts = values
                .iter()
                .filter(|&&column| is_word(cell(next, column)))
                .count();
            let numbers = block
                .iter()
                .filter(|&&column| is_value(cell(next, column)))
                .count();
            let above_numbers = !values.is_empty() && texts * 5 >= values.len() * 3 && numbers == 0;
            above_numbers || (beside(row.number) && numbers == 0)
        });
        let above = place
            .checked_sub(1)
            .and_then(|above| head.get(above))
            .filter(|above| {
                let names = texts(Some(row), block);
                let different: HashSet<&String> = names.iter().collect();
                above.number + 1 == row.number
                    && width(above, block) > 1
                    && (beside(above.number) || different.len() < names.len())
            });
        let child_below = || head.get(place + 1).copied();
        let (parent, child) = match (above, below) {
            _ if lines.is_some_and(|lines| lines > 1) => match child_below() {
                Some(child) => (Some(row), child),
                None => (None, row),
            },
            _ if lines.is_some() => (None, row),
            (Some(above), _) => (Some(*above), row),
            (None, Some(below)) => (Some(row), *below),
            (None, None) => (None, row),
        };
        let titles = head
            .get(..place)
            .unwrap_or_default()
            .iter()
            .filter(|other| parent.is_none_or(|parent| parent.number != other.number));
        let clear = titles
            .map(|title| width(title, block))
            .all(|title| title <= 2 && title * 5 < block.len() * 4);
        let mut columns = Vec::with_capacity(block.len());
        let mut group: Option<(usize, String)> = None;
        for &column in block {
            let own = tidy(&cell(child, column).text);
            let Some(parent) = parent else {
                columns.push(own);
                continue;
            };
            let over = tidy(&cell(parent, column).text);
            if !over.is_empty() {
                group = Some((column, over.clone()));
            }
            let merge = |start: usize| {
                merges.iter().any(|merge| {
                    merge.rows.0 <= parent.number
                        && parent.number <= merge.rows.1
                        && merge.columns.0 <= start
                        && column <= merge.columns.1
                })
            };
            let over = match &group {
                Some((start, name))
                    if *start == column || merge(*start) || !beside(parent.number) =>
                {
                    name.clone()
                }
                _ => String::new(),
            };
            columns.push(match (over.is_empty(), own.is_empty()) {
                (false, false) if over != own => format!("{over} {own}"),
                (_, false) => own,
                // The name of a group does not belong to a column without its own part.
                (false, true) if group.as_ref().is_some_and(|(start, _)| *start == column) => over,
                _ => String::new(),
            });
        }
        let sure = lines.is_some() || (clear && parent.is_none_or(|parent| beside(parent.number)));
        Some(Names {
            rows: (
                parent.map_or(child.number, |parent| parent.number),
                child.number,
            ),
            columns,
            sure,
        })
    }
}

fn cell(row: &Row, place: usize) -> &Cell {
    static EMPTY: Cell = Cell {
        text: String::new(),
        stored: Stored::Text,
    };
    row.cells.get(place).unwrap_or(&EMPTY)
}

fn is_filled(row: &Row, place: usize) -> bool {
    !cell(row, place).is_blank()
}

fn width(row: &Row, block: &[usize]) -> usize {
    block.iter().filter(|&&place| is_filled(row, place)).count()
}

fn texts(row: Option<&Row>, block: &[usize]) -> Vec<String> {
    block
        .iter()
        .map(|&place| {
            row.map(|row| plain(&cell(row, place).text))
                .unwrap_or_default()
        })
        .collect()
}

/// One space between words, and no space at the ends.
fn tidy(text: &str) -> String {
    let visible: String = text
        .chars()
        .filter(|&letter| !crate::cell::is_hidden(letter))
        .collect();
    visible.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The columns where more than half of the values are numbers, dates or times.
fn value_columns(rows: &[&Row], block: &[usize]) -> Vec<usize> {
    let is_column = |place: &usize| {
        let cells = rows
            .iter()
            .map(|row| cell(row, *place))
            .filter(|cell| !cell.is_blank() && !is_missing(&cell.text));
        let (mut all, mut values) = (0, 0);
        for cell in cells {
            all += 1;
            values += usize::from(is_value(cell));
        }
        values * 2 > all
    };
    block.iter().copied().filter(is_column).collect()
}

/// True when the row has names above the values.
fn is_header(row: &Row, block: &[usize], values: &[usize]) -> bool {
    let filled = || {
        block
            .iter()
            .map(|&place| cell(row, place))
            .filter(|cell| !cell.is_blank())
    };
    let strange = |cell: &Cell| is_value(cell) && !is_period(cell);
    if values.is_empty() {
        let different: HashSet<String> = filled().map(|cell| plain(&cell.text)).collect();
        return different.len() == filled().count() && !filled().any(strange);
    }
    let numbers = values
        .iter()
        .filter(|&&place| strange(cell(row, place)))
        .count();
    let words = values
        .iter()
        .filter(|&&place| is_word(cell(row, place)) || is_period(cell(row, place)))
        .count();
    // A header with only years above numbers needs a word somewhere.
    let named = filled().any(is_word);
    numbers == 0 && named && words * 5 >= values.len() * 3
}

/// A text that is not a value, and not a word for a missing value.
fn is_word(cell: &Cell) -> bool {
    !cell.is_blank() && !is_value(cell) && !is_missing(&cell.text)
}

/// A year or the first day of a month, which are usual names of columns.
fn is_period(cell: &Cell) -> bool {
    let text = cell.text.trim();
    let year = text.len() == 4
        && text
            .parse::<u32>()
            .is_ok_and(|year| (1900..=2100).contains(&year));
    year || (cell.stored != Stored::Text
        && text
            .get(4..)
            .is_some_and(|rest| rest.starts_with('-') && rest.ends_with("-01")))
}

fn is_value(cell: &Cell) -> bool {
    if cell.stored != Stored::Text {
        return cell.stored != Stored::Error;
    }
    let text = cell.text.trim();
    if text.len() > 48 || !text.bytes().any(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let number = number::written(text.strip_suffix('%').unwrap_or(text));
    let is_number = number.is_some_and(|number| {
        let allowed = number.allowed();
        allowed.point.is_some() || allowed.comma.is_some()
    });
    is_number || date::written(text).is_some() || date::time(text).is_some()
}

/// Words that stand for a missing value in most files.
#[must_use]
pub fn is_missing(text: &str) -> bool {
    matches!(
        plain(text).as_str(),
        "" | "-"
            | "--"
            | "---"
            | "n/a"
            | "na"
            | "n.a."
            | "null"
            | "none"
            | "nan"
            | "nd"
            | "n/d"
            | "n.d."
            | "s/d"
            | "s/n"
            | "sin dato"
            | "sin datos"
            | "no aplica"
            | "#n/a"
            | "."
            | "?"
    )
}

/// True for a row that starts with the label of an average. The word can also be a value, so it is always a doubt.
fn is_average(row: &Row) -> bool {
    let first = row.cells.iter().find(|cell| !cell.is_blank());
    first.is_some_and(|cell| {
        let text = plain(&cell.text);
        [
            "average",
            "averages",
            "avg",
            "mean",
            "promedio",
            "promedios",
        ]
        .contains(&text.trim_end_matches([':', ' ', '.']))
    })
}

/// The label of a total. `Some(true)` when the words cannot be a value of the data.
fn label(text: &str) -> Option<bool> {
    if text.len() > 60 {
        return None;
    }
    let text = plain(text);
    let text = text.trim_end_matches([':', ' ', '.']);
    let strong = [
        "subtotal",
        "sub total",
        "sub-total",
        "gran total",
        "grand total",
        "total general",
        "suma total",
    ];
    if strong.iter().any(|label| {
        text.strip_prefix(label)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', ':']))
    }) {
        return Some(true);
    }
    let weak = ["total", "totales", "totals", "suma", "sumas", "sum"];
    let is_weak = weak.contains(&text)
        || text.starts_with("total ")
        || text.starts_with("totales ")
        || text.starts_with("total:");
    is_weak.then_some(false)
}

/// The value of a number with a decimal point, and with a decimal comma.
fn amounts(text: &str) -> (Option<f64>, Option<f64>) {
    let start = text.trim_start().chars().next();
    if text.len() > 40
        || !start.is_some_and(|letter| !letter.is_alphabetic() || letter.is_ascii_uppercase())
    {
        return (None, None);
    }
    let read = |mark| number::convert(text, mark).and_then(|number| number.parse().ok());
    (read(number::Mark::Point), read(number::Mark::Comma))
}

/// True when a number of the row is the sum of the rows above it.
fn adds_up(row: &Row, others: &[&&Row], counts: &BTreeMap<usize, Counts>) -> bool {
    let close = |sum: f64, value: f64| {
        value != 0.0 && (sum - value).abs() <= (value.abs() * 1e-7).max(0.011)
    };
    counts.iter().any(|(&place, counts)| {
        let (point, comma) = amounts(&cell(row, place).text);
        let others = others.iter().map(|other| amounts(&cell(other, place).text));
        let (points, commas) = others.fold((0.0, 0.0), |sum, other| {
            (
                sum.0 + other.0.unwrap_or(0.0),
                sum.1 + other.1.unwrap_or(0.0),
            )
        });
        // The sum of the column has the total row too, so the rest must be the same as the total.
        point.is_some_and(|value| close(counts.sums.0 - value - points, value))
            || comma.is_some_and(|value| close(counts.sums.1 - value - commas, value))
    })
}

/// Gives a number to columns without a name, and makes every name different.
fn name_columns(columns: &mut [Column]) {
    let mut used: HashMap<String, usize> = HashMap::new();
    for (index, column) in columns.iter_mut().enumerate() {
        if column.name.is_empty() {
            column.name = format!("Column {}", index + 1);
        }
        let base = column.name.clone();
        loop {
            let count = used.entry(plain(&column.name)).or_default();
            *count += 1;
            if *count == 1 {
                break;
            }
            column.name = format!("{base} {count}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Doubt, Outline, RowKind, Table};
    use crate::cell::{Cell, Row};
    use crate::sheet::Merge;

    /// Rows from a picture: cells are separated by `|`, and an empty line is an empty row.
    fn rows(picture: &str) -> Vec<Row> {
        let lines = picture.lines().map(str::trim).zip(1..);
        lines
            .map(|(line, number)| Row {
                number,
                cells: line
                    .split('|')
                    .map(|text| Cell::text(text.trim()))
                    .collect(),
                ..Row::default()
            })
            .collect()
    }

    fn tables(picture: &str, merges: &[Merge]) -> Vec<Table> {
        let mut outline = Outline::default();
        for row in rows(picture) {
            outline.add(&row);
        }
        outline.tables(merges)
    }

    fn names(table: &Table) -> Vec<&str> {
        table
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect()
    }

    fn numbers(table: &Table, picture: &str, kind: RowKind) -> Vec<u64> {
        rows(picture)
            .iter()
            .filter(|row| table.kind(row) == kind)
            .map(|row| row.number)
            .collect()
    }

    #[test]
    fn titles_totals_and_notes_are_not_data() {
        let picture = "Gastos de marzo
            Sucursal Norte

            Fecha|Concepto|Importe
            01/03/2026|Papel|100.50
            02/03/2026|Tinta|200.00
            Total||300.50

            Nota: sin impuestos";
        let found = tables(picture, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(names(&found[0]), ["Fecha", "Concepto", "Importe"]);
        assert_eq!(
            (found[0].header, found[0].doubts.as_slice()),
            (Some((4, 4)), &[][..])
        );
        assert_eq!(numbers(&found[0], picture, RowKind::Data), [5, 6]);
        assert_eq!(numbers(&found[0], picture, RowKind::Total), [7]);
    }

    #[test]
    fn averages_at_the_end_are_not_data() {
        let picture = "Name|Score\nA|1\nB|3\nTotal|4\nAverage|2";
        let found = tables(picture, &[]);
        assert_eq!(numbers(&found[0], picture, RowKind::Total), [4]);
        assert_eq!(numbers(&found[0], picture, RowKind::DoubtfulTotal), [5]);
        assert_eq!(found[0].doubts, [Doubt::TotalRow(5)]);
    }

    #[test]
    fn a_full_row_with_the_word_total_is_a_total_only_when_it_adds_the_others() {
        let sum = "Producto|Enero|Febrero\nA|1|2\nB|3|4\nTotal|4|6";
        let found = tables(sum, &[]);
        assert_eq!(numbers(&found[0], sum, RowKind::Total), [4]);
        assert!(found[0].doubts.is_empty());
        let other = "Producto|Enero|Febrero\nA|1|2\nB|3|4\nTotal|9|9";
        assert_eq!(tables(other, &[])[0].doubts, [Doubt::TotalRow(4)]);
        let middle = "Sexo|Personas\nTotal|7\nHombres|3\nMujeres|4";
        assert_eq!(
            numbers(&tables(middle, &[])[0], middle, RowKind::Data),
            [2, 3, 4]
        );
    }

    #[test]
    fn a_header_can_have_two_rows() {
        let picture = "Zona|Presupuesto||Real|\n|Unidades|Importe|Unidades|Importe\nNorte|1|2|3|4\nSur|5|6|7|8";
        let merges = [
            Merge {
                rows: (1, 2),
                columns: (0, 0),
            },
            Merge {
                rows: (1, 1),
                columns: (1, 2),
            },
            Merge {
                rows: (1, 1),
                columns: (3, 4),
            },
        ];
        let right = [
            "Zona",
            "Presupuesto Unidades",
            "Presupuesto Importe",
            "Real Unidades",
            "Real Importe",
        ];
        let found = tables(picture, &merges);
        assert_eq!(
            (names(&found[0]), found[0].header),
            (right.to_vec(), Some((1, 2)))
        );
        assert!(found[0].doubts.is_empty());
        let found = tables(picture, &[]);
        assert_eq!(
            (names(&found[0]), found[0].doubts.as_slice()),
            (right.to_vec(), &[Doubt::HeaderRow][..])
        );
    }

    #[test]
    fn two_tables_can_share_a_sheet() {
        let beside = "Clave|Nombre||Puesto|Sueldo\n1|Ana||Caja|10\n2|Luis||Venta|20\n3|Eva|||\n4|Juan|||\n5|Rosa|||";
        let found = tables(beside, &[]);
        assert_eq!(
            found.iter().map(names).collect::<Vec<_>>(),
            [vec!["Clave", "Nombre"], vec!["Puesto", "Sueldo"]]
        );
        assert_eq!(numbers(&found[1], beside, RowKind::Data), [2, 3]);
        let below = "Clave|Nombre\n1|Ana\n2|Luis\n\nPuesto|Sueldo\nCaja|10\nVenta|20";
        let found = tables(below, &[]);
        assert_eq!(
            found.iter().map(names).collect::<Vec<_>>(),
            [vec!["Clave", "Nombre"], vec!["Puesto", "Sueldo"]]
        );
        assert_eq!(numbers(&found[0], below, RowKind::Data), [2, 3]);
        assert_eq!(numbers(&found[1], below, RowKind::Data), [6, 7]);
    }

    #[test]
    fn printed_pages_repeat_the_header() {
        let picture = "Fecha|Importe\n01/01/2026|5\n\nFecha|Importe\n02/01/2026|6\n\n03/01/2026|7";
        let found = tables(picture, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(numbers(&found[0], picture, RowKind::Data), [2, 5, 7]);
        assert_eq!(numbers(&found[0], picture, RowKind::RepeatedHeader), [4]);
    }

    #[test]
    fn a_table_without_a_header_asks() {
        let found = tables("Ana|5|2026-01-01\nLuis|6|2026-01-02\nEva|7|2026-01-03", &[]);
        assert_eq!(
            (names(&found[0]), found[0].header),
            (vec!["Column 1", "Column 2", "Column 3"], None)
        );
        assert_eq!(found[0].doubts, [Doubt::NoHeader]);
    }

    #[test]
    fn years_can_be_names_of_columns() {
        let found = tables("Producto|2024|2025\nA|10.5|11\nB|12|13.5", &[]);
        assert_eq!(
            (names(&found[0]), found[0].header),
            (vec!["Producto", "2024", "2025"], Some((1, 1)))
        );
    }

    #[test]
    fn a_row_with_too_many_cells_needs_a_person() {
        let picture = "A|B\nx|1\ny|2\nz|3|4\nw|5";
        let found = tables(picture, &[]);
        assert_eq!(names(&found[0]), ["A", "B"]);
        assert_eq!(numbers(&found[0], picture, RowKind::Broken), [4]);
    }

    #[test]
    fn a_sheet_with_only_a_note_has_no_table() {
        assert!(tables("Hecho por Ana\nVersión 2", &[]).is_empty());
        assert!(tables("", &[]).is_empty());
    }
}
