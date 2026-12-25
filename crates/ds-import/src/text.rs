//! Text files with separators: their encoding, their separator, and their rows.

use crate::cell::{Cell, Row};
use crate::error::ReadError;
use crate::limits::Limits;
pub use ds_recipe::reading::text::{Encoding, TextFormat};
use encoding_rs::{
    CoderResult, Decoder, DecoderResult, Encoding as Table, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252,
};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::ops::ControlFlow;

/// The table of the letters of an encoding.
const fn table(encoding: Encoding) -> &'static Table {
    match encoding {
        Encoding::Utf8 => UTF_8,
        Encoding::Utf16Le => UTF_16LE,
        Encoding::Utf16Be => UTF_16BE,
        // The upper half of this one is replaced later, in `Letters`.
        Encoding::Windows1252 | Encoding::Dos850 => WINDOWS_1252,
        Encoding::Windows1250 => encoding_rs::WINDOWS_1250,
        Encoding::Macintosh => encoding_rs::MACINTOSH,
    }
}

/// The upper half of the DOS page 850.
const DOS_850: &str = concat!(
    "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒ",
    "áíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐",
    "└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀",
    "ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}"
);

/// Turns bytes into text, piece by piece.
struct Letters<R> {
    input: R,
    decoder: Decoder,
    dos: Option<Vec<char>>,
    bytes: Vec<u8>,
    finished: bool,
}

const PIECE: usize = 256 * 1024;

impl<R: Read> Letters<R> {
    fn new(input: R, encoding: Encoding) -> Self {
        Self {
            input,
            decoder: table(encoding).new_decoder_with_bom_removal(),
            dos: (encoding == Encoding::Dos850).then(|| DOS_850.chars().collect()),
            bytes: vec![0; PIECE],
            finished: false,
        }
    }

    /// Adds more text. After the last piece, `finished` is true.
    fn read(&mut self, text: &mut String) -> Result<(), ReadError> {
        let read = read_some(&mut self.input, &mut self.bytes)?;
        self.finished = read == 0;
        let bytes = self.bytes.get(..read).unwrap_or_default();
        if let Some(upper) = &self.dos {
            text.extend(bytes.iter().map(|&byte| {
                match byte {
                    0..=127 => char::from(byte),
                    _ => upper
                        .get(usize::from(byte - 128))
                        .copied()
                        .unwrap_or('\u{fffd}'),
                }
            }));
            return Ok(());
        }
        let mut used = 0;
        loop {
            let rest = bytes.get(used..).unwrap_or_default();
            text.reserve(
                self.decoder
                    .max_utf8_buffer_length(rest.len())
                    .unwrap_or(PIECE),
            );
            let (result, count, _) = self.decoder.decode_to_string(rest, text, self.finished);
            used += count;
            if result == CoderResult::InputEmpty {
                return Ok(());
            }
        }
    }
}

/// Fills a buffer as far as possible, so that small pieces of a pipe or an archive do not matter.
fn read_some(input: &mut impl Read, buffer: &mut [u8]) -> Result<usize, ReadError> {
    let mut filled = 0;
    while let Some(rest) = buffer.get_mut(filled..).filter(|rest| !rest.is_empty()) {
        match input.read(rest) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(ReadError::Unreadable),
        }
    }
    Ok(filled)
}

/// Finds the encoding, and says if it is sure. It reads the whole file, because one letter at the end can decide. A file
/// that is not UTF-8 is read again, because the search for an old encoding is slow.
pub fn find_encoding<R: Read>(
    mut open: impl FnMut() -> Result<R, ReadError>,
) -> Result<(Encoding, bool), ReadError> {
    let mut input = open()?;
    let mut bytes = vec![0; PIECE];
    let mut checker = UTF_8.new_decoder_without_bom_handling();
    let mut scratch = String::with_capacity(PIECE + 16);
    let (mut good, mut wrong) = (0_usize, 0_usize);
    let mut first = true;
    loop {
        let read = read_some(&mut input, &mut bytes)?;
        let piece = bytes.get(..read).unwrap_or_default();
        if first {
            first = false;
            if let Some(encoding) = wide_encoding(piece)? {
                return Ok((encoding, true));
            }
        }
        let last = read < bytes.len();
        let mut used = 0;
        loop {
            scratch.clear();
            let rest = piece.get(used..).unwrap_or_default();
            let (result, count) =
                checker.decode_to_string_without_replacement(rest, &mut scratch, last);
            used += count;
            // A replacement letter that is in the file was damaged earlier. It is correct UTF-8.
            wrong += usize::from(matches!(result, DecoderResult::Malformed(..)));
            good += scratch.chars().filter(|letter| !letter.is_ascii()).count();
            if result == DecoderResult::InputEmpty {
                break;
            }
        }
        if last {
            break;
        }
    }
    // A few damaged letters do not make another encoding of a file that has many correct ones.
    if wrong == 0 || good > wrong * 20 {
        return Ok((Encoding::Utf8, wrong == 0));
    }
    old_encoding(open()?)
}

/// The most text with special letters that the search for an old encoding looks at.
const OLD_LETTERS: usize = 8 * 1024 * 1024;

/// Finds the encoding of a file that is older than UTF-8. Only the lines with special letters say something.
fn old_encoding(input: impl Read) -> Result<(Encoding, bool), ReadError> {
    let mut input = BufReader::with_capacity(PIECE, input);
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    let mut dos = DosSigns::default();
    let mut seen = 0;
    let mut line = Vec::new();
    while seen < OLD_LETTERS {
        line.clear();
        // A file without ends of line is one line, so its parts are looked at one by one.
        let read = (&mut input)
            .take(PIECE as u64)
            .read_until(b'\n', &mut line)
            .map_err(|error| ReadError::from(&error))?;
        if read == 0 {
            break;
        }
        if !line.is_ascii() {
            detector.feed(&line, false);
            dos.feed(&line);
            seen += read;
        }
    }
    detector.feed(b"", true);
    if dos.is_likely() {
        return Ok((Encoding::Dos850, true));
    }
    let guess = detector.guess(None, chardetng::Utf8Detection::Deny);
    Ok(if guess == encoding_rs::WINDOWS_1250 {
        (Encoding::Windows1250, true)
    } else {
        // Another alphabet, such as Greek or Japanese, is not in the list, so a person must look at the letters.
        (Encoding::Windows1252, guess == encoding_rs::WINDOWS_1252)
    })
}

/// UTF-16, from its mark or from the zero bytes of its common letters. Zero bytes without a pattern are not text.
fn wide_encoding(start: &[u8]) -> Result<Option<Encoding>, ReadError> {
    if start.starts_with(&[0xff, 0xfe]) {
        return Ok(Some(Encoding::Utf16Le));
    }
    if start.starts_with(&[0xfe, 0xff]) {
        return Ok(Some(Encoding::Utf16Be));
    }
    let start = start.get(..start.len().min(4096)).unwrap_or_default();
    let zeros = |rest: usize| {
        start
            .iter()
            .skip(rest)
            .step_by(2)
            .filter(|&&byte| byte == 0)
            .count()
    };
    let (even, odd, half) = (zeros(0), zeros(1), start.len() / 2);
    match (even, odd) {
        (0, 0) => Ok(None),
        _ if odd * 10 > half * 8 && even * 10 < half => Ok(Some(Encoding::Utf16Le)),
        _ if even * 10 > half * 8 && odd * 10 < half => Ok(Some(Encoding::Utf16Be)),
        _ => Err(ReadError::Broken),
    }
}

/// Counts bytes that are letters in the page 850 and signs in Windows, and the other way around, when they stand
/// between two plain letters.
#[derive(Default)]
struct DosSigns {
    dos: usize,
    windows: usize,
    last: [u8; 2],
}

impl DosSigns {
    fn feed(&mut self, piece: &[u8]) {
        for &byte in piece {
            let [before, middle] = self.last;
            if middle >= 128 && (before.is_ascii_alphabetic() || byte.is_ascii_alphabetic()) {
                match middle {
                    // á í ó ú ñ Ñ, and é ü ç, which are signs or empty places in Windows.
                    0xa0..=0xa5 | 0x81 | 0x82 | 0x87 | 0x90 => self.dos += 1,
                    // Every letter with an accent in Windows.
                    0xc0..=0xff => self.windows += 1,
                    _ => {}
                }
            }
            self.last = [middle, byte];
        }
    }

    const fn is_likely(&self) -> bool {
        self.dos > self.windows * 4
    }
}

/// The first part of a file as text, for guesses.
pub fn sample(
    input: impl Read,
    encoding: Encoding,
    bytes: usize,
) -> Result<(String, bool), ReadError> {
    let mut letters = Letters::new(input, encoding);
    let mut text = String::new();
    while !letters.finished && text.len() < bytes {
        letters.read(&mut text)?;
    }
    Ok((text, letters.finished))
}

/// The separators that programs use, with the most common one first.
const SEPARATORS: [char; 6] = [',', ';', '\t', '|', '^', '~'];

/// Rows that decide the separator.
const DECIDING_ROWS: usize = 400;

/// Finds the separator from the first part of a file. `complete` is true when the sample is the whole file.
pub fn find_separator(sample: &str, complete: bool) -> Option<char> {
    let mut best: Option<(char, u64)> = None;
    for separator in SEPARATORS {
        let mut widths: Vec<usize> = Vec::new();
        let mut splitter = Splitter::new(Some(separator));
        let mut rest = sample;
        while widths.len() < DECIDING_ROWS {
            let Some((row, used)) = splitter.row(rest, complete) else {
                break;
            };
            rest = rest.get(used..).unwrap_or_default();
            if !row.is_blank() {
                widths.push(row.cells.len());
            }
        }
        let Some((width, count)) = most_common(&widths) else {
            continue;
        };
        if width < 2 {
            continue;
        }
        // The share of rows with the same width decides. With the same share, the wider table wins, because a
        // decimal comma can also give two columns in every row.
        let share = (count * 1000 / widths.len()) as u64;
        let header = widths.iter().position(|&other| other == width).unwrap_or(0);
        let value = share * 100 + (width.min(50) as u64) * 40 + if header == 0 { 1500 } else { 0 };
        if best.is_none_or(|(_, other)| value > other) {
            best = Some((separator, value));
        }
    }
    best.map(|(separator, _)| separator)
}

/// The value that repeats most, and how often. A single row counts too.
pub fn most_common(widths: &[usize]) -> Option<(usize, usize)> {
    let mut sorted = widths.to_vec();
    sorted.sort_unstable();
    sorted
        .chunk_by(|one, other| one == other)
        .map(|group| (group.first().copied().unwrap_or(0), group.len()))
        .max_by_key(|&(width, count)| (count, width))
}

/// Cuts text into rows.
///
/// A value in quotes can have separators and ends of line. A quote that opens and never closes would swallow the
/// rest of the file, so such a line is read alone, without quotes, and it is marked as broken.
struct Splitter {
    separator: Option<char>,
    line: u64,
    /// Cells of the last rows that had more than one.
    widths: VecDeque<usize>,
    /// Lines before this one belong to a record that was not clear, so they are broken too.
    unclear_until: u64,
    /// Bytes where a quote can close. It shrinks with each one that never does, so that a file full of them does
    /// not take hours.
    reach: usize,
}

/// Rows that say how many cells are usual.
const RECENT_ROWS: usize = 16;
/// The smallest part of the file where a quote can close.
const SMALLEST_REACH: usize = 4096;

impl Splitter {
    fn new(separator: Option<char>) -> Self {
        Self {
            separator,
            line: 1,
            widths: VecDeque::with_capacity(RECENT_ROWS),
            unclear_until: 0,
            reach: LARGEST_ROW,
        }
    }

    /// The number of cells of the last rows. One row can be a title, so it says nothing.
    fn usual_width(&self) -> Option<usize> {
        let widths: Vec<usize> = self.widths.iter().copied().collect();
        most_common(&widths)
            .filter(|&(_, count)| count > 1)
            .map(|(width, _)| width)
    }

    /// The next row and its length in the text, or `None` when the text ends before the row does.
    fn row(&mut self, text: &str, complete: bool) -> Option<(Row, usize)> {
        if text.is_empty() {
            return None;
        }
        let end_of_line = line_end(text, complete)?;
        let first = match self.split(text, complete) {
            Split::NeedsMore => return None,
            Split::Row(cells, used, lines) => {
                let suspicious =
                    lines > 1 && self.usual_width().is_some_and(|width| width != cells.len());
                if suspicious {
                    self.unclear_until = self.unclear_until.max(self.line + lines);
                }
                (!suspicious).then_some((cells, used, lines))
            }
            Split::Broken => None,
            Split::Endless => {
                self.reach = (self.reach / 2).max(SMALLEST_REACH);
                None
            }
        };
        let broken = first.is_none() || self.line < self.unclear_until;
        let (cells, used, lines) = first.unwrap_or_else(|| {
            let line = text.get(..end_of_line.0).unwrap_or_default();
            let cells = match self.separator {
                Some(separator) => line.split(separator).map(Cell::text).collect(),
                None => vec![Cell::text(line)],
            };
            (cells, end_of_line.1, 1)
        });
        let row = Row {
            number: self.line,
            cells,
            hidden: false,
            broken,
        };
        self.line += lines;
        if !broken && row.cells.len() > 1 {
            if self.widths.len() == RECENT_ROWS {
                self.widths.pop_front();
            }
            self.widths.push_back(row.cells.len());
        }
        Some((row, used))
    }

    fn split(&self, text: &str, complete: bool) -> Split {
        let bytes = text.as_bytes();
        // Every separator is one byte, and no byte of a longer letter looks like it.
        let separator = self.separator.and_then(|letter| u8::try_from(letter).ok());
        let mut cells = Vec::with_capacity(self.widths.back().copied().unwrap_or(8));
        let quoted = bytes.get(..bytes.len().min(self.reach)).unwrap_or(bytes);
        let mut place = 0;
        let mut lines = 1;
        loop {
            let mut value = String::new();
            // Some programs write spaces before the quote.
            let spaces = bytes
                .iter()
                .skip(place)
                .take_while(|&&byte| byte == b' ')
                .count();
            if bytes.get(place + spaces) == Some(&b'"') {
                place += spaces + 1;
                let start_line = lines;
                loop {
                    let Some(length) = quoted.iter().skip(place).position(|&byte| byte == b'"')
                    else {
                        // The quote never closes, or the rest of the value did not arrive yet.
                        return if complete || quoted.len() < bytes.len() {
                            Split::Endless
                        } else {
                            Split::NeedsMore
                        };
                    };
                    let part = text.get(place..place + length).unwrap_or_default();
                    lines += count_lines(part);
                    value.push_str(part);
                    place += length + 1;
                    match bytes.get(place) {
                        Some(b'"') => {
                            value.push('"');
                            place += 1;
                        }
                        None if !complete => return Split::NeedsMore,
                        next if ends_value(next.copied(), separator) => break,
                        Some(b' ') if ends_after_spaces(bytes, place, separator) => {
                            place += bytes
                                .iter()
                                .skip(place)
                                .take_while(|&&byte| byte == b' ')
                                .count();
                            break;
                        }
                        // A quote in the middle of a value. In one line it is a letter. After an end of line, the
                        // first quote was never closed.
                        _ if lines > start_line => return Split::Broken,
                        _ => value.push('"'),
                    }
                }
            } else {
                let length = bytes
                    .iter()
                    .skip(place)
                    .position(|&byte| byte == b'\n' || byte == b'\r' || Some(byte) == separator)
                    .unwrap_or(bytes.len() - place);
                value.push_str(text.get(place..place + length).unwrap_or_default());
                place += length;
            }
            cells.push(Cell::text(value));
            match bytes.get(place) {
                Some(&byte) if Some(byte) == separator => place += 1,
                Some(b'\r') if place + 1 == bytes.len() && !complete => return Split::NeedsMore,
                Some(b'\r') if bytes.get(place + 1) == Some(&b'\n') => {
                    return Split::Row(cells, place + 2, lines);
                }
                Some(_) => return Split::Row(cells, place + 1, lines),
                None if complete => return Split::Row(cells, place, lines),
                None => return Split::NeedsMore,
            }
        }
    }
}

/// The largest row in quotes, in bytes.
const LARGEST_ROW: usize = 4 * 1024 * 1024;

enum Split {
    NeedsMore,
    /// A quote closed in a place that does not end a value.
    Broken,
    /// A quote never closed.
    Endless,
    /// The cells, the length in bytes and the number of lines.
    Row(Vec<Cell>, usize, u64),
}

const fn ends_value(next: Option<u8>, separator: Option<u8>) -> bool {
    match (next, separator) {
        (None | Some(b'\n' | b'\r'), _) => true,
        (Some(next), Some(separator)) => next == separator,
        _ => false,
    }
}

fn ends_after_spaces(bytes: &[u8], place: usize, separator: Option<u8>) -> bool {
    ends_value(
        bytes
            .iter()
            .skip(place)
            .find(|&&byte| byte != b' ')
            .copied(),
        separator,
    )
}

/// Counts ends of line. `\r\n` is one.
fn count_lines(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let returns = bytes
        .iter()
        .enumerate()
        .filter(|&(place, &byte)| byte == b'\r' && bytes.get(place + 1) != Some(&b'\n'))
        .count();
    (bytes.iter().filter(|&&byte| byte == b'\n').count() + returns) as u64
}

/// The end of the first line: without its mark, and with it.
fn line_end(text: &str, complete: bool) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    match bytes
        .iter()
        .position(|&byte| byte == b'\n' || byte == b'\r')
    {
        Some(place) if bytes.get(place) == Some(&b'\r') => match bytes.get(place + 1) {
            Some(b'\n') => Some((place, place + 2)),
            None if !complete => None,
            _ => Some((place, place + 1)),
        },
        Some(place) => Some((place, place + 1)),
        None => complete.then_some((bytes.len(), bytes.len())),
    }
}

/// Reads every row of a text file.
pub fn read_rows(
    input: impl Read,
    format: TextFormat,
    limits: &Limits,
    mut sink: impl FnMut(Row) -> ControlFlow<()>,
) -> Result<(), ReadError> {
    let mut letters = Letters::new(input, format.encoding);
    let mut splitter = Splitter::new(format.separator);
    let mut text = String::new();
    let mut rows = 0;
    loop {
        letters.read(&mut text)?;
        let mut start = 0;
        while let Some((row, used)) =
            splitter.row(text.get(start..).unwrap_or_default(), letters.finished)
        {
            start += used;
            // Excel writes this line for itself. It is not data.
            if row.number == 1
                && row
                    .cells
                    .first()
                    .is_some_and(|cell| cell.text.starts_with("sep="))
            {
                splitter.widths.clear();
                continue;
            }
            rows += 1;
            limits.check(rows, &row)?;
            if sink(row).is_break() {
                return Ok(());
            }
        }
        if letters.finished {
            return Ok(());
        }
        text.drain(..start);
        if text.len() > limits.cell_bytes.max(LARGEST_ROW) * 2 {
            return Err(ReadError::TooLarge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Encoding, TextFormat, find_encoding, find_separator, read_rows};
    use crate::limits::Limits;
    use std::ops::ControlFlow;

    /// The rows as text, with the line number, and a mark for broken ones.
    fn rows(text: &str, separator: char) -> Vec<String> {
        let mut found = Vec::new();
        let format = TextFormat {
            encoding: Encoding::Utf8,
            separator: Some(separator),
        };
        read_rows(text.as_bytes(), format, &Limits::default(), |row| {
            let cells: Vec<&str> = row.cells.iter().map(|cell| cell.text.as_str()).collect();
            found.push(format!(
                "{}{} {}",
                row.number,
                if row.broken { "!" } else { "" },
                cells.join("/")
            ));
            ControlFlow::Continue(())
        })
        .unwrap();
        found
    }

    #[test]
    fn quotes_protect_separators_and_ends_of_line() {
        let text = "a,b\r\n\"1,5\",\"two\nlines\"\n\"say \"\"hi\"\"\", \"x\" \rlast,\n";
        assert_eq!(
            rows(text, ','),
            ["1 a/b", "2 1,5/two\nlines", "4 say \"hi\"/x", "5 last/"]
        );
    }

    #[test]
    fn a_quote_in_the_middle_is_a_letter() {
        assert_eq!(
            rows("a;b\nMonitor 24\";5\n\"Pipe 3\" steel\";6", ';'),
            ["1 a/b", "2 Monitor 24\"/5", "3 Pipe 3\" steel/6"]
        );
    }

    #[test]
    fn a_quote_that_never_closes_only_breaks_its_line() {
        assert_eq!(
            rows("a,b\n\"open,1\nc,2\nd,3\n", ','),
            ["1 a/b", "2! \"open/1", "3 c/2", "4 d/3"]
        );
        // Another quote later does not hide the problem.
        assert_eq!(
            rows("a,b\n\"open,1\nc,2\n\"d\",3\n", ','),
            ["1 a/b", "2! \"open/1", "3 c/2", "4 d/3"]
        );
        assert_eq!(
            rows("a,b\n\"open,1\n3\" pipe,2\n", ','),
            ["1 a/b", "2! \"open/1", "3 3\" pipe/2"]
        );
    }

    #[test]
    fn a_title_does_not_say_how_many_cells_a_row_has() {
        let text = "Report,January\n\na,b,c\n\"1\n2\",3,4\n5,6,7\n";
        assert_eq!(rows(text, ',')[2..], ["3 a/b/c", "4 1\n2/3/4", "6 5/6/7"]);
    }

    #[test]
    fn every_line_of_an_unclear_record_is_broken() {
        let text = "a,b\n1,2\n\"open,1\nc,2\nd\",3,4\n5,6\n";
        let right = [
            "1 a/b",
            "2 1/2",
            "3! \"open/1",
            "4! c/2",
            "5! d\"/3/4",
            "6 5/6",
        ];
        assert_eq!(rows(text, ','), right);
    }

    #[test]
    fn many_quotes_that_never_close_do_not_take_long() {
        let text = format!("a,b\n{}", "\"\"\"x,1\n".repeat(200_000));
        assert_eq!(rows(&text, ',').len(), 200_001);
    }

    #[test]
    fn pieces_of_a_large_file_do_not_change_the_rows() {
        let line = "\"é, \"\"ñ\"\"\r\nmore\",12\r\n";
        let text = format!("a,b\r\n{}", line.repeat(40_000));
        let found = rows(&text, ',');
        assert_eq!(found.len(), 40_001);
        assert_eq!(
            found.last().map(String::as_str),
            Some("80000 é, \"ñ\"\r\nmore/12")
        );
    }

    #[test]
    fn encodings_are_found() {
        let guess = |bytes: &[u8]| find_encoding(|| Ok(bytes)).unwrap();
        let find = |bytes: &[u8]| guess(bytes).0;
        let greek = b"\xcc\xe1\xf1\xdf\xe1 \xd0\xe1\xf0\xe1\xe4\xef\xf0\xef\xfd\xeb\xef\xf5, \xc1\xe8\xde\xed\xe1, \xc5\xeb\xeb\xdc\xe4\xe1";
        assert!(!guess(greek).1 && guess(b"A\xf1o,Pe\xf1\xf3n,Garc\xeda").1);
        assert_eq!(find("Año, Peñón".as_bytes()), Encoding::Utf8);
        assert_eq!(find("In\u{fffd}s Garc\u{fffd}a".as_bytes()), Encoding::Utf8);
        assert_eq!(find(b"A\xf1o,Pe\xf1\xf3n,Garc\xeda"), Encoding::Windows1252);
        assert_eq!(find(b"A\xa4o,Pe\xa4\xa2n,Garc\xa1a"), Encoding::Dos850);
        assert_eq!(find(b"\xff\xfea\0b\0"), Encoding::Utf16Le);
        assert_eq!(find(b"\0a\0b\0,\0c"), Encoding::Utf16Be);
        assert!(find_encoding(|| Ok(&b"PK\0\0\0\x01\x02abcd\0"[..])).is_err());
    }

    #[test]
    fn a_letter_at_the_end_of_a_long_file_decides() {
        let mut bytes = b"1,plain text\n".repeat(60_000);
        assert_eq!(find_encoding(|| Ok(&bytes[..])).unwrap().0, Encoding::Utf8);
        bytes.extend(b"2,Pe\xf1\xf3n, A\xf1o, Garc\xeda\n");
        let found = find_encoding(|| Ok(&bytes[..])).unwrap();
        assert_eq!(found, (Encoding::Windows1252, true));
    }

    #[test]
    fn separators_are_found() {
        assert_eq!(
            find_separator("a;b;c\n1,5;2,5;x\n3,5;4,5;y\n", true),
            Some(';')
        );
        assert_eq!(
            find_separator("Report of sales\n\na,b\n1,2\n3,4\n5,6\n", true),
            Some(',')
        );
        assert_eq!(find_separator("name\nAna\nLuis\n", true), None);
    }
}
