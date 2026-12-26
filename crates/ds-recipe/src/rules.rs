//! What a rule asks of one value.
//!
//! A rule looks at the canonical text of a value, after its type. A cell without a value is not its subject.

use crate::check::{ColumnType, Found};
use crate::ids::ValueId;
use crate::private::{Private, Value, ValueKind};
use crate::recipe::Rule;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// A rule about one value, with its private values.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) enum Test {
    /// Not less than the first one and not more than the second one.
    Range {
        least: Option<String>,
        most: Option<String>,
        numbers: bool,
    },
    /// One of these.
    List(BTreeSet<String>),
    /// It has one of these shapes.
    Like(BTreeSet<String>),
    /// It is written like an email address.
    Email,
}

impl Test {
    /// The test of a rule. `None` for a rule that needs more than the value, or when its values are not there.
    pub(crate) fn of(rule: &Rule, found: &Found, private: &Private) -> Option<Self> {
        let text = |id: &ValueId| match private.values.get(id) {
            Some(Value::Text(text)) => Some(text.clone()),
            _ => None,
        };
        let texts = |id: &ValueId| match private.values.get(id) {
            Some(Value::Texts(texts)) => Some(texts.iter().cloned().collect()),
            _ => None,
        };
        match rule {
            Rule::Range {
                column,
                least,
                most,
            } => {
                let kind = found.get(column)?;
                let limit = |id: &Option<ValueId>| match id {
                    None => Some(None),
                    Some(id) => text(id).map(Some),
                };
                Some(Self::Range {
                    least: limit(least)?,
                    most: limit(most)?,
                    numbers: matches!(kind, ColumnType::Integer | ColumnType::Decimal { .. }),
                })
            }
            Rule::List { values, .. } => texts(values).map(Self::List),
            Rule::Like { shapes, .. } => texts(shapes).map(Self::Like),
            Rule::Email { .. } => Some(Self::Email),
            Rule::NotEmpty { .. } | Rule::Unique { .. } | Rule::Exists { .. } => None,
        }
    }

    /// True when the value is what the rule expects.
    pub(crate) fn holds(&self, text: &str) -> bool {
        match self {
            Self::Range {
                least,
                most,
                numbers,
            } => {
                let order = |limit: &String| {
                    if *numbers {
                        numbers_in_order(text, limit)
                    } else {
                        // The canonical texts of dates and times have the order of the calendar.
                        text.cmp(limit)
                    }
                };
                least.as_ref().is_none_or(|limit| order(limit).is_ge())
                    && most.as_ref().is_none_or(|limit| order(limit).is_le())
            }
            Self::List(values) => values.contains(text),
            Self::Like(shapes) => shapes.contains(&shape(text)),
            Self::Email => is_email(text),
        }
    }
}

/// The values that a rule needs.
pub(crate) fn values_of(rule: &Rule) -> Vec<(ValueId, ValueKind)> {
    match rule {
        Rule::Range { least, most, .. } => {
            let limits = least.iter().chain(most);
            limits.map(|limit| (*limit, ValueKind::Text)).collect()
        }
        Rule::List { values, .. } => vec![(*values, ValueKind::Texts)],
        Rule::Like { shapes, .. } => vec![(*shapes, ValueKind::Texts)],
        Rule::NotEmpty { .. } | Rule::Unique { .. } | Rule::Email { .. } | Rule::Exists { .. } => {
            Vec::new()
        }
    }
}

/// Which canonical number comes first. It looks at the digits, so no number is too large for it.
fn numbers_in_order(left: &str, right: &str) -> Ordering {
    let parts = |text: &str| -> (bool, String, String) {
        let digits = text.trim_start_matches('-');
        let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
        let whole = whole.trim_start_matches('0').to_owned();
        let part = part.trim_end_matches('0').to_owned();
        let is_zero = whole.is_empty() && part.is_empty();
        (text.starts_with('-') && !is_zero, whole, part)
    };
    let (left, right) = (parts(left), parts(right));
    let size =
        |(_, whole, part): &(bool, String, String)| (whole.len(), whole.clone(), part.clone());
    match (left.0, right.0) {
        (false, true) => Ordering::Greater,
        (true, false) => Ordering::Less,
        (false, false) => size(&left).cmp(&size(&right)),
        (true, true) => size(&right).cmp(&size(&left)),
    }
}

/// The shape of a text: `A` for each capital, `a` for each other letter, `0` for each digit, and the other signs as they
/// are. `P-0001` has the shape `A-0000`.
#[must_use]
pub fn shape(text: &str) -> String {
    let sign = |letter: char| {
        if letter.is_uppercase() {
            'A'
        } else if letter.is_alphabetic() {
            'a'
        } else if letter.is_numeric() {
            '0'
        } else {
            letter
        }
    };
    text.chars().map(sign).collect()
}

/// True for a text that is written like an email address. Only its server knows if the address exists.
#[must_use]
pub fn is_email(text: &str) -> bool {
    /// The longest address that a server accepts.
    const LONGEST: usize = 254;
    /// The longest part between two points of a domain.
    const LABEL: usize = 63;
    let Some((person, domain)) = text.split_once('@') else {
        return false;
    };
    let is_sign =
        |letter: char| letter.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~.".contains(letter);
    let good_person = !person.is_empty()
        && person.chars().all(is_sign)
        && person.split('.').all(|part| !part.is_empty());
    let good_label = |label: &str| {
        !label.is_empty()
            && label.len() <= LABEL
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|letter| letter.is_alphanumeric() || letter == '-')
    };
    let last = domain.rsplit('.').next().unwrap_or_default();
    text.len() <= LONGEST
        && good_person
        && domain.contains('.')
        && domain.split('.').all(good_label)
        && last.chars().count() > 1
        && !last.chars().all(|letter| letter.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::{Test, is_email, numbers_in_order, shape};
    use std::cmp::Ordering;

    #[test]
    fn a_shape_keeps_only_how_a_text_is_written() {
        assert_eq!(shape("P-0001"), "A-0000");
        assert_eq!(shape("Ñu 7/b"), "Aa 0/a");
        assert_eq!(shape("東1"), "a0");
        assert_eq!(shape(""), "");
    }

    #[test]
    fn numbers_have_their_order_with_any_number_of_digits() {
        let large = "9".repeat(38);
        let rising = [
            &format!("-{large}"),
            "-10",
            "-2.5",
            "-2.25",
            "-0.5",
            "0",
            "0.05",
            "0.5",
            "2",
            "2.25",
            "2.5",
            "10",
            &large,
        ];
        for (place, left) in rising.iter().enumerate() {
            for (other, right) in rising.iter().enumerate() {
                assert_eq!(numbers_in_order(left, right), place.cmp(&other));
            }
        }
        assert_eq!(numbers_in_order("2.50", "2.5"), Ordering::Equal);
        assert_eq!(numbers_in_order("-0", "0"), Ordering::Equal);
    }

    #[test]
    fn a_range_includes_its_limits() {
        let range = |least: Option<&str>, most: Option<&str>, numbers| Test::Range {
            least: least.map(str::to_owned),
            most: most.map(str::to_owned),
            numbers,
        };
        let some = range(Some("2"), Some("10"), true);
        let good: Vec<&str> = ["1.99", "2", "9.5", "10", "10.01"]
            .into_iter()
            .filter(|text| some.holds(text))
            .collect();
        assert_eq!(good, ["2", "9.5", "10"]);
        let days = range(None, Some("2026-01-31"), false);
        assert!(days.holds("2026-01-31") && !days.holds("2026-02-01"));
    }

    #[test]
    fn an_email_has_a_person_and_a_domain() {
        for good in [
            "ana@example.com",
            "a.b+c@mail.example.mx",
            "josé@correo.example",
        ] {
            assert!(is_email(good), "{good}");
        }
        for bad in [
            "",
            "ana",
            "ana@",
            "@example.com",
            "ana@example",
            "ana@@example.com",
            "ana ruiz@example.com",
            "ana@example..com",
            "ana@-example.com",
            "ana@example.com.",
            ".ana@example.com",
            "ana@127.0.0.1",
            "ana@example.com, luis@example.com",
        ] {
            assert!(!is_email(bad), "{bad}");
        }
    }
}
