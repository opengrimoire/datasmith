//! The schedule of the open project: when the system starts its folder without the app.
//!
//! The private part of the project has the moment that the person chose. The system is asked each time whether it
//! has the schedule, so a schedule that somebody removed outside of the app shows as lost, and never as working.

use crate::pipeline::PipelineInput;
use crate::session::State;
use crate::view::Language;
use crate::{App, Problem};
use ds_cli::guide;
use ds_cli::text::{self, Line};
use ds_project::pipeline::{Content, Extra, MANIFEST, Pipeline, PipelineError};
use ds_project::schedule::{self, FOLDER, Name, Plan, ScheduleError, Scheduler};
use ds_recipe::schedule::{Days, Start, Weekday, When};
use jiff::ZonedDateTime;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum WeekdayView {
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
    /// Sunday.
    Sunday,
}

/// The days of a schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DaysView {
    /// Every day.
    Every,
    /// One day of each week.
    Week {
        /// The day.
        day: WeekdayView,
    },
    /// One day of each month, from 1 to 28.
    Month {
        /// The day.
        day: u8,
    },
}

/// The moment when a run starts, in the time of the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WhenView {
    /// The days.
    pub days: DaysView,
    /// The hour, from 0 to 23.
    pub hour: u8,
    /// The minute, from 0 to 59.
    pub minute: u8,
}

impl From<Weekday> for WeekdayView {
    fn from(day: Weekday) -> Self {
        match day {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

impl From<WeekdayView> for Weekday {
    fn from(day: WeekdayView) -> Self {
        match day {
            WeekdayView::Monday => Self::Monday,
            WeekdayView::Tuesday => Self::Tuesday,
            WeekdayView::Wednesday => Self::Wednesday,
            WeekdayView::Thursday => Self::Thursday,
            WeekdayView::Friday => Self::Friday,
            WeekdayView::Saturday => Self::Saturday,
            WeekdayView::Sunday => Self::Sunday,
        }
    }
}

impl From<When> for WhenView {
    fn from(when: When) -> Self {
        Self {
            days: match when.days {
                Days::Every => DaysView::Every,
                Days::Week { day } => DaysView::Week { day: day.into() },
                Days::Month { day } => DaysView::Month { day },
            },
            hour: when.hour,
            minute: when.minute,
        }
    }
}

impl From<WhenView> for When {
    fn from(when: WhenView) -> Self {
        Self {
            days: match when.days {
                DaysView::Every => Days::Every,
                DaysView::Week { day } => Days::Week { day: day.into() },
                DaysView::Month { day } => Days::Month { day },
            },
            hour: when.hour,
            minute: when.minute,
        }
    }
}

/// What starts a run without the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum StartView {
    /// A moment that repeats.
    Moment {
        /// The moment.
        when: WhenView,
    },
    /// A new file of a source, or a file of a source that changed.
    NewFile,
}

impl From<Start> for StartView {
    fn from(start: Start) -> Self {
        match start {
            Start::Moment { when } => Self::Moment { when: when.into() },
            Start::NewFile => Self::NewFile,
        }
    }
}

impl From<StartView> for Start {
    fn from(start: StartView) -> Self {
        match start {
            StartView::Moment { when } => Self::Moment { when: when.into() },
            StartView::NewFile => Self::NewFile,
        }
    }
}

/// How the schedule of the project stands in the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum ScheduleState {
    /// The project has no schedule.
    Off,
    /// The system has the schedule and will start it.
    On,
    /// The person chose a moment, but the system does not have the schedule anymore.
    Lost,
    /// No scheduler answers on this computer, so nobody knows.
    Unavailable,
}

/// The schedule of the open project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ScheduleView {
    /// How it stands.
    pub state: ScheduleState,
    /// The start that the person chose. A schedule that is on without it is one that the project does not know,
    /// and it can only be removed.
    pub start: Option<StartView>,
    /// The next start, as `2026-01-31T08:00:00Z`, when the schedule is on and starts at a moment.
    pub next: Option<String>,
    /// Why the last action did not work.
    pub problem: Option<String>,
}

/// A new start for the schedule.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SetScheduleInput {
    /// What starts a run.
    pub start: StartView,
    /// The language of the person.
    pub language: Language,
}

/// The sentence for a schedule that the system did not take or give.
pub(crate) const fn line(error: &ScheduleError) -> Option<Line> {
    match error {
        ScheduleError::Unavailable => Some(Line::NoScheduler),
        ScheduleError::Refused => Some(Line::ScheduleRefused),
        ScheduleError::Path => Some(Line::SchedulePath),
        ScheduleError::Storage => Some(Line::ScheduleStorage),
        // The interface offers only moments that exist.
        ScheduleError::Moment => None,
    }
}

fn sentence(error: &ScheduleError, language: Language) -> Result<String, Problem> {
    let line = line(error).ok_or(Problem::Request)?;
    Ok(text::line(line, language.into()).to_owned())
}

/// The name of the schedule of the open project.
pub(crate) fn name(state: &State) -> Name {
    Name::of(state.snapshot.recipe.id)
}

/// The schedule that starts the program of a folder for the open project.
pub(crate) fn plan(state: &State, start: Start, folder: &Path) -> Result<Plan, ScheduleError> {
    Plan::new(name(state), start, folder, guide::PROGRAM)
}

/// Writes the files of a schedule into the folder, for a person who installs it by hand.
///
/// A file of the schedule that was there before, and that this one does not have, goes away: a person who
/// installs it by hand would start the old schedule.
pub(crate) fn write_ready(pipeline: &Pipeline, plan: &Plan) -> Result<(), PipelineError> {
    let ready = plan.ready(&ZonedDateTime::now());
    for name in plan.names() {
        if ready.iter().all(|file| file.name != name) {
            pipeline.remove_extra(&format!("{FOLDER}/{name}"))?;
        }
    }
    for file in ready {
        pipeline.add(&Extra {
            name: &format!("{FOLDER}/{}", file.name),
            content: Content::Bytes(&file.content),
            starts: false,
        })?;
    }
    Ok(())
}

fn view(state: &State, scheduler: &dyn Scheduler, problem: Option<String>) -> ScheduleView {
    let start = state.snapshot.private.schedule;
    let (state, next) = match (start, scheduler.is_there(&name(state))) {
        (_, Err(_)) => (ScheduleState::Unavailable, None),
        (None, Ok(false)) => (ScheduleState::Off, None),
        (Some(_), Ok(false)) => (ScheduleState::Lost, None),
        (Some(Start::Moment { when }), Ok(true)) => {
            let next = schedule::next(when, &ZonedDateTime::now());
            (ScheduleState::On, next)
        }
        (None | Some(Start::NewFile), Ok(true)) => (ScheduleState::On, None),
    };
    ScheduleView {
        state,
        start: start.map(Into::into),
        next: next.map(|moment| moment.timestamp().to_string()),
        problem,
    }
}

/// Installs the schedule for the folder of the project and remembers its start. It gives the reason when the
/// system did not take the schedule, and then the project is as before.
fn set(
    state: &mut State,
    scheduler: &dyn Scheduler,
    start: Start,
) -> Result<Option<ScheduleError>, Problem> {
    let folder = state.snapshot.private.pipeline.clone();
    let folder = folder.ok_or(Problem::NotThere)?;
    if !folder.join(MANIFEST).is_file() {
        return Err(Problem::NotThere);
    }
    let pipeline = Pipeline::open(&folder).map_err(|_| Problem::NotThere)?;
    if pipeline.manifest().project != state.snapshot.recipe.id {
        return Err(Problem::NotThere);
    }
    let plan = match plan(state, start, &folder) {
        Ok(plan) => plan,
        Err(error) => return Ok(Some(error)),
    };
    if let Err(error) = scheduler.install(&plan) {
        return Ok(Some(error));
    }
    let kept = state
        .project
        .change_private(|private| private.schedule = Some(start));
    if let Err(error) = kept {
        // The project does not know the schedule, so it must not stay. When the system keeps it, the view shows a
        // schedule without a moment, which a person can remove.
        let _ = scheduler.remove(plan.name());
        return Err(error.into());
    }
    state.refresh_private();
    // The files for the hand say the same start. The schedule works without them.
    Ok(write_ready(&pipeline, &plan)
        .err()
        .map(|_| ScheduleError::Storage))
}

/// Removes the schedule from the system, and then from the project.
fn remove(state: &mut State, scheduler: &dyn Scheduler) -> Result<Option<ScheduleError>, Problem> {
    if let Err(error) = scheduler.remove(&name(state)) {
        return Ok(Some(error));
    }
    if state.snapshot.private.schedule.is_some() {
        state
            .project
            .change_private(|private| private.schedule = None)?;
        state.refresh_private();
    }
    Ok(None)
}

impl App {
    /// The schedule of the open project, as the system has it now.
    pub(crate) fn schedule(&self, _: PipelineInput) -> Result<ScheduleView, Problem> {
        self.with(|session| Ok(view(&session.state(), self.scheduler.as_ref(), None)))
    }

    /// Installs the schedule for this user, in the place of the one that the project had.
    pub(crate) fn set_schedule(&self, input: SetScheduleInput) -> Result<ScheduleView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let scheduler = self.scheduler.as_ref();
            let problem = match set(&mut state, scheduler, input.start.into())? {
                Some(error) => Some(sentence(&error, input.language)?),
                None => None,
            };
            Ok(view(&state, scheduler, problem))
        })
    }

    /// Removes the schedule completely: from the system, and from the project.
    pub(crate) fn remove_schedule(&self, input: PipelineInput) -> Result<ScheduleView, Problem> {
        self.with(|session| {
            let mut state = session.state();
            let scheduler = self.scheduler.as_ref();
            let problem = match remove(&mut state, scheduler)? {
                Some(error) => Some(sentence(&error, input.language)?),
                None => None,
            };
            Ok(view(&state, scheduler, problem))
        })
    }
}
