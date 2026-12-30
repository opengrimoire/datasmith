//! XLS files (BIFF8), the format of Excel before 2007.

use super::sheet::{Cell, Sheet, Workbook};

const SECTOR: usize = 512;
const END_OF_CHAIN: u32 = 0xffff_fffe;
const FREE: u32 = 0xffff_ffff;
const LONGEST_RECORD: usize = 8224;

/// Writes a workbook. A sheet can have 65,536 rows, as in Excel 2003.
#[must_use]
pub fn write(workbook: &Workbook) -> Vec<u8> {
    container(&stream(workbook))
}

fn short(value: usize) -> [u8; 2] {
    u16::try_from(value).unwrap_or(u16::MAX).to_le_bytes()
}

fn long(value: usize) -> [u8; 4] {
    u32::try_from(value).unwrap_or(u32::MAX).to_le_bytes()
}

fn record(out: &mut Vec<u8>, kind: u16, content: &[u8]) {
    out.extend(kind.to_le_bytes());
    out.extend(short(content.len()));
    out.extend(content);
}

/// Text with 16-bit letters, after its length in 1 or 2 bytes.
fn wide(text: &str, long_length: bool) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut bytes = if long_length {
        short(units.len()).to_vec()
    } else {
        vec![short(units.len())[0]]
    };
    bytes.push(1);
    bytes.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    bytes
}

fn stream(workbook: &Workbook) -> Vec<u8> {
    let formats = workbook.formats();
    let mut strings: Vec<&str> = Vec::new();
    let sheets: Vec<Vec<u8>> = workbook
        .sheets
        .iter()
        .map(|sheet| sheet_stream(sheet, &formats, &mut strings))
        .collect();

    let mut head = Vec::new();
    record(
        &mut head,
        0x0809,
        &[
            0x00, 0x06, 0x05, 0x00, 0xbb, 0x0d, 0xcc, 0x07, 0, 0, 0, 0, 0x06, 0, 0, 0,
        ],
    );
    record(&mut head, 0x0042, &[0xb0, 0x04]);
    record(&mut head, 0x0022, &[u8::from(workbook.system_1904), 0]);
    for (index, format) in formats.iter().enumerate().skip(1) {
        let mut content = short(163 + index).to_vec();
        content.extend(wide(format, true));
        record(&mut head, 0x041e, &content);
    }
    for index in 0..formats.len() {
        let mut content = vec![0, 0];
        content.extend(short(if index == 0 { 0 } else { 163 + index }));
        content.extend([0; 16]);
        record(&mut head, 0x00e0, &content);
    }
    let names: Vec<Vec<u8>> = workbook
        .sheets
        .iter()
        .map(|sheet| wide(&sheet.name, false))
        .collect();
    let mut tail = Vec::new();
    shared_strings(&mut tail, &strings);
    record(&mut tail, 0x000a, &[]);

    // Each entry of the list has the position of its sheet, so the size of the list comes first.
    let list: usize = names.iter().map(|name| 4 + 6 + name.len()).sum();
    let mut position = head.len() + list + tail.len();
    for ((sheet, name), content) in workbook.sheets.iter().zip(&names).zip(&sheets) {
        let mut entry = long(position).to_vec();
        entry.extend([u8::from(sheet.hidden), 0]);
        entry.extend(name);
        record(&mut head, 0x0085, &entry);
        position += content.len();
    }
    head.extend(tail);
    head.extend(sheets.concat());
    head
}

/// The list of texts. A long list continues in more records, always between two texts.
fn shared_strings(out: &mut Vec<u8>, strings: &[&str]) {
    let mut kind = 0x00fc;
    let mut content = [long(strings.len()), long(strings.len())].concat();
    for text in strings {
        let bytes = wide(text, true);
        if content.len() + bytes.len() > LONGEST_RECORD {
            record(out, kind, &content);
            kind = 0x003c;
            content.clear();
        }
        content.extend(bytes);
    }
    record(out, kind, &content);
}

fn sheet_stream<'a>(sheet: &'a Sheet, formats: &[&str], strings: &mut Vec<&'a str>) -> Vec<u8> {
    let mut out = Vec::new();
    record(
        &mut out,
        0x0809,
        &[
            0x00, 0x06, 0x10, 0x00, 0xbb, 0x0d, 0xcc, 0x07, 0, 0, 0, 0, 0x06, 0, 0, 0,
        ],
    );
    let size = [
        &long(0)[..],
        &long(sheet.rows.len()),
        &short(0),
        &short(sheet.width()),
        &short(0),
    ]
    .concat();
    record(&mut out, 0x0200, &size);
    for &row in &sheet.hidden_rows {
        let options: u32 = 0x0100 | 0x20;
        let content = [
            &short(row)[..],
            &short(0),
            &short(sheet.width()),
            &short(255),
            &[0; 4],
            &options.to_le_bytes(),
        ]
        .concat();
        record(&mut out, 0x0208, &content);
    }
    for (row, cells) in sheet.rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            cell_record(&mut out, cell.shown(), row, column, formats, strings);
        }
    }
    if !sheet.merges.is_empty() {
        let mut content = short(sheet.merges.len()).to_vec();
        for &(top, left, bottom, right) in &sheet.merges {
            content.extend([short(top), short(bottom), short(left), short(right)].concat());
        }
        record(&mut out, 0x00e5, &content);
    }
    record(&mut out, 0x000a, &[]);
    out
}

fn cell_record<'a>(
    out: &mut Vec<u8>,
    cell: &'a Cell,
    row: usize,
    column: usize,
    formats: &[&str],
    strings: &mut Vec<&'a str>,
) {
    let place = |style: usize| [short(row), short(column), short(style)].concat();
    match cell {
        Cell::Empty | Cell::Formula(..) => {}
        Cell::Text(text) => {
            let index = strings
                .iter()
                .position(|known| known == text)
                .unwrap_or_else(|| {
                    strings.push(text);
                    strings.len() - 1
                });
            record(out, 0x00fd, &[place(0), long(index).to_vec()].concat());
        }
        Cell::Number(value, format) => {
            let style = formats
                .iter()
                .position(|known| known == format)
                .unwrap_or(0);
            record(
                out,
                0x0203,
                &[place(style), value.to_le_bytes().to_vec()].concat(),
            );
        }
        Cell::Boolean(value) => {
            record(out, 0x0205, &[place(0), vec![u8::from(*value), 0]].concat())
        }
        Cell::Error(code) => {
            let number = match *code {
                "#NULL!" => 0x00,
                "#DIV/0!" => 0x07,
                "#VALUE!" => 0x0f,
                "#REF!" => 0x17,
                "#NAME?" => 0x1d,
                "#NUM!" => 0x24,
                _ => 0x2a,
            };
            record(out, 0x0205, &[place(0), vec![number, 1]].concat());
        }
    }
}

/// Puts the stream in the container of old Office files: a header, the sectors, a folder and the chains.
fn container(stream: &[u8]) -> Vec<u8> {
    // Streams under 4,096 bytes go to another place, so a short one gets zeros at its end.
    let size = stream.len().max(4096);
    let data = size.div_ceil(SECTOR);
    let entries = SECTOR / 4;
    // The chains describe the data, the folder and themselves.
    let mut chains = 1;
    while chains * entries < data + 1 + chains {
        chains += 1;
    }
    let mut out = Vec::with_capacity((data + chains + 2) * SECTOR);
    out.extend([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    out.extend([0; 16]);
    out.extend([0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0]);
    out.extend([0; 10]);
    out.extend(long(chains));
    out.extend(long(data));
    out.extend([0; 4]);
    out.extend(long(4096));
    out.extend(END_OF_CHAIN.to_le_bytes());
    out.extend([0; 4]);
    out.extend(END_OF_CHAIN.to_le_bytes());
    out.extend([0; 4]);
    assert!(chains <= 109, "the file is too large for the lab");
    for index in 0..109 {
        out.extend(if index < chains {
            long(data + 1 + index)
        } else {
            FREE.to_le_bytes()
        });
    }
    out.extend(stream);
    out.resize(SECTOR + data * SECTOR, 0);
    folder_entry(&mut out, "Root Entry", 5, 1, END_OF_CHAIN, 0);
    folder_entry(&mut out, "Workbook", 2, FREE, 0, size);
    out.resize(SECTOR + (data + 1) * SECTOR, 0);
    let mut chain: Vec<u32> = (1..=data)
        .map(|next| u32::try_from(next).unwrap_or(END_OF_CHAIN))
        .collect();
    chain[data - 1] = END_OF_CHAIN;
    chain.push(END_OF_CHAIN);
    chain.extend(std::iter::repeat_n(0xffff_fffd, chains));
    chain.resize(chains * entries, FREE);
    out.extend(chain.iter().flat_map(|sector| sector.to_le_bytes()));
    out
}

fn folder_entry(out: &mut Vec<u8>, name: &str, kind: u8, child: u32, start: u32, size: usize) {
    let begin = out.len();
    out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    out.resize(begin + 64, 0);
    out.extend(short((name.len() + 1) * 2));
    out.extend([kind, 1]);
    out.extend(FREE.to_le_bytes());
    out.extend(FREE.to_le_bytes());
    out.extend(child.to_le_bytes());
    out.resize(begin + 116, 0);
    out.extend(start.to_le_bytes());
    out.extend(long(size));
    out.extend([0; 4]);
}

#[cfg(test)]
mod tests {
    use super::write;
    use crate::random::Random;
    use crate::write::sheet::{Cell, Sheet, Workbook};
    use ds_import::cell::{Row, Stored};
    use ds_import::{Limits, ReadError, Source};
    use std::ops::ControlFlow;

    fn book() -> Vec<u8> {
        let mut cells = vec![vec!["Code".into(), "Amount".into()]];
        for number in 1..200_u32 {
            cells.push(vec![
                Cell::Number(f64::from(number), "00000"),
                Cell::general(f64::from(number)),
            ]);
        }
        let mut sheet = Sheet::new("Codes", cells);
        sheet.hidden_rows.push(2);
        write(&Workbook::one(sheet))
    }

    fn read(bytes: &[u8], limits: &Limits) -> Result<Vec<Row>, ReadError> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("book.xls");
        std::fs::write(&path, bytes).unwrap();
        let mut source = Source::open(&path, limits)?;
        let mut rows = Vec::new();
        for sheet in source.sheets() {
            source.merges(&sheet.name)?;
            source.read_rows(&sheet.name, limits, |row| {
                rows.push(row);
                ControlFlow::Continue(())
            })?;
        }
        Ok(rows)
    }

    #[test]
    fn an_old_book_shows_its_codes_and_hidden_rows() {
        let rows = read(&book(), &Limits::default()).unwrap();
        assert_eq!(rows.len(), 200);
        let row = &rows[2];
        assert_eq!((row.number, row.hidden), (3, true));
        assert_eq!(rows.iter().filter(|row| row.hidden).count(), 1);
        let cells: Vec<_> = row
            .cells
            .iter()
            .map(|cell| (cell.text.as_str(), cell.stored))
            .collect();
        assert_eq!(cells, [("00002", Stored::Text), ("2", Stored::Number)]);
    }

    #[test]
    fn an_old_book_over_a_limit_is_refused() {
        let limits = Limits {
            old_book_bytes: 1024,
            ..Limits::default()
        };
        assert_eq!(read(&book(), &limits), Err(ReadError::TooLarge));
        let limits = Limits {
            old_book_cells: 10,
            ..Limits::default()
        };
        assert_eq!(read(&book(), &limits), Err(ReadError::TooLarge));
    }

    #[test]
    fn a_damaged_old_book_has_an_answer() {
        let good = book();
        let mut random = Random::new(7, "damage");
        for _ in 0..300 {
            let mut bytes = good.clone();
            for _ in 0..4 {
                let place = random.index(bytes.len());
                bytes[place] = random.bits().to_le_bytes()[0];
            }
            if random.chance(25) {
                bytes.truncate(random.index(good.len()));
            }
            // Any answer is good, and a panic or a wait without end is not.
            let _ = read(&bytes, &Limits::default());
        }
    }
}
