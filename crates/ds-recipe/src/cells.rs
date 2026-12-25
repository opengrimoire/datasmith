//! What the steps of a table do with one cell.
//!
//! The preview of a page, the complete run and the measurements all use this one function, so a person never sees
//! another value than the one that is saved.

use crate::check::ColumnType;
use crate::ids::{ColumnId, StepId};
use crate::private::{Private, Value};
use crate::reading::{Reading, Stored};
use crate::recipe::{Action, Case, Clean, Misfits, Step};
use crate::words::{is_blank, is_hidden, plain, trimmed};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Debug, Formatter};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// The most digits of an exact number in the database.
const DECIMAL_DIGITS: usize = 38;

/// What a cell is after some steps. An empty cell, a word for a missing value and a value that does not fit are
/// different answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The file has nothing there.
    Blank,
    /// A step made it empty, for example because its word means that there is no value.
    Emptied,
    /// It has a value.
    Value,
    /// It does not fit the type, so its row cannot stay.
    Misfit,
    /// It did not fit the type, and the person decided to leave it empty.
    MisfitEmptied,
}

impl State {
    /// All of them. The place of each one is its number in the working data.
    pub const ALL: [Self; 5] = [
        Self::Blank,
        Self::Emptied,
        Self::Value,
        Self::Misfit,
        Self::MisfitEmptied,
    ];

    /// Its number in the working data.
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::Blank => 0,
            Self::Emptied => 1,
            Self::Value => 2,
            Self::Misfit => 3,
            Self::MisfitEmptied => 4,
        }
    }
}

/// A cell after some steps.
#[derive(Clone, PartialEq, Eq)]
pub struct Outcome<'a> {
    /// The text of a value, or the text that does not fit. `None` when the cell is empty.
    pub text: Option<Cow<'a, str>>,
    /// How the text was stored when the steps ended, or when it did not fit. A repair is about this text and kind,
    /// which can be different from the cell of the file.
    pub stored: Stored,
    /// What it is.
    pub state: State,
}

/// It says the state, and never the text.
impl Debug for Outcome<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Outcome({:?})", self.state)
    }
}

/// The steps of a table that change one column, with their values.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
pub struct Program {
    changes: Vec<Change>,
}

/// It says how many changes there are, and never their values.
impl Debug for Program {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "Program({})", self.changes.len())
    }
}

/// One change of a cell.
#[derive(Clone, PartialEq, Eq, Serialize)]
enum Change {
    Clean(Clean),
    Missing(BTreeSet<String>),
    Replace(BTreeMap<String, Vec<(Stored, Option<String>)>>),
    Type {
        reading: Reading,
        kind: ColumnType,
        empty: bool,
    },
    /// Turns a text into yes or no, for a condition.
    Contains(String),
}

/// A step whose values are not in the private part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeedsValues(pub StepId);

impl Program {
    /// Collects what some steps do with a column.
    ///
    /// # Errors
    ///
    /// When the values of a step are not there. A step never does nothing in silence.
    pub fn of(steps: &[Step], column: ColumnId, private: &Private) -> Result<Self, NeedsValues> {
        let mut changes = Vec::new();
        for step in steps.iter().filter(|step| !step.off) {
            let missing = NeedsValues(step.id);
            match &step.action {
                Action::Clean { columns, how } if columns.contains(&column) => {
                    changes.push(Change::Clean(*how));
                }
                Action::Missing { column: id, words } if *id == column => {
                    let Some(Value::Texts(words)) = private.values.get(words) else {
                        return Err(missing);
                    };
                    let words = words.iter().map(|word| trimmed(word).to_owned()).collect();
                    changes.push(Change::Missing(words));
                }
                Action::Replace { column: id, pairs } if *id == column => {
                    let Some(Value::Pairs(pairs)) = private.values.get(pairs) else {
                        return Err(missing);
                    };
                    let mut map: BTreeMap<String, Vec<_>> = BTreeMap::new();
                    for pair in pairs {
                        let from = if is_blank(&pair.from) { "" } else { &pair.from };
                        let known = map.entry(from.to_owned()).or_default();
                        if known.iter().all(|(stored, _)| *stored != pair.stored) {
                            let to = pair.to.clone().filter(|to| !is_blank(to));
                            known.push((pair.stored, to));
                        }
                    }
                    changes.push(Change::Replace(map));
                }
                Action::SetType {
                    column: id,
                    to,
                    misfits,
                } if *id == column => changes.push(Change::Type {
                    reading: Reading::of(to, private).ok_or(missing)?,
                    kind: to.into(),
                    empty: *misfits == Misfits::Empty,
                }),
                _ => {}
            }
        }
        Ok(Self { changes })
    }

    /// The same steps, and then the question if the text has a part. Case and accents do not count.
    #[must_use]
    pub fn contains(mut self, part: &str) -> Self {
        self.changes.push(Change::Contains(plain(part)));
        self
    }

    /// True when every text stays as it is, so the column does not need a pass.
    ///
    /// It is only right for a source table that already has nothing in the blank cells, by the rule of
    /// [`is_blank`]. An error of a formula does not fit any type. Only a text file has none, so the caller says it.
    #[must_use]
    pub fn keeps_all(&self, only_text: bool) -> bool {
        self.changes.iter().all(|change| {
            let text = matches!(change, Change::Type { reading, .. } if *reading == Reading::Text);
            text && only_text
        })
    }

    /// Runs the steps over a cell.
    #[must_use]
    pub fn run<'a>(&self, text: &'a str, stored: Stored) -> Outcome<'a> {
        let state = if is_blank(text) {
            State::Blank
        } else {
            State::Value
        };
        self.run_from(text, stored, state)
    }

    /// The text that a person can change in a cell.
    ///
    /// A person writes text in the form of the column, but a spreadsheet stores a number or a day in its own form. A
    /// stored `1.255` is `1,255` in a column with a decimal comma, because there `1.255` means another number.
    #[must_use]
    pub fn write<'a>(&self, text: &'a str, stored: Stored) -> Cow<'a, str> {
        let same = Cow::Borrowed(text);
        if stored == Stored::Text {
            return same;
        }
        let mut readings = self.changes.iter().filter_map(|change| match change {
            Change::Type { reading, .. } => Some(reading),
            _ => None,
        });
        let written = readings.next().and_then(|reading| {
            let value = reading.convert(text, stored).ok()?;
            reading.write(&value)
        });
        let result = |text, stored| {
            let outcome = self.run(text, stored);
            (outcome.state, outcome.text.map(Cow::into_owned))
        };
        match written {
            Some(written) if result(&written, Stored::Text) == result(text, stored) => {
                Cow::Owned(written)
            }
            _ => same,
        }
    }

    /// The result for the rows of an area that does not have the column.
    ///
    /// Nobody could write anything there, so it is not the same as an empty cell: it never means no.
    #[must_use]
    pub fn absent(&self) -> Outcome<'static> {
        self.run_from("", Stored::Text, State::Emptied)
    }

    fn run_from<'a>(&self, text: &'a str, stored: Stored, state: State) -> Outcome<'a> {
        let mut stored = stored;
        let mut state = state;
        let mut text = Cow::Borrowed(text);
        for change in &self.changes {
            let full = state == State::Value;
            match change {
                Change::Clean(how) if full => {
                    if stored == Stored::Text {
                        text = Cow::Owned(clean(&text, *how));
                        // A lonely accent leaves nothing.
                        if is_blank(&text) {
                            state = State::Emptied;
                        }
                    }
                }
                Change::Missing(words) if full => {
                    if words.contains(trimmed(&text)) {
                        state = State::Emptied;
                    }
                }
                Change::Replace(map) => {
                    // An empty cell has no kind, so a repair of empty cells is always about text.
                    let (from, kind) = if full {
                        (text.as_ref(), stored)
                    } else {
                        ("", Stored::Text)
                    };
                    let to = map
                        .get(from)
                        .and_then(|known| known.iter().find(|(stored, _)| *stored == kind));
                    match to {
                        Some((_, Some(to))) => {
                            text = Cow::Owned(to.clone());
                            // A person wrote it, so it follows the mark and the formats of the column.
                            stored = Stored::Text;
                            state = State::Value;
                        }
                        Some((_, None)) => state = State::Emptied,
                        None => {}
                    }
                }
                Change::Type {
                    reading,
                    kind,
                    empty,
                } => {
                    if full {
                        match reading.convert(&text, stored) {
                            Ok(value) if holds(*kind, &value) => {
                                text = Cow::Owned(value);
                                stored = Stored::Text;
                            }
                            _ if *empty => state = State::MisfitEmptied,
                            _ => {
                                state = State::Misfit;
                                break;
                            }
                        }
                    } else if state == State::Blank && blank_is_no(reading) {
                        text = Cow::Borrowed("false");
                        state = State::Value;
                    }
                }
                Change::Contains(part) => {
                    let found = full && plain(&text).contains(part.as_str());
                    text = Cow::Borrowed(if found { "true" } else { "false" });
                    state = State::Value;
                }
                Change::Clean(_) | Change::Missing(_) => {}
            }
        }
        let text = matches!(state, State::Value | State::Misfit).then_some(text);
        Outcome {
            text,
            state,
            stored,
        }
    }
}

/// True for a column with one word for yes, where nothing means no. A word for a missing value is still not a no.
const fn blank_is_no(reading: &Reading) -> bool {
    matches!(reading, Reading::Boolean { values: Some(values) } if values.no.is_none())
}

/// True when the type of the database can hold a canonical text exactly.
#[must_use]
pub fn holds(kind: ColumnType, text: &str) -> bool {
    match kind {
        ColumnType::Raw | ColumnType::Text | ColumnType::Time | ColumnType::Boolean => true,
        ColumnType::Integer => text.parse::<i64>().is_ok(),
        ColumnType::Decimal { scale } => {
            let whole = text.split_once('.').map_or(text, |(whole, _)| whole);
            whole.trim_start_matches('-').len() + usize::from(scale) <= DECIMAL_DIGITS
        }
        // No database agrees about the year 0.
        ColumnType::Date | ColumnType::DateTime => !text.starts_with("0000"),
    }
}

/// Changes how a text is written.
#[must_use]
pub fn clean(text: &str, how: Clean) -> String {
    let mut text = text.to_owned();
    if how.spaces {
        let seen: String = text.chars().filter(|&letter| !is_hidden(letter)).collect();
        text = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    if how.accents {
        text = without_accents(&text);
    }
    match how.case {
        None => text,
        Some(Case::Lower) => text.to_lowercase(),
        Some(Case::Upper) => text.to_uppercase(),
        Some(Case::Words) => in_words(&text),
    }
}

/// Removes accents. The `ñ` stays, because it is another letter and not an `n` with an accent.
fn without_accents(text: &str) -> String {
    const TILDE: char = '\u{303}';
    let mut result = String::with_capacity(text.len());
    let mut last = ' ';
    for letter in text.nfd() {
        let is_enye = letter == TILDE && matches!(last, 'n' | 'N');
        if is_enye || !is_combining_mark(letter) {
            result.push(letter);
        }
        last = letter;
    }
    result.nfc().collect()
}

/// A capital at the start of each word, and small letters after it.
pub(crate) fn in_words(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut inside = false;
    for letter in text.chars() {
        if inside {
            result.extend(letter.to_lowercase());
        } else {
            result.extend(letter.to_uppercase());
        }
        inside = letter.is_alphanumeric()
            || is_combining_mark(letter)
            || (inside && matches!(letter, '\'' | '\u{2019}'));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{Outcome, Program, State, clean};
    use crate::ids::{ColumnId, StepId, ValueId};
    use crate::private::{Pair, Private, Value};
    use crate::reading::Stored;
    use crate::reading::number::Mark;
    use crate::recipe::{Action, Case, Clean, Misfits, Step, TypeChoice};

    const COLUMN: ColumnId = ColumnId(1);

    fn steps(actions: Vec<Action>) -> Vec<Step> {
        let step = |(id, action)| Step {
            id: StepId(id),
            off: false,
            open: false,
            action,
        };
        (10..).zip(actions).map(step).collect()
    }

    fn typed(to: TypeChoice, misfits: Misfits) -> Action {
        Action::SetType {
            column: COLUMN,
            to,
            misfits,
        }
    }

    fn program(actions: Vec<Action>, values: Vec<Value>) -> Program {
        let mut private = Private::default();
        private.values.extend((1..).map(ValueId).zip(values));
        Program::of(&steps(actions), COLUMN, &private).unwrap()
    }

    fn see(program: &Program, text: &str, stored: Stored) -> (Option<String>, State) {
        let Outcome { text, state, .. } = program.run(text, stored);
        (text.map(std::borrow::Cow::into_owned), state)
    }

    fn value(text: &str) -> (Option<String>, State) {
        (Some(text.to_owned()), State::Value)
    }

    const COMMA: TypeChoice = TypeChoice::Decimal {
        mark: Mark::Comma,
        scale: 3,
        unit: None,
    };

    #[test]
    fn empty_missing_and_misfit_are_different() {
        let missing = Action::Missing {
            column: COLUMN,
            words: ValueId(1),
        };
        let words = vec![Value::Texts(vec!["N/A".to_owned()])];
        let program = program(vec![missing, typed(COMMA, Misfits::SetAside)], words);
        assert_eq!(
            see(&program, " \u{200b}", Stored::Text),
            (None, State::Blank)
        );
        assert_eq!(see(&program, " N/A ", Stored::Text), (None, State::Emptied));
        assert_eq!(
            see(&program, "n/a", Stored::Text),
            (Some("n/a".to_owned()), State::Misfit)
        );
        assert_eq!(see(&program, "1.234,5", Stored::Text), value("1234.5"));
    }

    #[test]
    fn a_stored_value_is_changed_in_the_form_of_its_column() {
        let decimals = program(vec![typed(COMMA, Misfits::SetAside)], Vec::new());
        assert_eq!(decimals.write("1.2", Stored::Number), "1,2");
        assert_eq!(decimals.write("1.2", Stored::Text), "1.2");
        // What does not fit stays as it is.
        assert_eq!(decimals.write("2026-03-01", Stored::Date), "2026-03-01");
        let none = program(Vec::new(), Vec::new());
        assert_eq!(none.write("1.2", Stored::Number), "1.2");
    }

    #[test]
    fn a_repair_is_about_one_kind_of_value_and_gives_text() {
        let replace = Action::Replace {
            column: COLUMN,
            pairs: ValueId(1),
        };
        let pairs = Value::Pairs(vec![Pair {
            from: "1.234".to_owned(),
            stored: Stored::Number,
            to: Some("1.500".to_owned()),
        }]);
        let program = program(vec![replace, typed(COMMA, Misfits::SetAside)], vec![pairs]);
        assert_eq!(see(&program, "1.234", Stored::Number), value("1500"));
        assert_eq!(see(&program, "1.234", Stored::Text), value("1234"));
        assert_eq!(see(&program, "1.235", Stored::Number), value("1.235"));
    }

    #[test]
    fn a_repair_can_be_repaired_with_what_the_result_says() {
        let whole = TypeChoice::Integer {
            mark: Mark::Point,
            unit: None,
        };
        let replace = |values| Action::Replace {
            column: COLUMN,
            pairs: ValueId(values),
        };
        let pair = |from: &str, stored, to: &str| {
            Value::Pairs(vec![Pair {
                from: from.to_owned(),
                stored,
                to: Some(to.to_owned()),
            }])
        };
        let first = pair("1.5", Stored::Number, "one");
        let once = program(
            vec![replace(1), typed(whole.clone(), Misfits::SetAside)],
            vec![first.clone()],
        );
        let wrong = once.run("1.5", Stored::Number);
        assert_eq!((wrong.state, wrong.stored), (State::Misfit, Stored::Text));
        let second = pair(&wrong.text.unwrap(), wrong.stored, "2");
        let twice = program(
            vec![replace(1), replace(2), typed(whole, Misfits::SetAside)],
            vec![first, second],
        );
        assert_eq!(see(&twice, "1.5", Stored::Number), value("2"));
    }

    #[test]
    fn a_column_that_is_not_there_never_means_no() {
        let words = Some(ValueId(1));
        let actions = vec![typed(TypeChoice::Boolean { words }, Misfits::SetAside)];
        let program = program(actions, vec![Value::Texts(vec!["X".to_owned()])]);
        assert_eq!(see(&program, "", Stored::Text), value("false"));
        assert_eq!(
            (program.absent().text, program.absent().state),
            (None, State::Emptied)
        );
    }

    #[test]
    fn a_text_that_cleaning_leaves_without_letters_is_empty() {
        let how = Clean {
            spaces: false,
            accents: true,
            case: None,
        };
        let columns = vec![COLUMN];
        let program = program(vec![Action::Clean { columns, how }], vec![]);
        assert_eq!(
            see(&program, "\u{301}", Stored::Text),
            (None, State::Emptied)
        );
    }

    #[test]
    fn nothing_is_no_only_where_the_file_has_nothing() {
        let words = Some(ValueId(2));
        let actions = vec![
            Action::Missing {
                column: COLUMN,
                words: ValueId(1),
            },
            typed(TypeChoice::Boolean { words }, Misfits::SetAside),
        ];
        let texts = |text: &str| Value::Texts(vec![text.to_owned()]);
        let program = program(actions, vec![texts("?"), texts("X")]);
        assert_eq!(see(&program, "x", Stored::Text), value("true"));
        assert_eq!(see(&program, "", Stored::Text), value("false"));
        assert_eq!(see(&program, "?", Stored::Text), (None, State::Emptied));
    }

    #[test]
    fn a_value_that_the_database_cannot_hold_does_not_fit() {
        let whole = TypeChoice::Integer {
            mark: Mark::Point,
            unit: None,
        };
        let set_aside = program(vec![typed(whole.clone(), Misfits::SetAside)], vec![]);
        let long = "9223372036854775808";
        assert_eq!(see(&set_aside, long, Stored::Text).1, State::Misfit);
        assert_eq!(
            see(&set_aside, "9223372036854775807", Stored::Text).1,
            State::Value
        );
        assert_eq!(see(&set_aside, "#REF!", Stored::Error).1, State::Misfit);
        let empty = program(vec![typed(whole, Misfits::Empty)], vec![]);
        assert_eq!(
            see(&empty, long, Stored::Text),
            (None, State::MisfitEmptied)
        );
    }

    #[test]
    fn a_step_without_its_values_says_it() {
        let missing = Action::Missing {
            column: COLUMN,
            words: ValueId(1),
        };
        let found = Program::of(&steps(vec![missing]), COLUMN, &Private::default());
        assert_eq!(found, Err(super::NeedsValues(StepId(10))));
    }

    #[test]
    fn a_condition_does_not_look_at_case_and_accents() {
        let program = Program::default().contains("MÓVIL");
        assert_eq!(see(&program, "Teléfono movil", Stored::Text), value("true"));
        assert_eq!(see(&program, "", Stored::Text), value("false"));
    }

    #[test]
    fn cleaning_keeps_the_letters_of_spanish() {
        let how = Clean {
            spaces: true,
            accents: true,
            case: Some(Case::Words),
        };
        assert_eq!(
            clean("  MARÍA\u{a0} \u{200b}ÑÁÑEZ  o'neill-paz ", how),
            "Maria Ñañez O'neill-Paz"
        );
    }
}
