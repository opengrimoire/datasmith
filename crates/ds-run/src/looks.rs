//! Compares how the values of a file are written with the last time.
//!
//! Some files change in a way that every step still accepts: codes lose their zeros, prices lose their decimal mark,
//! dates come in the other order when no day is after the 12th, or a column is suddenly empty. Nothing misfits then, so
//! the only sign is that the values looked different before. A question is always about a change, never about a form
//! that is strange alone.

use crate::RunError;
use crate::compare::{Accepted, Asked, is_misfit, own_part};
use crate::files::{Loaded, read_note, write_note};
use crate::renamed::{becomes_rows, needed};
use crate::save::{Changed, Decision, ReadArea};
use ds_engine::Work;
use ds_engine::cache;
use ds_engine::column::results;
use ds_engine::table::{Part, Plan};
use ds_import::text::is_misread;
use ds_recipe::cells::{Outcome, State};
use ds_recipe::check::Found;
use ds_recipe::ids::{AreaId, ColumnId, StepId};
use ds_recipe::private::{
    Digits, Feature, Form, Look, Looks, Months, Portion, Private, Spread, Style,
};
use ds_recipe::program::Program;
use ds_recipe::reading::Stored;
use ds_recipe::reading::date::month_number;
use ds_recipe::reading::number::Mark;
use ds_recipe::recipe::{Action, Input, InputColumn, Recipe, RowChoices, Step, TypeChoice};
use ds_recipe::rules::shape;
use ds_recipe::words::plain;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Debug, Formatter};

/// It changes when the same values give another look.
const VERSION: u8 = 5;
/// Fewer values say nothing about the way to write them.
const ENOUGH: u64 = 3;
/// A few prices without cents can be a coincidence.
const ENOUGH_NUMBERS: u64 = 5;
/// Different texts that say how a program writes a column.
const DIFFERENT: usize = 5;
/// Values that must agree, of each hundred, to say that a column is written in one way.
const NEARLY_ALL: u128 = 80;
/// Values that can still be written like that, of each hundred, when the way is gone.
const NEARLY_NONE: u128 = 20;
/// Prices with a decimal mark, of each hundred, in a column where it is never left out.
const ALWAYS: u128 = 90;
/// Dates of fewer months are together.
const SPREAD: usize = 3;
/// Digits that the middle number wins or loses when the unit is another one, such as cents or thousands.
const OTHER_UNIT: i32 = 2;
/// Years after the last ones, or before the first ones, that are still normal.
const MORE_YEARS: i32 = 2;
/// Values of each hundred that can be far away at each end and say nothing.
const RARE: u64 = 10;
/// A column with more different words is not a list of choices.
const MOST_WORDS: usize = 12;
/// Rows for each word of such a list, at least.
const ROWS_FOR_WORD: u64 = 3;
/// Forms that a look remembers.
const MOST_FORMS: usize = 8;
/// A column with more forms is free text.
const MOST_SEEN: usize = 200;
/// A longer value is free text.
const LONGEST: usize = 60;
/// Common values that a look remembers.
const MOST_MARKS: usize = 32;
/// How much the share of rows with a value must fall to ask, in hundredths of all rows.
const LOST: u128 = 50;
/// So many values must be expected with a feature before it says something that none has it. When the rows do not depend
/// on each other, this happens by chance in fewer than one of a thousand files.
const EXPECTED: u128 = 7;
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
    /// The dates are in years far from the others.
    Years {
        /// The years of the last time.
        before: Spread,
        /// The years of now.
        now: Spread,
    },
    /// The numbers are many times larger or smaller.
    Size {
        /// The digits of the last time.
        before: Spread,
        /// The digits of now.
        now: Spread,
        /// A value of now.
        example: String,
    },
    /// The column has a few words that come again and again, and none of the old ones came.
    Words {
        /// A value of now.
        example: String,
    },
    /// Most rows had a value, and most of them have none now.
    Empty,
    /// Many values had this, and none has it now.
    Lost(Feature),
    /// Nearly all texts had this style and nearly none has it now, or the other way around.
    Rewritten {
        /// The first style that is different.
        style: Style,
        /// True when the texts have it now.
        is_new: bool,
        /// A value of now.
        example: String,
    },
    /// A program saved the letters of some texts wrong.
    Broken {
        /// A value of now.
        example: String,
    },
}

/// What an [`Unlike`] is about, without the values. An answer about one of them says nothing about the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The form of codes.
    Written,
    /// The zeros at the start of codes. True when they are gone.
    Zeros(bool),
    /// The decimal mark.
    NoMark,
    /// The order of dates.
    Dates,
    /// The years.
    Years,
    /// The size of numbers.
    Size,
    /// The words of a list.
    Words,
    /// Rows without a value.
    Empty,
    /// Something that no value has now.
    Lost(Feature),
    /// The style of texts. True when it is new.
    Rewritten(Style, bool),
    /// Damaged letters.
    Broken,
}

impl Unlike {
    /// What it is about.
    #[must_use]
    pub const fn reason(&self) -> Reason {
        match self {
            Self::Written { .. } => Reason::Written,
            Self::Zeros { are_gone, .. } => Reason::Zeros(*are_gone),
            Self::NoMark { .. } => Reason::NoMark,
            Self::Dates { .. } => Reason::Dates,
            Self::Years { .. } => Reason::Years,
            Self::Size { .. } => Reason::Size,
            Self::Words { .. } => Reason::Words,
            Self::Empty => Reason::Empty,
            Self::Lost(feature) => Reason::Lost(*feature),
            Self::Rewritten { style, is_new, .. } => Reason::Rewritten(*style, *is_new),
            Self::Broken { .. } => Reason::Broken,
        }
    }

    /// True when one sentence can say it about two columns. A new form has its own example, and the answer about dates
    /// can change one step.
    fn says_the_same(&self, other: &Self) -> bool {
        let reason = self.reason();
        let is_general = matches!(
            reason,
            Reason::Zeros(_)
                | Reason::NoMark
                | Reason::Empty
                | Reason::Broken
                | Reason::Lost(_)
                | Reason::Rewritten(..)
        );
        is_general && reason == other.reason()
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
            Self::Years { .. } => "Years",
            Self::Size { .. } => "Size",
            Self::Words { .. } => "Words",
            Self::Empty => "Empty",
            Self::Lost(_) => "Lost",
            Self::Rewritten { .. } => "Rewritten",
            Self::Broken { .. } => "Broken",
        })
    }
}

/// The look of a column, with one value to show.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub look: Look,
    example: String,
    /// A number, as it is saved.
    number: String,
    /// A text with letters that are saved wrong.
    broken: String,
    /// A text that has each style, and one that does not.
    styled: BTreeMap<Style, [String; 2]>,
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
    /// The step, and the type with the other order when it has one.
    Date(StepId, Option<TypeChoice>),
    Time,
    /// A type that is written in only one way.
    Other,
}

impl Way {
    fn new(steps: &[Step], column: ColumnId) -> Self {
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
                            Kind::Date(step.id, to.other_way())
                        }
                        TypeChoice::Time {} => Kind::Time,
                        TypeChoice::Boolean { .. } => Kind::Other,
                    };
                    own.push(step.clone());
                    return Self { steps: own, kind };
                }
                _ => continue,
            }
            own.push(step.clone());
        }
        Self {
            steps: own,
            kind: Kind::Text,
        }
    }

    /// The programs that show the values: before the type, with it, and with its other order. For a text, how it is in
    /// the file, and after the steps.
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
            Kind::Time | Kind::Other => return Ok(vec![program(&self.steps)?]),
            Kind::Text => return Ok(vec![program(&[])?, program(&self.steps)?]),
            Kind::Number(_) | Kind::Date(..) => &self.steps[..self.steps.len() - 1],
        };
        let mut all = vec![program(before)?, program(&self.steps)?];
        if let Kind::Date(_, Some(other)) = &self.kind {
            let mut steps = self.steps.clone();
            if let Some(Action::SetType { to, .. }) = steps.last_mut().map(|step| &mut step.action)
            {
                to.clone_from(other);
            }
            all.push(program(&steps)?);
        }
        Ok(all)
    }

    /// Names the steps before a type of numbers or dates. Empty for other types.
    fn base(
        &self,
        column: ColumnId,
        plan: &Plan<'_>,
        rows: RowChoices,
    ) -> Result<String, RunError> {
        let kind: &[u8] = match self.kind {
            Kind::Number(_) => b"number",
            Kind::Date(..) => b"date",
            Kind::Text | Kind::Time | Kind::Other => return Ok(String::new()),
        };
        let before = &self.steps[..self.steps.len() - 1];
        let program = Program::of(before, column, &plan.states.found, plan.private)
            .map_err(|error| RunError::NeedsValues(error.0))?;
        let steps = name_of(&[program], rows)?;
        Ok(cache::name("", &[kind, steps.as_bytes()]))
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
    /// The rows of each word, exactly as it is written. `None` when the column has too many, or longer texts.
    words: Option<BTreeMap<String, u64>>,
    accented: Portion,
    broken: u64,
    /// The first broken text in the alphabet.
    broken_example: String,
    styles: BTreeMap<Style, Portion>,
    styled: BTreeMap<Style, [String; 2]>,
}

impl Texts {
    fn new() -> Self {
        Self {
            words: Some(BTreeMap::new()),
            ..Self::default()
        }
    }

    /// A text as it is in the file. A step can take away the hidden half of a broken letter.
    fn see_letters(&mut self, text: &str, rows: u64) {
        if is_misread(text) {
            self.broken += rows;
            if self.broken_example.is_empty() || text < self.broken_example.as_str() {
                text.clone_into(&mut self.broken_example);
            }
        }
    }

    fn see(&mut self, text: &str, rows: u64) {
        self.values += rows;
        let is_accented = |letter: char| !letter.is_ascii() && letter.is_alphabetic();
        count(&mut self.accented, rows, text.contains(is_accented));
        self.see_styles(text, rows);
        if let Some(words) = &mut self.words {
            *words.entry(text.to_owned()).or_default() += rows;
            if words.len() > MOST_WORDS || text.chars().count() > LONGEST {
                self.words = None;
            }
        }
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

    fn see_styles(&mut self, text: &str, rows: u64) {
        let mut add = |style, has_it: bool| {
            count(self.styles.entry(style).or_default(), rows, has_it);
            let example = &mut self.styled.entry(style).or_default()[usize::from(!has_it)];
            if example.is_empty() || (text.len(), text) < (example.len(), example.as_str()) {
                text.clone_into(example);
            }
        };
        let (has_small, has_capital) = (
            text.contains(char::is_lowercase),
            text.contains(char::is_uppercase),
        );
        // Digits and the letters of some languages have no case.
        if has_small || has_capital {
            add(Style::Small, has_small);
            add(Style::Capital, has_capital);
        }
        add(Style::Comma, text.contains(','));
        add(Style::Spaced, text.contains(' '));
    }

    fn finish(self, steps: String) -> Seen {
        // A few texts that come again and again say nothing about the program that wrote them.
        let words = self.words.as_ref();
        let is_varied = words.is_none_or(|words| words.len() >= DIFFERENT);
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
                words: self
                    .words
                    .map(|words| choices(&words, self.values))
                    .unwrap_or_default(),
                features: BTreeMap::from([(Feature::Accented, self.accented)]),
                styles: if is_varied {
                    self.styles
                } else {
                    BTreeMap::new()
                },
                broken: self.broken,
                ..Look::default()
            },
            example,
            number: String::new(),
            broken: self.broken_example,
            styled: self.styled,
        }
    }
}

/// Adds some rows, that have what is counted or not.
const fn count(portion: &mut Portion, rows: u64, has_it: bool) {
    portion.of += rows;
    if has_it {
        portion.rows += rows;
    }
}

/// Counts what the time of a value says. A date alone has no time.
fn see_time(look: &mut Look, value: &str, rows: u64) {
    let (day, time) = value
        .split_once('T')
        .map_or((None, value), |(day, time)| (Some(day), time));
    let Some(hour) = time.split_once(':').and_then(|(hour, _)| hour.parse().ok()) else {
        return;
    };
    let hour: u32 = hour;
    *look.hours.get_or_insert(0) |= 1_u32.checked_shl(hour).unwrap_or_default();
    let features = &mut look.features;
    if day.is_some() {
        let is_timed = time.bytes().any(|digit| matches!(digit, b'1'..=b'9'));
        count(features.entry(Feature::Timed).or_default(), rows, is_timed);
    }
    let is_late = hour > 12;
    count(
        features.entry(Feature::Afternoon).or_default(),
        rows,
        is_late,
    );
}

/// A small number for each word of a list of choices. Empty when the words are not one.
fn choices(words: &BTreeMap<String, u64>, values: u64) -> Vec<u16> {
    let is_list = words.len() > 1 && values >= words.len() as u64 * ROWS_FOR_WORD;
    // The names of months are new in each file.
    if !is_list
        || words
            .keys()
            .any(|word| month_number(&plain(word)).is_some())
    {
        return Vec::new();
    }
    let words = words
        .keys()
        .map(|word| (exact(word.as_bytes()) >> 16) as u16);
    let words: BTreeSet<u16> = words.collect();
    words.into_iter().collect()
}

/// The values without the rarest ones at each end.
fn spread(rows: &BTreeMap<i32, u64>) -> Option<Spread> {
    let all: u64 = rows.values().sum();
    let at = |percent: u64| {
        let mut left = all.saturating_sub(1) * percent / 100;
        rows.iter().find_map(|(value, rows)| {
            let is_here = left < *rows;
            left = left.saturating_sub(*rows);
            is_here.then_some(*value)
        })
    };
    Some(Spread {
        least: at(RARE)?,
        middle: at(50)?,
        most: at(100 - RARE)?,
    })
}

/// The digits of a number before its decimal mark. `0.05` has -1, and a zero has none.
fn size(number: &str) -> Option<i32> {
    let number = number.trim_start_matches('-');
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let whole = whole.trim_start_matches('0');
    if !whole.is_empty() {
        return i32::try_from(whole.len()).ok();
    }
    let zeros = part.find(|digit| digit != '0')?;
    i32::try_from(zeros).ok().map(|zeros| -zeros)
}

/// A number for a value, the same one in every system (FNV-1a).
fn mark(text: &str) -> u32 {
    exact(plain(text).as_bytes())
}

fn exact(text: &[u8]) -> u32 {
    text.iter().fold(0x811c_9dc5, |mark: u32, byte| {
        (mark ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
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
    let base = way.base(column, plan, part.area.rows)?;
    if let Some(mut seen) = read_note::<Seen>(work, &note)? {
        seen.look.base = base;
        return Ok(seen);
    }
    let programs: Vec<&Program> = programs.iter().collect();
    let filled = Cell::new(Portion::default());
    let read = |see: &mut dyn FnMut(&[Outcome<'_>], u64)| {
        let see = |outcomes: &[Outcome<'_>], rows| {
            // The first one shows the text before the type, and the second one the value.
            let is_filled = outcomes.iter().take(2).next_back().is_some_and(has_value);
            let known = filled.get();
            filled.set(Portion {
                rows: known.rows + if is_filled { rows } else { 0 },
                of: known.of + rows,
            });
            see(outcomes, rows);
        };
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
            let mut texts = Texts::new();
            read(&mut |outcomes, rows| {
                let [file, outcome] = outcomes else {
                    return;
                };
                if let Some(text) = value(outcome) {
                    texts.see(text, rows);
                    texts.see_letters(value(file).unwrap_or(text), rows);
                }
            })?;
            texts.finish(String::new())
        }
        Kind::Number(mark) => {
            let mut seen = Seen::default();
            let mut with_mark = Portion::default();
            let mut sizes = BTreeMap::new();
            let mut largest = i32::MIN;
            let mut negative = Portion::default();
            read(&mut |outcomes, rows| {
                if let Some(text) = outcomes.get(1).and_then(value) {
                    count(&mut negative, rows, text.starts_with('-'));
                }
                if let [_, typed] = outcomes
                    && let Some(text) = value(typed)
                    && let Some(size) = size(text)
                {
                    *sizes.entry(size).or_default() += rows;
                    // One of the largest, the same in each run.
                    if (size, text) > (largest, seen.number.as_str()) {
                        largest = size;
                        text.clone_into(&mut seen.number);
                    }
                }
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
            seen.look.numbers = sizes.values().sum();
            seen.look.spread = spread(&sizes);
            seen.look.features.insert(Feature::Negative, negative);
            seen
        }
        Kind::Date(..) => {
            let mut seen = Seen::default();
            let mut months = (HashSet::new(), HashSet::new());
            let mut is_certain = false;
            let mut years = BTreeMap::new();
            read(&mut |outcomes, rows| {
                let (now, turned) = match outcomes {
                    [before, now] => (now, turned_month(before, now)),
                    [_, now, turned] => (now, month(turned)),
                    _ => return,
                };
                if let Some(year) = month(now).and_then(|month| month.get(..4)?.parse().ok()) {
                    *years.entry(year).or_default() += rows;
                }
                if let Some(text) = value(now) {
                    see_time(&mut seen.look, text, rows);
                }
                match (month(now), turned) {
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
            seen.look.numbers = years.values().sum();
            seen.look.spread = spread(&years);
            seen
        }
        Kind::Time => {
            let mut seen = Seen::default();
            read(&mut |outcomes, rows| {
                if let Some(text) = outcomes.first().and_then(value) {
                    seen.look.values += rows;
                    see_time(&mut seen.look, text, rows);
                }
            })?;
            seen
        }
        Kind::Other => {
            read(&mut |_, _| {})?;
            Seen::default()
        }
    };
    seen.look.steps = steps;
    seen.look.base = base;
    seen.look.filled = Some(filled.get());
    write_note(work, &note, &seen)?;
    Ok(seen)
}

fn name_of(programs: &[Program], rows: RowChoices) -> Result<String, RunError> {
    let programs = serde_json::to_vec(&(programs, rows)).map_err(|_| RunError::Unknown)?;
    Ok(cache::name("", &[&[VERSION], &programs]))
}

/// True for a cell that is not empty, also when its value does not fit.
const fn has_value(outcome: &Outcome<'_>) -> bool {
    !matches!(outcome.state, State::Blank | State::Emptied)
}

/// The text of a value that is there.
fn value<'a>(outcome: &'a Outcome<'_>) -> Option<&'a str> {
    let text = outcome.text.as_deref();
    text.filter(|text| outcome.state == State::Value && !text.is_empty())
}

/// The year and the month of a date with its day and its month turned around. Only a text of numbers can be read so.
fn turned_month(before: &Outcome<'_>, now: &Outcome<'_>) -> Option<String> {
    let text = value(before).filter(|_| before.stored == Stored::Text)?;
    let is_number = |sign: char| !sign.is_alphabetic() || sign == 'T' || sign == 'Z';
    let date = value(now).filter(|_| text.chars().all(is_number))?;
    let day = date.get(8..10).filter(|&day| day <= "12")?;
    Some(format!("{}{day}", date.get(..5)?))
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

/// True when too few values came to say how a column is written.
fn is_few(look: &Look) -> bool {
    look.values.max(look.numbers) < ENOUGH
}

/// True when two looks can be compared: the steps are the same, or only the type reads its texts in another way.
fn is_comparable(before: &Look, look: &Look) -> bool {
    before.steps == look.steps || (!before.base.is_empty() && before.base == look.base)
}

/// The look that the next run compares with. A file with a few values does not say how a column is written, so then the
/// old one stays.
fn learn(before: Option<&Look>, now: Look) -> Look {
    match before {
        Some(before) if is_few(&now) && !is_few(before) && is_comparable(before, &now) => Look {
            filled: now.filled,
            ..before.clone()
        },
        _ => now,
    }
}

/// Everything that is different now, each with its own answer. Free text and names have no form that can change.
fn unlike(before: &Look, now: &Seen, way: &Way) -> Vec<Unlike> {
    let (look, example) = (&now.look, || now.example.clone());
    if !is_comparable(before, look) {
        return Vec::new();
    }
    let mut all = Vec::new();
    all.extend(is_emptied(before, look).then_some(Unlike::Empty));
    if is_few(before) || is_few(look) {
        return all;
    }
    // With another type, the texts can be written in another way because a person said so. The values stay comparable.
    let is_same_way = before.steps == look.steps;
    if is_same_way && before.broken == 0 && look.broken >= ENOUGH {
        // Damaged letters explain every other change of a text.
        all.push(Unlike::Broken {
            example: now.broken.clone(),
        });
        return all;
    }
    match &way.kind {
        Kind::Text if is_same_way => all.extend(
            other_code(before, now)
                .or_else(|| {
                    has_other_words(before, look).then(|| Unlike::Words { example: example() })
                })
                .or_else(|| other_style(before, now)),
        ),
        Kind::Number(_) => {
            let lost_mark = |old: Portion, new: Portion| {
                let was_always = is_most(old.rows, old.of, ALWAYS);
                let is_enough = old.of >= ENOUGH_NUMBERS && new.of >= ENOUGH_NUMBERS;
                is_enough && was_always && new.rows == 0
            };
            let marks = before.with_mark.zip(look.with_mark);
            let is_lost = is_same_way && marks.is_some_and(|(old, new)| lost_mark(old, new));
            all.extend(is_lost.then(|| Unlike::NoMark { example: example() }));
            // Without its mark, an amount with two decimals is a hundred times larger. That is the same change.
            let is_explained = |size: &Unlike| {
                let grown = |before: &Spread, now: &Spread| now.middle - before.middle;
                is_lost
                    && matches!(size, Unlike::Size { before, now, .. } if grown(before, now) == OTHER_UNIT)
            };
            all.extend(other_size(before, now).filter(|size| !is_explained(size)));
        }
        Kind::Date(step, turned) => {
            all.extend(other_order(before, look, (*step, turned.as_ref())));
            let years = before.spread.zip(look.spread);
            all.extend(years.and_then(|(before, now)| other_years(before, now)));
        }
        Kind::Text | Kind::Time | Kind::Other => {}
    }
    all.extend(lost(before, look).map(Unlike::Lost));
    all
}

/// A style that nearly all texts had and nearly none has now, or the other way around. One name in capitals is normal,
/// and a complete column of them comes from another program.
fn other_style(before: &Look, now: &Seen) -> Option<Unlike> {
    before.styles.iter().find_map(|(style, old)| {
        let new = now.look.styles.get(style)?;
        let is_enough = old.of.min(new.of) >= ENOUGH_NUMBERS;
        let is_nearly_none = |portion: &Portion| !is_most(portion.rows, portion.of, NEARLY_NONE);
        let is_nearly_all = |portion: &Portion| is_most(portion.rows, portion.of, NEARLY_ALL);
        let is_gone = is_nearly_all(old) && is_nearly_none(new);
        let is_new = is_nearly_none(old) && is_nearly_all(new);
        let example = now
            .styled
            .get(style)
            .map(|both| &both[usize::from(!is_new)]);
        (is_enough && (is_gone || is_new)).then(|| Unlike::Rewritten {
            style: *style,
            is_new,
            example: example.cloned().unwrap_or_default(),
        })
    })
}

/// What many values had and none has now. The first one says the most: without a time of day, there is no afternoon.
fn lost(before: &Look, look: &Look) -> Option<Feature> {
    let is_known = |word| before.words.contains(word);
    // A list of words can come without one of them, and that word can be the one with an accent.
    let is_same_list = !before.words.is_empty() && look.words.iter().all(is_known);
    let mut features = before.features.iter();
    let gone = features.find(|(feature, old)| {
        look.features.get(feature).is_some_and(|new| {
            // old.rows / old.of * new.of >= EXPECTED, without losing digits.
            let expected = u128::from(old.rows) * u128::from(new.of);
            let is_expected = old.of > 0 && expected >= EXPECTED * u128::from(old.of);
            let is_normal = match feature {
                Feature::Accented => is_same_list,
                Feature::Afternoon => has_only_mornings(before.hours, look.hours),
                Feature::Negative | Feature::Timed => false,
            };
            new.rows == 0 && is_expected && !is_normal
        })
    });
    gone.map(|(feature, _)| *feature)
}

/// True when no morning can be an afternoon of a clock with 12 hours: 15:00 would be 3:00, and no time is at an hour
/// that is new.
fn has_only_mornings(before: Option<u32>, now: Option<u32>) -> bool {
    let (Some(before), Some(now)) = (before, now) else {
        return false;
    };
    let afternoons = (before >> 13) << 1;
    let new = afternoons & !before;
    new != 0 && now & new == 0
}

/// True when far fewer rows have a value. A column that is often empty can be empty in one file.
fn is_emptied(before: &Look, look: &Look) -> bool {
    let (Some(old), Some(new)) = (before.filled, look.filled) else {
        return false;
    };
    // old.rows / old.of - new.rows / new.of >= LOST / 100, without losing digits.
    let share = |one: Portion, other: Portion| u128::from(one.rows) * u128::from(other.of) * 100;
    let all = u128::from(old.of) * u128::from(new.of);
    old.of.min(new.of) >= ENOUGH_NUMBERS && share(old, new) >= share(new, old) + all * LOST
}

/// Codes with another form, or with other zeros at their start.
fn other_code(before: &Look, now: &Seen) -> Option<Unlike> {
    let (look, example) = (&now.look, || now.example.clone());
    let (old, new) = (main_form(before)?, look.forms.first()?);
    if old.form == new.form {
        let (old, new) = (before.digits?, look.digits?);
        let is_fixed = |digits: Digits| digits.with_zeros > 0 && digits.least == digits.most;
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

/// True when a list of a few words has only new ones. Words with digits, such as periods, are new each time.
fn has_other_words(before: &Look, look: &Look) -> bool {
    let is_list = |look: &Look| !look.words.is_empty();
    let is_code = before.forms.iter().any(|form| form.form.contains('0'));
    let is_known = |word| before.words.contains(word);
    is_list(before) && is_list(look) && !is_code && !look.words.iter().any(is_known)
}

/// Numbers with another unit. Both the middle and the ends must be somewhere else.
fn other_size(before: &Look, now: &Seen) -> Option<Unlike> {
    let (old, new) = (before.spread?, now.look.spread?);
    let is_enough = before.numbers >= ENOUGH_NUMBERS && now.look.numbers >= ENOUGH_NUMBERS;
    let is_apart = new.most < old.least || new.least > old.most;
    let is_far = (new.middle - old.middle).abs() >= OTHER_UNIT;
    (is_enough && is_apart && is_far).then(|| Unlike::Size {
        before: old,
        now: new,
        example: now.number.clone(),
    })
}

/// Dates in years that are far from the ones of the last time. The next years are normal.
fn other_years(before: Spread, now: Spread) -> Option<Unlike> {
    let margin = before.most - before.least + MORE_YEARS;
    let is_far = now.most > before.most + margin || now.least < before.least - margin;
    is_far.then_some(Unlike::Years { before, now })
}

/// Dates that are together in only one of the two orders.
fn other_order(
    before: &Look,
    look: &Look,
    (step, turned): (StepId, Option<&TypeChoice>),
) -> Option<Unlike> {
    let now = look.months?;
    let is_wide = |many: usize, few: usize| many >= SPREAD && few * SPREAD <= many;
    let is_together = is_wide(now.now, now.turned);
    // Dates on the first day of each month always look like this, until somebody turns them around.
    let was_so = before
        .months
        .is_some_and(|months| months.turned < months.now);
    let is_apart = is_wide(now.turned, now.now)
        && before
            .months
            .is_some_and(|months| is_wide(months.now, months.turned));
    ((is_together && !was_so) || is_apart).then(|| Unlike::Dates {
        step,
        months: now,
        turned: turned.cloned(),
    })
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
            !part.area.places_of_rows().any(|place| place == *id)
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
            let way = Way::new(&plan.table.steps, column.id);
            let before = known.and_then(|looks| looks.get(&column.id));
            for changed in &read.changed {
                let (Some(before), Some(own)) = (before, own_part(plan, read.area, changed)) else {
                    continue;
                };
                let now = look(work, plan, &own, (column.id, &way))?;
                for unlike in unlike(before, &now, &way) {
                    let is_order = unlike.reason() == Reason::Dates;
                    if !is_order || !is_answered(&way, changed, accepted) {
                        asked.push((column.id, unlike, changed));
                    }
                }
            }
            let is_same = |before: &&Look| {
                let programs = way.programs(column.id, &plan.states.found, plan.private);
                let steps = programs.and_then(|programs| name_of(&programs, part.area.rows));
                read.changed.is_empty() && steps.is_ok_and(|steps| steps == before.steps)
            };
            let now = match before.filter(is_same) {
                Some(before) => Look {
                    base: way.base(column.id, plan, part.area.rows)?,
                    ..before.clone()
                },
                None => learn(before, look(work, plan, part, (column.id, &way))?.look),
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

/// True when a person already said that the dates of the step are read as before.
fn is_answered(way: &Way, changed: &Changed, accepted: &Accepted) -> bool {
    let step = way.steps.iter().rev();
    let mut step = step.filter(|step| matches!(step.action, Action::SetType { .. }));
    step.next().is_some_and(|step| {
        let asked = Asked::OtherWay(step.id);
        accepted.files.contains(&(asked, changed.hash.clone()))
    })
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
        let mut texts = Texts::new();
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
            .into_iter()
            .next()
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
            ..Seen::default()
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
            ..Seen::default()
        }
    }

    /// Numbers with these digits before the mark.
    fn sized(sizes: impl IntoIterator<Item = i32>) -> Seen {
        let mut rows = BTreeMap::new();
        for size in sizes {
            *rows.entry(size).or_default() += 1;
        }
        let mut seen = numbers(0, 0);
        seen.look.numbers = rows.values().sum();
        seen.look.spread = spread(&rows);
        seen
    }

    /// Certain dates of these years.
    fn years(years: impl IntoIterator<Item = i32>) -> Seen {
        let mut seen = sized(years);
        seen.look.with_mark = None;
        seen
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
        let is_asked = |before: &Seen, now: &Seen| !unlike(&before.look, now, &kind).is_empty();
        assert!(is_asked(&numbers(40, 40), &none));
        assert!(!is_asked(&numbers(20, 40), &none), "it mixed them before");
        assert!(!is_asked(&numbers(40, 40), &numbers(1, 40)));
        assert!(!is_asked(&numbers(40, 40), &numbers(0, 4)), "too few");
    }

    #[test]
    fn dates_are_different_when_the_other_order_brings_them_together() {
        let turned = TypeChoice::Text {};
        let kind = way(Kind::Date(StepId(1), Some(turned)));
        let is_asked = |before: &Seen, now: &Seen| !unlike(&before.look, now, &kind).is_empty();
        let normal = dates(None);
        assert!(is_asked(&normal, &dates(Some((12, 1)))));
        assert!(!is_asked(&normal, &dates(Some((1, 12)))));
        assert!(!is_asked(&normal, &dates(Some((2, 1)))));
        let first_days = dates(Some((12, 1)));
        assert!(!is_asked(&first_days, &dates(Some((12, 1)))));
        assert!(!is_asked(&first_days, &dates(None)));
        assert!(is_asked(&first_days, &dates(Some((1, 12)))));
    }

    #[test]
    fn numbers_with_another_unit_are_different_and_larger_ones_are_not() {
        assert_eq!(size("-1250.5"), Some(4));
        assert_eq!(size("0.05"), Some(-1));
        assert_eq!(size("0.5"), Some(0));
        assert_eq!(size("0"), None);
        let kind = way(Kind::Number(Mark::Point));
        let is_asked = |before: &Seen, now: &Seen| !unlike(&before.look, now, &kind).is_empty();
        let thousands = sized([4, 5, 5, 5, 5, 5, 6]);
        assert!(is_asked(&thousands, &sized([1, 2, 2, 2, 2, 2, 3])));
        assert!(is_asked(&sized([1, 2, 2, 2, 2, 2, 3]), &thousands));
        assert!(!is_asked(&thousands, &sized([5, 6, 6, 6, 6, 6, 7])));
        assert!(!is_asked(&thousands, &sized([2, 2, 2])), "too few");
        let wide = sized([1, 1, 2, 3, 4, 5, 6, 6]);
        assert!(!is_asked(&wide, &sized([1, 1, 1, 1, 1, 2])), "it had them");
    }

    #[test]
    fn dates_of_far_years_are_different_and_the_next_years_are_not() {
        let kind = way(Kind::Date(StepId(1), None));
        let is_asked = |before: &Seen, now: &Seen| !unlike(&before.look, now, &kind).is_empty();
        let before = years([2026; 30]);
        assert!(is_asked(&before, &years(2001..2029)));
        assert!(!is_asked(&before, &years([2027; 30])));
        assert!(!is_asked(&before, &years([2024; 30])));
        let one = (0..30).map(|row| if row == 0 { 1926 } else { 2026 });
        assert!(!is_asked(&before, &years(one)), "one date is a mistake");
        let births = years(1950..2005);
        assert!(!is_asked(&births, &years(1940..2010)));
    }

    #[test]
    fn a_list_of_words_is_different_when_none_of_them_comes_again() {
        let list = |words: &[&str]| texts((0..30).map(|row| words[row % words.len()].to_owned()));
        let before = list(&["Paid", "Open", "Late"]);
        let is_asked = |now: &Seen| matches!(change(&before, now), Some(Unlike::Words { .. }));
        assert!(is_asked(&list(&["PAID", "OPEN", "LATE"])));
        assert!(is_asked(&list(&["1", "2", "3"])));
        assert!(!is_asked(&list(&["Paid", "Sent"])), "one came again");
        assert!(!is_asked(&list(&["Sent"])), "one word is no list");
        assert_eq!(
            change(&list(&["January", "May"]), &list(&["June", "July"])),
            None
        );
        assert_eq!(
            change(&list(&["Week 1", "Week 2"]), &list(&["Week 3", "Week 4"])),
            None
        );
    }

    #[test]
    fn a_column_that_loses_most_of_its_values_is_different() {
        let filled = |rows, of| {
            let mut seen = texts([]);
            seen.look.filled = Some(Portion { rows, of });
            seen
        };
        let change = |before: (u64, u64), now: (u64, u64)| {
            change(&filled(before.0, before.1), &filled(now.0, now.1))
        };
        assert_eq!(change((96, 96), (0, 101)), Some(Unlike::Empty));
        assert_eq!(change((60, 100), (1, 10)), Some(Unlike::Empty));
        assert_eq!(change((100, 100), (51, 100)), None);
        assert_eq!(change((40, 100), (0, 100)), None, "often empty");
        assert_eq!(change((0, 100), (100, 100)), None, "more values");
        assert_eq!(change((4, 4), (0, 100)), None, "a few rows say nothing");
    }

    #[test]
    fn a_feature_of_many_values_that_none_has_now_is_lost() {
        let with = |feature, rows, of| {
            let mut seen = Seen::default();
            seen.look.values = of;
            seen.look.features.insert(feature, Portion { rows, of });
            seen
        };
        let negative = |rows, of| with(Feature::Negative, rows, of);
        let gone = Some(Unlike::Lost(Feature::Negative));
        assert_eq!(change(&negative(8, 79), &negative(0, 85)), gone);
        assert_eq!(change(&negative(8, 79), &negative(1, 85)), None);
        assert_eq!(change(&negative(2, 79), &negative(0, 85)), None, "rare");
        assert_eq!(change(&negative(40, 80), &negative(0, 9)), None, "short");
        assert_eq!(change(&negative(0, 79), &negative(9, 85)), None, "new");
        let timed = |rows| {
            let mut seen = with(Feature::Afternoon, rows / 2, 80);
            let all = Portion { rows, of: 80 };
            seen.look.features.insert(Feature::Timed, all);
            seen
        };
        let gone = Some(Unlike::Lost(Feature::Timed));
        assert_eq!(change(&timed(80), &timed(0)), gone, "one reason is enough");
    }

    #[test]
    fn names_in_another_style_are_different_and_a_few_of_them_are_not() {
        const NAMES: [&str; 6] = [
            "Ana Ruiz Mora",
            "Luis Paz",
            "Eva Sosa Gil",
            "Raúl Peña",
            "Noé Lara",
            "Iris Vega Solís",
        ];
        let before = named(&NAMES);
        let styled = |names: &[String]| texts(names.iter().cloned());
        let capital: Vec<String> = NAMES.iter().map(|name| name.to_uppercase()).collect();
        let rewritten = |style, is_new, example: &str| {
            Some(Unlike::Rewritten {
                style,
                is_new,
                example: example.to_owned(),
            })
        };
        let gone = rewritten(Style::Small, false, "LUIS PAZ");
        assert_eq!(change(&before, &styled(&capital)), gone);
        let back = rewritten(Style::Small, true, "Luis Paz");
        assert_eq!(change(&styled(&capital), &before), back);
        let small: Vec<String> = NAMES.iter().map(|name| name.to_lowercase()).collect();
        let gone = rewritten(Style::Capital, false, "luis paz");
        assert_eq!(change(&before, &styled(&small)), gone);
        let turned: Vec<String> = NAMES
            .iter()
            .filter_map(|name| name.split_once(' '))
            .map(|(first, last)| format!("{last}, {first}"))
            .collect();
        let new = rewritten(Style::Comma, true, "Paz, Luis");
        assert_eq!(change(&before, &styled(&turned)), new);
        let joined: Vec<String> = NAMES.iter().map(|name| name.replace(' ', "_")).collect();
        let gone = rewritten(Style::Spaced, false, "Luis_Paz");
        assert_eq!(change(&before, &styled(&joined)), gone);

        let mut mixed: Vec<String> = NAMES.iter().map(|&name| name.to_owned()).collect();
        mixed.extend(["ACME, S.A.".to_owned(), "PAZ, LUIS".to_owned()]);
        assert_eq!(change(&before, &styled(&mixed)), None, "a few");
        assert_eq!(change(&styled(&mixed), &before), None, "a few less");
        let same = ["ACME, S.A.", "ACME, S.A.", "PEÑA, LUIS"].map(str::to_owned);
        let same: Vec<String> = same.iter().cycle().take(15).cloned().collect();
        let same = styled(&same);
        assert_eq!(change(&before, &same), None, "the same few names");
    }

    #[test]
    fn a_time_says_if_it_is_in_the_afternoon() {
        let seen = |value| {
            let mut look = Look::default();
            see_time(&mut look, value, 1);
            let rows = |feature| look.features.get(&feature).map(|portion| portion.rows);
            (rows(Feature::Timed), rows(Feature::Afternoon))
        };
        assert_eq!(seen("2026-02-03"), (None, None));
        assert_eq!(seen("2026-02-03T00:00:00"), (Some(0), Some(0)));
        assert_eq!(seen("2026-02-03T00:00:01"), (Some(1), Some(0)));
        assert_eq!(seen("2026-02-03T13:00:00"), (Some(1), Some(1)));
        assert_eq!(seen("12:59:00"), (None, Some(0)));
    }

    #[test]
    fn a_month_with_only_mornings_is_normal_and_a_clock_with_12_hours_is_not() {
        let at = |hours: std::ops::Range<u32>, turn: fn(u32) -> u32| {
            let mut seen = Seen::default();
            for hour in hours.cycle().take(60) {
                see_time(&mut seen.look, &format!("{:02}:30:00", turn(hour)), 1);
                seen.look.values += 1;
            }
            seen
        };
        let same = |hour| hour;
        let twelve = |hour| (hour + 11) % 12 + 1;
        let gone = Some(Unlike::Lost(Feature::Afternoon));
        assert_eq!(change(&at(8..18, same), &at(8..12, same)), None);
        assert_eq!(change(&at(8..18, same), &at(8..18, twelve)), gone);
        let nights = "a clock of a whole day cannot show the difference";
        assert_eq!(change(&at(0..24, same), &at(0..12, same)), gone, "{nights}");
    }

    #[test]
    fn accents_that_are_gone_are_different_and_a_word_that_does_not_come_is_not() {
        let names = |names: &[&str]| named(&names.repeat(12));
        let before = names(&["Raúl Gómez", "Ana Ruiz", "Peter Parker"]);
        let after = names(&["Raul Gomez", "Ana Ruiz", "Peter Parker", "Eva Sol"]);
        let gone = Some(Unlike::Lost(Feature::Accented));
        assert_eq!(change(&before, &after), gone);
        let before = names(&["Venta", "Cambio", "Devolución"]);
        assert_eq!(change(&before, &names(&["Venta", "Cambio"])), None);
        assert_eq!(change(&before, &names(&["Venta", "Devolucion"])), gone);
        assert_eq!(change(&before, &named(&["Venta"; 40])), None);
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
