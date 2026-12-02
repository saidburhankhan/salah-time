//! Horizon reports: the Day and Week reports per project in the horizon
//! (Month, Block and Horizon in `periods`). Minutes and rates come from
//! `stats.table` over the same range, so every report figure equals the
//! Statistics figure for that range.
mod periods;
pub use periods::*;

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
use std::collections::{BTreeMap, BTreeSet};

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
    pub(crate) fn add(&mut self, colour: Option<Colour>, over: bool, excused: bool) {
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
pub(crate) struct Minutes {
    rows: BTreeMap<String, (i64, i64, Option<f64>)>,
    pub(crate) all_work: i64,
}

impl Minutes {
    pub(crate) fn load(
        store: &Store,
        config: &Config,
        today: NaiveDate,
        range: Range,
    ) -> Result<Self, Error> {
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
            rows: table
                .rows
                .into_iter()
                .map(|r| {
                    let rate = r.values.get(DISTRACTIONS_PER_HOUR).copied().flatten();
                    (r.key, (r.minutes, r.sessions, rate))
                })
                .collect(),
            all_work,
        })
    }

    /// As `load` over any span: a span longer than one `stats.table` range
    /// is read in consecutive ranges and summed (without distraction rates).
    pub(crate) fn load_span(
        store: &Store,
        config: &Config,
        today: NaiveDate,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Self, Error> {
        let step = Days::new(crate::stats::MAX_DAYS as u64 - 1);
        let mut total = Self {
            rows: BTreeMap::new(),
            all_work: 0,
        };
        let mut start = from;
        let mut parts = 0;
        while start <= to {
            let end = start.checked_add_days(step).unwrap_or(to).min(to);
            let part = Self::load(
                store,
                config,
                today,
                Range {
                    from: start,
                    to: end,
                },
            )?;
            parts += 1;
            total.all_work += part.all_work;
            for (key, (minutes, sessions, rate)) in part.rows {
                let row = total.rows.entry(key).or_insert((0, 0, rate));
                row.0 += minutes;
                row.1 += sessions;
            }
            match end.succ_opt() {
                Some(next) => start = next,
                None => break,
            }
        }
        if parts > 1 {
            total.rows.values_mut().for_each(|row| row.2 = None);
        }
        Ok(total)
    }

    pub(crate) fn of(&self, project: &str) -> (i64, i64, Option<f64>) {
        self.rows.get(project).copied().unwrap_or((0, 0, None))
    }
}

/// The day colours of a range, each day's states tagged with the member
/// project they count for, and the range's excused days.
pub(crate) struct DayColours {
    states: BTreeMap<NaiveDate, Vec<(horizon::Colouring, salah_domain::goal::State)>>,
    excused: BTreeSet<NaiveDate>,
}

impl DayColours {
    /// Days `from..=to` from Day 1 on; callers stop `to` at today.
    pub(crate) fn load(
        store: &Store,
        h: &Horizon,
        from: NaiveDate,
        to: NaiveDate,
        settle: Settle,
    ) -> Result<Self, Error> {
        Ok(Self {
            states: horizon::colouring_states(store, h, from, to, settle)?,
            excused: store.excused_days(from, to)?,
        })
    }

    fn days(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> impl Iterator<
        Item = (
            &NaiveDate,
            &Vec<(horizon::Colouring, salah_domain::goal::State)>,
        ),
    > {
        self.states.range(from..=to.max(from))
    }

    /// The day colours of every day in `from..=to`.
    pub(crate) fn overall(&self, from: NaiveDate, to: NaiveDate) -> ColourCounts {
        let mut counts = ColourCounts::default();
        if from > to {
            return counts;
        }
        for (date, list) in self.days(from, to) {
            let excused = self.excused.contains(date);
            let (colour, over) = if excused {
                (None, false)
            } else {
                day_colour(list.iter().map(|(_, s)| *s))
            };
            counts.add(colour, over, excused);
        }
        counts
    }

    /// A project's own colours over the days in `from..=to` that one of its
    /// spans covers.
    pub(crate) fn project(
        &self,
        spans: &[Membership],
        from: NaiveDate,
        to: NaiveDate,
    ) -> ColourCounts {
        let mut counts = ColourCounts::default();
        let Some(project) = spans.first().map(|m| m.project_id.as_str()) else {
            return counts;
        };
        if from > to {
            return counts;
        }
        for (date, list) in self.days(from, to) {
            if !spans.iter().any(|m| m.covers(*date)) {
                continue;
            }
            let (colour, over) = day_colour(
                list.iter()
                    .filter(|(owner, _)| owner.as_deref() == Some(project))
                    .map(|(_, s)| *s),
            );
            counts.add(colour, over, self.excused.contains(date));
        }
        counts
    }
}

/// Member spans that overlap `from..=to`, one entry per project in position
/// order: its latest span and all of its spans there (a renewed goal has
/// two).
pub(crate) fn projects_between(
    store: &Store,
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<(Membership, Vec<Membership>)>, Error> {
    let mut out: Vec<(Membership, Vec<Membership>)> = Vec::new();
    for m in members_between(store, h, from, to)? {
        match out
            .iter_mut()
            .find(|(_, spans)| spans[0].project_id == m.project_id)
        {
            Some((latest, spans)) => {
                if m.joined_on > latest.joined_on {
                    *latest = m.clone();
                }
                spans.push(m);
            }
            None => out.push((m.clone(), vec![m])),
        }
    }
    Ok(out)
}

pub(crate) fn members_between(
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
pub(crate) fn goals_by_project(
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
        let colouring = DayColours::load(store, &h, monday, last, settle)?;
        let mut projects = Vec::new();
        for (m, spans) in projects_between(store, &h, monday, sunday)? {
            let (total, count, rate) = minutes.of(&m.project_id);
            let counts = colouring.project(&spans, monday, last);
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

/// The longest range `horizon.colours` reads.
pub const MAX_COLOUR_DAYS: i64 = 400;

/// `horizon.colours`: the colour of each day in `from..=to` from Day 1
/// through today (the calendar's marks), the same colours `report.week`
/// lists. Empty without a horizon or when the range lies before Day 1 or
/// after today.
pub fn colours(
    store: &Store,
    config: &Config,
    from: NaiveDate,
    to: NaiveDate,
    today: NaiveDate,
) -> Result<Vec<WeekDay>, Error> {
    if to < from {
        return Err(Error::validation("to", "range ends before its start"));
    }
    if (to - from).num_days() >= MAX_COLOUR_DAYS {
        return Err(Error::validation(
            "to",
            format!("a range covers at most {MAX_COLOUR_DAYS} days"),
        ));
    }
    let settle = Settle::new(config, today);
    store.read_snapshot(|store| {
        let Some(h) = store.active_horizon()? else {
            return Ok(vec![]);
        };
        let last = to.min(today);
        let excused = store.excused_days(from, last)?;
        let states = horizon::colouring_states(store, &h, from, last, settle)?;
        Ok(states
            .iter()
            .map(|(date, list)| {
                let excused = excused.contains(date);
                let (colour, over) = if excused {
                    (None, false)
                } else {
                    day_colour(list.iter().map(|(_, s)| *s))
                };
                WeekDay {
                    date: *date,
                    day: h.day_number(*date),
                    colour,
                    over,
                    excused,
                }
            })
            .collect())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::table::tests::world;
    use crate::test_support::{config, date};

    #[test]
    fn a_span_longer_than_one_range_sums_its_ranges() {
        let w = world();
        let config = config();
        let today = date(25);
        let whole = Minutes::load(
            &w.store,
            &config,
            today,
            Range {
                from: date(1),
                to: date(30),
            },
        )
        .unwrap();
        let from = date(1) - Days::new(1500);
        let long = Minutes::load_span(&w.store, &config, today, from, date(30)).unwrap();
        for project in [w.quran.id.as_str(), w.gym.id.as_str(), NONE] {
            let (minutes, sessions, _) = whole.of(project);
            assert_eq!(long.of(project), (minutes, sessions, None), "{project}");
        }
        assert_eq!(long.all_work, whole.all_work);
        let short = Minutes::load_span(&w.store, &config, today, date(1), date(30)).unwrap();
        assert_eq!(
            short.of(&w.gym.id),
            whole.of(&w.gym.id),
            "one range keeps its rate"
        );
    }
}
