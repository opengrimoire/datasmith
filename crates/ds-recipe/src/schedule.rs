//! When a project runs by itself on this computer.

use serde::{Deserialize, Serialize};

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Weekday {
    /// The first day of the week of work.
    Monday,
    /// The day after Monday.
    Tuesday,
    /// The day after Tuesday.
    Wednesday,
    /// The day after Wednesday.
    Thursday,
    /// The day after Thursday.
    Friday,
    /// The day after Friday.
    Saturday,
    /// The day after Saturday.
    Sunday,
}

impl Weekday {
    /// All days, from Monday.
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    /// The place of the day in the week, from 0 for Monday.
    #[must_use]
    pub const fn number(self) -> usize {
        self as usize
    }
}

/// The days when a run starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Days {
    /// Each day.
    Every,
    /// One day of each week.
    Week {
        /// The day.
        day: Weekday,
    },
    /// One day of each month.
    Month {
        /// The day, from 1 to [`When::LAST_DAY`].
        day: u8,
    },
}

/// The moment when a run starts, in the time of the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// The days.
    pub days: Days,
    /// The hour, from 0 to 23.
    pub hour: u8,
    /// The minute, from 0 to 59.
    pub minute: u8,
}

impl When {
    /// The last day of a month that a schedule can name, because each month has it.
    pub const LAST_DAY: u8 = 28;

    /// The moment of a schedule that a person did not choose yet: each Monday at 8:00.
    pub const USUAL: Self = Self {
        days: Days::Week {
            day: Weekday::Monday,
        },
        hour: 8,
        minute: 0,
    };

    /// Is this a moment that exists?
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        let is_day = match self.days {
            Days::Every | Days::Week { .. } => true,
            Days::Month { day } => day >= 1 && day <= Self::LAST_DAY,
        };
        is_day && self.hour < 24 && self.minute < 60
    }
}

/// What starts a run without the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Start {
    /// A moment that repeats.
    Moment {
        /// The moment.
        when: When,
    },
    /// A new file of a source, or a file of a source that changed.
    NewFile,
}

impl Start {
    /// The start of a schedule that a person did not choose yet.
    pub const USUAL: Self = Self::Moment { when: When::USUAL };

    /// Is this a start that exists?
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        match self {
            Self::Moment { when } => when.is_valid(),
            Self::NewFile => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_is_written_with_its_kind() {
        let moment = serde_json::to_value(Start::USUAL).unwrap();
        assert_eq!(moment["type"], "moment");
        assert_eq!(moment["when"]["hour"], 8);
        let file = serde_json::to_value(Start::NewFile).unwrap();
        assert_eq!(file, serde_json::json!({ "type": "newFile" }));
        assert_eq!(
            serde_json::from_value::<Start>(file).unwrap(),
            Start::NewFile
        );
        assert!(Start::NewFile.is_valid() && Start::USUAL.is_valid());
    }

    #[test]
    fn a_moment_that_does_not_exist_is_not_valid() {
        let at = |days, hour, minute| When { days, hour, minute };
        assert!(at(Days::Every, 0, 0).is_valid());
        assert!(at(Days::Month { day: 28 }, 23, 59).is_valid());
        for wrong in [
            at(Days::Every, 24, 0),
            at(Days::Every, 8, 60),
            at(Days::Month { day: 0 }, 8, 0),
            at(Days::Month { day: 29 }, 8, 0),
        ] {
            assert!(!wrong.is_valid(), "{wrong:?}");
        }
    }
}
