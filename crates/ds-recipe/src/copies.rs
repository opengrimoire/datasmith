//! Protected copies: who receives them, and what happens to each column.

use crate::ids::{ColumnId, CopyId, KeyId, TableId};
use crate::recipe::Destination;
use serde::{Deserialize, Serialize};

/// One protected copy of the finished tables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProtectedCopy {
    /// Its id.
    pub id: CopyId,
    /// Its name.
    pub name: String,
    /// Who receives it.
    pub receiver: Receiver,
    /// The smallest group of people that look the same.
    pub group: u32,
    /// The language of invented values.
    pub language: Language,
    /// Its secret.
    pub key: CopyKey,
    /// What happens to each column. A column that is not here is not in the copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<CopiedColumn>,
    /// The kind of destination. Its place is private.
    pub destination: Destination,
    /// True when the people that share their description with fewer people than the group are not in the copy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub leaves_out: bool,
    /// What a person accepted, or `None` before the first copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Accepted>,
}

/// Who receives a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Receiver {
    /// People of the same team.
    Team,
    /// Another organization.
    Organization,
    /// Everybody.
    Everybody,
}

impl Receiver {
    /// The group size that the app offers for this receiver.
    #[must_use]
    pub const fn group(self) -> u32 {
        match self {
            Self::Team | Self::Organization => 5,
            Self::Everybody => 20,
        }
    }
}

/// A language of invented values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// Spanish.
    Es,
    /// English.
    En,
}

/// Which secret a copy uses. The secret itself is never here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum CopyKey {
    /// A key that stays on this computer. Copies with the same one can be joined.
    Kept {
        /// The random name of the key.
        id: KeyId,
    },
    /// A new key for each run, which nobody keeps.
    Once {},
}

/// What happens to a column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CopiedColumn {
    /// The table.
    pub table: TableId,
    /// The column.
    pub column: ColumnId,
    /// The method.
    pub method: Method,
}

/// How a value changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Method {
    /// It stays as it is.
    Keep {},
    /// The column is not in the copy.
    Remove {},
    /// A secret code in place of the value.
    Token {},
    /// A value from our lists.
    Invented {},
    /// A date without its day, month or year.
    Period {
        /// What stays.
        to: Period,
    },
    /// A number as the start of its group.
    Range {
        /// The size of a group.
        size: String,
        /// All smaller numbers become this one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        least: Option<String>,
        /// All larger numbers become this one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<String>,
    },
    /// The first characters of a code.
    Start {
        /// How many.
        letters: u32,
    },
    /// Values of few people become "Other".
    Common {},
    /// The dates of each person move by their own secret number of days.
    MoveDates {},
    /// The amounts of each person change by their own secret factor.
    ChangeAmounts {},
    /// Similar people exchange their values.
    Exchange {},
}

/// What stays of a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Period {
    /// The month and the year.
    Month,
    /// The quarter and the year.
    Quarter,
    /// The year.
    Year,
    /// The five years.
    FiveYears,
    /// The ten years.
    TenYears,
}

/// The measured risk that a person accepted. A later run that is worse stops. All shares are in people of 10,000.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Accepted {
    /// People in a group that is too small.
    pub alone: u32,
    /// People that one, two and three known events find.
    pub events: [u32; 3],
    /// People in groups that share their sensitive value.
    pub same_secret: u32,
    /// People that are not in the copy, because their group was too small.
    #[serde(default)]
    pub left_out: u32,
    /// People that the attack connects.
    pub attack: u32,
}

impl Accepted {
    /// The share of all people.
    pub const ALL: u32 = 10_000;

    /// All shares.
    #[must_use]
    pub fn shares(&self) -> [u32; 7] {
        let [one, two, three] = self.events;
        [
            self.alone,
            one,
            two,
            three,
            self.same_secret,
            self.attack,
            self.left_out,
        ]
    }
}
