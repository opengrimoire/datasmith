//! Reads a formula that a person writes.

use super::kinds::{self, Why};
use super::number::Number;
use super::{DEPTH, Formula, Function, Language, Literal, PARTS};
use crate::check::{Column, limits};
use crate::ids::{ColumnId, ValueId};
use crate::words::plain;
use std::ops::Range;

/// Something wrong in the text of a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The bytes of the text that it is about. It is empty when something is missing there.
    pub range: Range<usize>,
    /// What is wrong.
    pub why: Why,
}

const fn fault(range: Range<usize>, why: Why) -> Fault {
    Fault { range, why }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Number(String),
    Text(String),
    /// A word without brackets: a function, a column, true or false.
    Word(String),
    /// A name in brackets.
    Column(String),
    Sign(Function),
    Percent,
    Open,
    Close,
    Comma,
}

type Placed = (Token, Range<usize>);

/// Reads the text until a closing sign. Two closing signs are one letter of the text.
fn quoted(rest: &str, closes: impl Fn(char) -> bool) -> Option<(String, usize)> {
    let mut found = String::new();
    let mut letters = rest.char_indices().peekable();
    while let Some((place, letter)) = letters.next() {
        if closes(letter) && letters.next_if(|&(_, next)| next == letter).is_none() {
            return Some((found, place + letter.len_utf8()));
        }
        found.push(letter);
    }
    None
}

fn tokens(text: &str) -> Result<Vec<Placed>, Fault> {
    let mut found = Vec::new();
    let mut place = 0;
    // `ROUND([Price]; 1,5)` looks like two parts, but its writer means the number 1.5.
    let (mut has_semicolon, mut decimal) = (false, None);
    while let Some(rest) = text.get(place..)
        && let Some(letter) = rest.chars().next()
    {
        let start = place;
        place += letter.len_utf8();
        let after = text.get(place..).unwrap_or_default();
        let unfinished = || fault(start..text.len(), Why::Unfinished);
        let mut two = |second: &[(char, Function)], one: Function| {
            let next = after.chars().next();
            let sign = second.iter().find(|(letter, _)| Some(*letter) == next);
            sign.map_or(one, |&(letter, sign)| {
                place += letter.len_utf8();
                sign
            })
        };
        let token = match letter {
            letter if letter.is_whitespace() => continue,
            '(' => Token::Open,
            ')' => Token::Close,
            ',' => {
                let is_digit =
                    |letter: Option<char>| letter.is_some_and(|one| one.is_ascii_digit());
                let before = text.get(..start).and_then(|text| text.chars().next_back());
                if is_digit(before) && is_digit(after.chars().next()) {
                    decimal.get_or_insert(start..place);
                }
                Token::Comma
            }
            ';' => {
                has_semicolon = true;
                Token::Comma
            }
            '%' => Token::Percent,
            '+' => Token::Sign(Function::Add),
            '-' | '\u{2212}' => Token::Sign(Function::Subtract),
            '*' | '\u{d7}' => Token::Sign(Function::Multiply),
            '/' | '\u{f7}' => Token::Sign(Function::Divide),
            '&' => Token::Sign(Function::Join),
            '=' => Token::Sign(Function::Equal),
            '\u{2260}' => Token::Sign(Function::Different),
            '\u{2264}' => Token::Sign(Function::AtMost),
            '\u{2265}' => Token::Sign(Function::AtLeast),
            '<' => Token::Sign(two(
                &[('=', Function::AtMost), ('>', Function::Different)],
                Function::Less,
            )),
            '>' => Token::Sign(two(&[('=', Function::AtLeast)], Function::More)),
            '!' if after.starts_with('=') => {
                place += 1;
                Token::Sign(Function::Different)
            }
            '"' | '\u{201c}' | '\u{201d}' => {
                let plain = letter == '"';
                let closes = |letter| {
                    if plain {
                        letter == '"'
                    } else {
                        letter == '\u{201d}'
                    }
                };
                let (text, length) = quoted(after, closes).ok_or_else(unfinished)?;
                place += length;
                Token::Text(text)
            }
            '[' => {
                let (name, length) =
                    quoted(after, |letter| letter == ']').ok_or_else(unfinished)?;
                place += length;
                Token::Column(name)
            }
            letter if letter.is_ascii_digit() => {
                let end = rest
                    .find(|letter: char| !(letter.is_ascii_digit() || letter == '.'))
                    .unwrap_or(rest.len());
                place = start + end;
                Token::Number(rest.get(..end).unwrap_or_default().to_owned())
            }
            letter if letter.is_alphabetic() || letter == '_' => {
                let end = rest
                    .find(|letter: char| {
                        !(letter.is_alphanumeric()
                            || matches!(letter, '_' | '.')
                            || unicode_normalization::char::is_combining_mark(letter))
                    })
                    .unwrap_or(rest.len());
                place = start + end;
                Token::Word(rest.get(..end).unwrap_or_default().to_owned())
            }
            _ => return Err(fault(start..place, Why::Sign)),
        };
        found.push((token, start..place));
    }
    match decimal {
        Some(range) if has_semicolon => Err(fault(range, Why::Comma)),
        _ => Ok(found),
    }
}

/// A part with its place in the text.
#[derive(Clone, Debug)]
struct Node {
    what: What,
    range: Range<usize>,
    /// True when it stands in brackets of its own.
    alone: bool,
}

#[derive(Clone, Debug)]
enum What {
    Column(ColumnId),
    Number(String),
    Text(String),
    Truth(bool),
    Missing,
    Call(Function, Vec<Node>),
}

impl Node {
    const fn new(what: What, range: Range<usize>) -> Self {
        Self {
            what,
            range,
            alone: false,
        }
    }
}

struct Reader<'a> {
    tokens: std::iter::Peekable<std::vec::IntoIter<Placed>>,
    columns: &'a [Column],
    language: Language,
    /// The end of the text.
    end: usize,
    depth: usize,
}

/// How strong a sign holds its parts together. `None` for a function with a word.
pub(super) const fn strength(function: Function) -> Option<u8> {
    match function {
        Function::Equal
        | Function::Different
        | Function::Less
        | Function::AtMost
        | Function::More
        | Function::AtLeast => Some(1),
        Function::Join => Some(2),
        Function::Add | Function::Subtract => Some(3),
        Function::Multiply | Function::Divide => Some(4),
        Function::Negate => Some(5),
        _ => None,
    }
}

/// True for the signs that take many parts: `a + b + c` is one sum.
pub(super) const fn is_chain(function: Function) -> bool {
    matches!(
        function,
        Function::Add | Function::Multiply | Function::Join
    )
}

pub(super) const fn truth(yes: bool, language: Language) -> &'static str {
    match (yes, language) {
        (true, Language::English) => "TRUE",
        (false, Language::English) => "FALSE",
        (true, Language::Spanish) => "VERDADERO",
        (false, Language::Spanish) => "FALSO",
    }
}

const LANGUAGES: [Language; 2] = [Language::English, Language::Spanish];

/// The function with a word. The words of the other language are known too, because people copy formulas.
fn function(word: &str, language: Language) -> Option<Function> {
    let word = plain(word);
    let find = |language| {
        let is = |function: &&Function| plain(function.word(language)) == word;
        Function::ALL.iter().find(is).copied()
    };
    find(language).or_else(|| LANGUAGES.into_iter().find_map(find))
}

impl Reader<'_> {
    fn next_is(&mut self, token: &Token) -> Option<Range<usize>> {
        self.tokens
            .next_if(|(next, _)| next == token)
            .map(|(_, range)| range)
    }

    /// Goes into a part of a part. Brackets inside of brackets could fill the memory otherwise.
    fn inside<T>(
        &mut self,
        range: Range<usize>,
        read: impl FnOnce(&mut Self) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        if self.depth == DEPTH {
            return Err(fault(range, Why::TooLarge));
        }
        self.depth += 1;
        let found = read(self);
        self.depth -= 1;
        found
    }

    /// Reads signs that are at least this strong.
    fn signs(&mut self, least: u8) -> Result<Node, Fault> {
        let mut left = self.value()?;
        loop {
            let next = self.tokens.next_if(
                |(token, _)| matches!(token, Token::Sign(sign) if strength(*sign) >= Some(least)),
            );
            let Some((Token::Sign(sign), _)) = next else {
                return Ok(left);
            };
            let right = self.signs(strength(sign).unwrap_or(least) + 1)?;
            left = join(sign, left, right);
        }
    }

    fn value(&mut self) -> Result<Node, Fault> {
        let end = self.end;
        let missing = |place: usize| fault(place..place, Why::Missing);
        let (token, range) = self.tokens.next().ok_or_else(|| missing(end))?;
        let start = range.start;
        let mut node = match token {
            Token::Number(digits) => {
                if kinds::read(&digits).is_none() {
                    return Err(fault(range, Why::Digits));
                }
                Node::new(What::Number(digits), range)
            }
            Token::Text(text) if text.is_empty() => Node::new(What::Missing, range),
            Token::Text(text) => Node::new(What::Text(text), range),
            Token::Column(name) => Node::new(What::Column(self.column(&name, &range)?), range),
            Token::Word(word) => self.word(&word, range)?,
            Token::Sign(Function::Add) => self.inside(range, Self::value)?,
            Token::Sign(Function::Subtract) => {
                let of = self.inside(range, Self::value)?;
                let range = start..of.range.end;
                match of.what {
                    // `-5` is one number.
                    What::Number(digits) if !digits.starts_with('-') => {
                        Node::new(What::Number(format!("-{digits}")), range)
                    }
                    _ => Node::new(What::Call(Function::Negate, vec![of]), range),
                }
            }
            Token::Open => {
                let mut inner = self.inside(range.clone(), |reader| reader.signs(1))?;
                let Some(close) = self.next_is(&Token::Close) else {
                    return Err(self.not_closed(range));
                };
                inner.range = start..close.end;
                inner.alone = true;
                inner
            }
            Token::Sign(_) | Token::Close | Token::Comma | Token::Percent => {
                return Err(missing(start));
            }
        };
        if let Some(percent) = self.next_is(&Token::Percent) {
            let What::Number(digits) = &node.what else {
                return Err(fault(percent, Why::Unexpected));
            };
            let hundredth = Number::read(digits)
                .zip(kinds::read(digits))
                .and_then(|(number, (_, scale))| {
                    let part = number.over(Number::whole(100)).ok()?;
                    part.text(scale + 2)
                })
                .filter(|digits| kinds::read(digits).is_some())
                .ok_or_else(|| fault(node.range.clone(), Why::Digits))?;
            node = Node::new(What::Number(hundredth), start..percent.end);
        }
        Ok(node)
    }

    /// A bracket without its partner, or the thing that stands where the partner must be.
    fn not_closed(&mut self, open: Range<usize>) -> Fault {
        match self.tokens.peek() {
            None => fault(open, Why::Open),
            Some((Token::Comma, range)) => fault(range.clone(), Why::Comma),
            Some((_, range)) => fault(range.clone(), Why::Unexpected),
        }
    }

    fn word(&mut self, word: &str, range: Range<usize>) -> Result<Node, Fault> {
        let Some(open) = self.next_is(&Token::Open) else {
            for yes in [true, false] {
                let is = |language| plain(truth(yes, language)) == plain(word);
                if LANGUAGES.into_iter().any(is) {
                    return Ok(Node::new(What::Truth(yes), range));
                }
            }
            return Ok(Node::new(What::Column(self.column(word, &range)?), range));
        };
        let function = function(word, self.language)
            .ok_or_else(|| fault(range.clone(), Why::UnknownFunction))?;
        let (parts, end) = self.inside(range.clone(), |reader| reader.parts(open))?;
        Ok(Node::new(What::Call(function, parts), range.start..end))
    }

    /// The parts of a function, after its bracket.
    fn parts(&mut self, open: Range<usize>) -> Result<(Vec<Node>, usize), Fault> {
        let mut parts = Vec::new();
        if let Some(close) = self.next_is(&Token::Close) {
            return Ok((parts, close.end));
        }
        loop {
            parts.push(self.signs(1)?);
            if let Some(close) = self.next_is(&Token::Close) {
                return Ok((parts, close.end));
            }
            if self.next_is(&Token::Comma).is_none() {
                return Err(self.not_closed(open));
            }
        }
    }

    /// The column with a name: exactly, or without looking at case and accents when only one has it then.
    fn column(&self, name: &str, range: &Range<usize>) -> Result<ColumnId, Fault> {
        if let Some(column) = self.columns.iter().find(|column| column.name == name) {
            return Ok(column.id);
        }
        let name = plain(name);
        let mut alike = self
            .columns
            .iter()
            .filter(|column| plain(&column.name) == name);
        match (alike.next(), alike.next()) {
            (Some(column), None) => Ok(column.id),
            (None, _) => Err(fault(range.clone(), Why::UnknownColumn)),
            _ => Err(fault(range.clone(), Why::Unclear)),
        }
    }
}

fn join(sign: Function, left: Node, right: Node) -> Node {
    let range = left.range.start..right.range.end;
    // A comparison with nothing asks if the value is missing.
    if matches!(sign, Function::Equal | Function::Different) {
        let of = match (&left.what, &right.what) {
            (_, What::Missing) => Some(left.clone()),
            (What::Missing, _) => Some(right.clone()),
            _ => None,
        };
        if let Some(of) = of {
            let blank = Node::new(What::Call(Function::IsBlank, vec![of]), range.clone());
            return match sign {
                Function::Equal => blank,
                _ => Node::new(What::Call(Function::Not, vec![blank]), range),
            };
        }
    }
    let parts = match left {
        Node {
            what: What::Call(function, mut parts),
            alone: false,
            ..
        } if function == sign && is_chain(sign) => {
            parts.push(right);
            parts
        }
        left => vec![left, right],
    };
    Node::new(What::Call(sign, parts), range)
}

/// Makes the tree, and remembers the place of each part in the order of [`Formula::visit`].
fn tree(
    node: Node,
    compared: bool,
    places: &mut Vec<Range<usize>>,
    keep: &mut impl FnMut(String) -> ValueId,
) -> Formula {
    places.push(node.range);
    match node.what {
        What::Column(column) => Formula::Column { column },
        // What a value is compared with can be the salary of one person.
        What::Number(digits) if compared => {
            let decimals = digits.split_once('.').map_or(0, |(_, part)| part.len());
            Formula::Value {
                value: keep(digits),
                kind: Literal::Number,
                // Too many of them do not fit any type, also when the number does not fit here.
                scale: u8::try_from(decimals).unwrap_or(u8::MAX),
            }
        }
        What::Number(digits) => Formula::Number { digits },
        What::Text(text) => Formula::Value {
            value: keep(text),
            kind: Literal::Text,
            scale: 0,
        },
        What::Truth(yes) => Formula::Truth { yes },
        What::Missing => Formula::Missing {},
        What::Call(function, parts) => {
            let compared = compared || strength(function) == Some(1);
            let of = parts
                .into_iter()
                .map(|part| tree(part, compared, places, keep))
                .collect();
            Formula::Call { function, of }
        }
    }
}

/// Reads a formula and checks its types. `keep` gets each private value and gives its id.
///
/// # Errors
///
/// The first thing that is wrong, with its place in the text.
pub fn parse(
    text: &str,
    columns: &[Column],
    language: Language,
    keep: &mut impl FnMut(String) -> ValueId,
) -> Result<Formula, Fault> {
    if text.len() > limits::TEXT {
        return Err(fault(0..text.len(), Why::TooLarge));
    }
    let mut tokens = tokens(text)?;
    // People start with `=`, as in a spreadsheet.
    if matches!(tokens.first(), Some((Token::Sign(Function::Equal), _))) {
        tokens.remove(0);
    }
    if tokens.is_empty() {
        return Err(fault(0..text.len(), Why::Empty));
    }
    if tokens.len() > PARTS * 2 {
        return Err(fault(0..text.len(), Why::TooLarge));
    }
    let mut reader = Reader {
        tokens: tokens.into_iter().peekable(),
        columns,
        language,
        end: text.trim_end().len(),
        depth: 0,
    };
    let node = reader.signs(1)?;
    if let Some((token, range)) = reader.tokens.next() {
        let why = match token {
            Token::Comma => Why::Comma,
            _ => Why::Unexpected,
        };
        return Err(fault(range, why));
    }
    let mut places = Vec::new();
    // A person writes the values again when something is wrong, so nothing is kept before the types are good.
    let mut texts = Vec::new();
    let mut formula = tree(node, false, &mut places, &mut |text| {
        texts.push(text);
        ValueId(0)
    });
    let kind = |id| {
        columns
            .iter()
            .find(|column| column.id == id)
            .map(|column| column.kind)
    };
    kinds::check(&formula, &kind).map_err(|found| {
        let range = places.get(found.part).cloned();
        fault(range.unwrap_or(0..text.len()), found.why)
    })?;
    let mut texts = texts.into_iter();
    give(&mut formula, &mut || texts.next().map(&mut *keep));
    Ok(formula)
}

/// Gives each private value its id, in the order of the tree.
fn give(formula: &mut Formula, next: &mut impl FnMut() -> Option<ValueId>) {
    match formula {
        Formula::Value { value, .. } => {
            if let Some(id) = next() {
                *value = id;
            }
        }
        Formula::Call { of, .. } => {
            for part in of {
                give(part, next);
            }
        }
        _ => {}
    }
}
