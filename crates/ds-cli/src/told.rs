//! What the runner tells about a question: names and counts, and never a value of the data.

use ds_import::ReadError;
use ds_project::runs::Cause;
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId};
use ds_recipe::private::Portion;
use ds_recipe::recipe::{Action, AreaDoubt, Input, Recipe};
use ds_run::save::Decision;
use ds_run::{PostgresError, Reason};
use serde::{Deserialize, Serialize};

/// The longest name that the runner shows or writes.
const LONGEST_NAME: usize = 120;
/// The word of a question about one file of a folder.
pub const IN_FOLDER: &str = "inFolder";
/// The most names of one list.
const MOST_NAMES: usize = 20;

/// An answer that a person can give in the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Answer {
    /// Go on with what the run found.
    Accept,
    /// Go on without the file, or without the rows that are there already.
    Without,
    /// Yes to the question. The recipe of the folder changes.
    Yes,
    /// No to the question. The recipe of the folder changes.
    No,
}

impl Answer {
    /// The word of the answer in the command.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Without => "without",
            Self::Yes => "yes",
            Self::No => "no",
        }
    }

    /// The answer of a word of the command.
    #[must_use]
    pub fn of(word: &str) -> Option<Self> {
        let all = [Self::Accept, Self::Without, Self::Yes, Self::No];
        all.into_iter().find(|answer| answer.word() == word)
    }
}

/// What a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(
    missing_docs,
    reason = "each one is a kind of `Decision`, which describes it"
)]
pub enum Kind {
    Questions,
    File,
    Server,
    Letters,
    NoTable,
    Unclear,
    NoColumns,
    SameColumn,
    NewColumns,
    FewRows,
    RowsOutside,
    MoreTables,
    MoreSheets,
    OtherWay,
    Rows,
    FilesGone,
    NoFit,
    OtherLook,
    FewSaved,
    Misfits,
    Rule,
    Key,
    NotUnique,
    Several,
    Conflicts,
    NoPartner,
    FewPartners,
    TooLarge,
    LongNumbers,
    Structure,
    OtherValues,
    BlankValues,
    Overwrites,
    RowsThere,
    NeedsKey,
    Others,
    NameTaken,
    InTheWay,
    RowsInUse,
    ZeroByte,
    NotInExcel,
    StrangeFile,
    Destination,
}

/// A question of a run, as the runner writes it in `state/question.json` and shows it. It has names of files, sheets,
/// tables and columns, and counts. It never has a value of a cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Notice {
    /// What the question is about.
    pub kind: Kind,
    /// The group of the question, as the record of the run has it.
    pub cause: Cause,
    /// The name of the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The sheet of the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    /// The file of a folder that the question is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The name of the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    /// The other table or the other column of the question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    /// The number of the step in its table. The first one is 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    /// Names of columns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    /// Names of sheets, of files, or of things in the database.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// Names of things in the database that the run would remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<String>,
    /// Words of the program that say more, for example why a file cannot be read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// A count of the last time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Part>,
    /// A count of this time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<Part>,
    /// The rows that the question is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u64>,
    /// The answers that the terminal can give. Other questions need the app.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<Answer>,
}

/// A count, alone or as a part of all rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Part {
    /// The count.
    pub count: u64,
    /// All rows, when the count is a part of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
}

impl Part {
    const fn alone(count: u64) -> Option<Self> {
        Some(Self { count, of: None })
    }

    const fn of(portion: Portion) -> Option<Self> {
        Some(Self {
            count: portion.rows,
            of: Some(portion.of),
        })
    }
}

/// A name without signs that change a terminal, and not longer than a line.
#[must_use]
pub fn clean(name: &str) -> String {
    let plain = name.chars().map(|sign| {
        let is_hidden = sign.is_control() || matches!(sign, '\u{2028}' | '\u{2029}' | '\u{feff}');
        if is_hidden { ' ' } else { sign }
    });
    let mut text: String = plain.take(LONGEST_NAME).collect();
    if name.chars().count() > LONGEST_NAME {
        text.push('…');
    }
    text
}

fn cleaned<'a>(names: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let names = names.into_iter().take(MOST_NAMES);
    names.map(|name| clean(name)).collect()
}

fn count(number: usize) -> u64 {
    u64::try_from(number).unwrap_or(u64::MAX)
}

/// Finds the names of a recipe.
struct Names<'a>(&'a Recipe);

impl Names<'_> {
    fn source(&self, id: SourceId) -> Option<String> {
        let mut sources = self.0.sources.iter();
        let source = sources.find(|source| source.id == id)?;
        Some(clean(&source.name))
    }

    /// The source and the sheet of an area.
    fn area(&self, id: AreaId) -> (Option<String>, Option<String>) {
        for source in &self.0.sources {
            if let Some(area) = source.areas.iter().find(|area| area.id == id) {
                let sheet = area.sheet.as_deref().map(clean);
                return (Some(clean(&source.name)), sheet);
            }
        }
        (None, None)
    }

    /// The names that the file gives to columns of an area.
    fn headers(&self, area: AreaId, columns: &[ColumnId]) -> Vec<String> {
        let areas = self.0.sources.iter().flat_map(|source| &source.areas);
        let known = areas.filter(|known| known.id == area);
        let known = known.flat_map(|area| &area.columns);
        let found = known.filter(|column| columns.contains(&column.id));
        cleaned(found.map(|column| &column.header))
    }

    fn table(&self, id: TableId) -> Option<String> {
        let mut tables = self.0.tables.iter();
        let table = tables.find(|table| table.id == id)?;
        Some(clean(&table.name))
    }

    /// The number of a step in its table.
    fn step(&self, table: TableId, id: StepId) -> Option<usize> {
        let mut tables = self.0.tables.iter();
        let table = tables.find(|known| known.id == table)?;
        let place = table.steps.iter().position(|step| step.id == id)?;
        Some(place + 1)
    }

    /// The name of a column that a table takes from a file.
    fn column(&self, id: ColumnId) -> String {
        let steps = self.0.tables.iter().flat_map(|table| &table.steps).rev();
        let mut renamed = steps
            .filter(|step| !step.off)
            .filter_map(|step| match &step.action {
                Action::Rename { column, name } if *column == id => Some(name),
                _ => None,
            });
        let mut taken = self.0.tables.iter().flat_map(|table| match &table.input {
            Input::Areas { columns, .. } => columns.as_slice(),
            Input::Split { .. } => &[],
        });
        let name = renamed.next();
        let name = name.or_else(|| Some(&taken.find(|column| column.id == id)?.name));
        name.map_or_else(|| id.to_string(), |name| clean(name))
    }

    fn columns(&self, ids: &[ColumnId]) -> Vec<String> {
        let ids = ids.iter().take(MOST_NAMES);
        ids.map(|id| self.column(*id)).collect()
    }

    /// The columns of a relation and the table that they point to.
    fn relation(&self, id: RelationId) -> (Vec<String>, Option<String>) {
        let mut relations = self.0.relations.iter();
        let Some(relation) = relations.find(|relation| relation.id == id) else {
            return (Vec::new(), None);
        };
        (self.columns(&relation.columns), self.table(relation.to))
    }
}

impl Notice {
    fn new(kind: Kind, decision: &Decision) -> Self {
        Self {
            kind,
            cause: decision.cause(),
            source: None,
            sheet: None,
            file: None,
            table: None,
            other: None,
            step: None,
            columns: Vec::new(),
            names: Vec::new(),
            lost: Vec::new(),
            details: Vec::new(),
            before: None,
            now: None,
            rows: None,
            answers: Vec::new(),
        }
    }

    /// Tells a decision of a run with the names of this recipe.
    #[must_use]
    pub fn of(recipe: &Recipe, decision: &Decision) -> Self {
        let mut notice = tell(&Names(recipe), decision);
        let answers = [
            (Answer::Accept, decision.can_be_accepted()),
            (Answer::Without, decision.can_be_left_out()),
            (Answer::Yes, decision.can_be_settled(true)),
            (Answer::No, decision.can_be_settled(false)),
        ];
        let answers = answers.into_iter().filter(|(_, is_possible)| *is_possible);
        notice.answers = answers.map(|(answer, _)| answer).collect();
        notice
    }

    fn in_area(mut self, names: &Names<'_>, area: AreaId) -> Self {
        (self.source, self.sheet) = names.area(area);
        self
    }

    fn maybe_in_area(self, names: &Names<'_>, area: Option<AreaId>) -> Self {
        match area {
            Some(area) => self.in_area(names, area),
            None => self,
        }
    }

    fn in_table(mut self, names: &Names<'_>, table: TableId) -> Self {
        self.table = names.table(table);
        self
    }

    fn at_step(mut self, names: &Names<'_>, table: TableId, step: StepId) -> Self {
        self.table = names.table(table);
        self.step = names.step(table, step);
        self
    }

    const fn with_rows(mut self, rows: u64) -> Self {
        self.rows = Some(rows);
        self
    }

    const fn with_counts(mut self, before: u64, now: u64) -> Self {
        self.before = Part::alone(before);
        self.now = Part::alone(now);
        self
    }

    const fn with_parts(mut self, before: Portion, now: Portion) -> Self {
        self.before = Part::of(before);
        self.now = Part::of(now);
        self
    }

    fn with_detail(mut self, detail: &str) -> Self {
        self.details.push(detail.to_owned());
        self
    }
}

#[allow(clippy::too_many_lines, reason = "one arm for each kind of decision")]
fn tell(names: &Names<'_>, decision: &Decision) -> Notice {
    let new = |kind| Notice::new(kind, decision);
    match decision {
        Decision::Questions(open) => new(Kind::Questions).with_rows(count(*open)),
        Decision::File { source, error } => {
            let mut notice = new(Kind::File).with_detail(file_problem(*error));
            notice.source = names.source(*source);
            notice
        }
        Decision::Server { source, error } => {
            let mut notice = new(Kind::Server).with_detail(server_problem(*error));
            notice.source = names.source(*source);
            notice
        }
        Decision::Letters {
            source, damaged, ..
        } => {
            let detail = if *damaged { "damaged" } else { "other" };
            let mut notice = new(Kind::Letters).with_detail(detail);
            notice.source = names.source(*source);
            notice
        }
        Decision::NoTable(area) => new(Kind::NoTable).in_area(names, *area),
        Decision::Unclear(area) => new(Kind::Unclear).in_area(names, *area),
        Decision::NoColumns {
            area,
            columns,
            same,
            ..
        } => match same {
            Some(same) => {
                let mut notice = new(Kind::SameColumn).in_area(names, *area);
                notice.columns = names.headers(*area, &[same.column]);
                notice.other = Some(clean(&same.header));
                notice
            }
            None => {
                let mut notice = new(Kind::NoColumns).in_area(names, *area);
                notice.columns = names.headers(*area, columns);
                notice
            }
        },
        Decision::NewColumns { area, columns, .. } => {
            let mut notice = new(Kind::NewColumns).in_area(names, *area);
            notice.columns = cleaned(columns.iter().map(|column| &column.header));
            let beside: Vec<ColumnId> = columns.iter().map(|column| column.beside).collect();
            notice.other = names.headers(*area, &beside).into_iter().next();
            notice
        }
        Decision::FewRows {
            area, before, now, ..
        } => new(Kind::FewRows)
            .in_area(names, *area)
            .with_counts(*before, *now),
        Decision::RowsOutside {
            area, before, now, ..
        } => new(Kind::RowsOutside)
            .in_area(names, *area)
            .with_counts(*before, *now),
        Decision::MoreTables {
            area, before, now, ..
        } => new(Kind::MoreTables)
            .in_area(names, *area)
            .with_counts(count(*before), count(*now)),
        Decision::MoreSheets {
            source,
            names: sheets,
            ..
        } => {
            let mut notice = new(Kind::MoreSheets);
            notice.source = names.source(*source);
            notice.names = cleaned(sheets);
            notice
        }
        Decision::OtherWay {
            area, table, step, ..
        } => new(Kind::OtherWay)
            .at_step(names, *table, *step)
            .in_area(names, *area),
        Decision::Rows { area, doubts, .. } => {
            let mut notice = new(Kind::Rows).in_area(names, *area);
            let doubts = doubts.iter().map(|doubt| doubt_word(*doubt).to_owned());
            notice.details = doubts.collect();
            notice
        }
        Decision::InFolder {
            source, name, why, ..
        } => {
            let mut notice = tell(names, why);
            notice.source = names.source(*source);
            notice.file = Some(clean(name));
            notice.details.push(IN_FOLDER.to_owned());
            notice
        }
        Decision::FilesGone {
            source,
            names: files,
            ..
        } => {
            let mut notice = new(Kind::FilesGone);
            notice.source = names.source(*source);
            notice.names = cleaned(files);
            notice
        }
        Decision::NoFit {
            area,
            table,
            step,
            before,
            now,
            ..
        } => new(Kind::NoFit)
            .at_step(names, *table, *step)
            .maybe_in_area(names, *area)
            .with_parts(*before, *now),
        Decision::OtherLook {
            area,
            table,
            columns,
            unlike,
            ..
        } => {
            let mut notice = new(Kind::OtherLook)
                .in_table(names, *table)
                .in_area(names, *area)
                .with_detail(reason_word(unlike.reason()));
            notice.columns = names.columns(columns);
            notice
        }
        Decision::FewSaved {
            area,
            table,
            before,
            now,
            ..
        } => new(Kind::FewSaved)
            .in_table(names, *table)
            .maybe_in_area(names, *area)
            .with_parts(*before, *now),
        Decision::Misfits { table, step, rows } => new(Kind::Misfits)
            .at_step(names, *table, *step)
            .with_rows(*rows),
        Decision::Rule { table, step, rows } => new(Kind::Rule)
            .at_step(names, *table, *step)
            .with_rows(*rows),
        Decision::Key { table, rows } => new(Kind::Key).in_table(names, *table).with_rows(*rows),
        Decision::NotUnique { table, step, rows } => new(Kind::NotUnique)
            .at_step(names, *table, *step)
            .with_rows(*rows),
        Decision::Several { table, step, rows } => new(Kind::Several)
            .at_step(names, *table, *step)
            .with_rows(*rows),
        Decision::Conflicts {
            table, step, rows, ..
        } => new(Kind::Conflicts)
            .at_step(names, *table, *step)
            .with_rows(*rows),
        Decision::NoPartner {
            table,
            relation,
            rows,
            ..
        } => {
            let mut notice = new(Kind::NoPartner)
                .in_table(names, *table)
                .with_rows(*rows);
            (notice.columns, notice.other) = names.relation(*relation);
            notice
        }
        Decision::FewPartners {
            area,
            table,
            relation,
            before,
            now,
            ..
        } => {
            let mut notice = new(Kind::FewPartners)
                .in_table(names, *table)
                .maybe_in_area(names, *area)
                .with_parts(*before, *now);
            (notice.columns, notice.other) = names.relation(*relation);
            notice
        }
        Decision::TooLarge { table, step } => new(Kind::TooLarge).at_step(names, *table, *step),
        Decision::LongNumbers {
            table,
            column,
            more,
            ..
        } => {
            let mut notice = new(Kind::LongNumbers)
                .in_table(names, *table)
                .with_rows(count(*more));
            notice.columns = names.columns(&[*column]);
            notice
        }
        Decision::Structure { table, longer, .. } => {
            let mut notice = new(Kind::Structure);
            notice.table = table.and_then(|table| names.table(table));
            notice.columns = names.columns(longer.as_slice());
            notice
        }
        Decision::OtherValues { table, rows, .. } => new(Kind::OtherValues)
            .in_table(names, *table)
            .with_rows(*rows),
        Decision::BlankValues { table, rows, .. } => new(Kind::BlankValues)
            .in_table(names, *table)
            .with_rows(*rows),
        Decision::Overwrites { table, rows, .. } => new(Kind::Overwrites)
            .in_table(names, *table)
            .with_rows(*rows),
        Decision::RowsThere {
            table,
            source,
            name,
            rows,
            there,
            was_loaded,
            ..
        } => {
            let mut notice = new(Kind::RowsThere)
                .in_table(names, *table)
                .with_rows(*rows);
            notice.source = names.source(*source);
            notice.file = name.as_deref().map(clean);
            notice.now = Part::alone(*there);
            if *was_loaded {
                notice.details.push("loadedBefore".to_owned());
            }
            notice
        }
        Decision::NeedsKey { table } => new(Kind::NeedsKey).in_table(names, *table),
        Decision::Others { things, .. } => {
            let mut notice = new(Kind::Others);
            let named = |is_lost: bool| {
                let found = things.iter().filter(move |thing| thing.is_lost == is_lost);
                cleaned(found.map(|thing| &thing.name))
            };
            notice.names = named(false);
            notice.lost = named(true);
            notice
        }
        Decision::NameTaken { name } => {
            let mut notice = new(Kind::NameTaken);
            notice.names = vec![clean(name)];
            notice
        }
        Decision::InTheWay { things } => {
            let mut notice = new(Kind::InTheWay);
            notice.names = cleaned(things.iter().map(|thing| &thing.name));
            notice
        }
        Decision::RowsInUse { name, rows } => {
            let mut notice = new(Kind::RowsInUse);
            notice.names = vec![clean(name)];
            notice.rows = *rows;
            notice
        }
        Decision::ZeroByte { table, column } => {
            let mut notice = new(Kind::ZeroByte).in_table(names, *table);
            notice.columns = names.columns(&[*column]);
            notice
        }
        Decision::NotInExcel { table, .. } => new(Kind::NotInExcel).in_table(names, *table),
        Decision::StrangeFile { name } => {
            let mut notice = new(Kind::StrangeFile);
            notice.names = vec![clean(name)];
            notice
        }
        Decision::Destination {
            changed,
            others_stay,
            ..
        } => {
            let mut notice = new(Kind::Destination);
            if *changed {
                notice.details.push("changed".to_owned());
            }
            if *others_stay {
                notice.details.push("othersStay".to_owned());
            }
            notice
        }
    }
}

/// Why a file cannot be read, as a word of the program.
#[must_use]
pub const fn file_problem(error: ReadError) -> &'static str {
    match error {
        ReadError::Unreadable => "unreadable",
        ReadError::Gone => "gone",
        ReadError::Locked => "locked",
        ReadError::Changed => "changed",
        ReadError::Stopped => "stopped",
        ReadError::NoTable => "noTable",
        ReadError::Broken => "broken",
        ReadError::TooLarge => "tooLarge",
        ReadError::TooMany => "tooMany",
        ReadError::Password => "password",
        ReadError::Unsupported => "unsupported",
    }
}

/// Why a server did not do what the run needs, as a word of the program.
#[must_use]
pub const fn server_problem(error: PostgresError) -> &'static str {
    match error {
        PostgresError::Refused(_) => "refused",
        PostgresError::Stopped => "stopped",
        PostgresError::Lost => "lost",
        PostgresError::InUse => "inUse",
        PostgresError::Denied => "denied",
        PostgresError::Full => "full",
        PostgresError::Value | PostgresError::Zero(_) => "value",
        PostgresError::TooLarge => "tooLarge",
        PostgresError::Changed => "changed",
        PostgresError::Needed => "needed",
        PostgresError::Other(_) => "other",
    }
}

const fn doubt_word(doubt: AreaDoubt) -> &'static str {
    match doubt {
        AreaDoubt::Letters => "letters",
        AreaDoubt::Header => "header",
        AreaDoubt::HiddenRows => "hiddenRows",
        AreaDoubt::DoubtfulTotals => "doubtfulTotals",
        AreaDoubt::SingleCells => "singleCells",
    }
}

const fn reason_word(reason: Reason) -> &'static str {
    match reason {
        Reason::Written => "written",
        Reason::Zeros(true) => "zerosGone",
        Reason::Zeros(false) => "zerosNew",
        Reason::NoMark => "noMark",
        Reason::Dates => "dates",
        Reason::Years => "years",
        Reason::Size => "size",
        Reason::Words => "words",
        Reason::Empty => "empty",
        Reason::Lost(_) => "lost",
        Reason::Rewritten(..) => "rewritten",
        Reason::Broken => "broken",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;
    use ds_recipe::copies::Language;
    use ds_recipe::ids::ProjectId;
    use ds_recipe::recipe::TypeChoice;
    use ds_run::{More, NewColumn, Same, Unlike};

    /// A value that only a cell of a file has.
    const PLANTED: &str = "Zacarías Quintanilla 5512345678";

    const KINDS: [Kind; 43] = [
        Kind::Questions,
        Kind::File,
        Kind::Server,
        Kind::Letters,
        Kind::NoTable,
        Kind::Unclear,
        Kind::NoColumns,
        Kind::SameColumn,
        Kind::NewColumns,
        Kind::FewRows,
        Kind::RowsOutside,
        Kind::MoreTables,
        Kind::MoreSheets,
        Kind::OtherWay,
        Kind::Rows,
        Kind::FilesGone,
        Kind::NoFit,
        Kind::OtherLook,
        Kind::FewSaved,
        Kind::Misfits,
        Kind::Rule,
        Kind::Key,
        Kind::NotUnique,
        Kind::Several,
        Kind::Conflicts,
        Kind::NoPartner,
        Kind::FewPartners,
        Kind::TooLarge,
        Kind::LongNumbers,
        Kind::Structure,
        Kind::OtherValues,
        Kind::BlankValues,
        Kind::Overwrites,
        Kind::RowsThere,
        Kind::NeedsKey,
        Kind::Others,
        Kind::NameTaken,
        Kind::InTheWay,
        Kind::RowsInUse,
        Kind::ZeroByte,
        Kind::NotInExcel,
        Kind::StrangeFile,
        Kind::Destination,
    ];

    fn recipe() -> Recipe {
        Recipe::new(ProjectId(1), "Ventas".to_owned())
    }

    fn planted() -> String {
        PLANTED.to_owned()
    }

    fn no_fit() -> Decision {
        Decision::NoFit {
            area: None,
            table: TableId(1),
            step: StepId(2),
            before: Portion { rows: 1, of: 10 },
            now: Portion { rows: 6, of: 10 },
            examples: vec![planted()],
            more: Some(Box::new(More {
                to: TypeChoice::Text {},
                example: planted(),
                value: planted(),
            })),
            hash: planted(),
        }
    }

    /// Decisions that carry values of cells, for the person in the app.
    fn with_values() -> Vec<Decision> {
        vec![
            no_fit(),
            Decision::NoColumns {
                area: AreaId(1),
                columns: vec![ColumnId(1)],
                same: Some(Same {
                    column: ColumnId(1),
                    header: "Monto".to_owned(),
                    examples: vec![planted()],
                    can_miss: true,
                }),
                can_miss: true,
                hash: planted(),
            },
            Decision::NewColumns {
                area: AreaId(1),
                columns: vec![NewColumn {
                    header: "Marzo".to_owned(),
                    beside: ColumnId(1),
                    is_before: false,
                }],
                examples: vec![planted()],
            },
            Decision::OtherLook {
                area: AreaId(1),
                table: TableId(1),
                columns: vec![ColumnId(1)],
                unlike: Unlike::Written {
                    before: planted(),
                    example: planted(),
                },
                hash: planted(),
            },
            Decision::InFolder {
                source: SourceId(1),
                name: "enero.csv".to_owned(),
                hash: planted(),
                why: Box::new(no_fit()),
            },
        ]
    }

    #[test]
    fn a_question_tells_names_and_counts_and_never_a_value() {
        for decision in with_values() {
            let notice = Notice::of(&recipe(), &decision);
            let mut told = serde_json::to_string(&notice).unwrap();
            told.push_str(&text::question(&notice, Language::En));
            told.push_str(&text::question(&notice, Language::Es));
            assert!(!told.contains("Zacar"), "{told}");
            assert!(!told.contains("5512345678"), "{told}");
        }
        let same = Notice::of(&recipe(), &with_values()[1]);
        assert_eq!(same.kind, Kind::SameColumn);
        assert_eq!(same.other.as_deref(), Some("Monto"));
        assert_eq!(same.answers, [Answer::Accept, Answer::Yes, Answer::No]);
    }

    #[test]
    fn a_question_about_a_file_of_a_folder_names_the_file_and_can_go_on_without_it() {
        let notice = Notice::of(&recipe(), &with_values()[4]);
        assert_eq!(notice.kind, Kind::NoFit);
        assert_eq!(notice.file.as_deref(), Some("enero.csv"));
        assert_eq!(notice.step, None);
        assert_eq!(
            notice.now,
            Some(Part {
                count: 6,
                of: Some(10)
            })
        );
        assert_eq!(
            notice.answers,
            [Answer::Accept, Answer::Without, Answer::Yes]
        );
        let label = text::answer(notice.kind, true, Answer::Without, Language::En);
        assert_eq!(label, "Go on without this file");
    }

    #[test]
    fn a_question_comes_back_from_its_file_as_it_was_written() {
        for decision in with_values() {
            let notice = Notice::of(&recipe(), &decision);
            let written = serde_json::to_string(&notice).unwrap();
            let read: Notice = serde_json::from_str(&written).unwrap();
            assert_eq!(read, notice);
        }
    }

    #[test]
    fn every_kind_of_question_has_a_sentence_in_both_languages() {
        let decision = Decision::Questions(1);
        for kind in KINDS {
            let mut notice = Notice::new(kind, &decision);
            notice.source = Some("Ventas 2026".to_owned());
            notice.table = Some("ventas".to_owned());
            notice.other = Some("clientes".to_owned());
            notice.columns = vec!["cliente".to_owned()];
            notice.names = vec!["Hoja2".to_owned()];
            notice.rows = Some(3);
            notice.before = Part::alone(10);
            notice.now = Part::alone(4);
            let english = text::question(&notice, Language::En);
            let spanish = text::question(&notice, Language::Es);
            assert!(english.len() > 20 && spanish.len() > 20, "{kind:?}");
            assert_ne!(english, spanish, "{kind:?}");
            // A sign of a name that is missing.
            assert!(
                !english.contains(" ?") && !spanish.contains(" ?"),
                "{kind:?}: {english}"
            );
            for answer in [Answer::Accept, Answer::Without, Answer::Yes, Answer::No] {
                for in_folder in [false, true] {
                    let english = text::answer(kind, in_folder, answer, Language::En);
                    let spanish = text::answer(kind, in_folder, answer, Language::Es);
                    assert!(
                        !english.is_empty() && english != spanish,
                        "{kind:?} {answer:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_name_of_a_file_cannot_change_the_terminal() {
        let hostile = "ventas\u{1b}[2J\u{7}\r\n.csv";
        assert_eq!(clean(hostile), "ventas [2J   .csv");
        let long = "a".repeat(500);
        assert_eq!(clean(&long).chars().count(), LONGEST_NAME + 1);
        let decision = Decision::StrangeFile {
            name: hostile.to_owned(),
        };
        let notice = Notice::of(&recipe(), &decision);
        let sentence = text::question(&notice, Language::En);
        assert!(
            !sentence.contains('\u{1b}') && !sentence.contains('\n'),
            "{sentence:?}"
        );
    }

    #[test]
    fn an_answer_is_one_of_four_words() {
        assert_eq!(Answer::of("accept"), Some(Answer::Accept));
        assert_eq!(Answer::of("without"), Some(Answer::Without));
        assert_eq!(Answer::of("yes"), Some(Answer::Yes));
        assert_eq!(Answer::of("no"), Some(Answer::No));
        assert_eq!(Answer::of("Accept"), None);
        assert_eq!(Answer::of(""), None);
    }
}
