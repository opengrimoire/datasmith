//! What the screen of protected copies shows.

use super::look::{Look, Measured};
use crate::Problem;
use crate::destination::{DestinationKind, written};
use crate::saving::RunView;
use crate::server::ServerView;
use crate::view::{
    ClassName, ColumnKind, IdentifierName, Language, PeriodName, ReceiverName, WayName,
};
use ds_engine::risk::Site;
use ds_protect::guess::{Guess, Reason};
use ds_protect::method::{fitting, proposed, way};
use ds_recipe::about::{About, Class, How, Linked, Who};
use ds_recipe::check::Column;
use ds_recipe::copies::{Method, ProtectedCopy};
use ds_recipe::ids::{ColumnId, CopyId, RelationId, TableId};
use ds_recipe::recipe::{Recipe, Table};
use ds_run::prepare::Snapshot;
use ds_run::protect::about::Guessed;
use ds_run::protect::improve::{Improved, Way};
use ds_run::protect::make::Example;
use ds_run::protect::measure::{Block, is_worse};
use ds_run::protect::save::Refusal;
use serde::{Deserialize, Serialize};

/// The most letters of an example.
const LETTERS: usize = 80;

/// The screen of protected copies.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ProtectionView {
    /// The decisions that it shows.
    pub revision: u64,
    /// All copies.
    pub copies: Vec<CopyCard>,
    /// The copy that the person looks at.
    pub copy: Option<CopyView>,
    /// The tables of the project.
    pub tables: Vec<PeopleTable>,
    /// True when what the rows say is not the one of the present decisions yet.
    pub waits: bool,
    /// True while the app searches for a better copy.
    pub searches: bool,
    /// Why the last search did not end.
    pub unfound: Option<Problem>,
    /// Why the rows could not be read.
    pub problem: Option<Problem>,
    /// What remains in the copy.
    pub remains: Option<RemainsView>,
    /// What the last save of the copy said.
    pub end: Option<CopyEnd>,
    /// True while the copy is written.
    pub saves: bool,
    /// The last saves of the copy, the newest first.
    pub runs: Vec<RunView>,
}

/// A copy in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct CopyCard {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: CopyId,
    /// Its name.
    pub name: String,
    /// Who receives it.
    pub receiver: ReceiverName,
}

/// The settings of a copy.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CopyView {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: CopyId,
    /// Its name.
    pub name: String,
    /// Who receives it.
    pub receiver: ReceiverName,
    /// The smallest group.
    pub group: u32,
    /// The group that the app offers for this receiver.
    pub offered: u32,
    /// The language of invented values.
    pub language: Language,
    /// True when the people of small groups are not in the copy.
    pub leaves_out: bool,
    /// Its secret.
    pub key: CopyKeyView,
    /// What it makes.
    pub kind: DestinationKind,
    /// The file, the folder or the server. Nothing when a server is not chosen yet.
    pub place: Option<String>,
    /// The server, when it goes to one.
    pub server: Option<ServerView>,
    /// True when a person saved it before.
    pub accepted: bool,
}

/// The secret of a copy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CopyKeyView {
    /// This computer keeps it.
    Kept {
        /// Copies that were written with it.
        copies: u64,
        /// The names of the other copies of the project that use it.
        shared: Vec<String>,
    },
    /// Nobody keeps it.
    Once {},
    /// This computer does not have it.
    Missing {},
}

/// A table, with what is known about its people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PeopleTable {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: TableId,
    /// Its name.
    pub name: String,
    /// Its rows, when they were counted.
    pub rows: Option<u64>,
    /// Who the rows are about, when a person said it.
    pub who: Option<WhoName>,
    /// Who they seem to be about.
    pub guess: Option<WhoName>,
    /// The tables that a row of this one refers to.
    pub ways: Vec<WayToPerson>,
    /// Columns that are calculated from others, when a person confirmed them.
    pub links: Vec<LinkName>,
    /// Columns that seem to be.
    pub guessed_links: Vec<GuessedLink>,
    /// Its columns.
    pub columns: Vec<PeopleColumn>,
}

/// Who the rows of a table are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum WhoName {
    /// The person of this column.
    Column {
        /// The column.
        #[cfg_attr(test, ts(as = "String"))]
        column: ColumnId,
    },
    /// The person of the row that a relation leads to.
    Through {
        /// The relation.
        #[cfg_attr(test, ts(as = "String"))]
        relation: RelationId,
    },
    /// Nobody.
    Nobody {},
}

impl From<Who> for WhoName {
    fn from(who: Who) -> Self {
        match who {
            Who::Column { column } => Self::Column { column },
            Who::Through { relation } => Self::Through { relation },
            Who::Nobody {} => Self::Nobody {},
        }
    }
}

impl From<WhoName> for Who {
    fn from(who: WhoName) -> Self {
        match who {
            WhoName::Column { column } => Self::Column { column },
            WhoName::Through { relation } => Self::Through { relation },
            WhoName::Nobody {} => Self::Nobody {},
        }
    }
}

/// A relation that can lead to the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct WayToPerson {
    /// The relation.
    #[cfg_attr(test, ts(as = "String"))]
    pub relation: RelationId,
    /// The name of the table there.
    pub table: String,
}

/// A number that is calculated from others of its row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct LinkName {
    /// The result.
    #[cfg_attr(test, ts(as = "String"))]
    pub result: ColumnId,
    /// Where it comes from.
    #[cfg_attr(test, ts(as = "Vec<String>"))]
    pub parts: Vec<ColumnId>,
    /// True for a product, false for a sum.
    pub product: bool,
}

impl From<&Linked> for LinkName {
    fn from(link: &Linked) -> Self {
        Self {
            result: link.result,
            parts: link.parts.clone(),
            product: link.how == How::Product,
        }
    }
}

impl From<LinkName> for Linked {
    fn from(link: LinkName) -> Self {
        Self {
            result: link.result,
            parts: link.parts,
            how: if link.product { How::Product } else { How::Sum },
        }
    }
}

/// A calculation that the rows show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GuessedLink {
    /// The calculation.
    pub link: LinkName,
    /// The rows where it is true.
    pub right: u64,
    /// The rows that were looked at.
    pub of: u64,
}

/// A column, with what it says about a person and what the copy does with it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct PeopleColumn {
    /// Its id.
    #[cfg_attr(test, ts(as = "String"))]
    pub id: ColumnId,
    /// Its name.
    pub name: String,
    /// Its type.
    pub kind: ColumnKind,
    /// What it says, when a person confirmed it.
    pub about: Option<AboutName>,
    /// What it seems to say.
    pub guess: Option<GuessView>,
    /// What the copy does with it. A column without this is not in the copy.
    pub method: Option<MethodName>,
    /// The ways that fit the column.
    pub ways: Vec<WayName>,
    /// The first value, for this screen only.
    pub before: Option<String>,
    /// The same value in the copy.
    pub after: Option<String>,
}

/// What a column says about a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AboutName {
    /// The class.
    pub class: ClassName,
    /// The kind of identifier.
    pub identifier: Option<IdentifierName>,
}

/// What a column seems to say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct GuessView {
    /// The class.
    pub class: ClassName,
    /// The kind of identifier.
    pub identifier: Option<IdentifierName>,
    /// Why.
    pub reason: ReasonName,
    /// What the app offers to do.
    pub method: MethodName,
}

/// Why a column seems to be of a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ReasonName {
    /// This share of the values has the shape, in percent.
    Shape {
        /// The share.
        percent: u8,
    },
    /// The name says it.
    Name {},
    /// It is a key, or refers to one.
    Key {},
    /// It has the names of the files.
    File {},
    /// Nearly each value is another one.
    AllDifferent {},
    /// Some texts have an identifier inside.
    Inside {},
    /// The texts are long.
    Long {},
    /// It says when something happened.
    When {},
    /// Each person has only one value.
    OnePerPerson {},
    /// Nothing shows that it is about a person.
    Nothing {},
}

impl From<Reason> for ReasonName {
    fn from(reason: Reason) -> Self {
        match reason {
            Reason::Shape { percent } => Self::Shape { percent },
            Reason::Name => Self::Name {},
            Reason::Key => Self::Key {},
            Reason::File => Self::File {},
            Reason::AllDifferent => Self::AllDifferent {},
            Reason::Inside => Self::Inside {},
            Reason::Long => Self::Long {},
            Reason::When => Self::When {},
            Reason::OnePerPerson => Self::OnePerPerson {},
            Reason::Nothing => Self::Nothing {},
        }
    }
}

/// What a copy does with a column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum MethodName {
    /// It stays.
    Keep {},
    /// It is not in the copy.
    Remove {},
    /// A secret code.
    Token {},
    /// An invented value.
    Invented {},
    /// The start of a longer time.
    Period {
        /// The time.
        to: PeriodName,
    },
    /// The lowest number of its group.
    Range {
        /// The size of a group.
        size: String,
        /// Lower numbers become this one.
        least: Option<String>,
        /// Higher numbers become this one.
        most: Option<String>,
    },
    /// The first letters.
    Start {
        /// How many.
        letters: u32,
    },
    /// Only values that enough people have.
    Common {},
    /// Days that are different for each person.
    MoveDates {},
    /// A factor that is different for each person.
    ChangeAmounts {},
    /// Values of people of the same group change places.
    Exchange {},
}

impl From<&Method> for MethodName {
    fn from(method: &Method) -> Self {
        match method.clone() {
            Method::Keep {} => Self::Keep {},
            Method::Remove {} => Self::Remove {},
            Method::Token {} => Self::Token {},
            Method::Invented {} => Self::Invented {},
            Method::Period { to } => Self::Period { to: to.into() },
            Method::Range { size, least, most } => Self::Range { size, least, most },
            Method::Start { letters } => Self::Start { letters },
            Method::Common {} => Self::Common {},
            Method::MoveDates {} => Self::MoveDates {},
            Method::ChangeAmounts {} => Self::ChangeAmounts {},
            Method::Exchange {} => Self::Exchange {},
        }
    }
}

impl From<MethodName> for Method {
    fn from(method: MethodName) -> Self {
        match method {
            MethodName::Keep {} => Self::Keep {},
            MethodName::Remove {} => Self::Remove {},
            MethodName::Token {} => Self::Token {},
            MethodName::Invented {} => Self::Invented {},
            MethodName::Period { to } => Self::Period { to: to.into() },
            MethodName::Range { size, least, most } => Self::Range { size, least, most },
            MethodName::Start { letters } => Self::Start { letters },
            MethodName::Common {} => Self::Common {},
            MethodName::MoveDates {} => Self::MoveDates {},
            MethodName::ChangeAmounts {} => Self::ChangeAmounts {},
            MethodName::Exchange {} => Self::Exchange {},
        }
    }
}

/// The names of a column and of its table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ColumnName {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// Its name.
    pub table_name: String,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// Its name.
    pub name: String,
}

/// What remains in a copy.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct RemainsView {
    /// The people of the copy.
    pub people: u64,
    /// The columns that describe a person.
    pub descriptions: Vec<ColumnName>,
    /// People whose description nobody else has.
    pub alone: u64,
    /// People in a group that is smaller than the chosen one, with the ones that are alone.
    pub few: u64,
    /// The columns with something sensitive.
    pub secrets: Vec<ColumnName>,
    /// People whose group says their sensitive value.
    pub same_secret: u64,
    /// The columns with events.
    pub events: Vec<ColumnName>,
    /// People with events.
    pub tried: u64,
    /// People that one, two and three known events find.
    pub found: [u64; 3],
    /// People that somebody with the original finds.
    pub matched: u64,
    /// People that are not in the copy because their group was small.
    pub left_out: u64,
    /// The rows that left with them.
    pub left_rows: u64,
    /// What does not let the copy leave.
    pub blocks: Vec<BlockView>,
    /// True when more people can be found than a person accepted.
    pub worse: bool,
    /// How the columns changed.
    pub still: Vec<StillView>,
    /// How the numbers move together.
    pub related: Vec<RelatedView>,
    /// What the search for a better copy found.
    pub better: Option<BetterView>,
}

/// Something that does not let a copy leave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BlockView {
    /// Nobody said who the rows are about.
    NoPerson {
        /// The table.
        #[cfg_attr(test, ts(as = "String"))]
        table: TableId,
        /// Its name.
        name: String,
    },
    /// The copy has no column.
    NoColumns {},
    /// A column still has identifiers.
    Leftover {
        /// The column.
        column: ColumnName,
        /// The people.
        people: u64,
    },
    /// A column that identifies a person would leave open, as a part or with the value of another person.
    Open {
        /// The column.
        column: ColumnName,
    },
    /// The name of a table or a column has something of a person.
    Name {
        /// The name of the table.
        table: Option<String>,
        /// The name of the column.
        column: Option<String>,
    },
    /// All values moved in the same way.
    Pattern {
        /// The column.
        column: ColumnName,
    },
    /// The column still says when a moved date was.
    Telling {
        /// The column.
        column: ColumnName,
        /// The moved date.
        date: ColumnName,
    },
    /// Rows would have the same key.
    Key {
        /// The name of the table.
        table: String,
        /// The rows.
        rows: u64,
    },
    /// Values that must be different are the same.
    Repeated {
        /// The column.
        column: ColumnName,
        /// The rows.
        rows: u64,
    },
    /// Values break a rule of the project.
    Rule {
        /// The column.
        column: ColumnName,
        /// The rows.
        rows: u64,
    },
    /// Values would be missing where one must be.
    NoValue {
        /// The column.
        column: ColumnName,
        /// The rows.
        rows: u64,
    },
}

/// A column before and after.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct StillView {
    /// The column.
    pub column: ColumnName,
    /// The different values of the original and of the copy.
    pub different: (u64, u64),
    /// The averages.
    pub average: Option<(f64, f64)>,
}

/// Two columns that move together, before and after, from -1 to 1.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct RelatedView {
    /// One column.
    pub one: ColumnName,
    /// The other one.
    pub other: ColumnName,
    /// How much.
    pub together: (f64, f64),
}

/// What the search for a better copy found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BetterView {
    /// The people have too many different descriptions for the search.
    TooMany {},
    /// The search ended.
    Found {
        /// The people of the copy.
        people: u64,
        /// The people in small groups now.
        small: u64,
        /// The smallest loss with nobody in a small group.
        whole: Option<BetterWay>,
        /// A smaller loss that leaves a few people out.
        nearly: Option<BetterWay>,
        /// False when a smaller loss can exist.
        complete: bool,
    },
}

/// Changes that make a copy better.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct BetterWay {
    /// The changes.
    pub changes: Vec<BetterChange>,
    /// The people that the copy leaves out.
    pub small: u64,
    /// What it loses of these columns, in percent.
    pub lost: u8,
    /// True when it loses very much.
    pub heavy: bool,
}

/// A change of one column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct BetterChange {
    /// The column.
    pub column: ColumnName,
    /// What the copy does now.
    pub before: MethodName,
    /// What it would do.
    pub after: MethodName,
}

/// How the save of a copy ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CopyEnd {
    /// The copy is there.
    Saved {},
    /// The project needs an answer before.
    Waits {},
    /// Something in the rows does not let it leave.
    Blocked {
        /// What.
        blocks: Vec<BlockView>,
    },
    /// More people can be found than a person accepted.
    Worse {},
    /// The place has the original or another copy.
    Original {},
    /// The database has tables of others.
    Shared {},
    /// It failed.
    Failed {
        /// Why.
        problem: Problem,
    },
}

/// The names of a project, for everything that shows a column.
pub(super) struct Names<'a> {
    snapshot: &'a Snapshot,
    recipe: &'a Recipe,
}

impl<'a> Names<'a> {
    pub(super) fn new(snapshot: &'a Snapshot) -> Self {
        Self {
            snapshot,
            recipe: snapshot.checked.usable(&snapshot.recipe),
        }
    }

    fn table(&self, id: TableId) -> String {
        let mut tables = self.recipe.tables.iter();
        let table = tables.find(|table| table.id == id);
        table.map(|table| table.name.clone()).unwrap_or_default()
    }

    /// The columns of the finished table.
    pub(super) fn columns(&self, table: TableId) -> &'a [Column] {
        let states = self.snapshot.checked.tables.get(&table);
        states.map_or(&[], |states| states.last.as_slice())
    }

    fn column(&self, table: TableId, id: ColumnId) -> ColumnName {
        let mut columns = self.columns(table).iter();
        let column = columns.find(|column| column.id == id);
        ColumnName {
            table,
            table_name: self.table(table),
            column: id,
            name: column.map(|column| column.name.clone()).unwrap_or_default(),
        }
    }

    pub(super) fn blocks(&self, blocks: &[Block]) -> Vec<BlockView> {
        blocks.iter().map(|block| self.block(block)).collect()
    }

    fn block(&self, block: &Block) -> BlockView {
        match *block {
            Block::NoPerson { table } => BlockView::NoPerson {
                table,
                name: self.table(table),
            },
            Block::NoColumns => BlockView::NoColumns {},
            Block::Leftover {
                table,
                column,
                people,
            } => BlockView::Leftover {
                column: self.column(table, column),
                people,
            },
            Block::Open { table, column } => BlockView::Open {
                column: self.column(table, column),
            },
            Block::Name { table, column } => BlockView::Name {
                table: table.map(|table| self.table(table)),
                column: table
                    .zip(column)
                    .map(|(table, column)| self.column(table, column).name),
            },
            Block::Pattern { table, column } => BlockView::Pattern {
                column: self.column(table, column),
            },
            Block::Telling {
                table,
                column,
                date,
            } => BlockView::Telling {
                column: self.column(table, column),
                date: self.column(table, date),
            },
            Block::Key { table, rows } => BlockView::Key {
                table: self.table(table),
                rows,
            },
            Block::Repeated {
                table,
                column,
                rows,
            } => BlockView::Repeated {
                column: self.column(table, column),
                rows,
            },
            Block::Rule {
                table,
                column,
                rows,
            } => BlockView::Rule {
                column: self.column(table, column),
                rows,
            },
            Block::NoValue {
                table,
                column,
                rows,
            } => BlockView::NoValue {
                column: self.column(table, column),
                rows,
            },
        }
    }

    /// What a person sees of a refused save.
    pub(super) fn refusal(&self, refusal: &Refusal) -> CopyEnd {
        match refusal {
            Refusal::Blocks(blocks) => CopyEnd::Blocked {
                blocks: self.blocks(blocks),
            },
            // The app accepts before it saves, so only another change in the same moment gets here.
            Refusal::NotAccepted | Refusal::Worse(_) => CopyEnd::Worse {},
            Refusal::Original => CopyEnd::Original {},
            Refusal::Shared => CopyEnd::Shared {},
        }
    }

    pub(super) fn remains(&self, measured: &Measured, copy: &ProtectedCopy) -> RemainsView {
        let remains = &measured.remains;
        let risk = &remains.risk;
        let name = |site: &Site| {
            let table = remains.tables.get(site.0)?;
            Some(self.column(*table, site.1))
        };
        let names = |sites: &[Site]| sites.iter().filter_map(name).collect();
        let still = measured.used.columns.iter();
        let related = measured.used.related.iter();
        RemainsView {
            people: risk.people,
            descriptions: names(&risk.descriptions),
            alone: risk.alone,
            few: risk.few,
            secrets: names(&risk.secrets),
            same_secret: risk.same_secret,
            events: names(&risk.events),
            tried: risk.tried,
            found: risk.found,
            matched: risk.matched,
            left_out: remains.left_out.people,
            left_rows: remains.left_out.rows,
            blocks: self.blocks(&remains.blocks),
            worse: copy
                .accepted
                .is_some_and(|accepted| is_worse(remains, &accepted)),
            still: still
                .filter_map(|still| {
                    Some(StillView {
                        column: name(&still.site)?,
                        different: still.different,
                        average: still.average,
                    })
                })
                .collect(),
            related: related
                .filter_map(|related| {
                    Some(RelatedView {
                        one: name(&related.one)?,
                        other: name(&related.other)?,
                        together: related.together,
                    })
                })
                .collect(),
            better: measured.better.as_ref().map(|better| match better {
                None => BetterView::TooMany {},
                Some(improved) => self.better(improved),
            }),
        }
    }

    fn better(&self, improved: &Improved) -> BetterView {
        let changes = |way: &Way| {
            let steps = improved.columns.iter().zip(&way.steps);
            steps
                .filter(|(_, step)| **step > 0)
                .filter_map(|(choice, step)| {
                    Some(BetterChange {
                        column: self.column(choice.table, choice.column),
                        before: (&choice.steps.first()?.method).into(),
                        after: (&choice.steps.get(*step)?.method).into(),
                    })
                })
                .collect()
        };
        let way = |way: &Way| BetterWay {
            changes: changes(way),
            small: way.small,
            lost: way.lost,
            heavy: way.is_heavy,
        };
        BetterView::Found {
            people: improved.people,
            small: improved.small,
            whole: improved.whole.as_ref().map(way),
            nearly: improved.nearly.as_ref().map(way),
            complete: improved.is_complete,
        }
    }

    /// All tables, with what is known, what the rows show, and what the copy does.
    pub(super) fn tables(
        &self,
        copy: Option<&ProtectedCopy>,
        look: Option<&Look>,
    ) -> Vec<PeopleTable> {
        let tables = self.recipe.tables.iter();
        tables.map(|table| self.people(table, copy, look)).collect()
    }

    fn people(
        &self,
        table: &Table,
        copy: Option<&ProtectedCopy>,
        look: Option<&Look>,
    ) -> PeopleTable {
        let guessed = look.and_then(|look| look.guesses.get(&table.id));
        let relations = self.recipe.relations.iter();
        let about = &table.about;
        let columns = self.columns(table.id).iter();
        PeopleTable {
            id: table.id,
            name: table.name.clone(),
            rows: look.and_then(|look| look.rows.get(&table.id).copied()),
            who: about.who.map(Into::into),
            guess: guessed.and_then(|guessed| guessed.who).map(Into::into),
            ways: relations
                .filter(|relation| relation.from == table.id)
                .map(|relation| WayToPerson {
                    relation: relation.id,
                    table: self.table(relation.to),
                })
                .collect(),
            links: about.links.iter().map(Into::into).collect(),
            guessed_links: guessed.map(guessed_links).unwrap_or_default(),
            columns: columns
                .map(|column| {
                    let site = (table.id, column.id);
                    let measured = look.and_then(|look| look.measured.as_ref());
                    let made = measured.and_then(|measured| measured.examples.get(&site));
                    let own = || guessed?.examples.get(&column.id);
                    people_column(column, about, guessed, copy, (site.0, made.or_else(own)))
                })
                .collect(),
        }
    }
}

fn guessed_links(guessed: &Guessed) -> Vec<GuessedLink> {
    let count = |rows: usize| u64::try_from(rows).unwrap_or(u64::MAX);
    let links = guessed.links.iter();
    links
        .map(|(link, (right, of))| GuessedLink {
            link: link.into(),
            right: count(*right),
            of: count(*of),
        })
        .collect()
}

fn people_column(
    column: &Column,
    about: &About,
    guessed: Option<&Guessed>,
    copy: Option<&ProtectedCopy>,
    (table, example): (TableId, Option<&Example>),
) -> PeopleColumn {
    let known = about.of(column.id);
    let guess = guessed.and_then(|guessed| guessed.columns.get(&column.id));
    let is_fixed = guessed.is_some_and(|guessed| guessed.fixed.contains(&column.id));
    let identifier = known.map_or_else(
        || guess.and_then(|guess| guess.identifier),
        |known| known.identifier,
    );
    // A column that nobody knows yet gets the careful list.
    let class = known.map_or_else(|| guess.map(|guess| guess.class), |known| Some(known.class));
    let class = class.unwrap_or(Class::Identifies);
    let mut copied = copy.iter().flat_map(|copy| &copy.columns);
    let copied = copied.find(|copied| copied.table == table && copied.column == column.id);
    PeopleColumn {
        id: column.id,
        name: column.name.clone(),
        kind: column.kind.into(),
        about: known.map(|known| AboutName {
            class: known.class.into(),
            identifier: known.identifier.map(Into::into),
        }),
        guess: guess.map(|guess: &Guess| GuessView {
            class: guess.class.into(),
            identifier: guess.identifier.map(Into::into),
            reason: guess.reason.into(),
            method: (&proposed(guess.class, column.kind, is_fixed)).into(),
        }),
        method: copied.map(|copied| (&copied.method).into()),
        ways: fitting(class, identifier, column.kind)
            .into_iter()
            .map(Into::into)
            .collect(),
        before: example.map(|example| short(&example.before)),
        after: example.and_then(|example| example.after.as_deref().map(short)),
    }
}

/// The start of a long text.
fn short(text: &str) -> String {
    match text.char_indices().nth(LETTERS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// True when this way fits the column.
pub(super) fn fits(method: &Method, about: &About, column: &Column) -> bool {
    about.of(column.id).is_some_and(|about| {
        fitting(about.class, about.identifier, column.kind).contains(&way(method))
    })
}

/// The place of a copy as a person writes it.
pub(super) fn place_text(place: &ds_recipe::place::Place) -> String {
    written(place)
}

#[cfg(test)]
mod tests {
    use super::{LETTERS, short};

    #[test]
    fn a_long_example_shows_only_its_start() {
        assert_eq!(short("Ana"), "Ana");
        let long = "ñ".repeat(LETTERS + 1);
        assert_eq!(short(&long), format!("{}…", "ñ".repeat(LETTERS)));
    }
}
