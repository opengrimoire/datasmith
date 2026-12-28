//! What the interface sees. These types are its contract, so a change inside of a recipe does not change a screen.

use crate::rules::{RuleInput, RuleKind};
use crate::server::ServerView;
use crate::steps::{AloneRows, ConditionInput, Kept, conditions_of};
use ds_engine::rows::Reason;
use ds_import::layout::Start;
use ds_model::{ColumnQuestion, ColumnWarning, spellings};
use ds_output::compared;
use ds_project::runs;
use ds_recipe::cells;
use ds_recipe::check::{self, ColumnType};
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId};
use ds_recipe::private::{self, Private, Value};
use ds_recipe::reading::date::{self, ShortYears};
use ds_recipe::reading::number::{self, Unit};
use ds_recipe::reading::text;
use ds_recipe::recipe::{self, Action, TypeChoice};
use ds_run::prepare::Snapshot;
use ds_run::propose::Keep;
use ds_run::{RunError, run, tables};
use serde::{Deserialize, Serialize};

/// Copies an enum of another crate, with a way there and back.
macro_rules! mirror {
    ($($(#[$note:meta])* $name:ident = $other:path { $($(#[$each:meta])* $variant:ident),+ $(,)? })+) => {$(
        $(#[$note])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(test, derive(ts_rs::TS))]
        #[serde(rename_all = "camelCase")]
        pub enum $name { $($(#[$each])* $variant),+ }

        impl From<$other> for $name {
            fn from(other: $other) -> Self {
                use $other as Other;
                match other { $(Other::$variant => Self::$variant),+ }
            }
        }

        impl From<$name> for $other {
            fn from(own: $name) -> Self {
                use $other as Other;
                match own { $($name::$variant => Other::$variant),+ }
            }
        }
    )+};
}

mirror! {
    /// Why a part of a database is not read.
    WhyOut = ds_import::WhyOut {
        /// It is a view, which has no rows of its own.
        View,
        /// Another program makes its rows.
        Virtual,
        /// It has no rows.
        Empty,
        /// It has files, pictures, damaged letters or values over the limit.
        Content,
        /// It is damaged.
        Unreadable,
        /// It has lists inside its lists.
        Lists,
        /// The user of the server cannot read it.
        Denied,
        /// The server hides some of its rows from this user.
        Hidden,
    }
    /// Why a server cannot be used.
    ConnectionProblem = ds_postgres::Refusal {
        /// The place has a name with a character that no name can have, or a port that is not one.
        Name,
        /// The shell of this program has settings for Postgres that would change the connection.
        Environment,
        /// No computer has this name.
        NoComputer,
        /// The computer is there, but nothing listens on this port.
        NoServer,
        /// Nothing answered in time.
        NoAnswer,
        /// Something answered that is not Postgres, or it hung up.
        NotPostgres,
        /// The server has no TLS.
        NoTls,
        /// The certificate comes from an authority that this computer does not know.
        Authority,
        /// The certificate is for another computer name.
        OtherComputer,
        /// The certificate is too old, or not valid for another reason.
        Certificate,
        /// The file with the certificate of the authority cannot be read.
        AuthorityFile,
        /// The user or the password is wrong.
        Login,
        /// The server does not accept this user from this computer, or not with this protection.
        NotAllowed,
        /// The server does not have this database.
        NoDatabase,
        /// The server has no free connection, or it starts or stops now.
        Busy,
        /// The server is older than the oldest version that is supported.
        TooOld,
        /// The database keeps its texts in another way than UTF-8.
        Encoding,
        /// The server only reads, because it is a copy of another one.
        ReadOnly,
        /// The database does not have this schema.
        NoSchema,
        /// The user cannot use the schema.
        NoSchemaRight,
        /// The user cannot create tables in the schema, or the schema.
        NoCreateRight,
        /// The user cannot make tables for the time of the work.
        NoTemporaryRight,
    }
    /// Something that some values of a column have.
    Feature = private::Feature {
        /// A number below zero.
        Negative,
        /// A date with a time that is not midnight.
        Timed,
        /// A time from 13:00 on.
        Afternoon,
        /// A text with a letter that English does not have.
        Accented,
    }
    /// What happens with rows that say something else than the table that a step makes.
    ConflictChoice = recipe::Conflicts {
        /// The most common values count.
        MostCommon,
        /// The last values count.
        Last,
        /// They wait for a person.
        SetAside,
    }
    /// What a run does with a database that is already there.
    WayChoice = recipe::Way {
        /// It makes the tables again.
        Replace,
        /// It adds the rows that the database does not have.
        Add,
        /// It adds rows, and changes the ones with the same key.
        Update,
    }
    /// What happens with rows that have other values in the database.
    OthersChoice = recipe::Others {
        /// The database keeps its values.
        Keep,
        /// The database gets the values of the files.
        Update,
    }
    /// What happens with a value of the database when the cell of the file is empty.
    BlanksChoice = recipe::Blanks {
        /// The database keeps its value.
        Keep,
        /// The database loses it.
        Empty,
    }
    /// What a thing of other people in a database is.
    ThingKind = compared::Kind {
        /// A table.
        Table,
        /// A view.
        View,
        /// An index.
        Index,
        /// A trigger.
        Trigger,
        /// A rule about who sees which rows.
        Policy,
        /// Something else that belongs to a table.
        Other,
    }
    /// What happens with rows that refer to a row of another table that is not there.
    PartnerChoice = recipe::WithoutPartner {
        /// They wait for a person.
        SetAside,
        /// Their reference becomes empty.
        Empty,
        /// The other table gets a row that only has the key.
        Add,
    }
    /// What happens with rows that are perhaps not data.
    RowChoice = recipe::RowChoice {
        /// They are data.
        Keep,
        /// They are not data.
        Remove,
        /// They wait for a person.
        SetAside,
    }
    /// What the reading of a table was not sure about.
    AreaDoubt = recipe::AreaDoubt {
        /// The letters.
        Letters,
        /// Which rows are the header.
        Header,
        /// Rows that the spreadsheet hides.
        HiddenRows,
        /// Rows that look like totals.
        DoubtfulTotals,
        /// Rows with only one cell.
        SingleCells,
    }
    /// Why two values look like the same thing.
    Alike = spellings::Alike {
        /// Only the case, the accents, the spaces or the signs are different.
        Writing,
        /// The words have another order.
        Order,
        /// One or two letters are different.
        Letters,
    }
    /// What a value says about the rows of a group.
    Summary = recipe::Summary {
        /// The number of rows, or of cells with a value.
        Count,
        /// The sum.
        Sum,
        /// The average.
        Average,
        /// The smallest value.
        Smallest,
        /// The largest value.
        Largest,
        /// The first value.
        First,
        /// The last value.
        Last,
    }
    /// What happens with values that do not fit a type.
    Misfits = recipe::Misfits {
        /// Their row waits for a person.
        SetAside,
        /// The cell is empty.
        Empty,
        /// The run stops.
        Stop,
    }
    /// The mark between a number and its decimals.
    Mark = number::Mark {
        /// `1,234.50`
        Point,
        /// `1.234,50`
        Comma,
    }
    /// How a date is written.
    DateFormat = date::DateFormat {
        /// `2026-01-31`
        YearFirst,
        /// `31/01/2026`
        DayFirst,
        /// `01/31/2026`
        MonthFirst,
        /// `31 ene 2026`
        Named,
        /// The number of a spreadsheet.
        Serial,
    }
    /// The letters of a text file.
    Encoding = text::Encoding {
        /// UTF-8.
        Utf8,
        /// UTF-16, small part first.
        Utf16Le,
        /// UTF-16, large part first.
        Utf16Be,
        /// Windows in the west of Europe and in America.
        Windows1252,
        /// Windows in the center of Europe.
        Windows1250,
        /// The old letters of DOS.
        Dos850,
        /// Old computers of Apple.
        Macintosh,
    }
    /// What a cell is.
    CellState = cells::State {
        /// The file has nothing here.
        Blank,
        /// A decision made it empty.
        Emptied,
        /// A value.
        Value,
        /// It does not fit the type of its column.
        Misfit,
        /// It did not fit, and a decision made it empty.
        MisfitEmptied,
    }
    /// The case of letters.
    Case = recipe::Case {
        /// `ana lópez`
        Lower,
        /// `ANA LÓPEZ`
        Upper,
        /// `Ana López`
        Words,
    }
    /// What stands between two parts of a text.
    Separator = recipe::Separator {
        /// Nothing.
        Nothing,
        /// Spaces.
        Space,
        /// A comma.
        Comma,
        /// A semicolon.
        Semicolon,
        /// A dash.
        Dash,
        /// A slash.
        Slash,
        /// A point.
        Point,
        /// A colon.
        Colon,
        /// An underscore.
        Underscore,
        /// A vertical line.
        Bar,
        /// The end of a line.
        Line,
    }
    /// A side of a text.
    Side = recipe::Side {
        /// Where it starts.
        Start,
        /// Where it ends.
        End,
    }
    /// How a run ended.
    RunOutcome = runs::Outcome {
        /// It works, or it ended without a word.
        Started,
        /// The database has the new tables.
        Saved,
        /// The files and the decisions are the ones of the last time, so nothing changed.
        NothingNew,
        /// It waits for an answer.
        NeedsDecision,
        /// It did not work.
        Failed,
        /// A person stopped it.
        Cancelled,
    }
    /// What a run needed, or what was wrong.
    RunCause = runs::Cause {
        /// Questions are open.
        Questions,
        /// A file is not there or cannot be read.
        File,
        /// A file does not look like the one before.
        Shape,
        /// Values do not fit.
        Misfits,
        /// A rule does not hold.
        Rule,
        /// Rows have the same key.
        Key,
        /// Rows do not fit with another table.
        Tables,
        /// The place has something else.
        Destination,
        /// A workbook cannot have one of the tables.
        Workbook,
        /// The result cannot be written.
        Write,
        /// The server cannot be used, or the work with it did not end.
        Server,
        /// Nobody knows if the server kept the result.
        Unsure,
        /// A step has no values on this computer.
        Step,
        /// A protected copy would show too much.
        Protection,
        /// The program or the computer.
        Program,
    }
    /// Where long work is.
    WorkState = run::State {
        /// It reads files.
        Reading,
        /// It converts values.
        Preparing,
        /// It looks at the result.
        Checking,
        /// It writes the database.
        Saving,
        /// It is complete.
        Finished,
        /// It waits for an answer.
        NeedsDecision,
        /// It did not work.
        Failed,
        /// A person stopped it.
        Cancelled,
    }
}

/// What names each row of a table.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum KeyChoice {
    /// Columns of the table.
    Columns {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// A number that the app gives.
    Generated {
        /// The name of its column.
        name: String,
    },
}

mirror! {
    /// What a column says about a person.
    ClassName = ds_recipe::about::Class {
        /// It names one person.
        Identifies,
        /// Others can know it.
        Describes,
        /// It can hurt somebody.
        Sensitive,
        /// Text that somebody wrote.
        FreeText,
        /// It is not about a person.
        Other,
    }

    /// The kind of an identifier.
    IdentifierName = ds_recipe::about::Identifier {
        /// The Mexican population number.
        Curp,
        /// The Mexican tax number.
        Rfc,
        /// The Mexican social security number.
        Nss,
        /// A Mexican bank account.
        Clabe,
        /// An international bank account.
        Iban,
        /// A bank card.
        Card,
        /// A mail address.
        Email,
        /// A phone number.
        Phone,
        /// An address of a computer.
        Ip,
        /// A point on the map.
        Coordinates,
        /// A complete name.
        Name,
        /// A first name.
        FirstName,
        /// A surname.
        Surname,
        /// A company.
        Company,
        /// A street with a number.
        Address,
        /// A code of an organization.
        Code,
    }

    /// The length of a period.
    PeriodName = ds_recipe::copies::Period {
        /// A month.
        Month,
        /// A quarter.
        Quarter,
        /// A year.
        Year,
        /// Five years.
        FiveYears,
        /// Ten years.
        TenYears,
    }

    /// Who receives a copy.
    ReceiverName = ds_recipe::copies::Receiver {
        /// People of the same team.
        Team,
        /// Another organization.
        Organization,
        /// Everybody.
        Everybody,
    }

    /// A way to change a column.
    WayName = ds_protect::method::Way {
        /// Nothing changes.
        Keep,
        /// The column leaves.
        Remove,
        /// A code in place of each value.
        Token,
        /// An invented value.
        Invented,
        /// A longer period of time.
        Period,
        /// A group of numbers.
        Range,
        /// Only the start of a code.
        Start,
        /// Rare values become one.
        Common,
        /// Days that are different for each person.
        MoveDates,
        /// A factor that is different for each person.
        ChangeAmounts,
        /// Values change places between people.
        Exchange,
    }
}

/// The language of the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// English.
    En,
    /// Spanish.
    Es,
}

impl From<Language> for ds_recipe::copies::Language {
    fn from(language: Language) -> Self {
        match language {
            Language::En => Self::En,
            Language::Es => Self::Es,
        }
    }
}

impl From<ds_recipe::copies::Language> for Language {
    fn from(language: ds_recipe::copies::Language) -> Self {
        match language {
            ds_recipe::copies::Language::En => Self::En,
            ds_recipe::copies::Language::Es => Self::Es,
        }
    }
}

/// The type of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ColumnKind {
    /// Nobody gave it a type. It is text.
    Raw,
    /// Text.
    Text,
    /// A whole number.
    Integer,
    /// An exact number.
    Decimal {
        /// The number of decimals.
        scale: u8,
    },
    /// A day.
    Date,
    /// A day with a time.
    DateTime,
    /// A time of the day.
    Time,
    /// Yes or no.
    Boolean,
}

impl From<ColumnType> for ColumnKind {
    fn from(kind: ColumnType) -> Self {
        match kind {
            ColumnType::Raw => Self::Raw,
            ColumnType::Text => Self::Text,
            ColumnType::Integer => Self::Integer,
            ColumnType::Decimal { scale } => Self::Decimal { scale },
            ColumnType::Date => Self::Date,
            ColumnType::DateTime => Self::DateTime,
            ColumnType::Time => Self::Time,
            ColumnType::Boolean => Self::Boolean,
        }
    }
}

/// The type that a step gives, with the way to read it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Reading {
    /// Text.
    Text {},
    /// A whole number.
    Integer {
        /// The mark of decimals in the file.
        mark: Mark,
        /// The currency or the percent sign that the values can have.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        unit: Option<Unit>,
    },
    /// An exact number.
    Decimal {
        /// The mark of decimals in the file.
        mark: Mark,
        /// The number of decimals.
        scale: u8,
        /// The currency or the percent sign that the values can have.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        unit: Option<Unit>,
    },
    /// A day.
    Date {
        /// The ways to write it, the first one that fits wins.
        formats: Vec<DateFormat>,
        /// First and last year that two digits can mean.
        short_years: Option<(u16, u16)>,
    },
    /// A day with a time.
    DateTime {
        /// The ways to write it.
        formats: Vec<DateFormat>,
        /// First and last year that two digits can mean.
        short_years: Option<(u16, u16)>,
    },
    /// A time of the day.
    Time {},
    /// Yes or no.
    Boolean {
        /// The word for yes, or nothing for the common words.
        yes: Option<String>,
        /// The word for no. Without it, an empty cell means no.
        no: Option<String>,
    },
}

impl Reading {
    /// The type of a step. A word that is not on this computer is not there.
    pub(crate) fn of(choice: &TypeChoice, private: &Private) -> Self {
        let own = |formats: &[date::DateFormat]| formats.iter().map(|&one| one.into()).collect();
        let years = |years: &Option<ShortYears>| years.map(|years| (years.first, years.last));
        match choice {
            TypeChoice::Text {} => Self::Text {},
            TypeChoice::Integer { mark, unit } => Self::Integer {
                mark: (*mark).into(),
                unit: *unit,
            },
            TypeChoice::Decimal { mark, scale, unit } => Self::Decimal {
                mark: (*mark).into(),
                scale: *scale,
                unit: *unit,
            },
            TypeChoice::Date {
                formats,
                short_years,
            } => Self::Date {
                formats: own(formats),
                short_years: years(short_years),
            },
            TypeChoice::DateTime {
                formats,
                short_years,
            } => Self::DateTime {
                formats: own(formats),
                short_years: years(short_years),
            },
            TypeChoice::Time {} => Self::Time {},
            TypeChoice::Boolean { words } => {
                let words = words.and_then(|words| private.values.get(&words));
                let mut words = match words {
                    Some(Value::Texts(words)) => words.iter().cloned(),
                    _ => [].iter().cloned(),
                };
                Self::Boolean {
                    yes: words.next(),
                    no: words.next(),
                }
            }
        }
    }

    /// The type that a guess gives.
    pub(crate) fn proposed(reading: &ds_recipe::reading::Reading) -> Self {
        use ds_recipe::reading::Reading as Guess;
        let own = |formats: &[date::DateFormat]| formats.iter().map(|&one| one.into()).collect();
        let years = |years: &Option<ShortYears>| years.map(|years| (years.first, years.last));
        match reading {
            Guess::Text => Self::Text {},
            Guess::Integer { mark, unit } => Self::Integer {
                mark: (*mark).into(),
                unit: *unit,
            },
            Guess::Decimal { mark, scale, unit } => Self::Decimal {
                mark: (*mark).into(),
                scale: *scale,
                unit: *unit,
            },
            Guess::Date {
                formats,
                short_years,
            } => Self::Date {
                formats: own(formats),
                short_years: years(short_years),
            },
            Guess::DateTime {
                formats,
                short_years,
            } => Self::DateTime {
                formats: own(formats),
                short_years: years(short_years),
            },
            Guess::Time => Self::Time {},
            Guess::Boolean { values } => Self::Boolean {
                yes: values.as_ref().map(|values| values.yes.clone()),
                no: values.as_ref().and_then(|values| values.no.clone()),
            },
        }
    }

    /// The type for a step.
    pub(crate) fn choice(self, keep: &mut Keep<'_>) -> Result<TypeChoice, RunError> {
        let other = |formats: Vec<DateFormat>| formats.into_iter().map(Into::into).collect();
        let years =
            |years: Option<(u16, u16)>| years.map(|(first, last)| ShortYears { first, last });
        Ok(match self {
            Self::Text {} => TypeChoice::Text {},
            Self::Integer { mark, unit } => TypeChoice::Integer {
                mark: mark.into(),
                unit,
            },
            Self::Decimal { mark, scale, unit } => TypeChoice::Decimal {
                mark: mark.into(),
                scale,
                unit,
            },
            Self::Date {
                formats,
                short_years,
            } => TypeChoice::Date {
                formats: other(formats),
                short_years: years(short_years),
            },
            Self::DateTime {
                formats,
                short_years,
            } => TypeChoice::DateTime {
                formats: other(formats),
                short_years: years(short_years),
            },
            Self::Time {} => TypeChoice::Time {},
            Self::Boolean { yes: None, .. } => TypeChoice::Boolean { words: None },
            Self::Boolean { yes: Some(yes), no } => {
                let words = std::iter::once(yes).chain(no).collect();
                TypeChoice::Boolean {
                    words: Some(keep(Value::Texts(words))?),
                }
            }
        })
    }
}

/// What the app cannot decide alone about a column.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ColumnAsk {
    /// Day or month first.
    DateOrder,
    /// Point or comma.
    DecimalMark,
    /// Dates that are written in several ways.
    MixedFormats {
        /// True when some dates fit two ways.
        two_ways: bool,
    },
    /// A word that perhaps means that there is no value.
    MissingWord {
        /// The word.
        word: String,
    },
    /// Most values fit the type, and some do not.
    Mostly {
        /// How many do not.
        rows: u64,
    },
    /// Numbers with and without a percent sign.
    Percentages,
    /// Numbers that are perhaps dates of a spreadsheet.
    SerialDates,
    /// Years with two digits.
    Century,
    /// Two values that perhaps mean yes and no.
    YesNo,
    /// Numbers that are perhaps identifiers.
    Identifier,
    /// Some values do not fit.
    Misfits {
        /// How many.
        rows: u64,
    },
    /// Amounts in more than one currency.
    Currencies,
}

impl From<&ColumnQuestion> for ColumnAsk {
    fn from(question: &ColumnQuestion) -> Self {
        match question {
            ColumnQuestion::DateOrder => Self::DateOrder,
            ColumnQuestion::DecimalMark => Self::DecimalMark,
            ColumnQuestion::MixedFormats { two_ways } => Self::MixedFormats {
                two_ways: *two_ways,
            },
            ColumnQuestion::MissingWord(word) => Self::MissingWord { word: word.clone() },
            ColumnQuestion::Mostly(rows) => Self::Mostly { rows: *rows },
            ColumnQuestion::Percentages => Self::Percentages,
            ColumnQuestion::SerialDates => Self::SerialDates,
            ColumnQuestion::Century => Self::Century,
            ColumnQuestion::YesNo => Self::YesNo,
            ColumnQuestion::Identifier => Self::Identifier,
            ColumnQuestion::Misfits(rows) => Self::Misfits { rows: *rows },
            ColumnQuestion::Currencies => Self::Currencies,
        }
    }
}

/// Something in a column that a person should know. It asks nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ColumnNotice {
    /// Long numbers that a spreadsheet already damaged.
    DamagedNumbers {
        /// How many.
        rows: u64,
    },
    /// Text with letters that were read in a wrong way before.
    DamagedText {
        /// How many.
        rows: u64,
    },
    /// Identifiers whose check digit is wrong.
    WrongCheckDigits {
        /// How many.
        rows: u64,
    },
    /// Errors of formulas.
    FormulaErrors {
        /// How many.
        rows: u64,
    },
}

impl From<&ColumnWarning> for ColumnNotice {
    fn from(warning: &ColumnWarning) -> Self {
        match *warning {
            ColumnWarning::DamagedNumbers(rows) => Self::DamagedNumbers { rows },
            ColumnWarning::DamagedText(rows) => Self::DamagedText { rows },
            ColumnWarning::WrongCheckDigits(_, rows) => Self::WrongCheckDigits { rows },
            ColumnWarning::FormulaErrors(rows) => Self::FormulaErrors { rows },
        }
    }
}

/// How a file is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Format {
    /// Text with a separator.
    Text {
        /// Its letters.
        encoding: Encoding,
        /// The separator, or nothing when each row has one value.
        separator: Option<char>,
    },
    /// A spreadsheet.
    Book {},
    /// A SQLite database.
    Database {},
    /// JSON.
    Json {},
}

impl From<recipe::FileFormat> for Format {
    fn from(format: recipe::FileFormat) -> Self {
        match format {
            recipe::FileFormat::Text { read } => Self::Text {
                encoding: read.encoding.into(),
                separator: read.separator,
            },
            recipe::FileFormat::Book {} => Self::Book {},
            recipe::FileFormat::Database {} => Self::Database {},
            recipe::FileFormat::Json { .. } => Self::Json {},
        }
    }
}

/// Which rows a person looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum View {
    /// The rows of the result.
    All {},
    /// The rows and the columns after a step.
    After {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// The rows that got nothing from the other table of a step.
    Alone {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// The rows that the key of the table does not tell apart.
    SameKey {},
    /// The rows that something took.
    Taken {
        /// Who took them.
        by: Taker,
    },
    /// The rows with a kind of cell in a column.
    Cells {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// The kind.
        kind: CellKind,
    },
    /// The rows that reach the step that a person tries, with their cells before and after it.
    Trial {
        /// The number of the trial.
        number: u64,
        /// True for only the rows that it changes.
        touched: bool,
    },
}

/// What a step that a person tries does with a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ColumnChange {
    /// It makes the column.
    New,
    /// It takes the column away.
    Gone,
    /// It changes cells of the column.
    Touched,
}

/// The kinds of cells that the strip under a header shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum CellKind {
    /// Cells with a value of the type.
    Fits,
    /// Cells with a value that does not fit.
    DoesNotFit,
    /// Cells without a value.
    Missing,
}

impl CellKind {
    pub(crate) const fn states(self) -> &'static [cells::State] {
        match self {
            Self::Fits => &[cells::State::Value],
            Self::DoesNotFit => &[cells::State::Misfit, cells::State::MisfitEmptied],
            Self::Missing => &[cells::State::Blank, cells::State::Emptied],
        }
    }
}

/// Who took a row out of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Taker {
    /// The decision about how to read the file.
    Reading {
        /// Removed or set aside.
        choice: RowChoice,
    },
    /// A step.
    Step {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// A step that found rows that say the same, where nobody can know which one is right.
    Tie {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// A step that moves columns to another table, for rows that have no key to find their values there.
    NoKey {
        /// The step.
        #[cfg_attr(test, ts(as = "String"))]
        step: StepId,
    },
    /// A column that needs a value.
    Required {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// A relation, for rows that refer to a row that is not there.
    NoPartner {
        /// The relation.
        #[cfg_attr(test, ts(as = "String"))]
        relation: RelationId,
    },
}

impl From<Reason> for Taker {
    fn from(reason: Reason) -> Self {
        match reason {
            Reason::Read(choice) => Self::Reading {
                choice: choice.into(),
            },
            Reason::Filter(step)
            | Reason::Duplicate(step)
            | Reason::NoValue(step)
            | Reason::NoColumn(step)
            | Reason::Conflict(step)
            | Reason::Rule(step, _)
            | Reason::Misfit(step, _) => Self::Step { step },
            Reason::Tie(step) => Self::Tie { step },
            Reason::NoKey(step) => Self::NoKey { step },
            Reason::Required(column) => Self::Required { column },
            Reason::NoPartner(relation) => Self::NoPartner { relation },
        }
    }
}

/// Rows that something took.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Taken {
    /// Who.
    pub by: Taker,
    /// True when they wait for a person, and false when they are removed.
    pub waits: bool,
    /// How many.
    pub rows: u64,
}

/// Where the rows of a table ended. The parts are together the rows that were read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Count {
    /// All rows.
    pub read: u64,
    /// Rows of the files that are in the result.
    pub saved: u64,
    /// Rows that became one with another row.
    pub joined: u64,
    /// Rows that wait for a person.
    pub set_aside: u64,
    /// Rows that are not wanted.
    pub removed: u64,
    /// Rows of the result. One row of a file can become several, and several can become one.
    pub rows: u64,
    /// Rows of the result that no file has: their key was needed by another table.
    pub added: u64,
}

impl From<tables::Count> for Count {
    fn from(count: tables::Count) -> Self {
        Self {
            read: count.read,
            saved: count.saved,
            joined: count.joined,
            set_aside: count.set_aside,
            removed: count.removed,
            rows: count.rows,
            added: count.added,
        }
    }
}

/// The cells of a column by their kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct Strip {
    /// Values of the type.
    pub fits: u64,
    /// Values that do not fit.
    pub does_not_fit: u64,
    /// Cells without a value.
    pub missing: u64,
}

/// What a step does, with its values.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepAction {
    /// Another name for a column.
    Rename {
        /// The new name.
        name: String,
    },
    /// Columns that are not wanted.
    Remove {},
    /// How text is written.
    Clean {
        /// Extra spaces go away.
        spaces: bool,
        /// Accents go away.
        accents: bool,
        /// The case of the letters.
        case: Option<Case>,
    },
    /// The same column a second time.
    Copy {
        /// The name of the new column.
        name: String,
    },
    /// Columns that become one text in a new column.
    Join {
        /// What stands between them.
        between: Separator,
        /// The name of the new column.
        name: String,
    },
    /// A new column that a formula calculates.
    Formula {
        /// The name of the new column.
        name: String,
    },
    /// Parts of a text that become new columns.
    Cut {
        /// What stands between the parts.
        at: Separator,
        /// Where the count of the parts starts.
        from: Side,
        /// The names of the new columns.
        to: Vec<String>,
    },
    /// Empty cells that take the value from above.
    Fill {},
    /// Words that mean that there is no value.
    Missing {
        /// The words, or nothing when they are not on this computer.
        words: Option<Vec<String>>,
    },
    /// Values that change.
    Replace {
        /// How many, or nothing when they are not on this computer.
        values: Option<u64>,
    },
    /// The type of a column.
    SetType {
        /// The type.
        to: Reading,
        /// What happens with values that do not fit.
        misfits: Misfits,
    },
    /// Rows that stay or go.
    Filter {
        /// True when the rows that fit stay.
        keep: bool,
        /// True when one of the conditions is enough.
        any: bool,
        /// The conditions, or nothing when they are not on this computer or have lists inside of lists.
        conditions: Option<Vec<ConditionInput>>,
    },
    /// Rows that say the same as another one.
    Duplicates {
        /// True when every column must be the same.
        all: bool,
        /// The row that stays. Its column is the last one of the step.
        keep: Kept,
    },
    /// Columns that come from another table.
    Lookup {
        /// The other table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// Its name.
        from: String,
        /// The names of the new columns.
        to: Vec<String>,
    },
    /// Columns that became rows.
    Unpivot {
        /// The name of the new column with their names.
        label: String,
        /// The name of the new column with their values.
        value: String,
    },
    /// Rows that became one for each group.
    Group {
        /// The names of the new columns.
        to: Vec<String>,
    },
    /// Rows that became columns. The columns of the step are those that name a row, the one with the names of the new
    /// columns, and the one with their cells.
    Pivot {
        /// The names of the new columns.
        to: Vec<String>,
    },
    /// Something that must be true.
    Rule {
        /// What the rule looks at.
        what: RuleKind,
        /// The rule, or nothing when its values are not on this computer.
        rule: Option<RuleInput>,
        /// The name of the other table, for a rule that looks there.
        from: Option<String>,
        /// What happens when it is not true.
        otherwise: Misfits,
    },
    /// Columns that become another table.
    Split {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        into: TableId,
    },
}

impl StepAction {
    pub(crate) fn of(action: &Action, snapshot: &Snapshot) -> Self {
        let private = snapshot.private.as_ref();
        let name_of = |table: TableId| {
            let mut tables = snapshot.recipe.tables.iter();
            let table = tables.find(|other| other.id == table);
            table.map(|table| table.name.clone())
        };
        match action {
            Action::Rename { name, .. } => Self::Rename { name: name.clone() },
            Action::Remove { .. } => Self::Remove {},
            Action::Clean { how, .. } => Self::Clean {
                spaces: how.spaces,
                accents: how.accents,
                case: how.case.map(Into::into),
            },
            Action::Copy { to, .. } => Self::Copy {
                name: to.name.clone(),
            },
            Action::Join { between, to, .. } => Self::Join {
                between: (*between).into(),
                name: to.name.clone(),
            },
            Action::Formula { to, .. } => Self::Formula {
                name: to.name.clone(),
            },
            Action::Cut { at, from, to, .. } => Self::Cut {
                at: (*at).into(),
                from: (*from).into(),
                to: to.iter().map(|new| new.name.clone()).collect(),
            },
            Action::Fill { .. } => Self::Fill {},
            Action::Missing { words, .. } => Self::Missing {
                words: match private.values.get(words) {
                    Some(Value::Texts(words)) => Some(words.clone()),
                    _ => None,
                },
            },
            Action::Replace { pairs, .. } => Self::Replace {
                values: match private.values.get(pairs) {
                    Some(Value::Pairs(pairs)) => Some(pairs.len() as u64),
                    _ => None,
                },
            },
            Action::SetType { to, misfits, .. } => Self::SetType {
                to: Reading::of(to, private),
                misfits: (*misfits).into(),
            },
            Action::Filter { keep, condition } => {
                let conditions = conditions_of(condition, private).ok();
                Self::Filter {
                    keep: *keep,
                    any: conditions.as_ref().is_some_and(|(any, _)| *any),
                    conditions: conditions.map(|(_, conditions)| conditions),
                }
            }
            Action::Duplicates { columns, keep } => Self::Duplicates {
                all: columns.is_empty(),
                keep: (*keep).into(),
            },
            Action::Lookup { table, take, .. } => Self::Lookup {
                table: *table,
                from: name_of(*table).unwrap_or_default(),
                to: take.iter().map(|taken| taken.to.name.clone()).collect(),
            },
            Action::Unpivot { label, value, .. } => Self::Unpivot {
                label: label.name.clone(),
                value: value.name.clone(),
            },
            Action::Group { figures, .. } => Self::Group {
                to: figures
                    .iter()
                    .map(|figure| figure.to.name.clone())
                    .collect(),
            },
            Action::Pivot { to, .. } => Self::Pivot {
                to: to.iter().map(|new| new.name.clone()).collect(),
            },
            Action::Rule { rule, otherwise } => Self::Rule {
                what: rule.into(),
                rule: RuleInput::read(rule, private).ok(),
                from: check::table_there(action).and_then(name_of),
                otherwise: (*otherwise).into(),
            },
            Action::Split { into, .. } => Self::Split { into: *into },
        }
    }
}

/// The columns that a step is about.
pub(crate) fn columns_of(action: &Action) -> Vec<ColumnId> {
    match action {
        Action::Rename { column, .. }
        | Action::Missing { column, .. }
        | Action::Replace { column, .. }
        | Action::SetType { column, .. }
        | Action::Copy { column, .. }
        | Action::Cut { column, .. } => vec![*column],
        Action::Remove { columns }
        | Action::Fill { columns }
        | Action::Join { columns, .. }
        | Action::Clean { columns, .. }
        | Action::Unpivot { columns, .. }
        | Action::Group { columns, .. }
        | Action::Split { columns, .. } => columns.clone(),
        Action::Filter { .. }
        | Action::Formula { .. }
        | Action::Duplicates { .. }
        | Action::Lookup { .. }
        | Action::Rule { .. }
        | Action::Pivot { .. } => check::columns_of(action),
    }
}

/// Why a step cannot work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum StepFault {
    /// A column that it needs is not there.
    NoColumn,
    /// It does not work with the type of a column.
    Type,
    /// No column would stay.
    NothingLeft,
    /// Two columns would have the same name.
    SameName,
    /// The column already has values from the rows above.
    Filled,
    /// Its values are not on this computer.
    NoValues,
    /// One of its values is not of the type of the column.
    Value,
    /// Something else.
    Other,
}

impl From<check::Reason> for StepFault {
    fn from(reason: check::Reason) -> Self {
        match reason {
            check::Reason::Unknown => Self::NoColumn,
            check::Reason::Type => Self::Type,
            check::Reason::List => Self::NothingLeft,
            check::Reason::SameName => Self::SameName,
            check::Reason::Filled => Self::Filled,
            check::Reason::NoValues => Self::NoValues,
            check::Reason::Value => Self::Value,
            check::Reason::Format
            | check::Reason::TooMany
            | check::Reason::Id
            | check::Reason::Name
            | check::Reason::Circle
            | check::Reason::Key
            | check::Reason::Partner
            | check::Reason::TooDeep => Self::Other,
        }
    }
}

/// A step of a table.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct StepView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: StepId,
    /// True when it rests.
    pub off: bool,
    /// True when it is a guess that waits for an answer.
    pub open: bool,
    /// Why it cannot work, when something before it changed. It does nothing then.
    pub broken: Option<StepFault>,
    /// What it does.
    pub action: StepAction,
    /// The columns that it is about.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub columns: Vec<ColumnId>,
    /// The names of these columns before the step.
    pub names: Vec<String>,
    /// The rows that it took, when they are counted.
    pub took: u64,
    /// The rows that got nothing from the other table, when they are counted.
    pub alone: Option<AloneRows>,
}

/// A column of a table at its end.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ColumnView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: ColumnId,
    /// Its name.
    pub name: String,
    /// Its type.
    pub kind: ColumnKind,
    /// What it means, in the words of the person.
    pub meaning: String,
    /// True when each row needs a value.
    pub required: bool,
    /// Its cells by their kind, when they are counted.
    pub strip: Option<Strip>,
    /// Letters of its longest value, when the app looked at them.
    pub longest: Option<usize>,
    /// What the app asks about it.
    pub asks: Vec<ColumnAsk>,
    /// What a person should know about it.
    pub notices: Vec<ColumnNotice>,
}

/// A table of the project.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct TableView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: TableId,
    /// Its name.
    pub name: String,
    /// What it means, in the words of the person.
    pub meaning: String,
    /// The tables of files that it has.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub areas: Vec<AreaId>,
    /// The tables where a step of this one can look.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub reads: Vec<TableId>,
    /// Its columns at the end.
    pub columns: Vec<ColumnView>,
    /// Its steps.
    pub steps: Vec<StepView>,
    /// The tables that its rows refer to.
    pub relations: Vec<RelationView>,
    /// What a person can clean next.
    pub suggestions: Vec<SuggestionView>,
    /// Its rows, when they are counted with the present decisions.
    pub count: Option<Count>,
    /// The rows that are not in the result.
    pub taken: Vec<Taken>,
    /// Why it cannot be prepared.
    pub problem: Option<crate::Problem>,
}

/// Columns of a table whose values are the key of rows in another table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RelationView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: RelationId,
    /// The columns.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub columns: Vec<ColumnId>,
    /// The other table.
    #[cfg_attr(test, ts(as = "String"))]
    pub to: TableId,
    /// What happens with rows that refer to nothing, when somebody decided it.
    pub without_partner: Option<PartnerChoice>,
    /// What a person can decide about them.
    pub choices: Vec<PartnerChoice>,
    /// Rows that refer to nothing, when they are counted with the present decisions.
    pub alone: Option<u64>,
    /// True when it does nothing because one of its parts changed.
    pub broken: bool,
}

/// The kinds of suggestions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum SuggestionKind {
    /// Extra spaces.
    Spaces,
    /// Columns without values.
    Empty,
    /// Months, quarters or years as columns.
    Periods,
    /// Empty cells below a value.
    Fill,
    /// Names with several spellings.
    Spellings,
    /// Equal rows.
    Copies,
    /// Rows with the same key.
    Repeated,
}

/// Columns with the count of the cells that change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ColumnsAndCells {
    /// The columns.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub columns: Vec<ColumnId>,
    /// The cells.
    pub cells: u64,
}

/// A step that a person can add to clean a table. It comes from evidence, and it never applies itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SuggestionView {
    /// Take away extra spaces and characters that nobody sees.
    Spaces(ColumnsAndCells),
    /// Give empty cells the value above them.
    Fill(ColumnsAndCells),
    /// Remove columns without any value.
    Empty {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// Turn months, quarters or years into rows.
    Periods {
        /// The columns.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
    },
    /// Join the spellings of the same name.
    Spellings {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
        /// Names with more than one spelling.
        names: usize,
    },
    /// Keep one of several equal rows.
    Copies {
        /// Rows that go away.
        rows: u64,
    },
    /// Keep one of several rows with the same key.
    Repeated {
        /// The key.
        #[cfg_attr(test, ts(as = "Vec<String>"))]
        columns: Vec<ColumnId>,
        /// Rows that go away.
        rows: u64,
        /// The only date of the table, which can say what row is the newest.
        #[cfg_attr(test, ts(as = "Option<String>"))]
        date: Option<ColumnId>,
    },
}

/// A table of a file.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AreaView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: AreaId,
    /// The sheet of a spreadsheet.
    pub sheet: Option<String>,
    /// What nobody answered yet.
    pub open: Vec<AreaDoubt>,
    /// The decisions about its rows.
    pub rows: RowChoices,
    /// First row of the header, or of the data without a header.
    pub start: Option<u64>,
    /// The headers of columns that the files have now and that no table has.
    pub new_columns: Vec<String>,
    /// The headers of columns that nobody wants.
    pub ignored: Vec<String>,
    /// Why it cannot be read.
    pub problem: Option<crate::Problem>,
}

/// The decisions about rows that are perhaps not data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RowChoices {
    /// Rows that the spreadsheet hides.
    pub hidden_rows: RowChoice,
    /// Rows that look like totals.
    pub doubtful_totals: RowChoice,
    /// Rows with only one cell.
    pub single_cells: RowChoice,
}

impl From<recipe::RowChoices> for RowChoices {
    fn from(rows: recipe::RowChoices) -> Self {
        Self {
            hidden_rows: rows.hidden_rows.into(),
            doubtful_totals: rows.doubtful_totals.into(),
            single_cells: rows.single_cells.into(),
        }
    }
}

/// A file of the project.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SourceView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: SourceId,
    /// Its name.
    pub name: String,
    /// Where it is on this computer.
    pub place: Option<String>,
    /// Its server, when its tables are on one.
    pub server: Option<ServerView>,
    /// How it is read.
    pub format: Format,
    /// Its files, when it is a folder.
    pub files: Option<Vec<FileView>>,
    /// Its tables.
    pub areas: Vec<AreaView>,
}

/// A file of a folder of the project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct FileView {
    /// Its name.
    pub name: String,
    /// The rows of its tables.
    pub rows: u64,
    /// True when the project leaves it out.
    pub out: bool,
}

/// Long work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct WorkView {
    /// Where it is.
    pub state: WorkState,
    /// The draft that it is about, or nothing when it is about the tables or the database.
    pub draft: Option<u32>,
    /// True when it saves the database or a protected copy. A new decision does not stop it.
    pub saving: bool,
    /// How much is done, in the unit of the state.
    pub done: u64,
    /// How much there is, or 0 when nobody knows.
    pub all: u64,
}

/// A small answer that the interface can ask for often.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Status {
    /// It grows with each decision.
    pub revision: u64,
    /// It grows with everything that a screen shows.
    pub changes: u64,
    /// True when something else will come without a new decision.
    pub busy: bool,
    /// True when suggestions can still come. Nobody waits for them.
    pub suggests: bool,
    /// The present work that a person waits for.
    pub work: Option<WorkView>,
}

/// The open project.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    /// The name of its folder.
    pub key: String,
    /// Its name.
    pub name: String,
    /// Its state.
    pub status: Status,
    /// True when there is a decision to undo.
    pub can_undo: bool,
    /// True when an undone decision can come back.
    pub can_redo: bool,
    /// Its files.
    pub sources: Vec<SourceView>,
    /// Its tables.
    pub tables: Vec<TableView>,
    /// What a person can decide about the tables of the database.
    pub proposals: Vec<crate::proposals::ProposalView>,
    /// Files that are not in the project yet.
    pub drafts: Vec<DraftCard>,
    /// The step that a person tries.
    pub trial: Option<crate::steps::TrialView>,
    /// The number of open questions.
    pub questions: usize,
    /// Why the last work did not finish.
    pub problem: Option<crate::Problem>,
}

/// A file that is not in the project yet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DraftCard {
    /// Its number.
    pub id: u32,
    /// The name of the file.
    pub name: String,
    /// True when the app still works on it.
    pub busy: bool,
    /// Why it cannot be used.
    pub problem: Option<crate::Problem>,
}

/// Where a table of a file starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableStart {
    /// The first row of the header, or of the data without a header.
    pub row: u64,
    /// Rows of the header, at most two.
    pub header_rows: u8,
}

impl From<TableStart> for Start {
    fn from(start: TableStart) -> Self {
        Self {
            row: start.row,
            header_rows: start.header_rows.min(2),
        }
    }
}
