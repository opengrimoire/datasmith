//! Recognizing an identifier by its shape and its check digits.

use ds_model::checks;
use ds_recipe::about::Identifier;
use std::net::IpAddr;

/// How sure a shape is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Strength {
    /// Other things have this shape too, so the name of the column must say it.
    Weak,
    /// Hardly anything else has this shape.
    Strong,
}

/// The kind of identifier that a value looks like.
#[must_use]
pub fn shape(value: &str) -> Option<(Identifier, Strength)> {
    use Strength::{Strong, Weak};
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    // A code with a wrong check digit is still the code of somebody, except for one that only has digits.
    match checks::check(value) {
        Some((checks::Identifier::Curp, _)) => return Some((Identifier::Curp, Strong)),
        Some((checks::Identifier::Rfc, _)) => return Some((Identifier::Rfc, Strong)),
        Some((checks::Identifier::Clabe, true)) => return Some((Identifier::Clabe, Strong)),
        _ => {}
    }
    if is_email(value) {
        return Some((Identifier::Email, Strong));
    }
    if value.parse::<IpAddr>().is_ok() {
        return Some((Identifier::Ip, Strong));
    }
    if is_point(value) {
        return Some((Identifier::Coordinates, Strong));
    }
    if is_iban(value) {
        return Some((Identifier::Iban, Strong));
    }
    let digits = digits(value);
    let is_number = value
        .chars()
        .all(|letter| letter.is_ascii_digit() || matches!(letter, ' ' | '-'));
    if is_number && is_card(&digits) {
        return Some((Identifier::Card, Strong));
    }
    if digits.len() == value.len() && digits.len() == 11 && is_luhn(&digits) {
        return Some((Identifier::Nss, Weak));
    }
    phone(value).map(|strength| (Identifier::Phone, strength))
}

/// Only the digits of a text.
#[must_use]
pub fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// True when a text has an email, a phone or a known code somewhere inside.
#[must_use]
pub fn has_inside(text: &str) -> bool {
    let is_end = |letter: char| {
        letter.is_whitespace() || matches!(letter, ',' | ';' | ':' | '(' | ')' | '<' | '>')
    };
    let mut parts = text.split(is_end).map(|part| part.trim_end_matches('.'));
    let is_known =
        |part: &str| matches!(shape(part), Some((_, Strength::Strong))) || is_ten_digits(part);
    parts.any(is_known)
}

fn is_ten_digits(part: &str) -> bool {
    part.len() == 10 && part.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_email(value: &str) -> bool {
    let Some((person, domain)) = value.split_once('@') else {
        return false;
    };
    let is_plain = |text: &str| {
        !text.is_empty()
            && !text.starts_with('.')
            && !text.ends_with('.')
            && !text.contains("..")
            && !text.contains(|letter: char| letter.is_whitespace() || letter == '@')
    };
    is_plain(person)
        && is_plain(domain)
        && domain.rsplit_once('.').is_some_and(|(_, end)| {
            end.chars().count() >= 2 && end.chars().all(char::is_alphabetic)
        })
}

/// The rule of Luhn: each second digit from the end counts double.
fn is_luhn(digits: &str) -> bool {
    let numbers = digits.chars().rev().filter_map(|digit| digit.to_digit(10));
    let sum: u32 = numbers
        .enumerate()
        .map(|(place, digit)| match (place % 2, digit) {
            (0, digit) => digit,
            (_, digit) if digit > 4 => digit * 2 - 9,
            (_, digit) => digit * 2,
        })
        .sum();
    sum > 0 && sum.is_multiple_of(10)
}

fn is_card(digits: &str) -> bool {
    (14..=16).contains(&digits.len())
        && digits.starts_with(['2', '3', '4', '5', '6'])
        && is_luhn(digits)
}

fn is_iban(value: &str) -> bool {
    let letters: Vec<char> = value
        .chars()
        .filter(|&letter| letter != ' ')
        .map(|letter| letter.to_ascii_uppercase())
        .collect();
    let (Some(country), Some(check), Some(account)) =
        (letters.get(..2), letters.get(2..4), letters.get(4..))
    else {
        return false;
    };
    if !(11..=30).contains(&account.len())
        || !country.iter().all(char::is_ascii_alphabetic)
        || !check.iter().all(char::is_ascii_digit)
        || !account.iter().all(char::is_ascii_alphanumeric)
    {
        return false;
    }
    let numbers = account.iter().chain(country).chain(check);
    let numbers = numbers.filter_map(|letter| letter.to_digit(36));
    let rest = numbers.fold(0, |rest, number| {
        let place = if number < 10 { 10 } else { 100 };
        (rest * place + number) % 97
    });
    rest == 1
}

/// Ten digits alone can be anything. With the signs that people write in phones they are one.
fn phone(value: &str) -> Option<Strength> {
    let is_sign = |letter: char| matches!(letter, ' ' | '-' | '.' | '(' | ')' | '+');
    if !value
        .chars()
        .all(|letter| letter.is_ascii_digit() || is_sign(letter))
    {
        return None;
    }
    let count = digits(value).len();
    let groups = value.split(is_sign).filter(|part| !part.is_empty()).count();
    let is_marked = value.starts_with('+') || (value.contains('(') && value.contains(')'));
    match count {
        10..=15 if is_marked => Some(Strength::Strong),
        10 if (2..=5).contains(&groups) && !value.contains('.') => Some(Strength::Strong),
        10 | 12 | 13 => Some(Strength::Weak),
        _ => None,
    }
}

/// True for a latitude and a longitude in one text.
fn is_point(value: &str) -> bool {
    let value = value.trim_start_matches('(').trim_end_matches(')');
    let Some((north, east)) = value.split_once(',') else {
        return false;
    };
    let is_degree = |text: &str, most: f64| {
        let text = text.trim();
        text.split_once('.')
            .is_some_and(|(_, after)| after.len() >= 3)
            && text.parse::<f64>().is_ok_and(|degree| degree.abs() <= most)
    };
    is_degree(north, 90.0) && is_degree(east, 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strong(value: &str) -> Option<Identifier> {
        shape(value).and_then(|(kind, strength)| (strength == Strength::Strong).then_some(kind))
    }

    #[test]
    fn check_digits_say_which_number_it_is() {
        assert_eq!(strong("032180000118359719"), Some(Identifier::Clabe));
        assert_eq!(strong("032180000118359718"), None);
        assert_eq!(strong("4111 1111 1111 1111"), Some(Identifier::Card));
        assert_eq!(strong("4111111111111112"), None);
        assert_eq!(
            strong("GB82 WEST 1234 5698 7654 32"),
            Some(Identifier::Iban)
        );
        assert_eq!(strong("GB82 WEST 1234 5698 7654 33"), None);
    }

    #[test]
    fn a_code_of_a_person_is_found_also_with_a_wrong_check_digit() {
        assert_eq!(strong("HEGG560427MVZRRL04"), Some(Identifier::Curp));
        assert_eq!(strong("HEGG560427MVZRRL05"), Some(Identifier::Curp));
        assert_eq!(strong("xaxx010101000"), Some(Identifier::Rfc));
        assert_eq!(strong("XAXX011301000"), None, "month 13");
    }

    #[test]
    fn a_shape_that_nothing_else_has_is_enough() {
        assert_eq!(strong("ana.lopez@example.org"), Some(Identifier::Email));
        assert_eq!(strong("ana lopez@example.org"), None);
        assert_eq!(strong("+52 55 1234 5678"), Some(Identifier::Phone));
        assert_eq!(strong("(33) 1234-5678"), Some(Identifier::Phone));
        assert_eq!(strong("55 1234 5678"), Some(Identifier::Phone));
        assert_eq!(strong("192.168.0.12"), Some(Identifier::Ip));
        assert_eq!(strong("19.4326, -99.1332"), Some(Identifier::Coordinates));
    }

    #[test]
    fn a_plain_number_needs_the_name_of_its_column() {
        assert_eq!(
            shape("5512345678"),
            Some((Identifier::Phone, Strength::Weak))
        );
        for text in [
            "12345",
            "2026-03-14 10:22",
            "2026-03-14",
            "1,250.00",
            "",
            "Pedro",
        ] {
            assert_eq!(shape(text), None, "{text}");
        }
    }

    #[test]
    fn an_identifier_inside_a_text_is_seen() {
        assert!(has_inside("Call her at 5512345678."));
        assert!(has_inside("wrote from ana@example.org, no answer"));
        assert!(!has_inside("Paid 2 of 3, on 2026-03-14"));
    }
}
