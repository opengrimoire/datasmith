//! The complete path of a project with several tables: files that continue a table, proposals that a person accepts or
//! not, keys, relations, and a real save.

use super::{Run, add, plain_rows};
use crate::measure::next::Places;
use crate::score::{Outcome, Produced, Score, Verdict, answer, score};
use crate::truth::{Counts, NoPartner, Question, Relation, Table, Truth};
use ds_recipe::ids::{ColumnId, RelationId, StepId, TableId};
use ds_recipe::recipe::{Action, Conflicts, Input, Key, Recipe, Refused, WithoutPartner};
use ds_run::RunError;
use ds_run::compare::Accepted;
use ds_run::evidence::keys;
use ds_run::join::{SameTables, same_tables, unite};
use ds_run::proposals::{Proposal, accepted, proposals};
use ds_run::relations::end_all;
use ds_run::save::{Decision, End};
use ds_run::tables::chain;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// More rounds than this are a circle.
const MOST_ROUNDS: usize = 20;

/// The header that each column of the project has in its file.
type Headers = BTreeMap<ColumnId, String>;

/// Runs the path and compares the database with the truth. A file that cannot be read has no result here.
pub(super) fn measure(truth: &Truth, folder: &Path) -> std::io::Result<Option<Score>> {
    let working = tempfile::tempdir()?;
    let files = folder.join("files");
    let mut run = Run::new(truth, working.path()).map_err(std::io::Error::other)?;
    run.joins = true;
    for file in &truth.files {
        match run.file(&files.join(file), file) {
            Ok(()) => {}
            Err(RunError::Read(_)) => return Ok(None),
            Err(error) => return Err(std::io::Error::other(error)),
        }
    }
    let saved = tempfile::tempdir()?;
    let places = Places::new(saved.path(), &files)?;
    run.find_files(&places);
    let waits = decide(&mut run, &places).map_err(std::io::Error::other)?;
    if let Some(decision) = waits {
        return Ok(Some(Score {
            id: truth.id.clone(),
            verdict: Verdict::Incomplete,
            questions: run.questions,
            reasons: vec![format!("nobody can answer {decision:?}")],
        }));
    }
    let (tables, counts) = read(&run).map_err(std::io::Error::other)?;
    let produced = Produced {
        tables,
        counts,
        warnings: std::mem::take(&mut run.warnings),
        questions: run.questions,
    };
    Ok(Some(score(truth, &Outcome::Finished(produced))))
}

/// Decides about the database until it is saved. Gives a question that the truth cannot answer.
pub(super) fn decide(run: &mut Run<'_>, places: &Places) -> Result<Option<Decision>, RunError> {
    decide_same(run)?;
    let headers = run.headers()?;
    for _ in 0..MOST_ROUNDS {
        if !decide_proposals(run, &headers)? {
            break;
        }
    }
    decide_keys(run, &headers)?;
    let mut allowed = Accepted::default();
    for _ in 0..MOST_ROUNDS {
        let decision = match run.save(places, &allowed)? {
            End::Saved(saved) => {
                run.take(saved.learned);
                return Ok(None);
            }
            End::NothingNew(_) => return Ok(None),
            End::Waits(decision) => decision,
        };
        run.questions += 1;
        let is_answered = match &decision {
            Decision::NoPartner { relation, .. } => {
                let choice = without_partner(run, &headers, *relation);
                run.recipe.set_without_partner(*relation, choice).is_ok()
            }
            Decision::Conflicts { table, step, .. } => {
                let common = Conflicts::MostCommon;
                run.recipe.set_conflicts(*table, *step, common).is_ok()
            }
            _ => allowed.accept(&decision),
        };
        if !is_answered {
            return Ok(Some(decision));
        }
    }
    Err(RunError::Unknown)
}

/// Decides about the tables with the same columns, one by one.
fn decide_same(run: &mut Run<'_>) -> Result<(), RunError> {
    while let Some(&SameTables { table, into }) = same_tables(&run.recipe, &run.studies).first() {
        let names = names_of(&run.recipe, table);
        let answers = names.iter().map(|file| Question::SameTable {
            file: file.clone(),
            with: None,
        });
        let known = answers
            .filter_map(|question| answer(run.truth, &question))
            .next();
        run.questions += 1;
        if matches!(known, Some(Question::SameTable { with: None, .. })) {
            let refused = run.recipe.refuse(table, &[Refused::Same { with: into }]);
            refused.map_err(|_| RunError::Unknown)?;
            continue;
        }
        let studies = run.studies.clone();
        run.change(|target| unite(target, table, into, &studies))?;
    }
    Ok(())
}

/// The names that the truth can use for the file of a table: with its sheet, and alone.
fn names_of(recipe: &Recipe, table: TableId) -> Vec<String> {
    let mut tables = recipe.tables.iter();
    let input = tables
        .find(|known| known.id == table)
        .map(|table| &table.input);
    let Some(Input::Areas { areas, .. }) = input else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for source in &recipe.sources {
        for area in source.areas.iter().filter(|area| areas.contains(&area.id)) {
            let sheet = area.sheet.iter();
            names.extend(sheet.map(|sheet| format!("{}#{sheet}", source.name)));
            names.push(source.name.clone());
        }
    }
    names
}

/// Accepts all certain proposals, as "Accept all" does. When there are none, the person decides about one.
/// False when nothing is left to decide.
fn decide_proposals(run: &mut Run<'_>, headers: &Headers) -> Result<bool, RunError> {
    let found = proposals(&run.work, &run.snapshot()?, &run.areas, &BTreeSet::new())?;
    let mut has_changed = false;
    for proposal in found.iter().filter(|proposal| proposal.is_certain()) {
        if let Some(next) = accepted(&run.snapshot()?, proposal) {
            run.recipe = (*next.recipe).clone();
            has_changed = true;
        }
    }
    if has_changed {
        return Ok(true);
    }
    let Some(proposal) = found.first() else {
        return Ok(false);
    };
    run.questions += 1;
    let next = if is_wanted(run.truth, headers, proposal) {
        accepted(&run.snapshot()?, proposal)
    } else {
        None
    };
    let Some(next) = next else {
        let refusals = proposal.refusals();
        let refused = run.recipe.refuse(proposal.table(), &refusals);
        refused.map_err(|_| RunError::Unknown)?;
        return Ok(true);
    };
    let before = std::mem::replace(&mut run.recipe, (*next.recipe).clone());
    if !proposal.has_exceptions() {
        return Ok(true);
    }
    match proposal {
        Proposal::Split(_) => {
            let (table, step) = new_split(&before, &run.recipe).ok_or(RunError::Unknown)?;
            let set = run.recipe.set_conflicts(table, step, Conflicts::MostCommon);
            set.map_err(|_| RunError::Unknown)?;
        }
        Proposal::Relation(_) => {
            let is_new = |id: &RelationId| !before.relations.iter().any(|known| known.id == *id);
            let mut ids = run.recipe.relations.iter().map(|relation| relation.id);
            let new = ids.find(is_new).ok_or(RunError::Unknown)?;
            let choice = without_partner(run, headers, new);
            let set = run.recipe.set_without_partner(new, choice);
            set.map_err(|_| RunError::Unknown)?;
        }
    }
    Ok(true)
}

/// The step that a recipe has and an earlier one does not have.
fn new_split(before: &Recipe, after: &Recipe) -> Option<(TableId, StepId)> {
    let is_known = |step: StepId| {
        let mut steps = before.tables.iter().flat_map(|table| &table.steps);
        steps.any(|known| known.id == step)
    };
    after.tables.iter().find_map(|table| {
        let mut steps = table.steps.iter();
        let step =
            steps.find(|step| matches!(step.action, Action::Split { .. }) && !is_known(step.id))?;
        Some((table.id, step.id))
    })
}

fn named(headers: &Headers, columns: &[ColumnId]) -> Vec<String> {
    let name = |id: &ColumnId| headers.get(id).cloned().unwrap_or_default();
    let mut names: Vec<String> = columns.iter().map(name).collect();
    names.sort_unstable();
    names
}

fn is_wanted(truth: &Truth, headers: &Headers, proposal: &Proposal) -> bool {
    let same = |names: &[String], columns: &[ColumnId]| {
        let mut names = names.to_vec();
        names.sort_unstable();
        names == named(headers, columns)
    };
    let mut tables = truth.tables.iter();
    match proposal {
        Proposal::Split(things) => {
            let moves = named(headers, &things.columns);
            tables.any(|table| {
                let has = |name: &String| table.columns.iter().any(|known| known.header == *name);
                same(&table.key, &[things.key]) && moves.iter().all(has)
            })
        }
        Proposal::Relation(reference) => tables.any(|table| {
            let mut relations = table.relations.iter();
            relations.any(|relation| {
                same(&relation.columns, &reference.columns)
                    && same(&relation.to_columns, &reference.key)
            })
        }),
    }
}

/// What the person wants for rows that refer to nothing.
fn without_partner(run: &Run<'_>, headers: &Headers, id: RelationId) -> WithoutPartner {
    let mut relations = run.recipe.relations.iter();
    let columns = relations.find(|relation| relation.id == id);
    let names = columns.map_or_else(Vec::new, |relation| named(headers, &relation.columns));
    let wanted = run
        .truth
        .questions
        .iter()
        .find_map(|question| match question {
            Question::NoPartner { column, choice } if names.contains(column) => Some(*choice),
            _ => None,
        });
    match wanted {
        Some(NoPartner::MakeEmpty) => WithoutPartner::Empty,
        Some(NoPartner::AddEntry) => WithoutPartner::Add,
        Some(NoPartner::SetAside) | None => WithoutPartner::SetAside,
    }
}

/// Takes the key that the values show, as a save does. A key with repeated rows is a question.
fn decide_keys(run: &mut Run<'_>, headers: &Headers) -> Result<(), RunError> {
    let found = keys(&run.work, &run.snapshot()?, &run.areas)?;
    let open: Vec<TableId> = run
        .recipe
        .tables
        .iter()
        .filter(|table| table.key.is_none())
        .map(|table| table.id)
        .collect();
    for table in open {
        let Some(Ok(Some(key))) = found.get(&table) else {
            continue;
        };
        if key.repeated > 0 {
            run.questions += 1;
            let names = named(headers, &key.columns);
            let is_right = run.truth.tables.iter().any(|table| {
                let mut right = table.key.clone();
                right.sort_unstable();
                right == names
            });
            if !is_right {
                continue;
            }
        }
        let columns = key.columns.clone();
        let set = run.recipe.set_key(table, Some(Key::Columns { columns }));
        set.map_err(|_| RunError::Unknown)?;
    }
    Ok(())
}

/// The tables as the save wrote them, and the count of the rows of the files.
pub(super) fn read(run: &Run<'_>) -> Result<(Vec<Table>, Counts), RunError> {
    let headers = run.headers()?;
    let snapshot = run.snapshot()?;
    let decisions = snapshot.decisions();
    let (recipe, checked, _) = decisions;
    let mut areas = run.areas.clone();
    let mut counted = Vec::with_capacity(recipe.tables.len());
    for id in &checked.order {
        let (stages, count) = chain(&run.work, decisions, &mut areas, *id)?.whole()?;
        counted.push((*id, stages, count));
    }
    let mut ended = end_all(&run.work, decisions, &areas, counted)?;
    let mut tables = Vec::with_capacity(recipe.tables.len());
    let mut counts = Counts::default();
    for table in &recipe.tables {
        let ended = ended.remove(&table.id).ok_or(RunError::Unknown)?;
        if matches!(table.input, Input::Areas { .. }) {
            add(&mut counts, &ended.count);
        }
        let names = |ids: &[ColumnId]| -> Vec<String> {
            let name = |id: &ColumnId| headers.get(id).cloned().unwrap_or_default();
            ids.iter().map(name).collect()
        };
        let key = |table: &ds_recipe::recipe::Table| match &table.key {
            Some(Key::Columns { columns }) => names(columns),
            _ => Vec::new(),
        };
        let relations = recipe.relations.iter();
        let relations = relations.filter(|relation| relation.from == table.id);
        let relations = relations.map(|relation| Relation {
            columns: names(&relation.columns),
            to_table: relation.to.to_string(),
            to_columns: recipe
                .tables
                .iter()
                .find(|known| known.id == relation.to)
                .map_or_else(Vec::new, key),
        });
        let (columns, rows) = plain_rows(
            &run.work,
            &ended.table.table,
            &ended.table.columns,
            &headers,
        )?;
        tables.push(Table {
            name: table.id.to_string(),
            columns,
            key: key(table),
            relations: relations.collect(),
            rows,
        });
    }
    Ok((tables, counts))
}
