//! The Month, Block and Horizon reports. Minutes come from `stats.table`
//! over the same range; day colours from the same day goals as the bar.
use super::{ColourCounts, DayColours, Minutes, goals_by_project, projects_between};
use crate::{
    Store,
    config::Config,
    horizon::{CheckpointView, HorizonView, NextCheckpoint, ProjectRef, Settle, member_view},
    stats::Range,
};
use chrono::{Datelike, Days, Months, NaiveDate};
use salah_domain::{
    error::Error,
    goal::{GoalView, Period},
    horizon::{Horizon, Kind, OutcomeTest},
};
use serde::Serialize;

/// Day colours with each colour's share of the scored (red, yellow or green)
/// days. Excused days and days without a scoring goal stay out of the
/// denominator and are counted on their own.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Adherence {
    #[serde(flatten)]
    pub counts: ColourCounts,
    /// Red + yellow + green days: the denominator of the percentages.
    pub scored: u32,
    pub green_percent: Option<f64>,
    pub yellow_percent: Option<f64>,
    pub red_percent: Option<f64>,
}

impl From<ColourCounts> for Adherence {
    fn from(counts: ColourCounts) -> Self {
        let scored = counts.red + counts.yellow + counts.green;
        let percent =
            |n: u32| (scored > 0).then(|| (f64::from(n) * 1000. / f64::from(scored)).round() / 10.);
        Self {
            scored,
            green_percent: percent(counts.green),
            yellow_percent: percent(counts.yellow),
            red_percent: percent(counts.red),
            counts,
        }
    }
}

/// A horizon project over one calendar month.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectMonth {
    /// The project's latest span in the month.
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    /// Every session stored on the project in the month (`stats.table`).
    pub minutes: i64,
    pub sessions: i64,
    pub distractions_per_hour: Option<f64>,
    /// The whole previous month (`stats.table`), and this month's change.
    pub previous_minutes: i64,
    pub change_minutes: i64,
    /// Month goals in the project's scope with the month's tier and state.
    pub goals: Vec<GoalView>,
    /// The project's day colours over its member days so far.
    pub colours: ColourCounts,
}

#[derive(Clone, Debug, Serialize)]
pub struct MonthAllWork {
    pub minutes: i64,
    pub previous_minutes: i64,
    pub change_minutes: i64,
    pub goals: Vec<GoalView>,
}

/// `report.month`.
#[derive(Clone, Debug, Serialize)]
pub struct MonthReport {
    /// `YYYY-MM`.
    pub month: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The horizon has completed its first month (today is on or after Day 1
    /// plus one calendar month).
    pub available: bool,
    /// Day colours from Day 1 through today within the month.
    pub colours: ColourCounts,
    pub projects: Vec<ProjectMonth>,
    pub all_work: MonthAllWork,
}

/// The first day of month `YYYY-MM`.
pub fn parse_month(text: &str) -> Result<NaiveDate, Error> {
    let error = || Error::validation("month", "use a valid YYYY-MM month");
    if text.len() != 7 {
        return Err(error());
    }
    let day = crate::goals::parse_day("month", &format!("{text}-01")).map_err(|_| error())?;
    Ok(day)
}

fn previous_month(first: NaiveDate) -> Result<(NaiveDate, NaiveDate), Error> {
    let prev = first
        .checked_sub_months(Months::new(1))
        .ok_or_else(|| Error::validation("month", "month out of range"))?;
    Period::Month.bounds(prev)
}

/// Whether the horizon's first month is complete: today is on or after Day 1
/// plus one calendar month.
fn after_first_month(h: &Horizon, today: NaiveDate) -> bool {
    h.start_day
        .checked_add_months(Months::new(1))
        .is_some_and(|day| today >= day)
}

pub fn month(
    store: &Store,
    config: &Config,
    month: NaiveDate,
    today: NaiveDate,
) -> Result<MonthReport, Error> {
    let (first, last) = Period::Month.bounds(month)?;
    let (prev_first, prev_last) = previous_month(first)?;
    let settle = Settle::new(config, today);
    let range = |from, to| Range { from, to };
    let minutes = Minutes::load(store, config, today, range(first, last))?;
    let previous = Minutes::load(store, config, today, range(prev_first, prev_last))?;
    store.read_snapshot(|store| {
        let at = last.min(today).max(first);
        let mut goals = goals_by_project(store, Period::Month, at, settle)?;
        let all_work = MonthAllWork {
            minutes: minutes.all_work,
            previous_minutes: previous.all_work,
            change_minutes: minutes.all_work - previous.all_work,
            goals: goals.remove(&None).unwrap_or_default(),
        };
        let label = format!("{:04}-{:02}", first.year(), first.month());
        let Some(h) = store.active_horizon()? else {
            return Ok(MonthReport {
                month: label,
                from: first,
                to: last,
                available: false,
                colours: ColourCounts::default(),
                projects: vec![],
                all_work,
            });
        };
        let seen = last.min(today);
        let colouring = DayColours::load(store, &h, first, seen, settle)?;
        let mut projects = Vec::new();
        for (m, spans) in projects_between(store, &h, first, last)? {
            let (total, count, rate) = minutes.of(&m.project_id);
            let (before, _, _) = previous.of(&m.project_id);
            projects.push(ProjectMonth {
                membership_id: m.id.clone(),
                project: crate::horizon::project_ref(store, &m.project_id)?,
                kind: m.kind,
                minutes: total,
                sessions: count,
                distractions_per_hour: rate,
                previous_minutes: before,
                change_minutes: total - before,
                goals: goals
                    .remove(&Some(m.project_id.clone()))
                    .unwrap_or_default(),
                colours: colouring.project(&spans, first, seen),
            });
        }
        Ok(MonthReport {
            month: label,
            from: first,
            to: last,
            available: after_first_month(&h, today),
            colours: colouring.overall(first, seen),
            projects,
            all_work,
        })
    })
}

/// Block k's first and last day.
pub fn block_bounds(h: &Horizon, k: i64) -> Result<(NaiveDate, NaiveDate), Error> {
    let error = || Error::validation("block", "block out of range");
    let k = u64::try_from(k)
        .ok()
        .filter(|k| *k >= 1)
        .ok_or_else(error)?;
    let size = u64::from(h.block_days);
    let from = h
        .start_day
        .checked_add_days(Days::new((k - 1) * size))
        .ok_or_else(error)?;
    let to = from
        .checked_add_days(Days::new(size - 1))
        .ok_or_else(error)?;
    Ok((from, to))
}

/// A horizon project over one block.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectBlock {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    /// Every session stored on the project in the block (`stats.table`).
    pub minutes: i64,
    pub sessions: i64,
    /// `minutes / 60`, to one decimal.
    pub hours: f64,
    /// The project's day colours over its member days so far.
    pub adherence: Adherence,
    /// Outcome-test sessions stored on the project in the block, by day.
    pub tests: Vec<OutcomeTest>,
}

/// `report.block`.
#[derive(Clone, Debug, Serialize)]
pub struct BlockReport {
    pub block: i64,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// The first block has ended (today is past its last day).
    pub available: bool,
    /// Day colours from the block's first day through today.
    pub adherence: Adherence,
    pub projects: Vec<ProjectBlock>,
    /// Minutes without projects excluded from all work.
    pub all_work_minutes: i64,
}

fn hours(minutes: i64) -> f64 {
    (minutes as f64 / 6.).round() / 10.
}

pub fn block(
    store: &Store,
    config: &Config,
    block: Option<i64>,
    today: NaiveDate,
) -> Result<BlockReport, Error> {
    let settle = Settle::new(config, today);
    let Some(h) = store.active_horizon()? else {
        return Ok(BlockReport {
            block: block.unwrap_or(1),
            from: None,
            to: None,
            available: false,
            adherence: Adherence::default(),
            projects: vec![],
            all_work_minutes: 0,
        });
    };
    let k = block.unwrap_or_else(|| h.block(today).unwrap_or(1));
    let (from, to) = block_bounds(&h, k)?;
    let minutes = Minutes::load(store, config, today, Range { from, to })?;
    store.read_snapshot(|store| {
        let seen = to.min(today);
        let colouring = DayColours::load(store, &h, from, seen, settle)?;
        let mut projects = Vec::new();
        for (m, spans) in projects_between(store, &h, from, to)? {
            let (total, count, _) = minutes.of(&m.project_id);
            projects.push(ProjectBlock {
                membership_id: m.id.clone(),
                project: crate::horizon::project_ref(store, &m.project_id)?,
                kind: m.kind,
                minutes: total,
                sessions: count,
                hours: hours(total),
                adherence: colouring.project(&spans, from, seen).into(),
                tests: store.outcome_tests(from, to, Some(&m.project_id))?,
            });
        }
        let (_, first_end) = block_bounds(&h, 1)?;
        Ok(BlockReport {
            block: k,
            from: Some(from),
            to: Some(to),
            available: today > first_end,
            adherence: colouring.overall(from, seen).into(),
            projects,
            all_work_minutes: minutes.all_work,
        })
    })
}

/// One block of a goal's span with the goal's day colours in it.
#[derive(Clone, Debug, Serialize)]
pub struct BlockAdherence {
    pub block: i64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    #[serde(flatten)]
    pub adherence: Adherence,
}

/// A member goal (one span) over the whole horizon.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonGoal {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    pub outcome: Option<String>,
    pub joined_on: NaiveDate,
    pub left_on: Option<NaiveDate>,
    /// Goal day n of today (of `left_on` for a closed span).
    pub goal_day: i64,
    /// `None`: open-ended.
    pub length_days: Option<u32>,
    pub ends_on: Option<NaiveDate>,
    pub checkpoint_every: u32,
    pub checkpoints: Vec<CheckpointView>,
    pub next_checkpoint: Option<NextCheckpoint>,
    /// The goal's day colours per block it has lived in so far.
    pub adherence: Vec<BlockAdherence>,
    /// Outcome-test sessions stored on the project during the span, by day.
    pub tests: Vec<OutcomeTest>,
}

/// `report.horizon`.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonReport {
    /// From Day 1 on.
    pub available: bool,
    pub horizon: Option<HorizonView>,
    /// Every span, open ones first, each in position order.
    pub goals: Vec<HorizonGoal>,
}

pub fn horizon(store: &Store, config: &Config, today: NaiveDate) -> Result<HorizonReport, Error> {
    let settle = Settle::new(config, today);
    store.read_snapshot(|store| {
        let Some(h) = store.active_horizon()? else {
            return Ok(HorizonReport {
                available: false,
                horizon: None,
                goals: vec![],
            });
        };
        let colouring = DayColours::load(store, &h, h.start_day, today, settle)?;
        let mut spans = store.memberships(&h.id, true)?;
        spans.sort_by_key(|m| m.left_on.is_some());
        let mut goals = Vec::new();
        for m in spans {
            let last = m.left_on.unwrap_or(today).min(today);
            let mut adherence = Vec::new();
            if m.joined_on <= last {
                let mut k = h.block(m.joined_on).unwrap_or(1);
                loop {
                    let (from, to) = block_bounds(&h, k)?;
                    if from > last {
                        break;
                    }
                    let (a, b) = (from.max(m.joined_on), to.min(last));
                    adherence.push(BlockAdherence {
                        block: k,
                        from,
                        to,
                        adherence: colouring.project(std::slice::from_ref(&m), a, b).into(),
                    });
                    k += 1;
                }
            }
            let tests = if m.joined_on <= last {
                store.outcome_tests(m.joined_on, last, Some(&m.project_id))?
            } else {
                vec![]
            };
            let view = member_view(store, m, today)?;
            let m = view.membership;
            goals.push(HorizonGoal {
                membership_id: m.id.clone(),
                project: view.project,
                kind: m.kind,
                outcome: m.outcome.clone(),
                joined_on: m.joined_on,
                left_on: m.left_on,
                goal_day: m.goal_day(last),
                length_days: m.length_days,
                ends_on: view.ends_on,
                checkpoint_every: m.checkpoint_every,
                checkpoints: view.checkpoints,
                next_checkpoint: view.next_checkpoint,
                adherence,
                tests,
            });
        }
        Ok(HorizonReport {
            available: today >= h.start_day,
            horizon: Some(HorizonView::new(h, today)),
            goals,
        })
    })
}
