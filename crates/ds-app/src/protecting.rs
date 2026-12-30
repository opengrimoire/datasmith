//! Protected copies: who the rows are about, what each copy does with each column, what remains, and its save.

pub(crate) mod look;
pub(crate) mod view;

use crate::destination::{DestinationKind, chosen, copy_place};
use crate::projects::Nothing;
use crate::saving::run_view;
use crate::server::{ServerInput, ServerView};
use crate::session::{Shared, State, Subject};
use crate::view::{ClassName, IdentifierName, Language, ReceiverName};
use crate::{App, Folders, Problem};
use ds_postgres::Purpose;
use ds_project::keys::KeptKey;
use ds_protect::key::Key;
use ds_protect::method::proposed;
use ds_recipe::about::ColumnAbout;
use ds_recipe::check::limits;
use ds_recipe::copies::{CopiedColumn, CopyKey, Method, ProtectedCopy};
use ds_recipe::ids::{ColumnId, CopyId, TableId};
use ds_recipe::place::Place;
use ds_recipe::recipe::Recipe;
use ds_run::protect::measure::limit;
pub(crate) use look::CopyRequest;
use look::{Guesses, Look, copy_of, secret};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use view::{
    CopyCard, CopyEnd, CopyKeyView, CopyView, LinkName, MethodName, Names, ProtectionView, WhoName,
    fits, place_text,
};

/// Saves of a copy that the screen shows.
const RUNS: usize = 5;

/// The decisions and the copy that a look is about.
type About = (u64, Option<CopyId>);

/// The result of the last look.
type Looked = (About, Result<Look, Problem>);

/// What the app knows about protected copies while a project is open.
#[derive(Default)]
pub(crate) struct Protecting {
    /// The copy that a person looks at.
    shown: Option<CopyId>,
    /// True when a screen waits for a look.
    asks: bool,
    /// The look of this moment.
    works: Option<About>,
    /// True when a person waits for the search of a better copy.
    improves: bool,
    /// What the rows say. They stay while no table changes.
    guesses: Option<Arc<Guesses>>,
    look: Option<Looked>,
    /// Why the search of a better copy did not end.
    unfound: Option<Problem>,
    /// Keys that nobody keeps. They live until their copy is saved, so that its values stay the same on the screen.
    once: BTreeMap<CopyId, Key>,
    /// A save that waits.
    pub(crate) save: Option<CopyRequest>,
    /// How the last save ended.
    end: Option<(CopyId, CopyEnd)>,
}

impl Protecting {
    /// Follows a decision. What the rows say is only true for the same tables.
    pub(crate) fn decided(&mut self, has_same_rows: bool) {
        self.asks = false;
        self.improves = false;
        self.unfound = None;
        self.end = None;
        if !has_same_rows {
            self.guesses = None;
        }
    }

    /// The result that a person saw.
    fn result(&self, revision: u64, copy: CopyId) -> Result<&Look, Problem> {
        match &self.look {
            Some((about, Ok(look))) if *about == (revision, Some(copy)) => Ok(look),
            _ => Err(Problem::Stale),
        }
    }

    /// Forgets what the rows say, because they are others.
    pub(crate) fn forget_rows(&mut self) {
        self.guesses = None;
    }

    /// True when something waits to start.
    pub(crate) const fn waits(&self) -> bool {
        self.asks || self.save.is_some()
    }

    /// Shows why a look did not end. A search that fails leaves the result that was there.
    pub(crate) fn fail(&mut self, about: About, problem: Problem) {
        self.works = None;
        let has_result = matches!(&self.look, Some((known, Ok(_))) if *known == about);
        if self.improves && has_result {
            self.unfound = Some(problem);
        } else {
            self.look = Some((about, Err(problem)));
        }
        self.improves = false;
    }

    /// Says that a save did not start.
    pub(crate) fn not_saved(&mut self, copy: CopyId, problem: Problem) {
        self.end = Some((copy, CopyEnd::Failed { problem }));
    }
}

impl CopyRequest {
    /// The copy that it writes.
    pub(crate) const fn copy(&self) -> CopyId {
        self.copy.id
    }

    /// Where it writes.
    pub(crate) const fn place(&self) -> &Place {
        &self.place
    }
}

/// The copy that a person wants to see.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ShownCopy {
    /// Its id. Without one, the first copy.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub copy: Option<CopyId>,
}

/// A new copy.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AddCopyInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// Its name.
    pub name: String,
    /// Who receives it.
    pub receiver: ReceiverName,
    /// The language of invented values.
    pub language: Language,
}

/// A copy, with the decisions that the person saw.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CopyIdInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The copy.
    #[cfg_attr(test, ts(as = "String"))]
    pub copy: CopyId,
}

/// A change of a copy.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ChangeCopyInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The copy.
    #[cfg_attr(test, ts(as = "String"))]
    pub copy: CopyId,
    /// The change.
    pub change: CopyChange,
}

/// One change of a copy.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum CopyChange {
    /// Its name.
    Rename {
        /// The new name.
        name: String,
    },
    /// Who receives it. The size of a group becomes the one that the app offers.
    Receiver {
        /// The new receiver.
        receiver: ReceiverName,
    },
    /// The smallest group.
    Group {
        /// People.
        group: u32,
    },
    /// The language of invented values.
    Language {
        /// The new language.
        language: Language,
    },
    /// Whether people of small groups leave.
    LeaveOut {
        /// True when they leave.
        leaves: bool,
    },
    /// The secret.
    Key {
        /// Which one.
        key: CopyKeyChoice,
    },
    /// What it makes.
    Kind {
        /// The kind.
        kind: DestinationKind,
    },
    /// What happens to some columns.
    Methods {
        /// The columns.
        columns: Vec<MethodInput>,
    },
}

/// The secret that a copy gets.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum CopyKeyChoice {
    /// A new one that this computer keeps.
    New {},
    /// One that nobody keeps.
    Once {},
    /// The one of another copy, so that both can be joined.
    Same {
        /// The other copy.
        #[cfg_attr(test, ts(as = "String"))]
        copy: CopyId,
    },
}

/// What a copy does with a column.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MethodInput {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// The method.
    pub method: MethodName,
}

/// What a person confirms about the tables, in one step.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ConfirmInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The copy that gets the columns.
    #[cfg_attr(test, ts(as = "Option<String>"))]
    pub copy: Option<CopyId>,
    /// Who the rows of tables are about.
    pub people: Vec<ConfirmWho>,
    /// What columns say.
    pub columns: Vec<ConfirmColumn>,
    /// The calculations of tables.
    pub links: Vec<ConfirmLinks>,
}

/// Who the rows of a table are about.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ConfirmWho {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The person.
    pub who: WhoName,
}

/// What a column says about a person.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ConfirmColumn {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// The column.
    #[cfg_attr(test, ts(as = "String"))]
    pub column: ColumnId,
    /// The class.
    pub class: ClassName,
    /// The kind of identifier.
    pub identifier: Option<IdentifierName>,
}

/// The calculations of a table.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ConfirmLinks {
    /// The table.
    #[cfg_attr(test, ts(as = "String"))]
    pub table: TableId,
    /// All of them. The earlier ones go away.
    pub links: Vec<LinkName>,
}

/// A place for a copy.
#[derive(Clone, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CopyPlaceInput {
    /// The copy.
    #[cfg_attr(test, ts(as = "String"))]
    pub copy: CopyId,
    /// The file or the folder.
    #[cfg_attr(test, ts(as = "String"))]
    pub path: PathBuf,
}

/// A server for a copy.
#[derive(Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CopyServerInput {
    /// The copy.
    #[cfg_attr(test, ts(as = "String"))]
    pub copy: CopyId,
    /// The server.
    pub server: ServerInput,
}

/// A save of a copy. The person saw what remains with this revision, so this also accepts it.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SaveCopyInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The copy.
    #[cfg_attr(test, ts(as = "String"))]
    pub copy: CopyId,
    /// The language of its dictionary and its report.
    pub language: Language,
}

/// One copy of a recipe that is about to change.
fn copy_mut(recipe: &mut Recipe, id: CopyId) -> Result<&mut ProtectedCopy, Problem> {
    let mut copies = recipe.copies.iter_mut();
    copies.find(|copy| copy.id == id).ok_or(Problem::NotThere)
}

/// A name for a copy that no other copy has.
fn good_name(recipe: &Recipe, own: Option<CopyId>, name: &str) -> Result<String, Problem> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Problem::Request);
    }
    let lower = name.to_lowercase();
    let mut others = recipe.copies.iter().filter(|copy| Some(copy.id) != own);
    if others.any(|copy| copy.name.to_lowercase() == lower) {
        return Err(Problem::NameTaken);
    }
    Ok(name.to_owned())
}

/// Sets what a copy does with a column.
fn set_method(copy: &mut ProtectedCopy, (table, column): (TableId, ColumnId), method: Method) {
    let mut known = copy.columns.iter_mut();
    match known.find(|known| known.table == table && known.column == column) {
        Some(known) => known.method = method,
        None => copy.columns.push(CopiedColumn {
            table,
            column,
            method,
        }),
    }
}

fn change(state: &mut State, id: CopyId, change: CopyChange) -> Result<(), Problem> {
    let snapshot = state.snapshot.clone();
    let present = copy_of(&snapshot, id).ok_or(Problem::NotThere)?;
    let key = match &change {
        CopyChange::Key { key } => Some(match key {
            CopyKeyChoice::New {} => CopyKey::Kept {
                id: state.vault.add()?,
            },
            CopyKeyChoice::Once {} => CopyKey::Once {},
            CopyKeyChoice::Same { copy } => {
                let other = copy_of(&snapshot, *copy).ok_or(Problem::NotThere)?;
                match other.key {
                    key @ CopyKey::Kept { .. } if *copy != id => key,
                    _ => return Err(Problem::Request),
                }
            }
        }),
        CopyChange::Methods { columns } => {
            let names = Names::new(&snapshot);
            for input in columns {
                let mut tables = snapshot.recipe.tables.iter();
                let table = tables.find(|table| table.id == input.table);
                let table = table.ok_or(Problem::NotThere)?;
                let mut known = names.columns(input.table).iter();
                let column = known.find(|column| column.id == input.column);
                let column = column.ok_or(Problem::NotThere)?;
                // Only a column that a person confirmed can be in a copy.
                let is_known = table.about.of(input.column).is_some();
                if !is_known || !fits(&input.method.clone().into(), &table.about, column) {
                    return Err(Problem::Request);
                }
            }
            None
        }
        CopyChange::Group { group } if !limits::GROUP.contains(group) => {
            return Err(Problem::Request);
        }
        _ => None,
    };
    let has_other_key = key.is_some_and(|key| key != present.key);
    state.change(|recipe, _| {
        let name = match &change {
            CopyChange::Rename { name } => Some(good_name(recipe, Some(id), name)?),
            _ => None,
        };
        let copy = copy_mut(recipe, id)?;
        match change {
            CopyChange::Rename { .. } => copy.name = name.unwrap_or_default(),
            CopyChange::Receiver { receiver } => {
                copy.receiver = receiver.into();
                copy.group = copy.receiver.group();
            }
            CopyChange::Group { group } => copy.group = group,
            CopyChange::Language { language } => copy.language = language.into(),
            CopyChange::LeaveOut { leaves } => copy.leaves_out = leaves,
            CopyChange::Key { .. } => copy.key = key.unwrap_or(copy.key),
            CopyChange::Kind { kind } => copy.destination = kind.into(),
            CopyChange::Methods { columns } => {
                for MethodInput {
                    table,
                    column,
                    method,
                } in columns
                {
                    set_method(copy, (table, column), method.into());
                }
            }
        }
        Ok(())
    })?;
    if has_other_key {
        state.protecting.once.remove(&id);
    }
    Ok(())
}

/// Writes what a person says about the tables. A column with a new class gets the method that the app offers for it.
fn confirm(state: &mut State, input: ConfirmInput) -> Result<(), Problem> {
    let snapshot = state.snapshot.clone();
    let names = Names::new(&snapshot);
    let guesses = state.protecting.guesses.clone();
    let is_fixed = |table: TableId, column: ColumnId| {
        let guessed = guesses.as_ref().and_then(|guesses| guesses.get(&table));
        guessed.is_some_and(|guessed| guessed.fixed.contains(&column))
    };
    let mut methods = Vec::new();
    for column in &input.columns {
        let mut known = names.columns(column.table).iter();
        let known = known.find(|known| known.id == column.column);
        let kind = known.ok_or(Problem::NotThere)?.kind;
        let site = (column.table, column.column);
        let mut tables = snapshot.recipe.tables.iter();
        let table = tables.find(|table| table.id == column.table);
        let before = table.and_then(|table| table.about.of(column.column));
        let is_same = before.is_some_and(|before| before.class == column.class.into());
        let method = proposed(column.class.into(), kind, is_fixed(site.0, site.1));
        methods.push((site, method, is_same));
    }
    state.change(|recipe, _| {
        for ConfirmWho { table, who } in input.people {
            let set = recipe.set_who(table, Some(who.into()));
            set.map_err(|_| Problem::NotThere)?;
        }
        for ConfirmColumn {
            table,
            column,
            class,
            identifier,
        } in input.columns
        {
            let about = ColumnAbout {
                column,
                class: class.into(),
                identifier: identifier.map(Into::into),
            };
            let confirmed = recipe.confirm(table, about);
            confirmed.map_err(|_| Problem::NotThere)?;
        }
        for ConfirmLinks { table, links } in input.links {
            let links = links.into_iter().map(Into::into).collect();
            let set = recipe.set_links(table, links);
            set.map_err(|_| Problem::NotThere)?;
        }
        for copy in &mut recipe.copies {
            let is_shown = Some(copy.id) == input.copy;
            for ((table, column), method, is_same) in &methods {
                let mut known = copy.columns.iter();
                let is_there = known.any(|known| known.table == *table && known.column == *column);
                // The facts are the same for all copies, so a new class also changes a copy that nobody looks at.
                if (is_shown && !is_there) || (is_there && !is_same) {
                    set_method(copy, (*table, *column), method.clone());
                }
            }
        }
        Ok(())
    })
}

/// Uses the changes that the search offers.
fn improve(state: &mut State, input: AcceptWayInput) -> Result<(), Problem> {
    let look = state.protecting.result(input.revision, input.copy)?;
    let better = look.measured.as_ref();
    let better = better.and_then(|measured| measured.better.as_ref()?.as_ref());
    let better = better.ok_or(Problem::NotThere)?;
    let way = if input.nearly {
        &better.nearly
    } else {
        &better.whole
    };
    let way = way.as_ref().ok_or(Problem::NotThere)?;
    let steps = better.columns.iter().zip(&way.steps);
    let steps = steps.filter(|(_, step)| **step > 0);
    let changes: Vec<((TableId, ColumnId), Method)> = steps
        .filter_map(|(choice, step)| {
            let step = choice.steps.get(*step)?;
            Some(((choice.table, choice.column), step.method.clone()))
        })
        .collect();
    let leaves_out = way.small > 0;
    state.change(|recipe, _| {
        let copy = copy_mut(recipe, input.copy)?;
        for (site, method) in changes {
            set_method(copy, site, method);
        }
        copy.leaves_out |= leaves_out;
        Ok(())
    })
}

/// The changes of the search that a person accepts.
#[derive(Clone, Copy, Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AcceptWayInput {
    /// The revision that the person saw.
    pub revision: u64,
    /// The copy.
    #[cfg_attr(test, ts(as = "String"))]
    pub copy: CopyId,
    /// True for the changes that also leave a few people out.
    pub nearly: bool,
}

/// Starts to write a copy. What the person saw becomes the limit of the later saves.
fn start(state: &mut State, folders: &Folders, input: SaveCopyInput) -> Result<(), Problem> {
    state.is_current(input.revision)?;
    if state.saves_copy() {
        return Ok(());
    }
    let look = state.protecting.result(input.revision, input.copy)?;
    let remains = look.measured.as_ref().map(|measured| &measured.remains);
    let remains = remains.ok_or(Problem::Stale)?;
    if !remains.blocks.is_empty() {
        return Err(Problem::Request);
    }
    let accepted = Some(limit(remains));
    let known = copy_of(&state.snapshot, input.copy).ok_or(Problem::NotThere)?;
    let known = known.clone();
    let on_server = DestinationKind::of_destination(known.destination) == DestinationKind::Postgres;
    let file = copy_place(state, folders, &known);
    let place = server_of(state, &known).map(Place::from);
    if on_server && place.is_none() {
        return Err(Problem::Request);
    }
    let place = place.unwrap_or_else(|| file.clone().into());
    let kept = secret(state, &known)?.ok_or(Problem::NotThere)?;
    if state.snapshot.private.copies.get(&input.copy) != Some(&place) {
        let place = place.clone();
        state.project.change_private(|private| {
            private.copies.insert(input.copy, place);
        })?;
        state.refresh_private();
    }
    if known.accepted != accepted {
        state.change(|recipe, _| {
            copy_mut(recipe, input.copy)?.accepted = accepted;
            Ok(())
        })?;
        // Only the limit changed, so the person still looks at the same result.
        let now = state.revision;
        if let Some(((revision, _), _)) = &mut state.protecting.look {
            *revision = now;
        }
    }
    let copy = copy_of(&state.snapshot, input.copy).ok_or(Problem::NotThere)?;
    let copy = copy.clone();
    let KeptKey { key, copies } = kept;
    state.changes += 1;
    state.protecting.end = None;
    state.protecting.save = Some(CopyRequest {
        snapshot: state.snapshot.clone(),
        copy,
        key,
        copies,
        place,
        beside: file,
        accepted: state.accepted.clone(),
        language: input.language.into(),
    });
    state.stop(Subject::Tables);
    state.stop(Subject::People);
    state.stop(Subject::Trial);
    Ok(())
}

/// The server of a copy, when it goes to one.
fn server_of(state: &State, copy: &ProtectedCopy) -> Option<ds_recipe::place::Server> {
    let place = state.snapshot.private.copies.get(&copy.id);
    let on_server = DestinationKind::of_destination(copy.destination) == DestinationKind::Postgres;
    place.filter(|_| on_server)?.server().cloned()
}

/// Remembers where a copy goes. What the last save said was about another place.
fn goes_to(state: &mut State, copy: CopyId, place: Place) -> Result<(), Problem> {
    state.project.change_private(|private| {
        private.copies.insert(copy, place);
    })?;
    state.refresh_private();
    state.changes += 1;
    state.protecting.end = None;
    Ok(())
}

fn key_view(state: &State, copy: &ProtectedCopy) -> Result<CopyKeyView, Problem> {
    let CopyKey::Kept { id } = copy.key else {
        return Ok(CopyKeyView::Once {});
    };
    let copies = state.snapshot.recipe.copies.iter();
    let shared = copies.filter(|other| other.id != copy.id && other.key == copy.key);
    Ok(state
        .vault
        .read(id)?
        .map_or(CopyKeyView::Missing {}, |kept| CopyKeyView::Kept {
            copies: kept.copies,
            shared: shared.map(|other| other.name.clone()).collect(),
        }))
}

fn copy_view(state: &State, folders: &Folders, copy: &ProtectedCopy) -> Result<CopyView, Problem> {
    let kind = DestinationKind::of_destination(copy.destination);
    let server = server_of(state, copy);
    let place = match &server {
        Some(server) => Some(place_text(&server.clone().into())),
        None if kind == DestinationKind::Postgres => None,
        None => Some(place_text(&copy_place(state, folders, copy).into())),
    };
    Ok(CopyView {
        id: copy.id,
        name: copy.name.clone(),
        receiver: copy.receiver.into(),
        group: copy.group,
        offered: copy.receiver.group(),
        language: copy.language.into(),
        leaves_out: copy.leaves_out,
        key: key_view(state, copy)?,
        kind,
        place,
        server: server
            .as_ref()
            .map(|server| ServerView::new(server, &state.secrets)),
        accepted: copy.accepted.is_some(),
    })
}

/// Shows the screen. A result of older decisions stays until the new one is there.
fn protection(state: &State, folders: &Folders) -> Result<ProtectionView, Problem> {
    let names = Names::new(&state.snapshot);
    let protecting = &state.protecting;
    let shown = protecting.shown;
    let copy = shown.and_then(|id| copy_of(&state.snapshot, id));
    let looked = protecting.look.as_ref();
    // The rows say the same for each copy, so the tables stay when a person looks at another one.
    let looked = looked.filter(|((_, copy), _)| *copy == shown);
    let look = looked.and_then(|(_, look)| look.as_ref().ok());
    let is_current = looked.is_some_and(|((revision, _), _)| *revision == state.revision);
    let problem = looked.and_then(|(_, look)| look.as_ref().err().copied());
    let measured = look.and_then(|look| look.measured.as_ref());
    let runs = shown.map(|id| state.project.runs_of(id).last(RUNS));
    let runs = runs.transpose()?.unwrap_or_default().into_iter();
    Ok(ProtectionView {
        revision: state.revision,
        copies: state
            .snapshot
            .recipe
            .copies
            .iter()
            .map(|copy| CopyCard {
                id: copy.id,
                name: copy.name.clone(),
                receiver: copy.receiver.into(),
            })
            .collect(),
        copy: copy
            .map(|copy| copy_view(state, folders, copy))
            .transpose()?,
        tables: names.tables(copy, look),
        waits: !is_current && !state.snapshot.recipe.tables.is_empty(),
        searches: protecting.improves,
        unfound: protecting.unfound.filter(|_| is_current),
        problem: problem.filter(|_| is_current),
        remains: measured
            .zip(copy)
            .map(|(measured, copy)| names.remains(measured, copy)),
        end: protecting
            .end
            .as_ref()
            .filter(|(copy, _)| Some(*copy) == shown)
            .map(|(_, end)| end.clone()),
        saves: state.saves_copy(),
        runs: runs
            .map(|(_, record)| run_view(record, &state.snapshot.recipe))
            .collect(),
    })
}

/// Shows the screen, and asks for a look when the one that is there is not about it.
fn show(shared: &Shared, state: &mut State, folders: &Folders) -> Result<ProtectionView, Problem> {
    let copies = &state.snapshot.recipe.copies;
    let is_there = |id: CopyId| copies.iter().any(|copy| copy.id == id);
    if !state.protecting.shown.is_some_and(is_there) {
        state.protecting.shown = copies.first().map(|copy| copy.id);
    }
    let about = (state.revision, state.protecting.shown);
    let look = state.protecting.look.as_ref();
    let is_there = look.is_some_and(|(known, _)| *known == about);
    let works = state.protecting.works == Some(about);
    if !is_there && !works && !state.snapshot.recipe.tables.is_empty() {
        state.protecting.asks = true;
        shared.wake(state);
    }
    protection(state, folders)
}

impl App {
    /// Does something with protected copies, and shows them.
    fn protecting(
        &self,
        act: impl FnOnce(&mut State) -> Result<(), Problem>,
    ) -> Result<ProtectionView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            act(&mut state)?;
            session.shared.wake(&state);
            show(&session.shared, &mut state, &self.folders)
        })
    }

    pub(crate) fn protection(&self, input: ShownCopy) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            let Some(copy) = input.copy else {
                return Ok(());
            };
            copy_of(&state.snapshot, copy).ok_or(Problem::NotThere)?;
            if state.protecting.shown != Some(copy) {
                state.protecting.shown = Some(copy);
                state.protecting.improves = false;
                state.protecting.unfound = None;
                state.protecting.end = None;
                state.stop(Subject::People);
            }
            Ok(())
        })
    }

    pub(crate) fn add_copy(&self, input: AddCopyInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.is_current(input.revision)?;
            let name = good_name(&state.snapshot.recipe, None, &input.name)?;
            let key = CopyKey::Kept {
                id: state.vault.add()?,
            };
            let mut added = None;
            state.change(|recipe, _| {
                let id = CopyId(recipe.take_id());
                let receiver = ds_recipe::copies::Receiver::from(input.receiver);
                recipe.copies.push(ProtectedCopy {
                    id,
                    name,
                    receiver,
                    group: receiver.group(),
                    language: input.language.into(),
                    key,
                    columns: Vec::new(),
                    destination: DestinationKind::Sqlite.into(),
                    leaves_out: false,
                    accepted: None,
                });
                added = Some(id);
                Ok(())
            })?;
            state.protecting.shown = added;
            Ok(())
        })
    }

    pub(crate) fn change_copy(&self, input: ChangeCopyInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.is_current(input.revision)?;
            change(state, input.copy, input.change)
        })
    }

    pub(crate) fn drop_copy(&self, input: CopyIdInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.is_current(input.revision)?;
            state.change(|recipe, _| {
                copy_mut(recipe, input.copy)?;
                recipe.copies.retain(|copy| copy.id != input.copy);
                Ok(())
            })
        })
    }

    pub(crate) fn confirm(&self, input: ConfirmInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.is_current(input.revision)?;
            confirm(state, input)
        })
    }

    pub(crate) fn search_better(&self, input: CopyIdInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.is_current(input.revision)?;
            if state.protecting.shown != Some(input.copy) {
                return Err(Problem::Stale);
            }
            state.stop(Subject::People);
            state.protecting.unfound = None;
            state.protecting.improves = true;
            state.protecting.asks = true;
            Ok(())
        })
    }

    pub(crate) fn accept_better(&self, input: AcceptWayInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.is_current(input.revision)?;
            improve(state, input)
        })
    }

    pub(crate) fn copy_to(&self, input: CopyPlaceInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            let copy = copy_of(&state.snapshot, input.copy).ok_or(Problem::NotThere)?;
            let kind = DestinationKind::of_destination(copy.destination);
            if kind == DestinationKind::Postgres {
                return Err(Problem::Request);
            }
            let place = chosen(&input.path, kind)?;
            goes_to(state, input.copy, place.into())
        })
    }

    pub(crate) fn copy_to_server(&self, input: CopyServerInput) -> Result<ProtectionView, Problem> {
        let id = input.copy;
        self.connected(input.server, Purpose::Destination, |session, server| {
            let mut state = session.state();
            let copy = copy_of(&state.snapshot, id).ok_or(Problem::NotThere)?;
            if DestinationKind::of_destination(copy.destination) != DestinationKind::Postgres {
                return Err(Problem::Stale);
            }
            goes_to(&mut state, id, server.into())?;
            show(&session.shared, &mut state, &self.folders)
        })
    }

    pub(crate) fn save_copy(&self, input: SaveCopyInput) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            crate::pipeline::follow(state);
            start(state, &self.folders, input)
        })
    }

    /// Looks again after a problem.
    pub(crate) fn look_again(&self, _: Nothing) -> Result<ProtectionView, Problem> {
        self.protecting(|state| {
            state.protecting.look = None;
            Ok(())
        })
    }
}
