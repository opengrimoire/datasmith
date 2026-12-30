//! The pieces of a JSON text, one after another. Numbers keep the exact text of the file.

use crate::error::ReadError;
use crate::text::Letters;
use std::io::Read;

/// A piece of JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Token {
    Object,
    EndObject,
    List,
    EndList,
    Comma,
    Colon,
    /// Its value is in [`Scanner::value`].
    Text,
    /// Its text is in [`Scanner::value`].
    Number,
    True,
    False,
    Null,
    /// Nothing follows.
    End,
}

/// Reads the pieces of a text. It only has a small part of the text in memory.
pub(super) struct Scanner<R> {
    letters: Letters<R>,
    text: String,
    place: usize,
    before: u64,
    value: String,
    longest: usize,
}

impl<R: Read> Scanner<R> {
    /// `longest` is the limit for one value, in bytes.
    pub(super) const fn new(letters: Letters<R>, longest: usize) -> Self {
        Self {
            letters,
            text: String::new(),
            place: 0,
            before: 0,
            value: String::new(),
            longest,
        }
    }

    /// The last text or number.
    pub(super) fn value(&self) -> &str {
        &self.value
    }

    /// Bytes of the text until here.
    pub(super) const fn read(&self) -> u64 {
        self.before + self.place as u64
    }

    fn peek(&mut self) -> Result<Option<u8>, ReadError> {
        while self.place == self.text.len() {
            if self.letters.is_finished() {
                return Ok(None);
            }
            self.before += self.text.len() as u64;
            self.text.clear();
            self.place = 0;
            self.letters.read(&mut self.text)?;
        }
        Ok(self.text.as_bytes().get(self.place).copied())
    }

    fn take(&mut self) -> Result<u8, ReadError> {
        let byte = self.peek()?.ok_or(ReadError::Broken)?;
        self.place += 1;
        Ok(byte)
    }

    /// The next piece.
    ///
    /// # Errors
    ///
    /// [`ReadError::Broken`] when no JSON has these letters, and [`ReadError::TooLarge`] for a value over the limit.
    pub(super) fn next(&mut self) -> Result<Token, ReadError> {
        loop {
            let Some(byte) = self.peek()? else {
                return Ok(Token::End);
            };
            let token = match byte {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    self.place += 1;
                    continue;
                }
                b'{' => Token::Object,
                b'}' => Token::EndObject,
                b'[' => Token::List,
                b']' => Token::EndList,
                b',' => Token::Comma,
                b':' => Token::Colon,
                b'"' => {
                    self.place += 1;
                    self.text()?;
                    return Ok(Token::Text);
                }
                b'-' | b'0'..=b'9' => {
                    self.number()?;
                    return Ok(Token::Number);
                }
                b't' => return self.word("true", Token::True),
                b'f' => return self.word("false", Token::False),
                b'n' => return self.word("null", Token::Null),
                _ => return Err(ReadError::Broken),
            };
            self.place += 1;
            return Ok(token);
        }
    }

    fn word(&mut self, word: &str, token: Token) -> Result<Token, ReadError> {
        for expected in word.bytes() {
            if self.take()? != expected {
                return Err(ReadError::Broken);
            }
        }
        self.ends(token)
    }

    /// A word or a number ends where no other letter follows, so `truex` and `1a` are damaged.
    fn ends(&mut self, token: Token) -> Result<Token, ReadError> {
        match self.peek()? {
            None | Some(b' ' | b'\t' | b'\r' | b'\n' | b',' | b']' | b'}' | b'{' | b'[') => {
                Ok(token)
            }
            Some(_) => Err(ReadError::Broken),
        }
    }

    fn grow(&self) -> Result<(), ReadError> {
        if self.value.len() > self.longest {
            return Err(ReadError::TooLarge);
        }
        Ok(())
    }

    /// Reads a text after its first quote.
    fn text(&mut self) -> Result<(), ReadError> {
        self.value.clear();
        loop {
            self.peek()?.ok_or(ReadError::Broken)?;
            let rest = self.text.get(self.place..).unwrap_or_default();
            let plain = rest
                .bytes()
                .position(|byte| byte == b'"' || byte == b'\\' || byte < b' ')
                .unwrap_or(rest.len());
            self.value.push_str(rest.get(..plain).unwrap_or_default());
            self.place += plain;
            self.grow()?;
            if self.place == self.text.len() {
                continue;
            }
            match self.take()? {
                b'"' => return Ok(()),
                b'\\' => self.escaped()?,
                _ => return Err(ReadError::Broken),
            }
        }
    }

    fn escaped(&mut self) -> Result<(), ReadError> {
        let letter = match self.take()? {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => self.coded()?,
            _ => return Err(ReadError::Broken),
        };
        self.value.push(letter);
        Ok(())
    }

    /// Reads the four digits of `\u`, and the second half of a letter that needs two of them. A half alone is no
    /// letter, so the file is damaged.
    fn coded(&mut self) -> Result<char, ReadError> {
        let first = self.digits()?;
        let code = if (0xd800..0xdc00).contains(&first) {
            if self.take()? != b'\\' || self.take()? != b'u' {
                return Err(ReadError::Broken);
            }
            let second = self.digits()?;
            if !(0xdc00..0xe000).contains(&second) {
                return Err(ReadError::Broken);
            }
            0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00)
        } else {
            first
        };
        char::from_u32(code).ok_or(ReadError::Broken)
    }

    fn digits(&mut self) -> Result<u32, ReadError> {
        let mut code = 0;
        for _ in 0..4 {
            let digit = char::from(self.take()?).to_digit(16);
            code = code * 16 + digit.ok_or(ReadError::Broken)?;
        }
        Ok(code)
    }

    /// Reads a number as JSON writes it: no zeros at its start, and digits on both sides of the point.
    fn number(&mut self) -> Result<(), ReadError> {
        self.value.clear();
        self.sign(b"-")?;
        let start = self.value.len();
        let whole = self.many()?;
        if whole > 1 && self.value.as_bytes().get(start) == Some(&b'0') {
            return Err(ReadError::Broken);
        }
        if self.sign(b".")? {
            self.many()?;
        }
        if self.sign(b"eE")? {
            self.sign(b"+-")?;
            self.many()?;
        }
        self.ends(Token::Number).map(|_| ())
    }

    /// Takes one of these letters when it is the next one.
    fn sign(&mut self, letters: &[u8]) -> Result<bool, ReadError> {
        let next = self.peek()?.filter(|byte| letters.contains(byte));
        if let Some(byte) = next {
            self.value.push(char::from(byte));
            self.place += 1;
        }
        Ok(next.is_some())
    }

    /// Takes one digit or more.
    fn many(&mut self) -> Result<usize, ReadError> {
        let mut count = 0;
        while let Some(byte) = self.peek()?.filter(u8::is_ascii_digit) {
            self.value.push(char::from(byte));
            self.place += 1;
            count += 1;
            self.grow()?;
        }
        if count == 0 {
            return Err(ReadError::Broken);
        }
        Ok(count)
    }
}

/// Lists and objects, without their content.
impl<R: Read> Scanner<R> {
    /// Goes to the next key of an object, or to its end. The key is in [`Scanner::value`], and its value is next.
    pub(super) fn key(&mut self, is_first: bool) -> Result<bool, ReadError> {
        let mut token = self.next()?;
        if token == Token::EndObject {
            return Ok(false);
        }
        if !is_first {
            if token != Token::Comma {
                return Err(ReadError::Broken);
            }
            token = self.next()?;
        }
        if token != Token::Text || self.next()? != Token::Colon {
            return Err(ReadError::Broken);
        }
        Ok(true)
    }

    /// The first piece of the next item of a list, or nothing at its end.
    pub(super) fn item(&mut self, is_first: bool) -> Result<Option<Token>, ReadError> {
        let token = self.next()?;
        if token == Token::EndList {
            return Ok(None);
        }
        if is_first {
            return Ok(Some(token));
        }
        if token != Token::Comma {
            return Err(ReadError::Broken);
        }
        self.next().map(Some)
    }

    /// Reads a value to its end and forgets it. `depth` is how many objects and lists can still open.
    pub(super) fn skip(&mut self, token: Token, depth: usize) -> Result<(), ReadError> {
        let inner = depth.checked_sub(1).ok_or(ReadError::TooLarge);
        let mut is_first = true;
        match token {
            Token::Object => {
                let inner = inner?;
                while self.key(is_first)? {
                    is_first = false;
                    let token = self.next()?;
                    self.skip(token, inner)?;
                }
                Ok(())
            }
            Token::List => {
                let inner = inner?;
                while let Some(token) = self.item(is_first)? {
                    is_first = false;
                    self.skip(token, inner)?;
                }
                Ok(())
            }
            Token::Text | Token::Number | Token::True | Token::False | Token::Null => Ok(()),
            _ => Err(ReadError::Broken),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Scanner, Token};
    use crate::error::ReadError;
    use crate::text::{Encoding, Letters};
    use serde_json::{Map, Value};
    use std::io::Read;

    /// Gives one byte each time, so every piece is cut at each place.
    struct Slow<'a>(&'a [u8]);

    impl Read for Slow<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let one = buffer.len().min(1);
            self.0.read(&mut buffer[..one])
        }
    }

    fn value<R: Read>(scanner: &mut Scanner<R>, token: Token) -> Result<Value, ReadError> {
        Ok(match token {
            Token::Object => {
                let mut object = Map::new();
                while scanner.key(object.is_empty())? {
                    let key = scanner.value().to_owned();
                    let token = scanner.next()?;
                    let inner = value(scanner, token)?;
                    object.insert(key, inner);
                }
                Value::Object(object)
            }
            Token::List => {
                let mut list = Vec::new();
                while let Some(token) = scanner.item(list.is_empty())? {
                    list.push(value(scanner, token)?);
                }
                Value::Array(list)
            }
            Token::Text => Value::String(scanner.value().to_owned()),
            Token::Number => serde_json::from_str(scanner.value()).unwrap(),
            Token::True => Value::Bool(true),
            Token::False => Value::Bool(false),
            Token::Null => Value::Null,
            _ => return Err(ReadError::Broken),
        })
    }

    fn read(text: &str) -> Result<Value, ReadError> {
        let letters = Letters::new(Slow(text.as_bytes()), Encoding::Utf8);
        let mut scanner = Scanner::new(letters, 1_000);
        let token = scanner.next()?;
        let value = value(&mut scanner, token)?;
        if scanner.next()? == Token::End {
            Ok(value)
        } else {
            Err(ReadError::Broken)
        }
    }

    /// A small generator of numbers that gives the same ones each time.
    struct Chance(u64);

    impl Chance {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % limit as u64).unwrap()
        }

        fn write(&mut self, depth: usize, out: &mut String) {
            const PLAIN: [&str; 14] = [
                "0",
                "-0.50",
                "12",
                "1e3",
                "-7.25E-2",
                "true",
                "false",
                "null",
                "\"\"",
                "\"Ñandú\"",
                r#""a\"\\\/\b\f\n\r\t""#,
                r#""\u00d1\ud83d\ude00""#,
                "\"[1,2]\"",
                "\"😀 b\"",
            ];
            let kind = if depth == 0 { 0 } else { self.below(4) };
            match kind {
                2 => {
                    out.push('{');
                    for place in 0..self.below(4) {
                        out.push_str(if place == 0 { " " } else { ",\n" });
                        out.push_str(&format!("\"k{place}\" : "));
                        self.write(depth - 1, out);
                    }
                    out.push('}');
                }
                3 => {
                    out.push('[');
                    for place in 0..self.below(4) {
                        out.push_str(if place == 0 { "" } else { " , " });
                        self.write(depth - 1, out);
                    }
                    out.push(']');
                }
                _ => out.push_str(PLAIN[self.below(PLAIN.len())]),
            }
        }
    }

    #[test]
    fn reads_and_refuses_the_same_texts_as_another_reader() {
        const LETTERS: [char; 20] = [
            '{', '}', '[', ']', ',', ':', '"', '\\', '0', '1', '.', '-', '+', 'e', 'u', 't', ' ',
            '\n', '\u{1}', 'ñ',
        ];
        let mut chance = Chance(20_261_227);
        let (mut good, mut damaged) = (0, 0);
        for _ in 0..20_000 {
            let mut text = String::new();
            chance.write(4, &mut text);
            assert_eq!(read(&text).ok(), serde_json::from_str(&text).ok(), "{text}");
            let mut letters: Vec<char> = text.chars().collect();
            let place = chance.below(letters.len());
            match chance.below(3) {
                0 => letters.truncate(place),
                1 => letters[place] = LETTERS[chance.below(LETTERS.len())],
                _ => letters.insert(place, LETTERS[chance.below(LETTERS.len())]),
            }
            let text: String = letters.into_iter().collect();
            let expected: Option<Value> = serde_json::from_str(&text).ok();
            if expected.is_some() {
                good += 1;
            } else {
                damaged += 1;
            }
            assert_eq!(read(&text).ok(), expected, "{text}");
        }
        assert!(good > 1_000 && damaged > 1_000, "{good} {damaged}");
    }
}
