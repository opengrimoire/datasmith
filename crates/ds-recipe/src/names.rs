//! Names of projects, tables and columns: what a person can see completely.

use std::collections::HashSet;

/// Longest name, in letters.
pub const LONGEST: usize = crate::check::limits::NAME;

/// Letters that change what a person sees without being seen.
const fn is_hidden(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// True for a name that a person can see completely.
#[must_use]
pub fn is_good(name: &str) -> bool {
    let is_bad = |letter: char| letter.is_control() || is_hidden(letter);
    !name.trim().is_empty() && name.chars().count() <= LONGEST && !name.contains(is_bad)
}

/// Makes names from headers and file names, each one different from the others.
#[derive(Clone, Debug, Default)]
pub struct Names {
    used: HashSet<String>,
}

impl Names {
    /// Takes a name that is already there.
    pub fn take(&mut self, name: &str) {
        self.used.insert(name.to_lowercase());
    }

    /// Makes a good name from a text. An empty text becomes a number, and a repeated one gets a number.
    pub fn make(&mut self, text: &str) -> String {
        let clean: String = text
            .chars()
            .filter(|letter| !is_hidden(*letter))
            .map(|letter| if letter.is_control() { ' ' } else { letter })
            .collect();
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut name: String = clean.chars().take(LONGEST).collect();
        let mut number = 1_u32;
        while name.trim().is_empty() || self.used.contains(&name.to_lowercase()) {
            number += 1;
            let end = if clean.is_empty() {
                (number - 1).to_string()
            } else {
                format!(" {number}")
            };
            let start = LONGEST - end.len();
            name = clean.chars().take(start).chain(end.chars()).collect();
        }
        self.take(&name);
        name
    }
}

#[cfg(test)]
mod tests {
    use super::{LONGEST, Names, is_good};

    #[test]
    fn every_text_becomes_a_good_name_that_is_new() {
        let long = "ñ".repeat(LONGEST + 5);
        let texts = [
            "Fecha\nde venta",
            "fecha de venta",
            "",
            " \u{200b} ",
            &long,
            &long,
            "FECHA DE VENTA 2",
        ];
        let mut names = Names::default();
        let made: Vec<String> = texts.iter().map(|text| names.make(text)).collect();
        assert_eq!(made[..4], ["Fecha de venta", "fecha de venta 2", "1", "2"]);
        assert_eq!(made[6], "FECHA DE VENTA 2 2");
        assert!(made.iter().all(|name| is_good(name)));
        assert_ne!(made[4], made[5]);
    }
}
