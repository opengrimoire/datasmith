//! Numbers as people write them.
//!
//! A number stays text with digits and a point until it is an exact decimal of the database. It never becomes a
//! binary float.

use serde::{Deserialize, Serialize};

/// The sign between the whole part and the decimals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mark {
    /// `1,234.56`
    #[default]
    Point,
    /// `1.234,56`
    Comma,
}

impl Mark {
    /// The letter.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::Point => '.',
            Self::Comma => ',',
        }
    }

    /// The other mark, which can group thousands.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Point => Self::Comma,
            Self::Comma => Self::Point,
        }
    }
}

/// A text that looks like a number, without its sign and its currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written<'a> {
    /// True below zero: `-5`, `5-` and `(5)`.
    pub negative: bool,
    /// The currency, such as `$`, `€` or `MXN`.
    pub currency: Option<&'a str>,
    /// True for a percentage, such as `15%`. Its value is a hundredth: `0.15`, as in a spreadsheet.
    pub percent: bool,
    /// Digits and marks, such as `1.234,56`.
    pub body: &'a str,
}

/// Codes of currencies that can stand beside a number. Others are ordinary text.
const CURRENCIES: [&str; 22] = [
    "MXN", "USD", "EUR", "GBP", "CAD", "ARS", "CLP", "COP", "PEN", "BRL", "UYU", "BOB", "PYG",
    "CRC", "GTQ", "CHF", "JPY", "CNY", "INR", "AUD", "M.N.", "US",
];

const SYMBOLS: [char; 7] = ['$', '€', '£', '¥', '₡', '₲', '₹'];

const fn is_gap(letter: char) -> bool {
    matches!(letter, ' ' | '\u{a0}' | '\u{202f}' | '\u{2009}')
}

/// Takes the sign and the currency away. `None` when the rest is not made of digits and marks.
#[must_use]
pub fn written(text: &str) -> Option<Written<'_>> {
    if !text.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // Most numbers only have digits and marks, so there is nothing to take away.
    if text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b','))
    {
        return Some(Written {
            negative: false,
            currency: None,
            percent: false,
            body: text,
        });
    }
    let mut rest = text.trim_matches(is_gap);
    let mut negative = false;
    if let Some(inner) = rest
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        negative = true;
        rest = inner.trim_matches(is_gap);
    }
    let mut percent = false;
    let mut currency = None;
    // The sign can stand before or after the currency: `-$5`, `$-5`, `$ 5-`.
    for _ in 0..4 {
        let sign = ['-', '\u{2212}'];
        if let Some(inner) = rest.strip_prefix(sign).or_else(|| rest.strip_suffix(sign)) {
            if negative {
                return None;
            }
            negative = true;
            rest = inner.trim_matches(is_gap);
        } else if let Some(inner) = rest.strip_suffix('%') {
            if percent {
                return None;
            }
            percent = true;
            rest = inner.trim_matches(is_gap);
        } else if let Some(inner) = rest.strip_prefix('+') {
            rest = inner;
        } else if let Some((found, inner)) = currency_of(rest) {
            // `US$` and `$ 5 MXN` have two parts. The code says more than the symbol.
            if currency.is_none() || found.len() > 1 {
                currency = Some(found);
            }
            rest = inner.trim_matches(is_gap);
        } else {
            break;
        }
    }
    let digits = rest.bytes().filter(u8::is_ascii_digit).count();
    let known = rest.chars().all(|letter| {
        letter.is_ascii_digit() || matches!(letter, '.' | ',' | '\'') || is_gap(letter)
    });
    (digits > 0 && known && !(percent && currency.is_some())).then_some(Written {
        negative,
        currency,
        percent,
        body: rest,
    })
}

fn currency_of(text: &str) -> Option<(&str, &str)> {
    let (first, last) = (*text.as_bytes().first()?, *text.as_bytes().last()?);
    // This runs for every value of a file, so the letters at the ends decide first what is worth a search.
    let can_be_symbol = |byte: u8| byte == b'$' || !byte.is_ascii();
    if can_be_symbol(first) || can_be_symbol(last) {
        for symbol in SYMBOLS {
            if let Some(rest) = text.strip_prefix(symbol) {
                return Some((text.get(..symbol.len_utf8())?, rest));
            }
            if let Some(rest) = text.strip_suffix(symbol) {
                return Some((text.get(rest.len()..)?, rest));
            }
        }
    }
    CURRENCIES.iter().find_map(|code| {
        let code_ends = (code.as_bytes().first()?, code.as_bytes().last()?);
        if !first.eq_ignore_ascii_case(code_ends.0) && !last.eq_ignore_ascii_case(code_ends.1) {
            return None;
        }
        let start = text
            .get(..code.len())
            .filter(|start| start.eq_ignore_ascii_case(code));
        if let Some(start) = start {
            return Some((start, text.get(code.len()..)?));
        }
        let place = text.len().checked_sub(code.len())?;
        let end = text
            .get(place..)
            .filter(|end| end.eq_ignore_ascii_case(code))?;
        Some((end, text.get(..place)?))
    })
}

/// Which marks a number allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// The number of decimals with a decimal point, or `None` when the point cannot be the decimal mark.
    pub point: Option<usize>,
    /// The same for the comma.
    pub comma: Option<usize>,
}

impl Written<'_> {
    /// Finds which marks the number allows. Both are possible for `1.234`, and for `125`.
    #[must_use]
    pub fn allowed(&self) -> Allowed {
        let decimals = |mark| {
            self.digits(mark)
                .map(|digits| digits.split_once('.').map_or(0, |(_, end)| end.len()))
        };
        Allowed {
            point: decimals(Mark::Point),
            comma: decimals(Mark::Comma),
        }
    }

    /// The number with a point, without groups and without its sign, such as `1234.56`.
    #[must_use]
    pub fn digits(&self, mark: Mark) -> Option<String> {
        let (whole, end) = match self.body.split_once(mark.letter()) {
            Some((whole, end)) => (whole, Some(end)),
            None => (self.body, None),
        };
        let mut result = without_groups(whole, mark.other().letter())?;
        if let Some(end) = end {
            if end.is_empty() || !end.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            if result.is_empty() {
                result.push('0');
            }
            result.push('.');
            result.push_str(end);
        }
        (!result.is_empty()).then_some(result)
    }
}

/// True for whole numbers with a mark between them that are not one number, such as `1,3,5` or `1.2.3`.
#[must_use]
pub fn is_list(text: &str) -> bool {
    let marked = |mark: char| {
        let mut parts = 0;
        text.split(mark).all(|part| {
            parts += 1;
            !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
        }) && parts > 2
    };
    (marked(',') || marked('.'))
        && written(text).is_none_or(|written| {
            let allowed = written.allowed();
            allowed.point.is_none() && allowed.comma.is_none()
        })
}

/// Removes the marks between groups of three digits. Groups of another size are not a number.
fn without_groups(whole: &str, group: char) -> Option<String> {
    let is_group = |letter: char| letter == group || letter == '\'' || is_gap(letter);
    let Some(used) = whole.chars().find(|&letter| is_group(letter)) else {
        return whole
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| whole.to_owned());
    };
    let mut parts = whole.split(used);
    let first = parts.next()?;
    let good = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if first.is_empty() || first.len() > 3 || first.starts_with('0') || !good(first) {
        return None;
    }
    let mut result = first.to_owned();
    for part in parts {
        if part.len() != 3 || !good(part) {
            return None;
        }
        result.push_str(part);
    }
    Some(result)
}

/// Moves the point two places: `7.5` gives `0.075`.
fn hundredth(digits: &str) -> String {
    let (whole, end) = digits.split_once('.').unwrap_or((digits, ""));
    let whole = format!("{whole:0>3}");
    let (start, moved) = whole.split_at(whole.len() - 2);
    format!("{start}.{moved}{end}")
}

/// Turns a number into its canonical text: `(1.234,50)` with a comma gives `-1234.5`.
#[must_use]
pub fn convert(text: &str, mark: Mark) -> Option<String> {
    let written = written(text)?;
    let mut digits = written.digits(mark)?;
    if written.percent {
        digits = hundredth(&digits);
    }
    let (whole, end) = digits.split_once('.').unwrap_or((digits.as_str(), ""));
    let whole = match whole.trim_start_matches('0') {
        "" => "0",
        whole => whole,
    };
    let end = end.trim_end_matches('0');
    let mut result = String::with_capacity(digits.len() + 1);
    if written.negative && (whole != "0" || !end.is_empty()) {
        result.push('-');
    }
    result.push_str(whole);
    if !end.is_empty() {
        result.push('.');
        result.push_str(end);
    }
    Some(result)
}

/// True for a number whose digits a spreadsheet already lost, such as `1.23457E+15`.
#[must_use]
pub fn is_damaged(text: &str) -> bool {
    let Some((start, end)) = text
        .trim()
        .split_once("E+")
        .or_else(|| text.trim().split_once("e+"))
    else {
        return false;
    };
    let digits = start.bytes().filter(u8::is_ascii_digit).count();
    let known = start
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b',' | b'-'));
    known
        && digits > 0
        && end
            .parse::<usize>()
            .is_ok_and(|exponent| exponent + 1 > digits)
}

#[cfg(test)]
mod tests {
    use super::{Allowed, Mark, convert, is_damaged, written};

    fn point(text: &str) -> Option<String> {
        convert(text, Mark::Point)
    }

    #[test]
    fn numbers_have_one_text() {
        for (text, right) in [
            ("1,234.50", "1234.5"),
            ("$ 25,506.87", "25506.87"),
            ("($18,988.89)", "-18988.89"),
            ("-$5", "-5"),
            ("$-5.00", "-5"),
            ("12.00-", "-12"),
            ("US$ 1'234.5", "1234.5"),
            ("1 234 MXN", "1234"),
            ("usd 7", "7"),
            ("$ 5 m.n.", "5"),
            ("5€", "5"),
            ("€0.10", "0.1"),
            (".5", "0.5"),
            ("-0.00", "0"),
            ("7.5%", "0.075"),
            ("(1,250 %)", "-12.5"),
            ("0%", "0"),
            ("96.43235998258245", "96.43235998258245"),
        ] {
            assert_eq!(point(text).as_deref(), Some(right), "{text}");
        }
        assert_eq!(
            convert("1.234.567,8", Mark::Comma).as_deref(),
            Some("1234567.8")
        );
    }

    #[test]
    fn other_texts_are_not_numbers() {
        for text in [
            "",
            "-",
            "12-34",
            "1,23,456",
            "1.2.3",
            "0,123,456",
            "12a",
            "$",
            "1,3,5",
            "(5",
            "5%%",
            "$5%",
            "--5",
        ] {
            assert_eq!(point(text), None, "{text}");
        }
        assert_eq!(point("1.234,56"), None);
    }

    #[test]
    fn some_numbers_can_be_read_in_two_ways() {
        let allowed = |text: &str| written(text).map(|number| number.allowed()).unwrap();
        assert_eq!(
            allowed("1.234"),
            Allowed {
                point: Some(3),
                comma: Some(0)
            }
        );
        assert_eq!(
            allowed("0.234"),
            Allowed {
                point: Some(3),
                comma: None
            }
        );
        assert_eq!(
            allowed("1234.567"),
            Allowed {
                point: Some(3),
                comma: None
            }
        );
        assert_eq!(
            allowed("1,5"),
            Allowed {
                point: None,
                comma: Some(1)
            }
        );
    }

    #[test]
    fn lost_digits_are_seen() {
        assert!(is_damaged("1.23457E+15"));
        assert!(!is_damaged("1.5E+1"));
        assert!(!is_damaged("PE+12"));
    }
}
