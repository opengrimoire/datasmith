//! Makes the view of the open project from its state.

use crate::proposals;
use crate::server::ServerView;
use crate::session::{Listed, Prepared, State, Subject};
use crate::steps;
use crate::suggestions;
use crate::view::{
    AreaView, ColumnView, DraftCard, FileView, ProjectView, RelationView, SourceView, Status,
    StepAction, StepView, Strip, TableView, Taken, Taker, WorkView, columns_of,
};
use ds_engine::fit::Fit;
use ds_recipe::cells::State as Cell;
use ds_recipe::check::{Column, Place, can_choose, made_by, readable};
use ds_recipe::ids::{AreaId, ColumnId, RelationId, SourceId, StepId, TableId};
use ds_recipe::place;
use ds_recipe::private::FolderFile;
use ds_recipe::recipe::{Action, Area, Input, Relation, Table, WithoutPartner};
use ds_run::new_headers;
use ds_run::propose::ColumnStudy;
use std::collections::HashMap;

pub(crate) fn status(state: &State) -> Status {
    Status {
        revision: state.revision,
        changes: state.changes,
        busy: state.is_busy(),
        suggests: suggestions::is_looking(state) || proposals::is_looking(state),
        work: state.waited().map(|current| {
            let progress = current.run.progress();
            WorkView {
                state: current.run.state().into(),
                draft: match current.about {
                    Subject::Draft(draft) => Some(draft),
                    Subject::Tables
                    | Subject::Trial
                    | Subject::People
                    | Subject::Save
                    | Subject::Copy
                    | Subject::Idle => None,
                },
                saving: matches!(current.about, Subject::Save | Subject::Copy),
                done: progress.done,
                all: progress.all,
            }
        }),
    }
}

/// True when a draft still waits for work that can change it.
pub(crate) fn is_reading(state: &State, draft: u32) -> bool {
    let is_now = state.current.as_ref();
    is_now.is_some_and(|current| current.about == Subject::Draft(draft))
        || state.jobs.iter().any(|(id, _)| *id == draft)
}

/// The files of a folder that a person accepted.
fn files(state: &State, folder: SourceId) -> Vec<FileView> {
    let files = state.snapshot.private.folders.get(&folder);
    let view = |file: &FolderFile| FileView {
        name: file.name.clone(),
        rows: file.shapes.values().map(|shape| shape.rows).sum(),
        out: file.out,
    };
    files.into_iter().flatten().map(view).collect()
}

fn place_of(state: &State, id: SourceId) -> Option<&place::Place> {
    state.snapshot.private.places.get(&id)
}

pub(crate) fn project(state: &State) -> ProjectView {
    let recipe = &state.snapshot.recipe;
    let history = state.project.history();
    ProjectView {
        key: state.project.key().as_str().to_owned(),
        name: recipe.name.clone(),
        status: status(state),
        can_undo: history.can_undo(),
        can_redo: history.can_redo(),
        sources: recipe
            .sources
            .iter()
            .map(|source| SourceView {
                id: source.id,
                name: source.name.clone(),
                place: place_of(state, source.id)
                    .and_then(place::Place::file)
                    .map(|path| path.to_string_lossy().into_owned()),
                server: place_of(state, source.id)
                    .and_then(place::Place::server)
                    .map(|server| ServerView::new(server, &state.secrets)),
                format: source.format.clone().into(),
                files: source.folder.then(|| files(state, source.id)),
                areas: source
                    .areas
                    .iter()
                    .map(|area| AreaView {
                        id: area.id,
                        sheet: area.sheet.clone(),
                        open: area.open.iter().map(|&doubt| doubt.into()).collect(),
                        rows: area.rows.into(),
                        start: state.areas.files.get(&area.id).map(|found| {
                            let header = found.loaded.header;
                            header.map_or(found.loaded.rows.0, |(first, _)| first)
                        }),
                        new_columns: new_columns(state, source.id, area),
                        ignored: area.ignored.clone(),
                        problem: state.area_problems.get(&area.id).copied(),
                    })
                    .collect(),
            })
            .collect(),
        tables: recipe.tables.iter().map(|one| table(state, one)).collect(),
        proposals: proposals::view(state),
        drafts: state
            .drafts
            .iter()
            .map(|(id, slot)| DraftCard {
                id: *id,
                name: slot.name.clone(),
                busy: is_reading(state, *id),
                problem: slot.problem,
            })
            .collect(),
        trial: steps::trial(state),
        questions: state.snapshot.checked.waiting(recipe),
        problem: state.problem,
    }
}

/// The headers that the files had the last time that the project accepted them, and that it does not read.
fn new_columns(state: &State, source: SourceId, area: &Area) -> Vec<String> {
    let private = &state.snapshot.private;
    let files = private.folders.get(&source).into_iter().flatten();
    let files = files.filter(|file| !file.out);
    let shapes = files.filter_map(|file| file.shapes.get(&area.id));
    new_headers(area, private.shapes.get(&area.id).into_iter().chain(shapes))
}

/// What the studies of all files together say about the columns of a table.
pub(crate) fn studies(state: &State, table: &Table) -> HashMap<ColumnId, ColumnStudy> {
    let Input::Areas { columns, .. } = &table.input else {
        return HashMap::new();
    };
    let sources = &state.snapshot.recipe.sources;
    let areas = sources.iter().flat_map(|source| &source.areas);
    let places: HashMap<ColumnId, (AreaId, usize)> = areas
        .flat_map(|area| {
            let columns = area.ids().enumerate();
            columns.map(|(place, column)| (column, (area.id, place)))
        })
        .collect();
    let study = |from: &ColumnId| {
        let (area, place) = places.get(from)?;
        let place = (*state.areas.files.get(area)?.places.get(*place)?)?;
        state.studies.get(area)?.get(place)
    };
    let of_files = columns.iter().filter_map(|column| {
        let mut studies = column.from.iter().filter_map(study);
        let mut all = studies.next()?.clone();
        studies.for_each(|study| all.join(study));
        Some((column.id, all))
    });
    let made = state.made.get(&table.id).into_iter().flatten();
    let made = made.map(|(column, study)| (*column, study.clone()));
    of_files.chain(made).collect()
}

fn strip(fit: &Fit) -> Strip {
    Strip {
        fits: fit.of(Cell::Value),
        does_not_fit: fit.of(Cell::Misfit) + fit.of(Cell::MisfitEmptied),
        missing: fit.of(Cell::Blank) + fit.of(Cell::Emptied),
    }
}

fn table(state: &State, table: &Table) -> TableView {
    let empty = Prepared::default();
    let prepared = state.tables.get(&table.id).unwrap_or(&empty);
    let stages = prepared.stages.iter().flat_map(|stages| stages.iter());
    let taken: Vec<Taken> = stages
        .flat_map(|rows| &rows.reasons)
        .filter(|(_, rows)| *rows > 0)
        .map(|(reason, rows)| Taken {
            by: (*reason).into(),
            waits: reason.waits(),
            rows: *rows,
        })
        .collect();
    let states = state.snapshot.checked.tables.get(&table.id);
    let last = states.map_or(&[][..], |states| &states.last);
    let start = states.map_or(&[][..], |states| &states.start);
    let studies = studies(state, table);
    let column = |column: &Column| {
        let fits = prepared.fits.as_ref();
        let fit = fits.and_then(|fits| fits.iter().find(|fit| fit.column == column.id));
        let guess = studies.get(&column.id).map(|study| &study.guess);
        ColumnView {
            id: column.id,
            name: column.name.clone(),
            kind: column.kind.into(),
            meaning: table.meaning(Some(column.id)).to_owned(),
            required: table.required.contains(&column.id),
            strip: fit.map(strip),
            // The steps can make a value longer than it is in the files.
            longest: fit
                .and_then(|fit| usize::try_from(fit.longest?).ok())
                .or_else(|| studies.get(&column.id).map(|study| study.summary.longest)),
            asks: guess.map_or_else(Vec::new, |guess| {
                guess.questions.iter().map(Into::into).collect()
            }),
            notices: guess.map_or_else(Vec::new, |guess| {
                guess.warnings.iter().map(Into::into).collect()
            }),
        }
    };
    // A step can be off, or stand after a step that needs its columns. Their names still say what is not there.
    let made = table.steps.iter().flat_map(|step| made_by(&step.action));
    let mut names: HashMap<ColumnId, &str> = made
        .map(|column| (column.id, column.name.as_str()))
        .chain(start.iter().map(|column| (column.id, column.name.as_str())))
        .collect();
    let broken = |step: StepId| {
        let mut broken = state.snapshot.checked.broken.iter();
        let fault = broken.find(|fault| fault.place == Place::Step(step));
        fault.map(|fault| fault.reason.into())
    };
    let mut steps = Vec::with_capacity(table.steps.len());
    for step in &table.steps {
        let columns = columns_of(&step.action);
        let known = columns.iter().filter_map(|column| names.get(column));
        let mut alone = prepared.alone.iter();
        steps.push(StepView {
            id: step.id,
            off: step.off,
            open: step.open,
            broken: broken(step.id),
            action: StepAction::of(&step.action, &state.snapshot),
            names: known.map(|name| (*name).to_owned()).collect(),
            columns,
            took: took(&taken, step.id),
            alone: alone.find(|(id, _)| *id == step.id).map(|(_, rows)| *rows),
        });
        if step.off {
            continue;
        }
        if let Action::Rename { column, name } = &step.action {
            names.insert(*column, name);
        }
    }
    TableView {
        id: table.id,
        name: table.name.clone(),
        meaning: table.meaning(None).to_owned(),
        areas: match &table.input {
            Input::Areas { areas, .. } => areas.clone(),
            Input::Split { .. } => Vec::new(),
        },
        reads: readable(&state.snapshot.recipe, table.id),
        columns: last.iter().map(column).collect(),
        steps,
        relations: relations(state, table.id, &prepared.related),
        suggestions: suggestions::view(state, table),
        count: prepared.count.map(Into::into),
        taken,
        problem: prepared.problem,
    }
}

/// The relations of a table, with the rows that refer to nothing.
fn relations(state: &State, table: TableId, related: &[(RelationId, Listed)]) -> Vec<RelationView> {
    let recipe = &*state.snapshot.recipe;
    let own = recipe.relations.iter().filter(|known| known.from == table);
    let view = |relation: &Relation| {
        let can = |choice: &WithoutPartner| {
            let mut other = relation.clone();
            other.without_partner = Some(*choice);
            can_choose(recipe, &other)
        };
        let all = [
            WithoutPartner::SetAside,
            WithoutPartner::Empty,
            WithoutPartner::Add,
        ];
        let mut related = related.iter();
        RelationView {
            id: relation.id,
            columns: relation.columns.clone(),
            to: relation.to,
            without_partner: relation.without_partner.map(Into::into),
            choices: all.into_iter().filter(can).map(Into::into).collect(),
            alone: related
                .find(|(id, _)| *id == relation.id)
                .map(|(_, rows)| rows.order.rows),
            broken: state.is_broken(relation.id),
        }
    };
    own.map(view).collect()
}

fn took(taken: &[Taken], step: StepId) -> u64 {
    let own = |taken: &&Taken| taken.by == Taker::Step { step };
    taken.iter().filter(own).map(|taken| taken.rows).sum()
}
