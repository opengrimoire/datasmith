//! Comparing words without their case, accents and spaces.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// True for spaces, and for characters that take no place but are not seen either.
#[must_use]
pub fn is_space(letter: char) -> bool {
    letter.is_whitespace() || is_hidden(letter)
}

/// True for characters that nobody sees, such as a zero width space or a soft hyphen.
#[must_use]
pub const fn is_hidden(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
    ) || (letter.is_ascii_control() && !matches!(letter, '\t' | '\n' | '\r'))
}

/// The text without the spaces and hidden characters at its ends. Two values that look equal are equal.
#[must_use]
pub fn trimmed(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// True when a person sees nothing.
#[must_use]
pub fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

/// Small letters without accents, with one space between words: `"  Teléfono  MÓVIL "` gives `telefono movil`.
#[must_use]
pub fn plain(text: &str) -> String {
    // Most values have no accents, and there are millions of them.
    if text.is_ascii() {
        return with_single_spaces(text.chars().map(|letter| letter.to_ascii_lowercase()));
    }
    with_single_spaces(
        text.nfkd()
            .filter(|&letter| !is_combining_mark(letter))
            .flat_map(char::to_lowercase),
    )
}

fn with_single_spaces(letters: impl Iterator<Item = char>) -> String {
    let mut result = String::with_capacity(letters.size_hint().0);
    for letter in letters {
        if !letter.is_whitespace() {
            result.push(letter);
        } else if !result.is_empty() && !result.ends_with(' ') {
            result.push(' ');
        }
    }
    result.truncate(result.trim_end().len());
    result
}

/// The words of a name, for example `["no", "empleado"]` for `No. empleado`, and `["order", "id"]` for `OrderID`.
#[must_use]
pub fn words(name: &str) -> Vec<String> {
    let mut separated = String::with_capacity(name.len() + 4);
    // An accent that is a character of its own would look like a space.
    let letters: Vec<char> = name.nfc().collect();
    for (place, &letter) in letters.iter().enumerate() {
        let before = place.checked_sub(1).and_then(|place| letters.get(place));
        let next = letters.get(place + 1);
        let starts = letter.is_uppercase()
            && before.is_some_and(|before| {
                before.is_lowercase()
                    || (before.is_uppercase() && next.is_some_and(|next| next.is_lowercase()))
            });
        if starts {
            separated.push(' ');
        }
        separated.push(if letter.is_alphanumeric() {
            letter
        } else {
            ' '
        });
    }
    plain(&separated)
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{plain, words};

    #[test]
    fn plain_text_has_no_case_accents_or_extra_spaces() {
        assert_eq!(plain("  Teléfono\u{a0} MÓVIL "), "telefono movil");
        assert_eq!(plain("AÑO"), "ano");
        assert_eq!(plain("  Total \t\r\n GENERAL "), "total general");
    }

    #[test]
    fn names_have_words() {
        assert_eq!(words("No. empleado"), ["no", "empleado"]);
        assert_eq!(words("OrderID"), ["order", "id"]);
        assert_eq!(words("Tele\u{301}fono móvil"), ["telefono", "movil"]);
        assert_eq!(
            words("CLABEInterbancaria_2"),
            ["clabe", "interbancaria", "2"]
        );
    }
}
