//! Compares how much of each file the steps can use with what a person accepted the last time.
//!
//! A file can have the right columns and still say something else, for example when its dates have another order. Then
//! its rows would be set aside in silence, so each file that changed is measured alone: in a large folder, the other
//! files would hide it.

use crate::RunError;
use crate::compare::{Accepted, Asked, is_misfit, own_part};
use crate::save::{Changed, Decision, ReadArea};
use crate::tables::{Count, reads};
use ds_engine::Work;
use ds_engine::cache;
use ds_engine::column::results;
use ds_engine::rows::{Reason, Rows};
use ds_engine::share::{self, shares};
use ds_engine::table::{Part, Plan};
use ds_model::{Unread, wider};
use ds_recipe::cells::Outcome;
use ds_recipe::check::made_by;
use ds_recipe::ids::{AreaId, ColumnId, RelationId, StepId, TableId};
use ds_recipe::private::{FolderFile, Portion, Private, Shape, Share};
use ds_recipe::program::Program;
use ds_recipe::recipe::{Action, Input, Misfits, Recipe, Rule, Step, TypeChoice};
use std::collections::{BTreeMap, BTreeSet};

/// A step that suddenly cannot use more than these rows of each hundred is a question.
const MORE_PERCENT: u128 = 5;
/// One bad value is normal, also in a small file. It is counted, and nobody is asked.
const LEAST: u64 = 2;
/// Values that a question shows.
pub(crate) const EXAMPLES: usize = 3;

/// What the steps of a table did with its files.
#[derive(Clone, Debug, Default)]
pub(crate) struct Measured {
    /// Each file of each table of files, by its place there.
    files: Vec<(AreaId, usize, One)>,
    /// All rows, through all stages.
    pub table: Share,
    /// Rows of the table that each step took.
    taken: BTreeMap<StepId, u64>,
}

#[derive(Clone, Debug, Default)]
struct One {
    share: Share,
    /// Rows that each step took. A step that empties a value takes none.
    taken: BTreeMap<StepId, u64>,
}

impl Measured {
    /// The share of each file, with the table of files and its place there.
    pub fn files(&self) -> impl Iterator<Item = (AreaId, usize, &Share)> {
        self.files
            .iter()
            .map(|(area, place, one)| (*area, *place, &one.share))
    }

    /// The share of one file.
    pub fn share_of(&self, area: AreaId, place: usize) -> Option<&Share> {
        let mut files = self.files();
        let file = files.find(|(own, file, _)| (*own, *file) == (area, place));
        file.map(|(_, _, share)| share)
    }

    /// Adds what the relations of the table found for the rows of a file.
    pub fn relate(&mut self, file: (AreaId, usize), found: BTreeMap<RelationId, Portion>) {
        let mut files = self.files.iter_mut();
        if let Some((_, _, one)) = files.find(|(area, place, _)| (*area, *place) == file) {
            one.share.relations = found;
        }
    }
}

/// Measures a table that has all its stages.
pub(crate) fn measure(
    work: &Work,
    (plans, stages): (&[Plan<'_>], &[Rows]),
    count: &Count,
    read: &[ReadArea],
) -> Result<Measured, RunError> {
    let mut all = Measured {
        table: Share {
            rows: count.read,
            arrived: count.saved + count.joined,
            ..Share::default()
        },
        ..Measured::default()
    };
    for (plan, rows) in plans.iter().zip(stages) {
        let columns: Vec<ColumnId> = plan.states.last.iter().map(|column| column.id).collect();
        // A step counts among all rows of its stage, also those of files where it found nothing.
        let mut seen = 0;
        for (place, part) in plan.parts.iter().enumerate() {
            let sizes: Vec<u64> = if has_files(plan) {
                let area = read.iter().find(|read| read.area == part.area.id);
                let area = area.ok_or(RunError::Unknown)?;
                area.files.iter().map(|file| file.rows).collect()
            } else {
                rows.parts.iter().map(|(_, rows)| *rows).collect()
            };
            let found = shares(work, plan, rows, (place, &sizes), &columns)?;
            for (file, share) in found.iter().enumerate() {
                let one = one(plan, share);
                for (step, now) in &one.share.steps {
                    let known = all.table.steps.entry(*step).or_default();
                    known.rows += now.rows;
                }
                for (step, rows) in &one.taken {
                    *all.taken.entry(*step).or_default() += rows;
                }
                if has_files(plan) {
                    all.files.push((part.area.id, file, one));
                }
            }
            seen += found.iter().map(|share| share.seen).sum::<u64>();
        }
        for step in &plan.table.steps {
            if let Some(known) = all.table.steps.get_mut(&step.id) {
                known.of = seen;
            }
        }
    }
    Ok(all)
}

/// True when the rows of a stage are rows of files, and not the ones that a step made. A made stage has no areas.
fn has_files(plan: &Plan<'_>) -> bool {
    matches!(&plan.table.input, Input::Areas { areas, .. } if !areas.is_empty())
}

/// Puts the counts of a file at the steps that decide about them.
fn one(plan: &Plan<'_>, found: &share::Share) -> One {
    let mut taken = BTreeMap::new();
    for (reason, rows) in &found.taken {
        if let Reason::Misfit(step, Misfits::SetAside)
        | Reason::Rule(step, Misfits::SetAside)
        | Reason::NoColumn(step)
        | Reason::Conflict(step)
        | Reason::NoKey(step) = reason
        {
            *taken.entry(*step).or_default() += rows;
        }
    }
    let mut steps: BTreeMap<StepId, u64> = taken.clone();
    for (column, cells) in &found.misfits {
        if let Some(step) = decides(&plan.table.steps, *column) {
            let known = steps.entry(step).or_default();
            *known = (*known).max(*cells);
        }
    }
    for (step, rows) in &found.alone {
        *steps.entry(*step).or_default() += rows;
    }
    let portion = |rows| Portion {
        rows,
        of: found.seen,
    };
    One {
        share: Share {
            rows: found.rows,
            arrived: found.arrived,
            steps: steps
                .into_iter()
                .filter(|(_, rows)| *rows > 0)
                .map(|(step, rows)| (step, portion(rows)))
                .collect(),
            relations: BTreeMap::new(),
        },
        taken,
    }
}

/// The step that says which values of a column fit. A step that stops the run asks on its own.
fn decides(steps: &[Step], column: ColumnId) -> Option<StepId> {
    let mut steps = steps.iter().rev().filter(|step| !step.off);
    let step = steps.find(|step| match &step.action {
        Action::SetType { column: own, .. } => *own == column,
        Action::Rule { rule, otherwise } => {
            *otherwise == Misfits::Empty && rule.value_column() == Some(column)
        }
        action => made_by(action).iter().any(|made| made.id == column),
    })?;
    let stops = matches!(
        &step.action,
        Action::SetType {
            misfits: Misfits::Stop,
            ..
        }
    );
    (!stops).then_some(step.id)
}

/// How much of the files of a folder each table could use before a new content came: of the file with the same name, or
/// the worst of all files.
pub(crate) fn shares_before(
    earlier: &[&FolderFile],
    same_name: Option<&FolderFile>,
    area: AreaId,
) -> BTreeMap<TableId, Share> {
    let shape = |file: &FolderFile| file.shapes.get(&area).cloned();
    let own = same_name.and_then(shape).map(|shape| shape.shares);
    own.filter(|shares| !shares.is_empty()).unwrap_or_else(|| {
        let shapes = earlier.iter().filter_map(|file| shape(file));
        worst(&shapes.collect::<Vec<_>>())
    })
}

/// The worst that a person accepted in one of these files, for a file that has no last time.
fn worst(shapes: &[Shape]) -> BTreeMap<TableId, Share> {
    let mut all: BTreeMap<TableId, Share> = BTreeMap::new();
    for (table, share) in shapes.iter().flat_map(|shape| &shape.shares) {
        let Some(known) = all.get_mut(table) else {
            all.insert(*table, share.clone());
            continue;
        };
        // A file without rows says nothing.
        if share.rows > 0 && (known.rows == 0 || is_less(share.whole(), known.whole())) {
            (known.rows, known.arrived) = (share.rows, share.arrived);
        }
        for (step, portion) in &share.steps {
            let known = known.steps.entry(*step).or_default();
            if is_less(*known, *portion) {
                *known = *portion;
            }
        }
        for (relation, portion) in &share.relations {
            let known = known.relations.entry(*relation).or_insert(*portion);
            if is_less(*known, *portion) {
                *known = *portion;
            }
        }
    }
    all
}

/// A part of a whole, as two numbers that can be multiplied. The whole is never zero, and never less than the part.
fn numbers(portion: Portion) -> (u128, u128) {
    let of = portion.of.max(portion.rows).max(1);
    (u128::from(portion.rows), u128::from(of))
}

/// True when the first portion is smaller.
fn is_less(one: Portion, other: Portion) -> bool {
    let ((rows, of), (other_rows, other_of)) = (numbers(one), numbers(other));
    rows * other_of < other_rows * of
}

/// True when a step cannot use clearly more rows than before.
pub(crate) fn is_worse(now: Portion, before: Portion) -> bool {
    let ((rows, of), (rows_before, of_before)) = (numbers(now), numbers(before));
    let more = (rows * of_before).saturating_sub(rows_before * of);
    now.rows >= LEAST && more.saturating_mul(100) > (of * of_before).saturating_mul(MORE_PERCENT)
}

/// True when less than half of the usual rows arrive. Without a last time, only nothing at all is strange.
fn is_far_fewer(now: Portion, before: Option<Portion>) -> bool {
    match before.filter(|before| before.of > 0) {
        Some(before) => {
            let ((rows, of), (rows_before, of_before)) = (numbers(now), numbers(before));
            now.of > 0 && (rows * of_before).saturating_mul(2) < rows_before * of
        }
        None => now.of > 0 && now.rows == 0,
    }
}

/// The files that some tables are made of. The table of a split has none of its own.
pub(crate) fn areas_of<'a>(
    recipe: &Recipe,
    read: &'a [ReadArea],
    tables: &[TableId],
) -> Vec<&'a ReadArea> {
    let known = recipe.tables.iter();
    let known = known.filter(|known| tables.contains(&known.id));
    let areas = known.flat_map(|known| match &known.input {
        Input::Areas { areas, .. } => areas.as_slice(),
        Input::Split { .. } => &[],
    });
    let areas: BTreeSet<AreaId> = areas.copied().collect();
    let read = read.iter().filter(|read| areas.contains(&read.area));
    read.collect()
}

/// A table with everything that a comparison needs.
#[derive(Clone, Copy)]
pub(crate) struct Compared<'a> {
    pub id: TableId,
    pub plans: &'a [Plan<'a>],
    pub measured: &'a Measured,
    /// The files of the project, as this run reads them.
    pub read: &'a [ReadArea],
    pub this_year: u16,
}

/// Asks when the steps of a table can use far less of a file that changed.
pub(crate) fn less_fits(
    work: &Work,
    (recipe, checked, private): crate::tables::Decisions<'_>,
    table: Compared<'_>,
    accepted: &Accepted,
) -> Result<Option<Decision>, RunError> {
    let read = table.read;
    let mut answered = Answered::default();
    for (area, place, one) in &table.measured.files {
        let read = read.iter().find(|read| read.area == *area);
        let read = read.ok_or(RunError::Unknown)?;
        let hash = read.files.get(*place).map(|file| &file.hash);
        let mut changed = read.changed.iter();
        // The other files are the same as in the last run.
        let Some(changed) = changed.find(|changed| Some(&changed.hash) == hash) else {
            continue;
        };
        let one = (*area, changed, one);
        let asked = file(work, (table, private), one, accepted, &mut answered)?;
        if let Some(decision) = asked {
            return Ok(Some(match &changed.file {
                Some((source, name)) => decision.in_folder(*source, name, &changed.hash),
                None => decision,
            }));
        }
    }

    // What a file cannot say alone: the other tables that a step reads, and the steps after a new kind of rows.
    let is_changed = |areas: &[&ReadArea]| areas.iter().any(|area| !area.changed.is_empty());
    let own = areas_of(recipe, read, &[table.id]);
    let others = areas_of(recipe, read, &reads(recipe, checked, table.id));
    let is_other = is_changed(&others);
    if !is_other && (table.plans.len() < 2 || !is_changed(&own)) {
        return Ok(None);
    }
    let hashes = own.iter().chain(&others).map(|area| area.hash.as_bytes());
    let hash = cache::name("", &hashes.collect::<Vec<_>>());
    let first = table.plans.first().filter(|plan| has_files(plan));
    let first = first.map(|plan| &plan.table.steps);
    let is_first = |id: &StepId| {
        let mut steps = first.into_iter().flatten();
        steps.find(|step| step.id == *id).map(|step| &step.action)
    };
    let counts = |step: &StepId| match is_first(step) {
        // Its own files were compared one by one.
        Some(action) => {
            is_other
                && matches!(
                    action,
                    Action::Lookup { .. }
                        | Action::Rule {
                            rule: Rule::Exists { .. },
                            ..
                        }
                )
        }
        None => true,
    };
    let before = private.tables.get(&table.id);
    let Measured {
        table: now, taken, ..
    } = table.measured;
    let mut arrived = now.arrived + answered.rows;
    for (step, portion) in now.steps.iter().filter(|(step, _)| counts(step)) {
        if answered.steps.contains(step) || !is_worse(*portion, step_of(before, *step)) {
            continue;
        }
        let decision = Decision::NoFit {
            area: None,
            table: table.id,
            step: *step,
            before: step_of(before, *step),
            now: *portion,
            examples: Vec::new(),
            more: None,
            hash: hash.clone(),
        };
        if let Some(decision) = accepted.open(decision) {
            return Ok(Some(decision));
        }
        arrived += taken.get(step).unwrap_or(&0);
    }
    let now = Portion {
        rows: arrived.min(now.rows),
        of: now.rows,
    };
    Ok(few((None, table.id), before, now, &hash).and_then(|decision| accepted.open(decision)))
}

/// What a person already said about files of the table.
#[derive(Default)]
struct Answered {
    steps: BTreeSet<StepId>,
    /// Rows that do not arrive, and that a person knows about.
    rows: u64,
}

/// Compares one file that changed.
fn file(
    work: &Work,
    (table, private): (Compared<'_>, &Private),
    (area, changed, one): (AreaId, &Changed, &One),
    accepted: &Accepted,
    answered: &mut Answered,
) -> Result<Option<Decision>, RunError> {
    let before = changed.before.get(&table.id);
    let mut arrived = one.share.arrived;
    for (step, now) in &one.share.steps {
        let earlier = step_of(before, *step);
        if !is_worse(*now, earlier) {
            continue;
        }
        let is_answered = |asked| accepted.files.contains(&(asked, changed.hash.clone()));
        // Who reads the values as before knows that some of them do not fit.
        if is_answered(Asked::NoFit(*step)) || is_answered(Asked::OtherWay(*step)) {
            answered.steps.insert(*step);
            let lost = one.taken.get(step).unwrap_or(&0);
            answered.rows += lost;
            arrived += lost;
            continue;
        }
        let Unfit { examples, more } = unfit(work, (table, private), (area, changed), *step)?;
        return Ok(Some(Decision::NoFit {
            area: Some(area),
            table: table.id,
            step: *step,
            before: earlier,
            now: *now,
            examples,
            more: more.map(Box::new),
            hash: changed.hash.clone(),
        }));
    }
    let now = Portion {
        rows: arrived.min(one.share.rows),
        of: one.share.rows,
    };
    let Some(decision) = few((Some(area), table.id), before, now, &changed.hash) else {
        return Ok(None);
    };
    let open = accepted.open(decision);
    if open.is_none() {
        answered.rows += now.of - now.rows;
    }
    Ok(open)
}

fn step_of(share: Option<&Share>, step: StepId) -> Portion {
    let known = share.and_then(|share| share.steps.get(&step));
    known.copied().unwrap_or_default()
}

fn few(
    (area, table): (Option<AreaId>, TableId),
    before: Option<&Share>,
    now: Portion,
    hash: &str,
) -> Option<Decision> {
    let before = before.map(Share::whole);
    is_far_fewer(now, before).then(|| Decision::FewSaved {
        area,
        table,
        before: before.unwrap_or_default(),
        now,
        hash: hash.to_owned(),
    })
}

/// The values of a file that do not fit a step.
#[derive(Default)]
struct Unfit {
    examples: Vec<String>,
    more: Option<More>,
}

/// A type that also reads the values that do not fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct More {
    /// The type.
    pub to: TypeChoice,
    /// One of the values.
    pub example: String,
    /// What it is with this type, in the canonical text.
    pub value: String,
}

/// A type that can read more, while the values say if it does.
struct Trial {
    /// The place of its program.
    program: usize,
    to: TypeChoice,
    group: usize,
    /// True while it reads all values that do not fit now, and each other one is what it was.
    is_right: bool,
    /// Rows of the files that changed that it reads and that do not fit now.
    more: u64,
    /// The same for all files of the table.
    more_of_all: u64,
    /// What the examples are.
    values: BTreeMap<String, String>,
}

/// Looks at the values of the file that do not fit the type of a step. Other steps are not about one value.
fn unfit(
    work: &Work,
    (table, private): (Compared<'_>, &Private),
    (area, changed): (AreaId, &Changed),
    step: StepId,
) -> Result<Unfit, RunError> {
    // The engine gives the values in no fixed order, and the same file must ask the same question.
    let mut found: BTreeSet<String> = BTreeSet::new();
    let Some(plan) = table.plans.first() else {
        return Ok(Unfit::default());
    };
    let steps = &plan.table.steps;
    let Some(at) = steps.iter().position(|known| known.id == step) else {
        return Ok(Unfit::default());
    };
    let (Action::SetType { column, to, .. }, Some(part)) =
        (&steps[at].action, own_part(plan, area, changed))
    else {
        return Ok(Unfit::default());
    };
    let program = |steps: &[Step]| {
        Program::of(steps, *column, &plan.states.found, plan.private)
            .map_err(|error| RunError::NeedsValues(error.0))
    };
    let now = program(&steps[..=at])?;
    let mut unread = Unread::default();
    read(work, (plan, &part), &[&now], |outcomes, _| {
        for outcome in outcomes.iter().filter(|now| is_misfit(now.state)) {
            let text = outcome.text.as_deref().unwrap_or_default();
            unread.see(text);
            if !text.is_empty() {
                found.insert(text.to_owned());
                if found.len() > EXAMPLES {
                    found.pop_last();
                }
            }
        }
    })?;
    let examples: Vec<String> = found.iter().cloned().collect();

    let columns = match &plan.table.input {
        Input::Areas { columns, .. } => columns.as_slice(),
        Input::Split { .. } => &[],
    };
    let header = columns.iter().find(|known| known.id == *column);
    let header = header.map_or("", |column| column.name.as_str());
    let groups = wider(
        to,
        &unread,
        (header, table.this_year),
        has_mark(private, area, *column),
    );
    let mut trials = Vec::new();
    let mut programs = vec![now];
    for (group, to) in groups
        .into_iter()
        .enumerate()
        .flat_map(|(group, types)| types.into_iter().map(move |to| (group, to)))
    {
        let mut steps = steps[..=at].to_vec();
        if let Some(Action::SetType { to: old, .. }) = steps.last_mut().map(|step| &mut step.action)
        {
            old.clone_from(&to);
        }
        programs.push(program(&steps)?);
        trials.push(Trial {
            program: programs.len() - 1,
            to,
            group,
            is_right: true,
            more: 0,
            more_of_all: 0,
            values: BTreeMap::new(),
        });
    }
    if trials.is_empty() {
        return Ok(Unfit {
            examples,
            more: None,
        });
    }
    let programs: Vec<&Program> = programs.iter().collect();
    read(work, (plan, &part), &programs, |outcomes, _| {
        let Some((now, others)) = outcomes.split_first() else {
            return;
        };
        for (trial, other) in trials.iter_mut().zip(others) {
            if !is_misfit(now.state) {
                trial.is_right &= other.state == now.state && other.text == now.text;
                continue;
            }
            trial.is_right &= !is_misfit(other.state);
            if let (Some(text), Some(value)) = (&now.text, &other.text)
                && found.contains(text.as_ref())
            {
                trial.values.insert(text.to_string(), value.to_string());
            }
        }
    })?;
    trials.retain(|trial| trial.is_right);
    if !trials.is_empty() {
        compare_all(work, table, (plan, &programs), &mut trials)?;
        trials.retain(|trial| trial.is_right && trial.more == trial.more_of_all);
    }
    let first = trials.first().map(|trial| trial.group);
    trials.retain(|trial| Some(trial.group) == first);
    // Two of them would give a value two meanings.
    let only = trials.pop().filter(|_| trials.is_empty());
    let more = only.and_then(|trial| {
        let (example, value) = trial.values.into_iter().next()?;
        Some(More {
            to: trial.to,
            example,
            value,
        })
    });
    Ok(Unfit { examples, more })
}

/// Reads all files of a table with the types of the trials, because a type is for all of them. What fits now must stay as
/// it is. In a file that did not change, a person knows already what does not fit, so that must stay too.
fn compare_all(
    work: &Work,
    table: Compared<'_>,
    (plan, programs): (&Plan<'_>, &[&Program]),
    trials: &mut [Trial],
) -> Result<(), RunError> {
    // The first program has the present type, and the next ones belong to the trials that were there at the start.
    let types: Vec<&Program> = std::iter::once(programs.first())
        .chain(trials.iter().map(|trial| programs.get(trial.program)))
        .map(|program| program.copied().ok_or(RunError::Unknown))
        .collect::<Result<_, _>>()?;
    let mut compare = |part: &Part<'_>, is_all: bool| {
        read(work, (plan, part), &types, |outcomes, rows| {
            let Some((now, others)) = outcomes.split_first() else {
                return;
            };
            for (trial, other) in trials.iter_mut().zip(others) {
                if other.state == now.state && other.text == now.text {
                    continue;
                }
                if !is_misfit(now.state) {
                    trial.is_right = false;
                } else if is_all {
                    trial.more_of_all += rows;
                } else {
                    trial.more += rows;
                }
            }
        })
    };
    for part in &plan.parts {
        compare(part, true)?;
        let read = table.read.iter().filter(|read| read.area == part.area.id);
        for changed in read.flat_map(|read| &read.changed) {
            if let Some(own) = own_part(plan, part.area.id, changed) {
                compare(&own, false)?;
            }
        }
    }
    Ok(())
}

/// Runs programs over the values that a file gives to a column.
fn read(
    work: &Work,
    (plan, part): (&Plan<'_>, &Part<'_>),
    programs: &[&Program],
    see: impl FnMut(&[Outcome<'_>], u64),
) -> Result<(), RunError> {
    let place = |column| plan.place(part, column);
    let rows = part.area.rows;
    results(work, &part.source, part.shape, rows, programs, place, see)?;
    Ok(())
}

/// True when some value of a column was a number in a text, so its decimal mark is not a guess. Without a look at the
/// last file nobody knows it, so the mark of the column stays.
fn has_mark(private: &Private, area: AreaId, column: ColumnId) -> bool {
    let is_known = private
        .looks
        .get(&area)
        .is_some_and(|looks| looks.contains_key(&column));
    let mut looks = private
        .looks
        .values()
        .filter_map(|looks| looks.get(&column));
    !is_known || looks.any(|look| look.with_mark.is_none_or(|with_mark| with_mark.of > 0))
}

#[cfg(test)]
mod tests {
    use super::{is_far_fewer, is_worse, worst};
    use ds_recipe::ids::{StepId, TableId};
    use ds_recipe::private::{Portion, Shape, Share};

    const fn portion(rows: u64, of: u64) -> Portion {
        Portion { rows, of }
    }

    #[test]
    fn a_step_is_worse_above_five_more_of_each_hundred() {
        assert!(!is_worse(portion(5, 100), portion(0, 100)));
        assert!(is_worse(portion(6, 100), portion(0, 100)));
        assert!(!is_worse(portion(25, 100), portion(20, 100)));
        assert!(is_worse(portion(26, 100), portion(20, 100)));
        // One value is never a question, and a step that nobody measured had none.
        assert!(!is_worse(portion(1, 3), portion(0, 0)));
        assert!(is_worse(portion(2, 3), portion(0, 0)));
        assert!(!is_worse(portion(0, 0), portion(3, 4)));
    }

    #[test]
    fn far_fewer_is_less_than_half_of_the_usual_part() {
        assert!(!is_far_fewer(portion(45, 100), Some(portion(9, 10))));
        assert!(is_far_fewer(portion(44, 100), Some(portion(9, 10))));
        // A filter that keeps few rows is normal when it always did.
        assert!(!is_far_fewer(portion(8, 100), Some(portion(1, 10))));
        assert!(is_far_fewer(portion(0, 3), None));
        assert!(!is_far_fewer(portion(1, 3), None));
        assert!(!is_far_fewer(portion(0, 0), Some(portion(9, 10))));
    }

    #[test]
    fn a_new_file_is_compared_with_the_worst_of_the_others() {
        let (table, step) = (TableId(1), StepId(2));
        let shape = |arrived, misfits| Shape {
            shares: [(
                table,
                Share {
                    rows: 10,
                    arrived,
                    steps: [(step, portion(misfits, 10))].into(),
                    ..Share::default()
                },
            )]
            .into(),
            ..Shape::default()
        };
        let (one, two, empty) = (shape(9, 3), shape(4, 1), Shape::default());
        for shapes in [
            [one.clone(), two.clone(), empty.clone()],
            [empty.clone(), two, one],
        ] {
            let all = worst(&shapes);
            assert_eq!(all[&table].whole(), portion(4, 10));
            assert_eq!(all[&table].steps[&step], portion(3, 10));
        }
        assert!(worst(&[empty]).is_empty());
    }
}
