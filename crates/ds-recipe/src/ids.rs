//! Short names for the parts of a recipe. They never change, so a step still finds its column after a new name.

use serde::{Deserialize, Serialize};
use std::fmt::{self, Display, Formatter};

/// A text that is not a short name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAnId;

impl Display for NotAnId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str("not an id")
    }
}

/// Reads `c12`. Only one way to write a number is accepted, so two texts are never the same id.
fn number_of(text: &str, letter: char) -> Result<u32, NotAnId> {
    let digits = text.strip_prefix(letter).ok_or(NotAnId)?;
    let plain = !digits.starts_with('0') && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !plain {
        return Err(NotAnId);
    }
    digits.parse().map_err(|_| NotAnId)
}

macro_rules! ids {
    ($($(#[$note:meta])* $name:ident $letter:literal;)*) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(pub u32);

        impl Display for $name {
            fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}{}", $letter, self.0)
            }
        }

        impl TryFrom<String> for $name {
            type Error = NotAnId;

            fn try_from(text: String) -> Result<Self, NotAnId> {
                number_of(&text, $letter).map(Self)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.to_string()
            }
        }
    )*};
}

ids! {
    /// A file, or a folder with files of the same shape.
    SourceId 's';
    /// A table inside a file.
    AreaId 'a';
    /// A table of the result.
    TableId 't';
    /// A column. A column that moves to another table keeps its id.
    ColumnId 'c';
    /// A step.
    StepId 'p';
    /// A relation between two tables.
    RelationId 'r';
    /// A protected copy.
    CopyId 'y';
}

macro_rules! random_ids {
    ($($(#[$note:meta])* $name:ident $letter:literal;)*) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(pub u64);

        impl Display for $name {
            fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
                write!(formatter, "{}{:016x}", $letter, self.0)
            }
        }

        impl TryFrom<String> for $name {
            type Error = NotAnId;

            fn try_from(text: String) -> Result<Self, NotAnId> {
                let digits = text.strip_prefix($letter).ok_or(NotAnId)?;
                let good = |byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
                if digits.len() != 16 || !digits.bytes().all(good) {
                    return Err(NotAnId);
                }
                u64::from_str_radix(digits, 16).map(Self).map_err(|_| NotAnId)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.to_string()
            }
        }
    )*};
}

random_ids! {
    /// A project. A copy that the app makes gets a new one.
    ProjectId 'd';
    /// The secret of a protected copy. Only its name is in a recipe.
    KeyId 'k';
    /// A value of the private part. The number is random, and a changed value gets a new one. So a recipe that was
    /// changed on two computers never finds the value of another step.
    ValueId 'v';
}

#[cfg(test)]
mod tests {
    use super::{ColumnId, NotAnId, TableId, ValueId};

    #[test]
    fn an_id_has_one_form() {
        assert_eq!(ColumnId(12).to_string(), "c12");
        assert_eq!(ColumnId::try_from("c12".to_owned()), Ok(ColumnId(12)));
        for text in [
            "",
            "c",
            "12",
            "t12",
            "c012",
            "c0",
            "c+1",
            "c 1",
            "c4294967296",
            "C1",
        ] {
            assert_eq!(ColumnId::try_from(text.to_owned()), Err(NotAnId), "{text}");
        }
        assert_eq!(String::from(TableId(3)), "t3");
        assert_eq!(ValueId(255).to_string(), "v00000000000000ff");
        for text in [
            "v0",
            "v00000000000000FF",
            "v+0000000000000ff",
            "d00000000000000ff",
        ] {
            assert_eq!(ValueId::try_from(text.to_owned()), Err(NotAnId), "{text}");
        }
    }
}
