//! Horizon reports: the Day and Week reports per project in the horizon.
//! Minutes and rates come from `stats.table` over the same range, so every
//! report figure equals the Statistics figure for that range.
use crate::{
    Store,
    config::Config,
    day::{Snapshot, snapshot, total_minutes},
    goals,
    horizon::{self, DaySummary, ProjectRef, ScopeProject, Settle, project_ref},
    stats::{
        Calendar, Filter, NONE, Range,
        table::{self, DISTRACTIONS_PER_HOUR, Group},
    },
};
use chrono::{Days, NaiveDate};
use salah_domain::{
    error::Error,
    goal::{GoalView, Period, Scope},
    horizon::{Colour, Horizon, Kind, Membership, day_colour},
    item::Repeat,
    tracking::Session,
};
use serde::Serialize;
use std::collections::BTreeMap;

/// One planned routine or task of the day: planned minutes (the day's plan
/// or frozen snapshot), minutes logged on it that day and whether it has a
/// tick.
#[derive(Clone, Debug, Serialize)]
pub struct PlanRow {
    pub item_id: String,
    pub title: String,
    pub planned_minutes: Option<i64>,
    pub minutes: i64,
    pub done: bool,
}

/// A horizon project on one day.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectDay {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    pub goal_day: i64,
    /// Every session stored on the project that day (`stats.table`).
    pub minutes: i64,
    pub sessions: i64,
    /// Day goals in the project's scope (the project, its epics and
    /// routines) with that day's tier and state.
    pub goals: Vec<GoalView>,
    /// The project's colour that day: the worst state over `goals`.
    pub colour: Option<Colour>,
    pub over: bool,
    pub planned_minutes: i64,
    pub routines: Vec<PlanRow>,
    pub tasks: Vec<PlanRow>,
}

/// All work: minutes without projects excluded from all work, and the
/// all-work goals of the period.
#[derive(Clone, Debug, Serialize)]
pub struct AllWork {
    pub minutes: i64,
    pub goals: Vec<GoalView>,
}

/// `report.day`.
#[derive(Clone, Debug, Serialize)]
pub struct DayReport {
    pub day: NaiveDate,
    /// A horizon is active and the day is Day 1 or later.
    pub available: bool,
    /// Day N, block, colour, over, excused (with its excuse) and streak.
    pub horizon: Option<DaySummary>,
    pub projects: Vec<ProjectDay>,
    pub all_work: AllWork,
}

/// Day-colour counts over days already begun (today included).
#[derive(Clone, Debug, Default, Serialize)]
pub struct ColourCounts {
    pub red: u32,
    pub yellow: u32,
    /// Green days, `over` ones included.
    pub green: u32,
    pub over: u32,
    /// Days without a scoring goal.
    pub none: u32,
    pub excused: u32,
}

impl ColourCounts {
    fn add(&mut self, colour: Option<Colour>, over: bool, excused: bool) {
        if excused {
            self.excused += 1;
            return;
        }
        *match colour {
            Some(Colour::Red) => &mut self.red,
            Some(Colour::Yellow) => &mut self.yellow,
            Some(Colour::Green) => &mut self.green,
            None => &mut self.none,
        } += 1;
        if over {
            self.over += 1;
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct WeekDay {
    pub date: NaiveDate,
    pub day: i64,
    pub colour: Option<Colour>,
    pub over: bool,
    pub excused: bool,
}

/// A horizon project over one week.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectWeek {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    /// Planned minutes of its routines and tasks over the week's days.
    pub planned_minutes: i64,
    /// Every session stored on the project in the week (`stats.table`).
    pub minutes: i64,
    pub sessions: i64,
    /// As `stats.table` and Insights compute it; null without distractions.
    pub distractions_per_hour: Option<f64>,
    /// Week goals in the project's scope with the week's tier and state.
    pub goals: Vec<GoalView>,
    /// The project's day colours over the week's member days so far.
    pub colours: ColourCounts,
}

/// `report.week`.
#[derive(Clone, Debug, Serialize)]
pub struct WeekReport {
    /// The Monday.
    pub week: NaiveDate,
    pub to: NaiveDate,
    /// The horizon has completed its first week (today ≥ Day 8); the week
    /// report appears from then on.
    pub available: bool,
    /// The week's days from Day 1 through today with their colours.
    pub days: Vec<WeekDay>,
    pub colours: ColourCounts,
    pub projects: Vec<ProjectWeek>,
    pub all_work: AllWork,
}

/// The minutes, sessions and distraction rate of each project row of
/// `stats.table` over a range, and its all-work total.
struct Minutes {
    rows: BTreeMap<String, table::Row>,
    all_work: i64,
}

impl Minutes {
    fn load(store: &Store, config: &Config, today: NaiveDate, range: Range) -> Result<Self, Error> {
        let table = table::table(
            store,
            Calendar { config, today },
            range,
            Filter::default(),
            Group::Project,
        )?;
        let excluded = store.excluded_from_all_work()?;
        let all_work = table
            .rows
            .iter()
            .filter(|row| row.key == NONE || !excluded.contains(&row.key))
            .map(|row| row.minutes)
            .sum();
        Ok(Self {
            rows: table.rows.into_iter().map(|r| (r.key.clone(), r)).collect(),
            all_work,
        })
    }

    fn of(&self, project: &str) -> (i64, i64, Option<f64>) {
        self.rows.get(project).map_or((0, 0, None), |r| {
            (
                r.minutes,
                r.sessions,
                r.values.get(DISTRACTIONS_PER_HOUR).copied().flatten(),
            )
        })
    }
}

fn members_between(
    store: &Store,
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Membership>, Error> {
    Ok(store
        .memberships(&h.id, true)?
        .into_iter()
        .filter(|m| m.joined_on <= to && m.left_on.is_none_or(|left| left >= from))
        .collect())
}

/// Goals of `period` live on `at`, viewed at `at`, split by the member
/// project their scope lay in that day (`None`: all work). Goals of other
/// projects are left out.
fn goals_by_project(
    store: &Store,
    period: Period,
    at: NaiveDate,
    settle: Settle,
) -> Result<BTreeMap<Option<String>, Vec<GoalView>>, Error> {
    let mut by = BTreeMap::<Option<String>, Vec<GoalView>>::new();
    for g in store.goals_between(at, at)? {
        if g.period != period {
            continue;
        }
        let owner = if g.scope == Scope::default() {
            None
        } else {
            match ScopeProject::load(store, &g.scope, settle)?.on(at) {
                Some(p) => Some(p.to_owned()),
                None => continue,
            }
        };
        by.entry(owner)
            .or_default()
            .push(goals::view(store, g, at)?);
    }
    Ok(by)
}

fn finished(s: &Session) -> bool {
    s.is_live() && (s.started_at.is_none() || s.ended_at.is_some())
}

pub fn day(
    store: &Store,
    config: &Config,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<DayReport, Error> {
    let settle = Settle::new(config, today);
    // `stats.table` reads its own snapshot.
    let minutes = Minutes::load(store, config, today, Range { from: day, to: day })?;
    store.read_snapshot(|store| {
        let mut goals = goals_by_project(store, Period::Day, day, settle)?;
        let all_work = AllWork {
            minutes: minutes.all_work,
            goals: goals.remove(&None).unwrap_or_default(),
        };
        let Some(h) = store.active_horizon()? else {
            return Ok(DayReport {
                day,
                available: false,
                horizon: None,
                projects: vec![],
                all_work,
            });
        };
        let Snapshot { plan, .. } = snapshot(store, config, day, today)?;
        let sessions: Vec<Session> = store
            .sessions_between(day, day)?
            .into_iter()
            .filter(finished)
            .collect();
        let items: BTreeMap<String, _> = if day < today {
            store.items_on(day)?
        } else {
            store.items()?
        }
        .into_iter()
        .map(|i| (i.id.clone(), i))
        .collect();
        let mut projects = Vec::new();
        for m in members_between(store, &h, day, day)? {
            let (total, count, _) = minutes.of(&m.project_id);
            let project_goals = goals
                .remove(&Some(m.project_id.clone()))
                .unwrap_or_default();
            let (colour, over) = if day < h.start_day {
                (None, false)
            } else {
                day_colour(project_goals.iter().map(|g| g.progress.state))
            };
            let (mut routines, mut tasks) = (Vec::new(), Vec::new());
            for line in plan
                .iter()
                .filter(|l| l.project_id.as_deref() == Some(&m.project_id))
            {
                let item = items.get(&line.item_id);
                let on_item: Vec<&Session> = sessions
                    .iter()
                    .filter(|s| s.item_id.as_deref() == Some(&line.item_id))
                    .collect();
                let row = PlanRow {
                    item_id: line.item_id.clone(),
                    title: item.map(|i| i.title.clone()).unwrap_or_default(),
                    planned_minutes: line.planned_minutes,
                    minutes: total_minutes(on_item.iter().copied()),
                    done: on_item.iter().any(|s| s.is_tick()),
                };
                if item.is_some_and(|i| i.repeat != Repeat::None) {
                    routines.push(row);
                } else {
                    tasks.push(row);
                }
            }
            projects.push(ProjectDay {
                membership_id: m.id.clone(),
                project: project_ref(store, &m.project_id)?,
                kind: m.kind,
                goal_day: m.goal_day(day),
                minutes: total,
                sessions: count,
                goals: project_goals,
                colour,
                over,
                planned_minutes: routines
                    .iter()
                    .chain(&tasks)
                    .filter_map(|r| r.planned_minutes)
                    .sum(),
                routines,
                tasks,
            });
        }
        Ok(DayReport {
            day,
            available: day >= h.start_day,
            horizon: Some(horizon::summary(store, &h, day, settle)?),
            projects,
            all_work,
        })
    })
}

pub fn week(
    store: &Store,
    config: &Config,
    week: NaiveDate,
    today: NaiveDate,
) -> Result<WeekReport, Error> {
    let (monday, sunday) = Period::Week.bounds(week)?;
    let settle = Settle::new(config, today);
    let minutes = Minutes::load(
        store,
        config,
        today,
        Range {
            from: monday,
            to: sunday,
        },
    )?;
    store.read_snapshot(|store| {
        // Week goals belong to the project their scope lay in on the last day so far.
        let at = sunday.min(today).max(monday);
        let mut goals = goals_by_project(store, Period::Week, at, settle)?;
        let all_work = AllWork {
            minutes: minutes.all_work,
            goals: goals.remove(&None).unwrap_or_default(),
        };
        let Some(h) = store.active_horizon()? else {
            return Ok(WeekReport {
                week: monday,
                to: sunday,
                available: false,
                days: vec![],
                colours: ColourCounts::default(),
                projects: vec![],
                all_work,
            });
        };
        let last = sunday.min(today);
        let excused = store.excused_days(monday, sunday)?;
        let states = horizon::colouring_states(store, &h, monday, last, settle)?;
        let mut days = Vec::new();
        let mut colours = ColourCounts::default();
        for (date, list) in &states {
            let excused = excused.contains(date);
            let (colour, over) = if excused {
                (None, false)
            } else {
                day_colour(list.iter().map(|(_, s)| *s))
            };
            colours.add(colour, over, excused);
            days.push(WeekDay {
                date: *date,
                day: h.day_number(*date),
                colour,
                over,
                excused,
            });
        }
        let mut planned = BTreeMap::<String, i64>::new();
        for date in monday.iter_days().take(7) {
            for line in snapshot(store, config, date, today)?.plan {
                if let (Some(p), Some(m)) = (line.project_id, line.planned_minutes) {
                    *planned.entry(p).or_default() += m;
                }
            }
        }
        let mut projects = Vec::new();
        for m in members_between(store, &h, monday, sunday)? {
            let (total, count, rate) = minutes.of(&m.project_id);
            let mut counts = ColourCounts::default();
            for (date, list) in &states {
                if !m.covers(*date) {
                    continue;
                }
                let excused = excused.contains(date);
                let (colour, over) = day_colour(
                    list.iter()
                        .filter(|(owner, _)| owner.as_deref() == Some(&m.project_id))
                        .map(|(_, s)| *s),
                );
                counts.add(colour, over, excused);
            }
            projects.push(ProjectWeek {
                membership_id: m.id.clone(),
                project: project_ref(store, &m.project_id)?,
                kind: m.kind,
                planned_minutes: planned.get(&m.project_id).copied().unwrap_or(0),
                minutes: total,
                sessions: count,
                distractions_per_hour: rate,
                goals: goals
                    .remove(&Some(m.project_id.clone()))
                    .unwrap_or_default(),
                colours: counts,
            });
        }
        Ok(WeekReport {
            week: monday,
            to: sunday,
            available: h
                .start_day
                .checked_add_days(Days::new(7))
                .is_some_and(|day8| today >= day8),
            days,
            colours,
            projects,
            all_work,
        })
    })
}
