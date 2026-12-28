//! The method that the app proposes for a column, before a person decides.

use ds_recipe::about::Class;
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
}
