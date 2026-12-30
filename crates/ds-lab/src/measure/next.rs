//! The files of the next month: the first files are saved, others take their place, and the same recipe runs again.

use super::{Run, several};
use crate::THIS_YEAR;
use crate::score::{NextOutcome, Produced, Score, score_next};
use crate::truth::{Change, Gate, Next, NextResult};
use ds_import::limits::Limits;
use ds_project::runs::Runs;
use ds_recipe::formula::Language;
use ds_recipe::place::Place;
use ds_recipe::recipe::Recipe;
use ds_run::compare::Accepted;
use ds_run::prepare::Context;
use ds_run::save::{Decision, End, Learned, Target, remember, save};
use ds_run::settle::settle;
use ds_run::{Password, RunError};
use std::path::{Path, PathBuf};

/// More questions than this in one run are a circle.
const MOST_ANSWERS: usize = 12;

/// The folders of one project.
pub(super) struct Places {
    files: PathBuf,
    database: Place,
    runs: Runs,
}

impl Places {
    pub(super) fn new(folder: &Path, first: &Path) -> std::io::Result<Self> {
        let places = Self {
            files: folder.join("files"),
            database: folder.join("result.sqlite").into(),
            runs: Runs::new(folder.join("runs")),
        };
        std::fs::create_dir_all(&places.files)?;
        places.take(first)?;
        Ok(places)
    }

    /// Puts the files of a folder over the ones with the same names.
    fn take(&self, folder: &Path) -> std::io::Result<()> {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            std::fs::copy(entry.path(), self.files.join(entry.file_name()))?;
        }
        Ok(())
    }
}

/// Measures all the files of the next month of a case. Each folder comes after the first files, not after another one.
pub(super) fn measure(run: &Run<'_>, case: &Path) -> std::io::Result<Vec<(Change, Score)>> {
    let next = run.truth.next.iter();
    next.map(|next| {
        let folder = tempfile::tempdir()?;
        let places = Places::new(folder.path(), &case.join("files"))?;
        let mut run = run.again().map_err(std::io::Error::other)?;
        let outcome = after(&mut run, next, &places, &case.join(&next.folder))?;
        Ok((next.change, score_next(run.truth, next, &outcome)))
    })
    .collect()
}

fn after(
    run: &mut Run<'_>,
    next: &Next,
    places: &Places,
    folder: &Path,
) -> std::io::Result<NextOutcome> {
    run.find_files(places);
    let mut accepted = Accepted::default();
    let is_several = run.truth.gate == Gate::SeveralTables;
    let waits = if is_several {
        several::decide(run, places).map_err(std::io::Error::other)?
    } else {
        match run.save(places, &accepted).map_err(std::io::Error::other)? {
            End::Saved(saved) => {
                run.take(saved.learned);
                None
            }
            End::NothingNew(_) => return Err(std::io::Error::other("the first files are not new")),
            End::Waits(decision) => Some(decision),
        }
    };
    if let Some(decision) = waits {
        let message = format!("the first files wait for {decision:?}");
        return Err(std::io::Error::other(message));
    }
    places.take(folder)?;
    let mut questions = 0;
    let mut same_column = None;
    loop {
        // A file that nobody can read is a question for a person too.
        match run.save(places, &accepted).map_err(std::io::Error::other)? {
            End::NothingNew(_) if questions == 0 => return Ok(NextOutcome::AlreadyLoaded),
            End::NothingNew(_) => {
                return Ok(NextOutcome::Asked {
                    same_column,
                    after: None,
                });
            }
            End::Saved(saved) => {
                run.take(saved.learned);
                let result = if is_several {
                    several::read(run)
                } else {
                    run.finish()
                };
                let (tables, counts) = result.map_err(std::io::Error::other)?;
                let produced = Produced {
                    tables,
                    counts,
                    warnings: Vec::new(),
                    questions,
                };
                return Ok(match questions {
                    0 => NextOutcome::Continued(produced),
                    _ => NextOutcome::Asked {
                        same_column,
                        after: Some(produced),
                    },
                });
            }
            End::Waits(decision) => {
                questions += 1;
                same_column = same_column.or_else(|| proposed(&run.recipe, &decision));
                let is_answered =
                    questions <= MOST_ANSWERS && answers(run, next, &decision, &mut accepted);
                if !is_answered {
                    return Ok(NextOutcome::Asked {
                        same_column,
                        after: None,
                    });
                }
            }
        }
    }
}

/// The old and the new header of a column that can have another name.
fn proposed(recipe: &Recipe, decision: &Decision) -> Option<(String, String)> {
    let same = match decision {
        Decision::NoColumns { same, .. } => same.as_ref()?,
        Decision::InFolder { why, .. } => return proposed(recipe, why),
        _ => return None,
    };
    let mut areas = recipe.sources.iter().flat_map(|source| &source.areas);
    let header = areas.find_map(|area| {
        let mut columns = area.columns.iter();
        columns.find(|column| column.id == same.column)
    })?;
    Some((header.header.clone(), same.header.clone()))
}

/// Answers as a person who knows the files, with an answer that the screen offers. False when the person stops here.
fn answers(run: &mut Run<'_>, next: &Next, decision: &Decision, accepted: &mut Accepted) -> bool {
    let same_column = match &next.result {
        NextResult::Asks { tables: None, .. } => return false,
        NextResult::Asks { same_column, .. } => same_column.as_ref(),
        _ => None,
    };
    // The person says yes to the right pair only.
    let is_right = match proposed(&run.recipe, decision) {
        Some(pair) => same_column == Some(&pair),
        None => next.change == Change::OtherFormat,
    };
    if is_right && decision.can_be_settled(true) {
        return settle(&mut run.recipe, decision, true).is_ok();
    }
    !loses_rows(decision) && accepted.accept(decision)
}

/// True when accepting it leaves rows outside that the steps cannot read. The person wants all of them, and stops.
fn loses_rows(decision: &Decision) -> bool {
    match decision {
        Decision::InFolder { why, .. } => loses_rows(why),
        Decision::NoFit { .. } | Decision::OtherWay { .. } | Decision::FewSaved { .. } => true,
        _ => false,
    }
}

impl Run<'_> {
    /// The same project once more, with its own decisions.
    fn again(&self) -> Result<Self, RunError> {
        Ok(Self {
            truth: self.truth,
            work: self.work.another()?,
            joins: self.joins,
            recipe: self.recipe.clone(),
            private: self.private.clone(),
            areas: self.areas.clone(),
            named: self.named.clone(),
            warnings: Vec::new(),
            questions: 0,
            asked: Vec::new(),
            summaries: self.summaries.clone(),
            studies: self.studies.clone(),
        })
    }

    /// Says where the files of the project are.
    pub(super) fn find_files(&mut self, places: &Places) {
        for (source, file) in self.recipe.sources.iter().zip(&self.truth.files) {
            let place = places.files.join(file);
            self.private.places.insert(source.id, place.into());
        }
    }

    pub(super) fn save(&self, places: &Places, accepted: &Accepted) -> Result<End, RunError> {
        let snapshot = self.snapshot()?;
        let context = Context {
            limits: Limits::default(),
            this_year: THIS_YEAR,
        };
        let target = Target {
            place: &places.database,
            password: &Password::default(),
            beside: &places.files,
            runs: &places.runs,
            accepted,
            language: Language::English,
        };
        let work = self.work.another()?;
        let run = ds_run::run::Run::new(&work);
        run.work(|run| save(run, &work, &snapshot, context, target))
    }

    /// Takes what a run accepted, as the app does.
    pub(super) fn take(&mut self, learned: Learned) {
        remember(&mut self.private, &self.recipe, learned.clone());
        for file in learned.files {
            self.areas.files.insert(file.area, file.found);
        }
        self.areas.finished.clear();
        self.areas.borders.clear();
    }
}
