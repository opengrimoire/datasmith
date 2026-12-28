//! The report of a copy, from what was measured. It has names of the copy and counts, and no value.

use super::Made;
use crate::prepare::Snapshot;
use crate::save::Target;
use ds_engine::risk::{Site, Use};
use ds_output::dictionary::Changed;
use ds_output::report::{Find, Join, Keys, Learn, Named, Related, Report, Still};
use ds_output::table::Table;
use ds_project::runs::{self, Record};
use ds_recipe::copies::{CopyKey, Method, ProtectedCopy};
use ds_recipe::ids::{ColumnId, TableId};
use std::path::Path;

/// What a report needs beside the copy itself.
pub struct Facts<'a> {
    /// The copy in the working data, with what remains.
    pub made: &'a Made,
    /// Its columns beside the original ones.
    pub used: &'a Use,
    /// The tables as the destination has them.
    pub described: &'a [Table],
    /// The copies that were written with the same key before this one.
    pub copies: u64,
}

/// What happened to a column of the copy. `None` for a column that stayed as it was.
pub(super) fn changed(made: &Made, table: TableId, column: ColumnId) -> Option<Changed> {
    let columns = &made.plan.table(table)?.columns;
    let own = columns.iter().find(|own| own.id == column)?;
    if own.is_calculated {
        return Some(Changed::Calculated {});
    }
    (own.method != Method::Keep {}).then(|| Changed::By(own.method.clone()))
}

impl Facts<'_> {
    fn named(&self, table: TableId, column: ColumnId) -> Option<Named> {
        let table = self.described.iter().find(|one| one.id == table)?;
        let column = table.columns.iter().find(|one| one.id == column)?;
        Some(Named {
            table: table.name.clone(),
            column: column.name.clone(),
        })
    }

    /// The name of a measured column. A table that stays at home has none in the copy.
    fn at(&self, (table, column): Site) -> Option<Named> {
        let table = self.made.remains.tables.get(table)?;
        self.named(*table, column)
    }

    fn all(&self, sites: &[Site]) -> Vec<Named> {
        sites.iter().filter_map(|site| self.at(*site)).collect()
    }

    /// Says everything about the copy.
    #[must_use]
    pub fn report(&self, snapshot: &Snapshot, copy: &ProtectedCopy) -> Report {
        let remains = &self.made.remains;
        let risk = &remains.risk;
        let mut codes = Vec::new();
        let mut columns = Vec::new();
        let mut removed = 0;
        for table in &self.made.plan.tables {
            let original = snapshot.checked.tables.get(&table.id);
            let original = original.map_or(0, |states| states.last.len());
            removed += original.saturating_sub(table.columns.len()) as u64;
            for column in &table.columns {
                let Some(named) = self.named(table.id, column.id) else {
                    continue;
                };
                if column.method == (Method::Token {}) {
                    codes.push(named.clone());
                }
                columns.push((named, changed(self.made, table.id, column.id)));
            }
        }
        let still = self.used.columns.iter().filter_map(|still| {
            Some(Still {
                column: self.at(still.site)?,
                filled: still.filled,
                different: still.different,
                average: still.average,
                spread: still.spread,
            })
        });
        let related = self.used.related.iter().filter_map(|related| {
            Some(Related {
                one: self.at(related.one)?,
                other: self.at(related.other)?.column,
                together: related.together,
            })
        });
        Report {
            name: copy.name.clone(),
            receiver: copy.receiver,
            group: copy.group,
            people: risk.people,
            find: Find {
                descriptions: self.all(&risk.descriptions),
                alone: risk.alone,
                few: risk.few,
                left_out: (remains.left_out.people, remains.left_out.rows),
                events: self.all(&risk.events),
                tried: risk.tried,
                found: risk.found,
            },
            join: Join {
                codes,
                key: match copy.key {
                    CopyKey::Once {} => Keys::Once,
                    CopyKey::Kept { .. } => Keys::Kept {
                        copies: self.copies.saturating_add(1),
                    },
                },
                matched: risk.matched,
            },
            learn: Learn {
                secrets: self.all(&risk.secrets),
                same: risk.same_secret,
            },
            columns,
            removed,
            still: still.collect(),
            related: related.collect(),
        }
    }
}

/// Writes the report beside the copy. The copy is there already, so a problem here is not one of the run.
pub(super) fn place(saved: &Record, target: Target<'_>, report: &Report) -> runs::Dictionary {
    // A server has no place beside it.
    let (place, folder) = match saved.destination.file() {
        Some(place) => (place, None),
        None => (target.beside, target.beside.parent()),
    };
    match report.write(place, target.language) {
        Ok(name) => runs::Dictionary::Written {
            name,
            folder: folder.map(Path::to_path_buf),
        },
        Err(_) => runs::Dictionary::Failed {},
    }
}
