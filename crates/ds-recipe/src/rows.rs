//! What a row of a file is for a table, before any step.

use crate::recipe::{Area, RowChoice};
use serde::{Deserialize, Serialize};

/// What a row is for a table of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowKind {
    /// A row of the table.
    Data,
    /// The header again, inside the table.
    RepeatedHeader,
    /// A row that adds others.
    Total,
    /// A row with the label of a total, but its numbers are not the sum of the others.
    DoubtfulTotal,
    /// A row inside the table that only has one value.
    Single,
    /// A row whose cells do not match the columns, or whose quote never closes. A person must look at it.
    Broken,
    /// Not part of the table: a title, a note, the header, or an empty row.
    Outside,
}

impl RowKind {
    /// The kinds that the working data keeps. The place of each one is its number there.
    pub const STORED: [Self; 6] = [
        Self::Data,
        Self::RepeatedHeader,
        Self::Total,
        Self::DoubtfulTotal,
        Self::Single,
        Self::Broken,
    ];

    /// Its number in the working data, or `None` for a row that is not part of the table.
    #[must_use]
    pub const fn number(self) -> Option<u8> {
        match self {
            Self::Data => Some(0),
            Self::RepeatedHeader => Some(1),
            Self::Total => Some(2),
            Self::DoubtfulTotal => Some(3),
            Self::Single => Some(4),
            Self::Broken => Some(5),
            Self::Outside => None,
        }
    }
}

impl Area {
    /// What happens with a row, by the decisions about this table.
    ///
    /// A row can have two doubts. Then it only stays when both decisions keep it.
    #[must_use]
    pub const fn choice(&self, kind: RowKind, hidden: bool) -> RowChoice {
        let own = match kind {
            RowKind::Data => RowChoice::Keep,
            RowKind::RepeatedHeader | RowKind::Total | RowKind::Outside => RowChoice::Remove,
            RowKind::DoubtfulTotal => self.doubtful_totals,
            RowKind::Single => self.single_cells,
            // Nobody can say in which column its values belong, so no decision keeps it.
            RowKind::Broken => return RowChoice::SetAside,
        };
        if hidden && !matches!(own, RowChoice::Remove) {
            match self.hidden_rows {
                RowChoice::Keep => own,
                other => other,
            }
        } else {
            own
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RowKind;
    use crate::ids::AreaId;
    use crate::recipe::{Area, RowChoice};

    #[test]
    fn the_number_of_a_kind_is_its_place() {
        for (place, kind) in (0..).zip(RowKind::STORED) {
            assert_eq!(kind.number(), Some(place));
        }
    }

    #[test]
    fn a_row_with_two_doubts_stays_only_when_both_decisions_keep_it() {
        let area = |hidden_rows, single_cells| Area {
            open: Vec::new(),
            id: AreaId(1),
            sheet: None,
            header_rows: 1,
            columns: Vec::new(),
            hidden_rows,
            doubtful_totals: RowChoice::Remove,
            single_cells,
        };
        let (keep, remove, aside) = (RowChoice::Keep, RowChoice::Remove, RowChoice::SetAside);
        for (hidden_rows, single_cells, expected) in [
            (keep, keep, keep),
            (keep, aside, aside),
            (remove, aside, remove),
            (aside, keep, aside),
            (aside, remove, remove),
        ] {
            let found = area(hidden_rows, single_cells).choice(RowKind::Single, true);
            assert_eq!(found, expected, "{hidden_rows:?} {single_cells:?}");
        }
        assert_eq!(
            area(keep, keep).choice(RowKind::DoubtfulTotal, false),
            remove
        );
        assert_eq!(area(remove, keep).choice(RowKind::Broken, true), aside);
    }
}
