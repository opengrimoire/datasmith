//! A small reader for the XML inside office files.
//!
//! It only knows what these files use: elements, attributes, text and the predefined entities. It never opens
//! another file and never expands an entity of the document, so a hostile file cannot use them.

use crate::error::ReadError;
use std::io::BufRead;

/// The largest tag or piece of text, in bytes.
const LARGEST_PIECE: usize = 16 * 1024 * 1024;

/// One piece of a document.
#[derive(PartialEq, Eq)]
pub enum Piece<'a> {
    /// `<name a="b">`. The flag is true for `<name/>`, and then no `Close` follows.
    Open(Tag<'a>, bool),
    /// `</name>`.
    Close(&'a str),
    /// Text between tags, with its entities resolved.
    Text(String),
}

/// An element with its attributes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Tag<'a> {
    /// The name, with its prefix.
    pub name: &'a str,
    attributes: &'a str,
}

impl Tag<'_> {
    /// The value of an attribute.
    pub fn attribute(&self, name: &str) -> Option<String> {
        self.find(|key| key == name)
    }

    fn find(&self, is_it: impl Fn(&str) -> bool) -> Option<String> {
        let mut rest = self.attributes;
        while let Some((key, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let quote = after
                .chars()
                .next()
                .filter(|letter| matches!(letter, '"' | '\''))?;
            let (value, next) = after.get(1..)?.split_once(quote)?;
            if is_it(key.trim()) {
                return Some(resolve(value));
            }
            rest = next;
        }
        None
    }

    /// The value of an attribute that has this name after any prefix, such as `r:id` for `id`.
    pub fn prefixed(&self, name: &str) -> Option<String> {
        self.find(|key| key.rsplit_once(':').is_some_and(|(_, local)| local == name))
    }

    /// The value of an attribute that is a whole number.
    pub fn number(&self, name: &str) -> Option<usize> {
        self.attribute(name)?.parse().ok()
    }
}

/// Reads the pieces of a document one by one.
pub struct Xml<R> {
    input: R,
    buffer: Vec<u8>,
    text: String,
    inside: bool,
}

impl<R: BufRead> Xml<R> {
    /// Starts to read.
    pub const fn new(input: R) -> Self {
        Self {
            input,
            buffer: Vec::new(),
            text: String::new(),
            inside: false,
        }
    }

    /// The next piece, or `None` at the end.
    pub fn piece(&mut self) -> Result<Option<Piece<'_>>, ReadError> {
        loop {
            self.buffer.clear();
            let end = if self.inside { b'>' } else { b'<' };
            let read = self.read_until(end)?;
            if read == 0 {
                return Ok(None);
            }
            let mut complete = self.buffer.last() == Some(&end);
            if complete {
                self.buffer.pop();
            }
            if !self.inside {
                self.inside = complete;
                if self.buffer.is_empty() {
                    continue;
                }
                return Ok(Some(Piece::Text(resolve(&String::from_utf8_lossy(
                    &self.buffer,
                )))));
            }
            if self.buffer.starts_with(b"!--") || self.buffer.starts_with(b"![CDATA[") {
                if let Some(text) = self.finish_section(complete)? {
                    return Ok(Some(Piece::Text(text)));
                }
                continue;
            }
            // A quoted value can have the end mark of a tag inside.
            let mut quote = open_quote(None, &self.buffer);
            while complete && quote.is_some() {
                self.buffer.push(b'>');
                let before = self.buffer.len();
                self.read_until(b'>')?;
                complete = self.buffer.len() > before && self.buffer.last() == Some(&b'>');
                if complete {
                    self.buffer.pop();
                }
                quote = open_quote(quote, self.buffer.get(before..).unwrap_or_default());
            }
            if !complete {
                return Err(ReadError::Broken);
            }
            self.inside = false;
            if matches!(self.buffer.first(), Some(b'?' | b'!')) {
                continue;
            }
            self.text = String::from_utf8_lossy(&self.buffer).into_owned();
            return Ok(Some(tag(&self.text)));
        }
    }

    /// Reads the rest of a comment, or of a section whose text has no entities.
    fn finish_section(&mut self, mut complete: bool) -> Result<Option<String>, ReadError> {
        let comment = self.buffer.starts_with(b"!--");
        let end: &[u8] = if comment { b"--" } else { b"]]" };
        while complete && !(self.buffer.ends_with(end) && self.buffer.len() >= 5) {
            self.buffer.push(b'>');
            let before = self.buffer.len();
            self.read_until(b'>')?;
            complete = self.buffer.len() > before && self.buffer.last() == Some(&b'>');
            if complete {
                self.buffer.pop();
            }
        }
        if !complete {
            return Err(ReadError::Broken);
        }
        self.inside = false;
        let inner = self
            .buffer
            .get(8..self.buffer.len().saturating_sub(2))
            .unwrap_or_default();
        Ok((!comment && !inner.is_empty()).then(|| String::from_utf8_lossy(inner).into_owned()))
    }

    /// Like the function of the standard library, but with a limit.
    fn read_until(&mut self, end: u8) -> Result<usize, ReadError> {
        let mut total = 0;
        loop {
            let available = self.input.fill_buf().map_err(|_| ReadError::Broken)?;
            if available.is_empty() {
                return Ok(total);
            }
            let found = available.iter().position(|&byte| byte == end);
            let used = found.map_or(available.len(), |place| place + 1);
            self.buffer
                .extend_from_slice(available.get(..used).unwrap_or_default());
            self.input.consume(used);
            total += used;
            if self.buffer.len() > LARGEST_PIECE {
                return Err(ReadError::TooLarge);
            }
            if found.is_some() {
                return Ok(total);
            }
        }
    }
}

/// The quote of an attribute value that starts and does not end. `open` is the one from before the text.
fn open_quote(mut open: Option<u8>, text: &[u8]) -> Option<u8> {
    for &byte in text {
        match open {
            None if matches!(byte, b'"' | b'\'') => open = Some(byte),
            Some(quote) if quote == byte => open = None,
            _ => {}
        }
    }
    open
}

fn tag(text: &str) -> Piece<'_> {
    if let Some(name) = text.strip_prefix('/') {
        return Piece::Close(name.trim());
    }
    let (text, empty) = text
        .strip_suffix('/')
        .map_or((text, false), |rest| (rest, true));
    let (name, attributes) = text
        .split_once(|letter: char| letter.is_ascii_whitespace())
        .unwrap_or((text, ""));
    Piece::Open(Tag { name, attributes }, empty)
}

/// Replaces the predefined entities and the numbers of characters. Anything else stays as it is.
fn resolve(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        result.push_str(before);
        let entity = after.split_once(';').filter(|(name, _)| name.len() <= 10);
        let letter = entity.and_then(|(name, _)| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                let digits = name.strip_prefix('#')?;
                let code = match digits.strip_prefix(['x', 'X']) {
                    Some(hexadecimal) => u32::from_str_radix(hexadecimal, 16).ok()?,
                    None => digits.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        if let (Some(letter), Some((_, after))) = (letter, entity) {
            result.push(letter);
            rest = after;
        } else {
            result.push('&');
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::{Piece, Xml};

    fn read(text: &str) -> Vec<String> {
        let mut xml = Xml::new(text.as_bytes());
        let mut found = Vec::new();
        while let Some(piece) = xml.piece().unwrap() {
            found.push(match piece {
                Piece::Open(tag, empty) => format!(
                    "{}{} {:?}",
                    tag.name,
                    if empty { "/" } else { "" },
                    tag.attribute("a")
                ),
                Piece::Close(name) => format!("/{name}"),
                Piece::Text(text) => text,
            });
        }
        found
    }

    #[test]
    fn it_reads_tags_text_and_entities() {
        let pieces = read(
            "<?xml version=\"1.0\"?><!-- <x> --><r b='>' a=\"1 &amp; 2\">M&#233;xico &lt;&unknown;<c a='2'/></r>",
        );
        assert_eq!(
            pieces,
            [
                "r Some(\"1 & 2\")",
                "México <&unknown;",
                "c/ Some(\"2\")",
                "/r"
            ]
        );
    }

    #[test]
    fn it_reads_text_without_entities() {
        assert_eq!(
            read("<t><![CDATA[a > b & c]]></t>"),
            ["t None", "a > b & c", "/t"]
        );
    }

    #[test]
    fn a_quoted_value_with_many_end_marks_does_not_take_long() {
        let marks = ">".repeat(4_000_000);
        let text = format!("<r a=\"{marks}\"/>");
        assert_eq!(read(&text).len(), 1);
        let comment = format!("<r a=\"{}\"/>", marks.repeat(5));
        let mut xml = Xml::new(comment.as_bytes());
        assert!(matches!(
            xml.piece(),
            Err(crate::error::ReadError::TooLarge)
        ));
    }

    #[test]
    fn a_document_that_ends_too_early_is_broken() {
        let mut xml = Xml::new("<a><b".as_bytes());
        assert!(xml.piece().is_ok());
        assert!(xml.piece().is_err());
    }
}
