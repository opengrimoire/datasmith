//! Spaces of identifiers: the same person has the same token in all columns of one space.

use crate::key::{Key, Purpose, TOKEN, signs};
use crate::shape::digits;
use ds_recipe::about::Identifier;
use ds_recipe::ids::ColumnId;
use ds_recipe::words::{is_space, plain, trimmed};

/// Where an identifier is unique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Space {
    /// A kind that is the same everywhere, such as an email.
    Kind(Identifier),
    /// The numbers or codes of one key column, and of the columns that refer to it.
    Column(ColumnId),
}

impl Space {
    /// The space of a column. `home` is the key column that it refers to in the end, or the column itself.
    #[must_use]
    pub const fn of(identifier: Option<Identifier>, home: ColumnId) -> Self {
        match identifier {
            None | Some(Identifier::Code) => Self::Column(home),
            Some(kind) => Self::Kind(kind),
        }
    }

    /// The name of the space inside a calculation. It must never change, or a kept key gives other tokens.
    #[must_use]
    pub fn name(self) -> String {
        let kind = match self {
            Self::Column(column) => return format!("column {}", column.0),
            Self::Kind(kind) => kind,
        };
        let name = match kind {
            Identifier::Curp => "curp",
            Identifier::Rfc => "rfc",
            Identifier::Nss => "nss",
            Identifier::Clabe => "clabe",
            Identifier::Iban => "iban",
            Identifier::Card => "card",
            Identifier::Email => "email",
            Identifier::Phone => "phone",
            Identifier::Ip => "ip",
            Identifier::Coordinates => "coordinates",
            Identifier::Name => "name",
            Identifier::FirstName => "first name",
            Identifier::Surname => "surname",
            Identifier::Company => "company",
            Identifier::Address => "address",
            Identifier::Code => "code",
        };
        name.to_owned()
    }

    /// The form that all writings of the same identifier share. A number or code of somebody else stays as it is,
    /// because only they know if `A1` and `a1` are the same.
    #[must_use]
    pub fn normal(self, value: &str) -> String {
        let value = trimmed(value);
        let Self::Kind(kind) = self else {
            return value.to_owned();
        };
        let normal = match kind {
            Identifier::Curp | Identifier::Rfc | Identifier::Iban | Identifier::Ip => value
                .chars()
                .filter(|&letter| !is_space(letter) && letter != '-')
                .flat_map(char::to_uppercase)
                .collect(),
            Identifier::Nss | Identifier::Clabe | Identifier::Card => digits(value),
            Identifier::Phone => phone(value),
            Identifier::Email => value.to_lowercase(),
            Identifier::Code | Identifier::Coordinates => value.to_owned(),
            Identifier::Name
            | Identifier::FirstName
            | Identifier::Surname
            | Identifier::Company
            | Identifier::Address => plain(value),
        };
        // "None" in a column of phones has no digits, and it is not the same as "unknown".
        if normal.is_empty() {
            value.to_owned()
        } else {
            normal
        }
    }

    /// The token of a value.
    #[must_use]
    pub fn token(self, key: &Key, value: &str) -> String {
        let number = key.number(Purpose::Token, &[&self.name(), &self.normal(value)]);
        signs(&number, TOKEN)
    }
}

/// A Mexican phone without the numbers that people write before it: the country, and the old ones for a mobile.
fn phone(value: &str) -> String {
    let all = digits(value);
    let short = ["521", "52", "044", "045", "01"]
        .into_iter()
        .find_map(|start| all.strip_prefix(start).filter(|rest| rest.len() == 10));
    short.map_or_else(|| all.clone(), ToOwned::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMAIL: Space = Space::Kind(Identifier::Email);
    const PHONE: Space = Space::Kind(Identifier::Phone);
    const CODE: Space = Space::Column(ColumnId(3));

    fn key(byte: u8) -> Key {
        Key::new(&[byte; 32]).unwrap()
    }

    #[test]
    fn all_writings_of_an_identifier_have_the_same_token() {
        let key = key(1);
        for (space, one, other) in [
            (EMAIL, "Ana.Ruiz@Example.org ", "ana.ruiz@example.org"),
            (PHONE, "+52 1 55 1234 5678", "5512345678"),
            (PHONE, "(55) 1234-5678", "044 55 1234 5678"),
            (
                Space::Kind(Identifier::Curp),
                "hegg560427mvzrrl04",
                "HEGG560427MVZRRL04",
            ),
            (Space::Kind(Identifier::Name), "JOSÉ  Pérez", "Jose Perez"),
        ] {
            assert_eq!(space.token(&key, one), space.token(&key, other), "{one}");
        }
    }

    #[test]
    fn different_people_have_different_tokens() {
        let key = key(1);
        for (space, one, other) in [
            (PHONE, "+52 55 1234 5678", "+1 551 234 5678"),
            (PHONE, "none", "unknown"),
            (CODE, "A1", "a1"),
            (CODE, "0012", "12"),
        ] {
            assert_ne!(space.token(&key, one), space.token(&key, other), "{one}");
        }
    }

    #[test]
    fn another_space_or_key_gives_another_token() {
        assert_ne!(EMAIL.token(&key(1), "5"), PHONE.token(&key(1), "5"));
        assert_ne!(
            CODE.token(&key(1), "5"),
            Space::Column(ColumnId(4)).token(&key(1), "5")
        );
        assert_ne!(CODE.token(&key(1), "5"), CODE.token(&key(2), "5"));
        assert_eq!(CODE.token(&key(1), "5").len(), TOKEN);
    }
}
