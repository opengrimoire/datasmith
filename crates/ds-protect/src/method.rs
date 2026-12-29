//! The method that the app proposes for a column, before a person decides.

use crate::invent::can_invent;
use ds_recipe::about::{Class, Identifier};
use ds_recipe::check::ColumnType;
use ds_recipe::copies::{Method, Period};

/// The proposal for a column of a class.
///
/// An identifier becomes a token as a whole, and a free text leaves. A date that a person has only one time, such as
/// a birth, keeps its year. The dates of what happened move by days that are different for each person. Everything else
/// stays, and the measurement says what that costs.
#[must_use]
pub const fn proposed(class: Class, kind: ColumnType, is_fixed: bool) -> Method {
    let is_date = matches!(kind, ColumnType::Date | ColumnType::DateTime);
    match class {
        Class::Identifies => Method::Token {},
        Class::FreeText => Method::Remove {},
        Class::Describes if is_date && is_fixed => Method::Period { to: Period::Year },
        Class::Describes | Class::Sensitive if is_date => Method::MoveDates {},
        Class::Describes | Class::Sensitive | Class::Other => Method::Keep {},
    }
}

/// A way to change a column, without its details.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    /// The column stays as it is.
    Keep,
    /// The copy does not have the column.
    Remove,
    /// A secret code in place of each value.
    Token,
    /// An invented value of the same kind.
    Invented,
    /// The start of a longer time.
    Period,
    /// A range of numbers.
    Range,
    /// The first letters.
    Start,
    /// Only the values that enough people have.
    Common,
    /// Each person has its own number of days.
    MoveDates,
    /// Each person has its own factor.
    ChangeAmounts,
    /// The values of small groups change places.
    Exchange,
}

/// The way of a method.
#[must_use]
pub const fn way(method: &Method) -> Way {
    match method {
        Method::Keep {} => Way::Keep,
        Method::Remove {} => Way::Remove,
        Method::Token {} => Way::Token,
        Method::Invented {} => Way::Invented,
        Method::Period { .. } => Way::Period,
        Method::Range { .. } => Way::Range,
        Method::Start { .. } => Way::Start,
        Method::Common {} => Way::Common,
        Method::MoveDates {} => Way::MoveDates,
        Method::ChangeAmounts {} => Way::ChangeAmounts,
        Method::Exchange {} => Way::Exchange,
    }
}

/// True when a column of this class can leave in this way. An identifier leaves as a whole secret value or not at
/// all: a part of it, the same value or the value of another person still finds somebody.
#[must_use]
pub const fn is_whole(class: Class, way: Way) -> bool {
    !matches!(class, Class::Identifies) || matches!(way, Way::Token | Way::Invented | Way::Remove)
}

/// The ways that do something useful with a column of this class and type.
#[must_use]
pub fn fitting(class: Class, identifier: Option<Identifier>, kind: ColumnType) -> Vec<Way> {
    let mut ways = vec![Way::Token];
    if identifier.is_some_and(can_invent) {
        ways.push(Way::Invented);
    }
    match kind {
        ColumnType::Date | ColumnType::DateTime => ways.extend([Way::Period, Way::MoveDates]),
        ColumnType::Integer | ColumnType::Decimal { .. } => {
            ways.extend([Way::Range, Way::ChangeAmounts]);
        }
        ColumnType::Raw | ColumnType::Text => ways.extend([Way::Start, Way::Common]),
        ColumnType::Time | ColumnType::Boolean => {}
    }
    ways.extend([Way::Exchange, Way::Keep, Way::Remove]);
    ways.retain(|way| is_whole(class, *way));
    ways
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_is_replaced_as_a_whole_and_a_free_text_leaves() {
        for kind in [ColumnType::Text, ColumnType::Integer, ColumnType::Date] {
            assert_eq!(proposed(Class::Identifies, kind, true), Method::Token {});
            assert_eq!(proposed(Class::FreeText, kind, false), Method::Remove {});
        }
    }

    #[test]
    fn the_date_of_a_person_keeps_its_year_and_the_dates_of_events_move() {
        let year = Method::Period { to: Period::Year };
        assert_eq!(proposed(Class::Describes, ColumnType::Date, true), year);
        for class in [Class::Describes, Class::Sensitive] {
            let moved = proposed(class, ColumnType::DateTime, false);
            assert_eq!(moved, Method::MoveDates {});
        }
        // A date that is not about a person stays.
        assert_eq!(
            proposed(Class::Other, ColumnType::Date, false),
            Method::Keep {}
        );
        assert_eq!(
            proposed(Class::Describes, ColumnType::Text, true),
            Method::Keep {}
        );
    }

    #[test]
    fn a_column_has_only_the_ways_that_fit_its_type_and_its_kind() {
        let fitting = |identifier, kind| fitting(Class::Describes, identifier, kind);
        let name = fitting(Some(Identifier::Name), ColumnType::Text);
        assert!(name.contains(&Way::Invented) && name.contains(&Way::Start));
        assert!(!name.contains(&Way::MoveDates) && !name.contains(&Way::Range));
        let code = fitting(Some(Identifier::Curp), ColumnType::Text);
        assert!(!code.contains(&Way::Invented));
        let date = fitting(None, ColumnType::Date);
        assert!(date.contains(&Way::Period) && date.contains(&Way::MoveDates));
        assert!(!date.contains(&Way::ChangeAmounts));
        let amount = fitting(None, ColumnType::Decimal { scale: 2 });
        assert!(amount.contains(&Way::Range) && amount.contains(&Way::ChangeAmounts));
        let answer = fitting(None, ColumnType::Boolean);
        assert_eq!(answer, [Way::Token, Way::Exchange, Way::Keep, Way::Remove]);
    }

    #[test]
    fn an_identifier_only_leaves_as_a_whole_secret_value() {
        let kinds = [
            ColumnType::Text,
            ColumnType::Integer,
            ColumnType::Date,
            ColumnType::Boolean,
        ];
        for kind in kinds {
            let name = fitting(Class::Identifies, Some(Identifier::Name), kind);
            assert_eq!(name, [Way::Token, Way::Invented, Way::Remove], "{kind:?}");
            let code = fitting(Class::Identifies, None, kind);
            assert_eq!(code, [Way::Token, Way::Remove], "{kind:?}");
        }
        for class in [Class::Describes, Class::Sensitive, Class::Other] {
            assert!(fitting(class, None, ColumnType::Text).contains(&Way::Keep));
        }
    }

    #[test]
    fn each_proposal_is_a_way_that_fits() {
        let classes = [
            Class::Identifies,
            Class::Describes,
            Class::Sensitive,
            Class::FreeText,
            Class::Other,
        ];
        let kinds = [
            ColumnType::Text,
            ColumnType::Integer,
            ColumnType::Date,
            ColumnType::Boolean,
        ];
        for class in classes {
            for kind in kinds {
                for is_fixed in [true, false] {
                    let own = way(&proposed(class, kind, is_fixed));
                    assert!(
                        fitting(class, None, kind).contains(&own),
                        "{class:?} {kind:?}"
                    );
                }
            }
        }
    }
}
