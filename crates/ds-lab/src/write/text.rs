//! CSV and similar files.

/// How a text file stores its letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// UTF-8 without a mark.
    Utf8,
    /// UTF-8 with the mark that Excel writes.
    Utf8Mark,
    /// UTF-16, little end first, with its mark.
    Utf16,
    /// The encoding of Windows in Western Europe and America.
    Windows1252,
}

/// Changes text into the bytes of an encoding.
///
/// # Panics
///
/// Panics when a letter does not exist in the encoding, because the case is then wrong.
#[must_use]
pub fn encode(text: &str, encoding: Encoding) -> Vec<u8> {
    match encoding {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Utf8Mark => [&[0xef, 0xbb, 0xbf], text.as_bytes()].concat(),
        Encoding::Utf16 => {
            let units = std::iter::once(0xfeff).chain(text.encode_utf16());
            units.flat_map(u16::to_le_bytes).collect()
        }
        Encoding::Windows1252 => {
            let (bytes, _, failed) = encoding_rs::WINDOWS_1252.encode(text);
            assert!(!failed, "a letter does not exist in Windows-1252");
            bytes.into_owned()
        }
    }
}

/// Writes one line of a CSV file, without its end. A cell gets quotes only when it needs them.
pub fn line<S: AsRef<str>>(cells: &[S], separator: char) -> String {
    let cells: Vec<String> = cells
        .iter()
        .map(|cell| {
            let cell = cell.as_ref();
            if cell.contains([separator, '"', '\n', '\r']) {
                format!("\"{}\"", cell.replace('"', "\"\""))
            } else {
                cell.to_owned()
            }
        })
        .collect();
    cells.join(&separator.to_string())
}

/// Writes lines with an end after each one.
pub fn csv<S: AsRef<str>>(rows: &[Vec<S>], separator: char, end: &str) -> String {
    rows.iter().map(|row| line(row, separator) + end).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_get_quotes_only_when_needed() {
        assert_eq!(
            csv(&[vec!["a;b", "c", "d\"e"]], ';', "\r\n"),
            "\"a;b\";c;\"d\"\"e\"\r\n"
        );
    }

    #[test]
    fn encodings_have_their_bytes() {
        assert_eq!(encode("ñ", Encoding::Windows1252), [0xf1]);
        assert_eq!(encode("ñ", Encoding::Utf16), [0xff, 0xfe, 0xf1, 0x00]);
    }
}
