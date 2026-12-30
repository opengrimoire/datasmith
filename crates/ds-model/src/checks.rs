//! Identifiers with a known form and check digits.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// An identifier that can prove that it is well written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Identifier {
    /// Mexican population code, 18 characters.
    Curp,
    /// Mexican tax code, 12 or 13 characters.
    Rfc,
    /// Mexican bank account, 18 digits.
    Clabe,
}

/// Says if a value has the form of an identifier, and if its check digit is right.
#[must_use]
pub fn check(text: &str) -> Option<(Identifier, bool)> {
    let text = text.trim();
    if !text.is_ascii() {
        // Only the letter Ñ is possible outside ASCII, in an RFC or a CURP.
        let normal = text.to_uppercase();
        return normal
            .contains('Ñ')
            .then(|| check_letters(&normal))
            .flatten();
    }
    match text.len() {
        18 if text.bytes().all(|byte| byte.is_ascii_digit()) => {
            Some((Identifier::Clabe, clabe(text)))
        }
        12 | 13 | 18 => check_letters(&text.to_uppercase()),
        _ => None,
    }
}

fn check_letters(text: &str) -> Option<(Identifier, bool)> {
    let letters: Vec<char> = text.chars().collect();
    let is_letter = |letter: &char| letter.is_ascii_uppercase() || matches!(letter, 'Ñ' | '&');
    let digits =
        |part: Option<&[char]>| part.is_some_and(|part| part.iter().all(char::is_ascii_digit));
    let start = |count: usize| {
        letters
            .get(..count)
            .is_some_and(|part| part.iter().all(is_letter))
            && digits(letters.get(count..count + 6))
            && real_day(letters.get(count + 2..count + 6))
    };
    match letters.len() {
        18 => {
            let form = start(4)
                && letters
                    .get(10)
                    .is_some_and(|sex| matches!(sex, 'H' | 'M' | 'X'))
                && letters
                    .get(11..16)
                    .is_some_and(|part| part.iter().all(is_letter))
                && letters.get(17).is_some_and(char::is_ascii_digit);
            form.then(|| (Identifier::Curp, curp(&letters)))
        }
        12 if start(3) => Some((Identifier::Rfc, rfc(&letters))),
        13 if start(4) => Some((Identifier::Rfc, rfc(&letters))),
        _ => None,
    }
}

/// The month and the day of an RFC or a CURP.
fn real_day(part: Option<&[char]>) -> bool {
    let number = |place: usize| -> u32 {
        let digit = |place: usize| {
            part.and_then(|part| part.get(place))
                .and_then(|digit| digit.to_digit(10))
        };
        digit(place).unwrap_or(0) * 10 + digit(place + 1).unwrap_or(0)
    };
    (1..=12).contains(&number(0)) && (1..=31).contains(&number(2))
}

fn curp(letters: &[char]) -> bool {
    static VALUES: LazyLock<Vec<char>> =
        LazyLock::new(|| "0123456789ABCDEFGHIJKLMNÑOPQRSTUVWXYZ".chars().collect());
    let mut sum = 0;
    for (place, letter) in letters.iter().take(17).enumerate() {
        let Some(value) = VALUES.iter().position(|other| other == letter) else {
            return false;
        };
        sum += value * (18 - place);
    }
    letters
        .last()
        .and_then(|digit| digit.to_digit(10))
        .is_some_and(|digit| (10 - sum % 10) % 10 == digit as usize)
}

/// Codes for sales without a customer, and for customers of another country. Their last digit is not a check digit.
const GENERAL: [&str; 2] = ["XAXX010101000", "XEXX010101000"];

fn rfc(letters: &[char]) -> bool {
    if GENERAL
        .iter()
        .any(|code| code.chars().eq(letters.iter().copied()))
    {
        return true;
    }
    static VALUES: LazyLock<Vec<char>> =
        LazyLock::new(|| "0123456789ABCDEFGHIJKLMN&OPQRSTUVWXYZ Ñ".chars().collect());
    // The code of an organization has 12 characters, and counts with a space before it.
    let missing = 13 - letters.len();
    let mut sum = if missing == 1 { 37 * 13 } else { 0 };
    for (place, letter) in letters.iter().take(letters.len() - 1).enumerate() {
        let Some(value) = VALUES.iter().position(|other| other == letter) else {
            return false;
        };
        sum += value * (13 - missing - place);
    }
    let right = match 11 - sum % 11 {
        11 => '0',
        10 => 'A',
        digit => char::from_digit(u32::try_from(digit).unwrap_or(0), 10).unwrap_or('0'),
    };
    letters.last() == Some(&right)
}

fn clabe(text: &str) -> bool {
    let digits: Vec<u32> = text
        .chars()
        .filter_map(|digit| digit.to_digit(10))
        .collect();
    let sum: u32 = digits
        .iter()
        .take(17)
        .zip([3, 7, 1].into_iter().cycle())
        .map(|(digit, weight)| digit * weight % 10)
        .sum();
    digits.last() == Some(&((10 - sum % 10) % 10))
}

/// True for a text with letters that were destroyed before the file came here: `Jos\u{fffd}`, `JosÃ©` or `P?rez`.
#[must_use]
pub fn is_broken_text(text: &str) -> bool {
    if text.contains('\u{fffd}') || text.contains("â€") {
        return true;
    }
    if !text.contains(['Ã', 'Â', '?']) {
        return false;
    }
    let letters: Vec<char> = text.chars().collect();
    let wrong_pair = letters.windows(2).any(|pair| {
        matches!(
            pair,
            ['Ã' | 'Â', '\u{80}'..='\u{bf}' | 'š' | '‘' | '“' | '‰']
        )
    });
    let is_address = text.contains("://") || text.contains('=');
    let question_mark = !is_address
        && letters.windows(3).any(|part| matches!(part, [before, '?', after] if before.is_alphabetic() && after.is_lowercase()));
    wrong_pair || question_mark
}

/// True for a number of more than 15 digits that only has zeros after them. A spreadsheet keeps 15 digits.
#[must_use]
pub fn is_rounded(text: &str) -> bool {
    text.len() > 15
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && text.bytes().skip(15).all(|byte| byte == b'0')
}

#[cfg(test)]
mod tests {
    use super::{Identifier, check, is_broken_text, is_rounded};

    #[test]
    fn damage_of_other_programs_is_seen() {
        for text in [
            "Jos\u{fffd}",
            "JosÃ© PÃ©rez",
            "MarÃ\u{ad}a",
            "Ana Mu?oz",
            "itâ€™s",
        ] {
            assert!(is_broken_text(text), "{text}");
        }
        for text in [
            "José",
            "SÃO PAULO",
            "¿Qué?",
            "Is it? Yes",
            "http://a.mx/b?c=d",
        ] {
            assert!(!is_broken_text(text), "{text}");
        }
        assert!(is_rounded("123456789012345000") && !is_rounded("123456789012345678"));
    }

    #[test]
    fn known_examples_are_right() {
        // Examples of the public documentation, and the code for sales without a customer.
        assert_eq!(check("GODE561231GR8"), Some((Identifier::Rfc, true)));
        assert_eq!(check("XAXX010101000"), Some((Identifier::Rfc, true)));
        assert_eq!(check("032180000118359719"), Some((Identifier::Clabe, true)));
        assert_eq!(check("HEGG560427MVZRRL04"), Some((Identifier::Curp, true)));
    }

    #[test]
    fn a_changed_character_is_seen() {
        assert_eq!(
            check("032180000118359718"),
            Some((Identifier::Clabe, false))
        );
        assert_eq!(check("HEGG560427MVZRRL05"), Some((Identifier::Curp, false)));
        assert_eq!(check("HEGG561327MVZRRL04"), None);
        assert_eq!(check("Pedro Paramo"), None);
    }
}
