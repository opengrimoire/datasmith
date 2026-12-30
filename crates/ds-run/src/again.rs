//! Makes the tables again in a database that also has things of other people, such as a view or a table of their own.
//! Without them, a run writes a new file and gives it the name of the old one.

use crate::RunError;
use crate::destination::{asks_to_replace, last_inside, structure};
use crate::inside::STAGED;
use crate::loads::{Loads, Numbering};
use crate::save::{Book, Decision, Finished, Target, fill};
use crate::site::Site;
use ds_engine::Work;
use ds_output::OutputError;
use ds_output::sqlite::{Before, Found, Old, Staging, has_others, look};
use ds_output::table::Table;
use ds_project::runs::{Record, Runs, SavedTable};
use ds_recipe::ids::TableId;
use std::collections::BTreeMap;
use std::path::Path;

/// The tables of the project in a database that also has something of other people. It is `None` when there is nothing
/// else, and when no run knows what it left there: nobody can say then what belongs to whom.
pub(crate) fn beside_others(runs: &Runs, place: &Path) -> Result<Option<Vec<Old>>, RunError> {
    let (Some(last), Some(_)) = last_inside(runs, Site::File(place))? else {
        return Ok(None);
    };
    let old: Vec<Old> = last.structure.iter().map(as_old).collect();
    let is_beside = !old.is_empty() && has_others(place, &old)?;
    Ok(is_beside.then_some(old))
}

fn as_old(table: &SavedTable) -> Old {
    let columns = table.columns.iter();
    let columns = columns.map(|column| (Some(column.column), column.name.clone()));
    let generated = table.generated.iter().map(|name| (None, name.clone()));
    let references = table.references.iter().map(|reference| {
        let name = |id| {
            let mut columns = table.columns.iter();
            columns.find(|column| column.column == id)
        };
        let columns = reference.columns.iter().filter_map(|id| name(*id));
        columns.map(|column| column.name.clone()).collect()
    });
    Old {
        id: table.table,
        name: table.name.clone(),
        columns: columns.chain(generated).collect(),
        references: references.collect(),
    }
}

/// Makes the tables of the finished rows again beside the things of other people, or gives the question that waits.
/// The database did not change then. `content` is a hash of what the run would save.
pub(crate) fn make_again(
    work: &Work,
    (described, finished): (&[Table], &BTreeMap<TableId, Finished>),
    (loads, mut numbering): (Loads<'_>, BTreeMap<TableId, Numbering>),
    (place, old): (&Path, Vec<Old>),
    (last, target, content): (Option<&Record>, Target<'_>, &str),
    book: &mut Book<'_>,
) -> Result<Option<Decision>, RunError> {
    // The rows wait in a file of the project, so the database of the person is only locked for a short time.
    let mut staging = Staging::new(&work.folder().join(STAGED))?;
    let mut after = Vec::with_capacity(described.len());
    for table in described {
        let ready = finished.get(&table.id).ok_or(RunError::Unknown)?;
        let numbers = numbering.get_mut(&table.id);
        fill(work, ready, numbers, staging.table(table)?)?;
        after.push(ready.count.rows);
    }
    drop(numbering);
    loads.close()?;
    let staged = staging.finish()?;
    // The mark is only good while nothing is open.
    let Found::Database(mark) = look(place)? else {
        return Err(OutputError::Changed.into());
    };
    if let Some(decision) = asks_to_replace(mark.as_str(), last, (Site::File(place), target))? {
        return Ok(Some(decision));
    }
    let mut again = staged.again(Before::new(place)?, old)?;
    if let Some(name) = again.taken() {
        return Ok(Some(Decision::NameTaken {
            name: name.to_owned(),
        }));
    }
    let things = again.make::<RunError>(|| Ok(work.check()?))?;
    if !things.is_empty() {
        let decision = target.accepted.open(Decision::Others {
            hash: format!("{content} {} {things:?}", mark.as_str()),
            things: things.into_boxed_slice(),
        });
        if decision.is_some() {
            return Ok(decision);
        }
    }
    book.record.structure = structure(described, Site::File(place));
    // After a crash, a database with this number has the new tables, and one without it does not.
    book.record.number = Some(again.number());
    book.write()?;
    // After this moment the new tables are there, so nothing can stop or fail anymore.
    work.check()?;
    again.commit(&after)?;
    // Without a mark, the next run asks if it can replace the database.
    book.record.mark = match look(place) {
        Ok(Found::Database(mark)) => Some(mark.as_str().to_owned()),
        _ => None,
    };
    Ok(None)
}
