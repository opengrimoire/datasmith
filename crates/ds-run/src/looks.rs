//! Compares how the values of a file are written with the last time.
//!
//! Some files change in a way that every step still accepts: codes lose their zeros, prices lose their decimal mark, or
//! dates come in the other order when no day is after the 12th. Nothing misfits then, so the only sign is that the
//! values looked different before. A question is always about a change, never about a form that is strange alone.

use crate::RunError;
use crate::compare::{Accepted, Asked, is_misfit, own_part};
use crate::files::{Loaded, read_note, write_note};
use crate::renamed::{becomes_rows, needed};
use crate::save::{Changed, Decision, ReadArea};
use ds_engine::Work;
use ds_engine::cache;
use ds_engine::column::results;
use ds_engine::table::{Part, Plan};
use ds_recipe::cells::{Outcome, State};
use ds_recipe::check::Found;
use ds_recipe::ids::{AreaId, ColumnId, StepId};
use ds_recipe::private::{Digits, Form, Look, Looks, Months, Portion, Private};
use ds_recipe::program::Program;
use ds_recipe::reading::Stored;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{Action, Input, InputColumn, Recipe, RowChoices, Step, TypeChoice};
use ds_recipe::rules::shape;
use ds_recipe::words::plain;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Debug, Formatter};

/// It changes when the same values give another look.
const VERSION: u8 = 1;
/// Fewer values say nothing about the way to write them.
const ENOUGH: u64 = 3;
/// A few prices without cents can be a coincidence.
const ENOUGH_NUMBERS: u64 = 5;
/// Values that must agree, of each hundred, to say that a column is written in one way.
const NEARLY_ALL: u128 = 80;
/// Values that can still be written like that, of each hundred, when the way is gone.
const NEARLY_NONE: u128 = 20;
/// Prices with a decimal mark, of each hundred, in a column where it is never left out.
const ALWAYS: u128 = 90;
/// Dates of fewer months are together.
const SPREAD: usize = 3;
/// Forms that a look remembers.
const MOST_FORMS: usize = 8;
/// A column with more forms is free text.
const MOST_SEEN: usize = 200;
/// A longer value is free text.
const LONGEST: usize = 60;
/// Common values that a look remembers.
const MOST_MARKS: usize = 32;
/// With more different values, the common ones say little.
const MOST_DIFFERENT: usize = 5_000;

/// What is different in the way to write the values of a column.
#[derive(Clone, PartialEq, Eq)]
pub enum Unlike {
    /// Codes have another form.
    Written {
        /// The form of the last time, with a sign for each letter and digit.
        before: String,
        /// A value of now.
        example: String,
    },
    /// Codes have lost the zeros at their start, or have new ones.
    Zeros {
        /// True when they were there before.
        are_gone: bool,
        /// A value of now.
        example: String,
    },
    /// No number has a decimal mark anymore.
    NoMark {
        /// A value of now.
        example: String,
    },
    /// The dates are in many months, and in the other order they are together.
    Dates {
        /// The step that reads them.
        step: StepId,
        /// The months in each order.
        months: Months,
        /// The type that reads them in the other order. `None` when the step reads other files too.
        turned: Option<TypeChoice>,
    },
}

impl Unlike {
    /// True when one sentence can say it about two columns. A new form has its own example, and the answer about dates
    /// can change one step.
    const fn says_the_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Zeros { are_gone: one, .. }, Self::Zeros { are_gone: two, .. }) => *one == *two,
            (Self::NoMark { .. }, Self::NoMark { .. }) => true,
            _ => false,
        }
    }
}

/// It never shows the values.
impl Debug for Unlike {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Written { .. } => "Written",
            Self::Zeros { .. } => "Zeros",
            Self::NoMark { .. } => "NoMark",
            Self::Dates { .. } => "Dates",
        })
    }
}

/// The look of a column, with one value to show.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub look: Look,
    example: String,
}

/// How the steps read a column.
struct Way {
    /// The steps before the type, and the type.
    steps: Vec<Step>,
    kind: Kind,
}

enum Kind {
    Text,
    Number(Mark),
    /// The step, and the type with the other order.
    Date(StepId, TypeChoice),
}

impl Way {
    /// `None` for a type that is written in only one way.
    fn new(steps: &[Step], column: ColumnId) -> Option<Self> {
        let mut own = Vec::new();
        for step in steps.iter().filter(|step| !step.off) {
            match &step.action {
                Action::Clean { columns, .. } if columns.contains(&column) => {}
                Action::Missing { column: one, .. } | Action::Replace { column: one, .. }
                    if *one == column => {}
                Action::SetType {
                    column: one, to, ..
                } if *one == column => {
                    let kind = match to {
                        TypeChoice::Text {} => Kind::Text,
                        TypeChoice::Integer { mark, .. } | TypeChoice::Decimal { mark, .. } => {
                            Kind::Number(*mark)
                        }
                        TypeChoice::Date { .. } | TypeChoice::DateTime { .. } => {
                            Kind::Date(step.id, to.other_way()?)
                        }
                        TypeChoice::Time {} | TypeChoice::Boolean { .. } => return None,
                    };
                    own.push(step.clone());
                    return Some(Self { steps: own, kind });
                }
                _ => continue,
            }
            own.push(step.clone());
        }
        Some(Self {
            steps: own,
            kind: Kind::Text,
        })
    }

    /// The programs that show the values: before the type, with it, and with its other order.
    fn programs(
        &self,
        column: ColumnId,
        found: &Found,
        private: &Private,
    ) -> Result<Vec<Program>, RunError> {
        let program = |steps: &[Step]| {
            Program::of(steps, column, found, private)
                .map_err(|error| RunError::NeedsValues(error.0))
        };
        let before = match &self.kind {
            Kind::Text => return Ok(vec![program(&self.steps)?]),
            Kind::Number(_) | Kind::Date(..) => &self.steps[..self.steps.len() - 1],
        };
        let mut all = vec![program(before)?, program(&self.steps)?];
        if let Kind::Date(_, other) = &self.kind {
            let mut steps = self.steps.clone();
            if let Some(Action::SetType { to, .. }) = steps.last_mut().map(|step| &mut step.action)
            {
                to.clone_from(other);
            }
            all.push(program(&steps)?);
        }
        Ok(all)
    }
}

/// Collects the forms of a text column.
#[derive(Default)]
struct Texts {
    values: u64,
    forms: HashMap<String, (String, u64)>,
    is_free: bool,
    /// The shortest value of each form, and the first one of them in the alphabet.
    examples: HashMap<String, String>,
    digits: Option<Digits>,
    marks: HashMap<u32, u64>,
    is_different: bool,
}

impl Texts {
    fn see(&mut self, text: &str, rows: u64) {
        self.values += rows;
        if !self.is_different {
            *self.marks.entry(mark(text)).or_default() += rows;
            self.is_different = self.marks.len() > MOST_DIFFERENT;
        }
        if self.is_free || text.chars().count() > LONGEST {
            self.is_free = true;
            return;
        }
        let form = form(text);
        let known = self.forms.entry(form.clone());
        let (shown, all) = known.or_insert_with(|| (shape(text), 0));
        *all += rows;
        let own = shape(text);
        if (own.len(), &own) < (shown.len(), &*shown) {
            *shown = own;
        }
        let example = self.examples.entry(form);
        let example = example.or_insert_with(|| text.to_owned());
        if (text.len(), text) < (example.len(), example.as_str()) {
            text.clone_into(example);
        }
        self.is_free = self.forms.len() > MOST_SEEN;
        if let Some((length, has_zero)) = first_digits(text) {
            let zeros = if has_zero { rows } else { 0 };
            let digits = self.digits.get_or_insert(Digits {
                least: length,
                most: length,
                with_zeros: 0,
            });
            digits.least = digits.least.min(length);
            digits.most = digits.most.max(length);
            digits.with_zeros += zeros;
        }
    }

    fn finish(self, steps: String) -> Seen {
        let mut forms: Vec<Form> = if self.is_free {
            Vec::new()
        } else {
            let forms = self.forms.into_iter();
            forms
                .map(|(form, (shape, rows))| Form { form, shape, rows })
                .collect()
        };
        // The engine gives the values in no fixed order.
        forms.sort_by(|one, other| (other.rows, &one.form).cmp(&(one.rows, &other.form)));
        let example = forms.first().and_then(|form| self.examples.get(&form.form));
        let example = example.cloned().unwrap_or_default();
        forms.truncate(MOST_FORMS);
        let mut marks: Vec<(u32, u64)> = if self.is_different {
            Vec::new()
        } else {
            self.marks
                .into_iter()
                .filter(|(_, rows)| *rows > 1)
                .collect()
        };
        marks.sort_by(|one, other| (other.1, one.0).cmp(&(one.1, other.0)));
        // The high half says enough to compare two columns, and too little to find a value.
        let marks = marks.iter().take(MOST_MARKS);
        let marks: BTreeSet<u16> = marks
            .map(|(mark, _)| u16::try_from(mark >> 16).unwrap_or_default())
            .collect();
        Seen {
            look: Look {
                steps,
                values: self.values,
                digits: self.digits.filter(|_| !forms.is_empty()),
                forms,
                marks: marks.into_iter().collect(),
                ..Look::default()
            },
            example,
        }
    }
}

/// A number for a value, the same one in every system (FNV-1a).
fn mark(text: &str) -> u32 {
    let bytes = plain(text).into_bytes().into_iter();
    bytes.fold(0x811c_9dc5, |mark: u32, byte| {
        (mark ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// The form of a value: one sign for some letters or digits together. Equal words after another count one time, so names
/// with one and with three words are the same.
fn form(text: &str) -> String {
    let mut form = String::new();
    for sign in shape(text.trim()).chars() {
        if !(matches!(sign, 'A' | 'a' | '0' | ' ') && form.ends_with(sign)) {
            form.push(sign);
        }
    }
    let mut words: Vec<&str> = form.split(' ').collect();
    words.dedup();
    words.join(" ")
}

/// The length of the first number in a text, and if it starts with a zero that says nothing about its value.
fn first_digits(text: &str) -> Option<(usize, bool)> {
    let start = text.find(|letter: char| letter.is_ascii_digit())?;
    let digits = text[start..].bytes().take_while(u8::is_ascii_digit);
    let length = digits.count();
    Some((length, length > 1 && text[start..].starts_with('0')))
}

/// True when a text has the decimal mark before its last digits.
fn has_mark(text: &str, mark: Mark) -> bool {
    let mark = match mark {
        Mark::Point => '.',
        Mark::Comma => ',',
    };
    let rest = text.rsplit_once(mark).map(|(_, rest)| rest);
    rest.is_some_and(|rest| rest.starts_with(|letter: char| letter.is_ascii_digit()))
}

/// Looks at the values of one column in the rows of a part.
fn look(
    work: &Work,
    plan: &Plan<'_>,
    part: &Part<'_>,
    (column, way): (ColumnId, &Way),
) -> Result<Seen, RunError> {
    let programs = way.programs(column, &plan.states.found, plan.private)?;
    let place = |column| plan.place(part, column);
    let steps = name_of(&programs, part.area.rows)?;
    let place_of = programs.iter().flat_map(Program::files).map(place);
    let place_of: Vec<Option<usize>> = place_of.collect();
    let place_of = serde_json::to_vec(&place_of).map_err(|_| RunError::Unknown)?;
    let note = cache::name(
        "p",
        &[
            &[VERSION],
            b"look",
            part.source.as_bytes(),
            steps.as_bytes(),
            &place_of,
        ],
    );
    if let Some(seen) = read_note(work, &note)? {
        return Ok(seen);
    }
    let programs: Vec<&Program> = programs.iter().collect();
    let read = |see: &mut dyn FnMut(&[Outcome<'_>], u64)| {
        results(
            work,
            &part.source,
            part.shape,
            part.area.rows,
            &programs,
            place,
            see,
        )
    };
    let mut seen = match &way.kind {
        Kind::Text => {
            let mut texts = Texts::default();
            read(&mut |outcomes, rows| {
                if let [outcome] = outcomes
                    && let Some(text) = value(outcome)
                {
                    texts.see(text, rows);
                }
            })?;
            texts.finish(String::new())
        }
        Kind::Number(mark) => {
            let mut seen = Seen::default();
            let mut with_mark = Portion::default();
            read(&mut |outcomes, rows| {
                // A number of a spreadsheet has no text that can lose a mark.
                if let [before, typed] = outcomes
                    && let Some(text) = value(before).filter(|_| before.stored == Stored::Text)
                    && typed.state == State::Value
                {
                    with_mark.of += rows;
                    if has_mark(text, *mark) {
                        with_mark.rows += rows;
                    } else if seen.example.is_empty()
                        || (text.len(), text) > (seen.example.len(), seen.example.as_str())
                    {
                        // The longest one shows best that its mark is gone.
                        text.clone_into(&mut seen.example);
                    }
                }
            })?;
            seen.look.values = with_mark.of;
            seen.look.with_mark = Some(with_mark);
            seen
        }
        Kind::Date(..) => {
            let mut seen = Seen::default();
            let mut months = (HashSet::new(), HashSet::new());
            let mut is_certain = false;
            read(&mut |outcomes, rows| {
                let [_, now, turned] = outcomes else {
                    return;
                };
                match (month(now), month(turned)) {
                    (Some(now), Some(turned)) => {
                        months.0.insert(now);
                        months.1.insert(turned);
                    }
                    (None, None) => return,
                    _ => is_certain = true,
                }
                seen.look.values += rows;
            })?;
            seen.look.months = (!is_certain).then_some(Months {
                now: months.0.len(),
                turned: months.1.len(),
            });
            seen
        }
    };
    seen.look.steps = steps;
    write_note(work, &note, &seen)?;
    Ok(seen)
}

fn name_of(programs: &[Program], rows: RowChoices) -> Result<String, RunError> {
    let programs = serde_json::to_vec(&(programs, rows)).map_err(|_| RunError::Unknown)?;
    Ok(cache::name("", &[&[VERSION], &programs]))
}

/// The text of a value that is there.
fn value<'a>(outcome: &'a Outcome<'_>) -> Option<&'a str> {
    let text = outcome.text.as_deref();
    text.filter(|text| outcome.state == State::Value && !text.is_empty())
}

/// The year and the month of a date.
fn month(outcome: &Outcome<'_>) -> Option<String> {
    if is_misfit(outcome.state) {
        return None;
    }
    value(outcome)?.get(..7).map(str::to_owned)
}

/// The look of a new column that no step knows.
pub(crate) fn of_file(
    work: &Work,
    loaded: &Loaded,
    rows: RowChoices,
    place: usize,
) -> Result<Look, RunError> {
    let column = ColumnId(0);
    let program = Program::of(&[], column, &Found::new(), &Private::default());
    let program = program.map_err(|error| RunError::NeedsValues(error.0))?;
    let mut texts = Texts::default();
    let see = |outcomes: &[Outcome<'_>], rows| {
        for text in outcomes.iter().filter_map(value) {
            texts.see(text, rows);
        }
    };
    let (source, shape) = (&loaded.source, loaded.shape());
    results(work, source, shape, rows, &[&program], |_| Some(place), see)?;
    Ok(texts.finish(String::new()).look)
}

/// A part of a whole, in hundredths, compared without losing digits.
fn is_most(rows: u64, of: u64, percent: u128) -> bool {
    u128::from(rows) * 100 >= u128::from(of) * percent
}

/// The form of nearly all values.
fn main_form(look: &Look) -> Option<&Form> {
    let first = look.forms.first();
    first.filter(|form| is_most(form.rows, look.values, NEARLY_ALL))
}

/// The rows with a form.
fn rows_like(look: &Look, form: &str) -> u64 {
    let mut forms = look.forms.iter();
    forms
        .find(|known| known.form == form)
        .map_or(0, |form| form.rows)
}

/// True when both columns have the same code, such as a letter and some digits.
pub(crate) fn is_same_code(one: &Look, other: &Look) -> bool {
    let (Some(one), Some(other)) = (main_form(one), main_form(other)) else {
        return false;
    };
    one.form == other.form && one.form.contains('0')
}

/// True when most of the common values of one column are common in the other too.
pub(crate) fn has_same_values(one: &Look, other: &Look) -> bool {
    let known: BTreeSet<u16> = one.marks.iter().copied().collect();
    let both = other.marks.iter().filter(|mark| known.contains(mark));
    let both = both.count();
    both > 1 && both * 2 >= one.marks.len().min(other.marks.len())
}

/// What is different now. Free text and names have no form that can change.
fn unlike(before: &Look, now: &Seen, way: &Way) -> Option<Unlike> {
    let (look, example) = (&now.look, || now.example.clone());
    if before.steps != look.steps || before.values < ENOUGH || look.values < ENOUGH {
        return None;
    }
    match &way.kind {
        Kind::Text => {
            let (old, new) = (main_form(before)?, look.forms.first()?);
            if old.form == new.form {
                let (old, new) = (before.digits?, look.digits?);
                let is_fixed =
                    |digits: Digits| digits.with_zeros > 0 && digits.least == digits.most;
                let are_gone = is_fixed(old) && new.with_zeros == 0 && new.least < old.least;
                let are_new = is_fixed(new) && old.with_zeros == 0 && old.least < new.least;
                return (are_gone || are_new).then(|| Unlike::Zeros {
                    are_gone,
                    example: example(),
                });
            }
            let is_code = old.form.contains('0');
            let is_gone = !is_most(rows_like(look, &old.form), look.values, NEARLY_NONE);
            let is_new = !is_most(rows_like(before, &new.form), before.values, NEARLY_NONE);
            (is_code && is_gone && is_new).then(|| Unlike::Written {
                before: old.shape.clone(),
                example: example(),
            })
        }
        Kind::Number(_) => {
            let (old, new) = (before.with_mark?, look.with_mark?);
            let was_always = is_most(old.rows, old.of, ALWAYS);
            let is_enough = old.of >= ENOUGH_NUMBERS && new.of >= ENOUGH_NUMBERS;
            (is_enough && was_always && new.rows == 0)
                .then(|| Unlike::NoMark { example: example() })
        }
        Kind::Date(step, turned) => {
            let now = look.months?;
            let is_together =
                |months: Months| months.now >= SPREAD && months.turned * SPREAD <= months.now;
            // Dates on the first day of each month always look like this.
            let was_so = before
                .months
                .is_some_and(|months| months.turned < months.now);
            (is_together(now) && !was_so).then(|| Unlike::Dates {
                step: *step,
                months: now,
                turned: Some(turned.clone()),
            })
        }
    }
}

/// The columns of a table that take one of an area, and that a look can say something about.
fn columns_of<'a>(
    recipe: &'a Recipe,
    plan: &Plan<'a>,
    part: &'a Part<'_>,
    needed: &'a BTreeSet<ColumnId>,
) -> impl Iterator<Item = &'a InputColumn> {
    let columns = match &plan.table.input {
        Input::Areas { columns, .. } => columns.as_slice(),
        Input::Split { .. } => &[],
    };
    columns.iter().filter(move |column| {
        let mut from = column.from.iter();
        from.any(|id| {
            Some(*id) != part.area.file
                && part.places.contains_key(id)
                && needed.contains(id)
                && !becomes_rows(recipe, *id)
        })
    })
}

/// Asks when the values of a file that changed are written in another way, although each step can read them. It also
/// writes down how they look now, for the next run.
pub(crate) fn other_look(
    work: &Work,
    (recipe, plan): (&Recipe, &Plan<'_>),
    files: &[ReadArea],
    accepted: &Accepted,
    learned: &mut BTreeMap<AreaId, Looks>,
) -> Result<Option<Decision>, RunError> {
    let needed = needed(recipe);
    for part in &plan.parts {
        let Some(read) = files.iter().find(|read| read.area == part.area.id) else {
            continue;
        };
        let known = plan.private.looks.get(&read.area);
        let mut asked: Vec<(ColumnId, Unlike, &Changed)> = Vec::new();
        for column in columns_of(recipe, plan, part, &needed) {
            let Some(way) = Way::new(&plan.table.steps, column.id) else {
                continue;
            };
            let before = known.and_then(|looks| looks.get(&column.id));
            for changed in &read.changed {
                let (Some(before), Some(own)) = (before, own_part(plan, read.area, changed)) else {
                    continue;
                };
                if is_answered(&way, changed, accepted) {
                    continue;
                }
                let now = look(work, plan, &own, (column.id, &way))?;
                if let Some(unlike) = unlike(before, &now, &way) {
                    asked.push((column.id, unlike, changed));
                }
            }
            let is_same = |before: &&Look| {
                let programs = way.programs(column.id, &plan.states.found, plan.private);
                let steps = programs.and_then(|programs| name_of(&programs, part.area.rows));
                read.changed.is_empty() && steps.is_ok_and(|steps| steps == before.steps)
            };
            let now = match before.filter(is_same) {
                Some(before) => before.clone(),
                None => look(work, plan, part, (column.id, &way))?.look,
            };
            let area = learned.entry(read.area).or_default();
            area.insert(column.id, now);
        }
        if let Some(decision) = ask(plan, read.area, asked, accepted) {
            return Ok(Some(decision));
        }
    }
    Ok(None)
}

/// True when a person already said that the values of the step are read as before.
fn is_answered(way: &Way, changed: &Changed, accepted: &Accepted) -> bool {
    let step = way.steps.iter().rev();
    let mut step = step.filter(|step| matches!(step.action, Action::SetType { .. }));
    let is_known = |asked| accepted.files.contains(&(asked, changed.hash.clone()));
    step.next()
        .is_some_and(|step| is_known(Asked::NoFit(step.id)) || is_known(Asked::OtherWay(step.id)))
}

/// One question for the columns of a file with the same change.
fn ask(
    plan: &Plan<'_>,
    area: AreaId,
    mut asked: Vec<(ColumnId, Unlike, &Changed)>,
    accepted: &Accepted,
) -> Option<Decision> {
    while !asked.is_empty() {
        let (column, mut unlike, changed) = asked.remove(0);
        let mut columns = vec![column];
        asked.retain(|(other, reason, file)| {
            let is_same = file.hash == changed.hash && unlike.says_the_same(reason);
            if is_same {
                columns.push(*other);
            }
            !is_same
        });
        let is_alone = changed.file.is_none()
            && matches!(&plan.table.input, Input::Areas { areas, .. } if areas.len() == 1);
        if let Unlike::Dates { turned, .. } = &mut unlike
            && !is_alone
        {
            *turned = None;
        }
        let decision = Decision::OtherLook {
            area,
            table: plan.table.id,
            columns,
            unlike,
            hash: changed.hash.clone(),
        };
        let decision = match &changed.file {
            Some((source, name)) => decision.in_folder(*source, name, &changed.hash),
            None => decision,
        };
        if let Some(decision) = accepted.open(decision) {
            return Some(decision);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The look of a text column with these values.
    fn texts(values: impl IntoIterator<Item = String>) -> Seen {
        let mut texts = Texts::default();
        for value in values {
            texts.see(&value, 1);
        }
        texts.finish(String::new())
    }

    fn way(kind: Kind) -> Way {
        Way {
            steps: Vec::new(),
            kind,
        }
    }

    fn change(before: &Seen, now: &Seen) -> Option<Unlike> {
        unlike(&before.look, now, &way(Kind::Text))
    }

    fn named(names: &[&str]) -> Seen {
        texts(names.iter().map(|&name| name.to_owned()))
    }

    /// A number column in which some values have a decimal mark.
    fn numbers(rows: u64, of: u64) -> Seen {
        let look = Look {
            values: of,
            with_mark: Some(Portion { rows, of }),
            ..Look::default()
        };
        Seen {
            look,
            example: "1250".to_owned(),
        }
    }

    /// Dates that can all be read in two ways, or not.
    fn dates(months: Option<(usize, usize)>) -> Seen {
        let look = Look {
            values: 30,
            months: months.map(|(now, turned)| Months { now, turned }),
            ..Look::default()
        };
        Seen {
            look,
            example: String::new(),
        }
    }

    #[test]
    fn a_form_says_how_a_value_is_written_and_not_how_long_it_is() {
        assert_eq!(form("N-00012"), "A-0");
        assert_eq!(form("N-1"), "A-0");
        assert_eq!(form("Ana María López"), form("Ana López"));
        assert_ne!(form("N00012"), form("N-00012"));
        assert_eq!(first_digits("N-00012"), Some((5, true)));
        assert_eq!(first_digits("0"), Some((1, false)));
        assert_eq!(first_digits("North"), None);
        assert!(has_mark("$1,250.50", Mark::Point));
        assert!(!has_mark("$1,250", Mark::Point));
        assert!(!has_mark("Total.", Mark::Point));
    }

    #[test]
    fn codes_that_grow_look_the_same() {
        let before = texts((990..=999).map(|number| format!("A{number}")));
        let now = texts((1_000..1_010).map(|number| format!("A{number}")));
        assert_eq!(change(&before, &now), None);
        let before = texts((90..100).map(|number| format!("{number:05}")));
        let now = texts((99_995..100_005).map(|number| format!("{number:05}")));
        assert_eq!(change(&before, &now), None);
    }

    #[test]
    fn codes_that_lose_or_win_zeros_are_different() {
        let with = texts((90..110).map(|number| format!("{number:05}")));
        let without = texts((110..130).map(|number| number.to_string()));
        let gone = change(&with, &without);
        assert!(
            matches!(gone, Some(Unlike::Zeros { are_gone: true, example }) if example == "110")
        );
        let new = change(&without, &with);
        assert!(matches!(
            new,
            Some(Unlike::Zeros {
                are_gone: false,
                ..
            })
        ));
    }

    #[test]
    fn codes_with_a_new_sign_are_different_and_names_never_are() {
        let before = texts((1..20).map(|number| format!("N{number:05}")));
        let now = texts((20..40).map(|number| format!("N-{number:05}")));
        let Some(Unlike::Written { before, example }) = change(&before, &now) else {
            panic!("the codes have another form");
        };
        assert_eq!((&*before, &*example), ("A00000", "N-00020"));

        let cities = named(&["Lyon", "Paris", "Rouen", "Brest"]);
        let others = named(&["SAINT-MALO", "AIX 2", "LE HAVRE", "NICE"]);
        assert_eq!(change(&cities, &others), None);
        let notes = named(&["Paid 3 of 4", "waits for 2", "Sent. 12 boxes!", "ok"]);
        assert_eq!(change(&notes, &others), None);
    }

    #[test]
    fn a_few_values_and_other_steps_say_nothing() {
        let before = texts((1..20).map(|number| format!("{number:05}")));
        let few = named(&["21", "22"]);
        assert_eq!(change(&before, &few), None);
        let mut now = texts((20..40).map(|number| number.to_string()));
        now.look.steps = "other".to_owned();
        assert_eq!(change(&before, &now), None);
    }

    #[test]
    fn prices_without_a_mark_are_different_only_when_all_had_one() {
        let kind = way(Kind::Number(Mark::Point));
        let none = numbers(0, 40);
        let is_asked = |before: &Seen, now: &Seen| unlike(&before.look, now, &kind).is_some();
        assert!(is_asked(&numbers(40, 40), &none));
        assert!(!is_asked(&numbers(20, 40), &none), "it mixed them before");
        assert!(!is_asked(&numbers(40, 40), &numbers(1, 40)));
        assert!(!is_asked(&numbers(40, 40), &numbers(0, 4)), "too few");
    }

    #[test]
    fn dates_are_different_when_the_other_order_brings_them_together() {
        let turned = TypeChoice::Text {};
        let kind = way(Kind::Date(StepId(1), turned));
        let is_asked = |before: &Seen, now: &Seen| unlike(&before.look, now, &kind).is_some();
        let normal = dates(None);
        assert!(is_asked(&normal, &dates(Some((12, 1)))));
        assert!(!is_asked(&normal, &dates(Some((1, 12)))));
        assert!(!is_asked(&normal, &dates(Some((2, 1)))));
        let first_days = dates(Some((12, 1)));
        assert!(!is_asked(&first_days, &dates(Some((12, 1)))));
    }

    #[test]
    fn two_columns_with_the_same_words_or_codes_are_alike() {
        let repeated = |names: &[&str]| {
            let names = names.iter().flat_map(|name| [*name; 3]);
            texts(names.map(str::to_owned)).look
        };
        let cities = repeated(&["Lyon", "Paris", "Rouen"]);
        assert!(has_same_values(
            &cities,
            &repeated(&["PARIS", "Rouen", "Brest"])
        ));
        assert!(!has_same_values(
            &cities,
            &repeated(&["sent", "waits", "late"])
        ));
        let codes = |sign: &str| texts((1..9).map(|number| format!("{sign}{number:04}"))).look;
        assert!(is_same_code(&codes("N"), &codes("F")));
        assert!(!is_same_code(&codes("N"), &cities));
    }

    #[test]
    fn a_look_has_no_value_in_it() {
        let seen = texts((1..9).map(|number| format!("Quetzalcoatl {number}")));
        let look = serde_json::to_string(&seen.look).unwrap();
        assert!(!look.contains("Quetzal"), "{look}");
    }
}
