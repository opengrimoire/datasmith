//! What an old Excel file (XLS) shows and `calamine` does not say: the hidden rows, and the formats of numbers.
//!
//! The file is a small file system: a table of sectors, a folder, and streams. The stream `Workbook` is a list of
//! records. Only five kinds of records matter here.

use crate::error::ReadError;
use crate::sheet::NumberFormat;
use std::collections::{BTreeSet, HashMap};

/// What a sheet shows.
#[derive(Default)]
pub struct Shown {
    /// The hidden rows, from 1.
    pub hidden: BTreeSet<u64>,
    /// The formats that change how a number is read, by row and column from 0.
    pub formats: HashMap<(u32, u16), NumberFormat>,
}

const HEADER: usize = 512;
const FOLDER_ENTRY: usize = 128;
/// Numbers of sectors from here on have another meaning, such as the end of a chain.
const LAST_SECTOR: u32 = 0xffff_fffa;

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

fn long(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

/// The list of numbers in some bytes.
fn longs(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|four| u32::from_le_bytes(*four))
}

/// The sectors of a file.
struct Sectors<'a> {
    bytes: &'a [u8],
    /// The power of two of the size of a sector.
    shift: u32,
    /// For each sector, the one that follows it.
    next: Vec<u32>,
}

impl<'a> Sectors<'a> {
    fn open(bytes: &'a [u8]) -> Option<Self> {
        let shift = u32::from(short(bytes, 30)?);
        if !(9..=12).contains(&shift) {
            return None;
        }
        let mut sectors = Self {
            bytes,
            shift,
            next: Vec::new(),
        };
        // The header has the first places of the table, and a chain has the rest.
        let mut places: Vec<u32> = longs(bytes.get(76..HEADER)?).collect();
        let mut more = long(bytes, 68)?;
        let most = bytes.len() >> shift;
        let mut read = 0;
        while more < LAST_SECTOR && read <= most {
            let mut list: Vec<u32> = longs(sectors.sector(more)?).collect();
            more = list.pop()?;
            places.extend(list);
            read += 1;
        }
        places.retain(|&place| place < LAST_SECTOR);
        // A hostile file can name the same sector many times.
        if places.len() > most {
            return None;
        }
        for place in places {
            let part: Vec<u32> = longs(sectors.sector(place)?).collect();
            sectors.next.extend(part);
        }
        Some(sectors)
    }

    fn sector(&self, number: u32) -> Option<&'a [u8]> {
        let start = (number as usize).checked_add(1)?.checked_shl(self.shift)?;
        // The last sector of some files is not complete.
        let end = start.checked_add(1 << self.shift)?.min(self.bytes.len());
        self.bytes.get(start..end)
    }

    /// The content of a chain of sectors.
    fn chain(&self, first: u32) -> Option<Vec<u8>> {
        let mut content = Vec::new();
        for sector in follow(&self.next, first)? {
            content.extend_from_slice(self.sector(sector)?);
        }
        Some(content)
    }
}

/// The numbers of a chain. A chain that never ends gives nothing.
fn follow(next: &[u32], first: u32) -> Option<Vec<u32>> {
    let mut chain = Vec::new();
    let mut sector = first;
    while sector < LAST_SECTOR {
        if chain.len() >= next.len() {
            return None;
        }
        chain.push(sector);
        sector = *next.get(sector as usize)?;
    }
    Some(chain)
}

/// The stream with the sheets.
fn workbook(bytes: &[u8]) -> Option<Vec<u8>> {
    let sectors = Sectors::open(bytes)?;
    let folder = sectors.chain(long(bytes, 48)?)?;
    let entries = || folder.as_chunks::<FOLDER_ENTRY>().0.iter();
    let named = |name: &str| {
        entries().find(|&entry| {
            let letters = short(entry, 64).unwrap_or(0) as usize;
            let text = entry.get(..letters.clamp(2, 64) - 2).unwrap_or_default();
            let units = text
                .as_chunks()
                .0
                .iter()
                .map(|two| u16::from_le_bytes(*two));
            let text: String = char::decode_utf16(units).filter_map(Result::ok).collect();
            text.eq_ignore_ascii_case(name)
        })
    };
    let entry = named("Workbook").or_else(|| named("Book"))?;
    let (first, size) = (long(entry, 116)?, long(entry, 120)? as usize);
    let mut content = if size >= long(bytes, 56)? as usize {
        sectors.chain(first)?
    } else {
        // A small stream is inside of the stream of the first entry, in sectors of 64 bytes.
        let small = sectors.chain(long(entries().next()?, 116)?)?;
        let next: Vec<u32> = longs(&sectors.chain(long(bytes, 60)?)?).collect();
        let mut content = Vec::new();
        for sector in follow(&next, first)? {
            let start = (sector as usize).checked_mul(64)?;
            let end = start.checked_add(64)?.min(small.len());
            content.extend_from_slice(small.get(start..end)?);
        }
        content
    };
    content.truncate(size);
    Some(content)
}

/// The records from a position until the end of their part. Parts inside, such as a graph, are left out.
fn records(stream: &[u8], start: usize) -> impl Iterator<Item = (u16, &[u8])> {
    let mut at = start;
    let mut depth = 0_usize;
    std::iter::from_fn(move || {
        loop {
            let kind = short(stream, at)?;
            let begin = at.checked_add(4)?;
            let end = begin.checked_add(short(stream, at + 2)? as usize)?;
            let content = stream.get(begin..end)?;
            at = end;
            match kind {
                0x0809 => depth += 1,
                0x000a if depth <= 1 => return None,
                0x000a => depth -= 1,
                _ if depth <= 1 => return Some((kind, content)),
                _ => {}
            }
        }
    })
}

/// A format of numbers. Before Excel 97, the letters come right after their count.
fn format(content: &[u8], is_old: bool) -> Option<(u16, String)> {
    let id = short(content, 0)?;
    let letters = if is_old {
        content.get(3..)?
    } else {
        content.get(5..)?
    };
    // The marks and the zeros are simple letters. The others can be wrong here, because they do not matter.
    let wide = !is_old && content.get(4)? & 1 == 1;
    let step = if wide { 2 } else { 1 };
    let text = letters
        .iter()
        .step_by(step)
        .map(|&byte| char::from(byte))
        .collect();
    Some((id, text))
}

/// What each sheet shows, in the order of the book.
///
/// # Errors
///
/// When the file is damaged or needs a password.
pub fn shown(bytes: &[u8]) -> Result<Vec<Shown>, ReadError> {
    let stream = workbook(bytes).ok_or(ReadError::Broken)?;
    let is_old = short(&stream, 4) == Some(0x0500);
    let mut formats = HashMap::new();
    let mut styles: Vec<u16> = Vec::new();
    let mut starts = Vec::new();
    for (kind, content) in records(&stream, 0) {
        match kind {
            0x002f => return Err(ReadError::Password),
            0x041e => {
                if let Some((id, text)) = format(content, is_old) {
                    formats.insert(id, NumberFormat::of(&text));
                }
            }
            0x00e0 => styles.push(short(content, 2).ok_or(ReadError::Broken)?),
            0x0085 => starts.push(long(content, 0).ok_or(ReadError::Broken)? as usize),
            _ => {}
        }
    }
    let shown: Vec<NumberFormat> = styles
        .iter()
        .map(|format| {
            let own = formats.get(format).copied();
            own.unwrap_or_else(|| NumberFormat::built_in(*format))
        })
        .collect();
    // Two sheets at one place would make a small file cost much work.
    let places: BTreeSet<usize> = starts.iter().copied().collect();
    if places.len() != starts.len() {
        return Err(ReadError::Broken);
    }
    Ok(starts
        .iter()
        .map(|&start| sheet(&stream, start, &shown))
        .collect())
}

fn sheet(stream: &[u8], start: usize, formats: &[NumberFormat]) -> Shown {
    let mut shown = Shown::default();
    let mut add = |row: u16, column: usize, style: Option<u16>| {
        let found = style.and_then(|style| formats.get(style as usize));
        if let (Some(&format), Ok(column)) = (found, u16::try_from(column))
            && format != NumberFormat::default()
        {
            shown.formats.insert((u32::from(row), column), format);
        }
    };
    for (kind, content) in records(stream, start) {
        let Some(row) = short(content, 0) else {
            continue;
        };
        match kind {
            0x0208 if short(content, 12).is_some_and(|options| options & 0x20 != 0) => {
                shown.hidden.insert(u64::from(row) + 1);
            }
            // A number, a short number, and the result of a formula.
            0x0203 | 0x027e | 0x0006 => {
                if let Some(column) = short(content, 2) {
                    add(row, column as usize, short(content, 4));
                }
            }
            // Many short numbers: six bytes for each one, and the last column at the end.
            0x00bd => {
                let Some(first) = short(content, 2) else {
                    continue;
                };
                for place in 0..content.len().saturating_sub(6) / 6 {
                    add(row, first as usize + place, short(content, 4 + place * 6));
                }
            }
            _ => {}
        }
    }
    shown
}
