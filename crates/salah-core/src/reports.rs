//! Horizon reports: the Day and Week reports per attached project (Month,
//! Block and Horizon in `periods`). Day, Week and Month are global (every
//! project attached to any running horizon, once); Block and Horizon read one
//! horizon. Minutes and rates come from
//! `stats.table` over the same range, so every report figure equals the
//! Statistics figure for that range.
mod periods;
pub use periods::*;

use crate::{
    Store,
    config::Config,
    day::{Snapshot, snapshot, total_minutes},
    goals,
    horizon::{self, Coverage, DaySummary, ProjectRef, Settle, project_ref},
    stats::{
        Calendar, Filter, NONE, Range,
        table::{self, DISTRACTIONS_PER_HOUR, Group},
    },
};
use chrono::{Days, NaiveDate};
use salah_domain::{
    error::Error,
    goal::{GoalView, Period},
    horizon::{Colour, Kind, Membership, day_colour},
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

/// One horizon a project is attached to in a report's range.
#[derive(Clone, Debug, Serialize)]
pub struct Attachment {
    pub membership_id: String,
    pub horizon_id: String,
    pub horizon_name: String,
    pub kind: Kind,
}

/// An attached project on one day.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectDay {
    /// The span in its first horizon (by position) and that span's kind.
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    /// Every horizon the project is attached to that day.
    pub horizons: Vec<Attachment>,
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
    /// Some horizon runs that day.
    pub available: bool,
    /// Each horizon's Day N and block, the colour, over and streak.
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
}

impl ColourCounts {
    pub(crate) fn add(&mut self, colour: Option<Colour>, over: bool) {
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

/// The colour of one running day.
#[derive(Clone, Debug, Serialize)]
pub struct WeekDay {
    pub date: NaiveDate,
    pub colour: Option<Colour>,
    pub over: bool,
}

/// An attached project over one week.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectWeek {
    pub membership_id: String,
    pub project: ProjectRef,
    pub kind: Kind,
    pub horizons: Vec<Attachment>,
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
    /// The earliest horizon has completed its first week (today ≥ its Day
    /// 8); the week report appears from then on.
    pub available: bool,
    /// The week's running days through today with their colours.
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

/// The day colours of a range, each running day's states tagged with the
/// attached project they count for, and which projects are attached.
pub(crate) struct DayColours {
    states: BTreeMap<NaiveDate, Vec<(horizon::Colouring, salah_domain::goal::State)>>,
    pub(crate) coverage: Coverage,
}

impl DayColours {
    /// Running days in `from..=to`; callers stop `to` at today.
    pub(crate) fn load(
        store: &Store,
        from: NaiveDate,
        to: NaiveDate,
        settle: Settle,
    ) -> Result<Self, Error> {
        let coverage = Coverage::load(store)?;
        Ok(Self {
            states: horizon::colouring_states(store, &coverage, from, to, settle)?,
            coverage,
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
        let range = if from <= to {
            Some(self.states.range(from..=to))
        } else {
            None
        };
        range.into_iter().flatten()
    }

    /// Each running day of `from..=to` with its colour.
    pub(crate) fn listed(&self, from: NaiveDate, to: NaiveDate) -> Vec<WeekDay> {
        self.days(from, to)
            .map(|(date, list)| {
                let (colour, over) = day_colour(list.iter().map(|(_, s)| *s));
                WeekDay {
                    date: *date,
                    colour,
                    over,
                }
            })
            .collect()
    }

    /// The day colours of every running day in `from..=to`.
    pub(crate) fn overall(&self, from: NaiveDate, to: NaiveDate) -> ColourCounts {
        let mut counts = ColourCounts::default();
        for day in self.listed(from, to) {
            counts.add(day.colour, day.over);
        }
        counts
    }

    /// One horizon's colours over its running days in `from..=to`: the day
    /// goals of its attached projects plus all-work goals.
    pub(crate) fn in_horizon(
        &self,
        horizon_id: &str,
        from: NaiveDate,
        to: NaiveDate,
    ) -> ColourCounts {
        let mut counts = ColourCounts::default();
        let Some(h) = self.coverage.horizon(horizon_id) else {
            return counts;
        };
        for (date, list) in self.days(from, to) {
            if !h.runs(*date) {
                continue;
            }
            let (colour, over) = day_colour(
                list.iter()
                    .filter(|(owner, _)| {
                        owner.as_ref().is_none_or(|projects| {
                            projects
                                .iter()
                                .any(|p| self.coverage.attached(p, Some(horizon_id), *date))
                        })
                    })
                    .map(|(_, s)| *s),
            );
            counts.add(colour, over);
        }
        counts
    }

    /// A project's own colours over the days in `from..=to` it is attached
    /// (through `horizon`, or any horizon).
    pub(crate) fn project(
        &self,
        project: &str,
        horizon: Option<&str>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> ColourCounts {
        let mut counts = ColourCounts::default();
        for (date, list) in self.days(from, to) {
            if !self.coverage.attached(project, horizon, *date) {
                continue;
            }
            let (colour, over) = day_colour(
                list.iter()
                    .filter(|(owner, _)| {
                        owner
                            .as_ref()
                            .is_some_and(|projects| projects.iter().any(|p| p == project))
                    })
                    .map(|(_, s)| *s),
            );
            counts.add(colour, over);
        }
        counts
    }
}

/// One row per project attached in `from..=to` (through `horizon`, or any
/// horizon), in horizon and span order: its latest span in the first horizon,
/// all of its spans there and the horizons it is attached to.
pub(crate) fn projects_between(
    coverage: &Coverage,
    horizon: Option<&str>,
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<(Membership, Vec<Membership>, Vec<Attachment>)> {
    let mut out: Vec<(Membership, Vec<Membership>, Vec<Attachment>)> = Vec::new();
    for m in coverage.spans_between(horizon, from, to) {
        let attachment = || Attachment {
            membership_id: m.id.clone(),
            horizon_id: m.horizon_id.clone(),
            horizon_name: coverage
                .horizon(&m.horizon_id)
                .map(|h| h.name.clone())
                .unwrap_or_default(),
            kind: m.kind,
        };
        match out
            .iter_mut()
            .find(|(_, spans, _)| spans[0].project_id == m.project_id)
        {
            Some((latest, spans, attached)) => {
                if m.horizon_id == latest.horizon_id && m.joined_on > latest.joined_on {
                    *latest = m.clone();
                }
                match attached.iter_mut().find(|a| a.horizon_id == m.horizon_id) {
                    Some(a) if m.horizon_id == latest.horizon_id && latest.id == m.id => {
                        *a = attachment()
                    }
                    Some(_) => {}
                    None => attached.push(attachment()),
                }
                spans.push(m.clone());
            }
            None => out.push((m.clone(), vec![m.clone()], vec![attachment()])),
        }
    }
    out
}

/// Goals of `period` live on `at`, viewed at `at`, split by the projects
/// their included targets lay in that day (`None`: all work). A goal that
/// includes several projects is listed under each of them (its `scope` shows
/// it is shared). Goals of other projects are left out by the callers.
pub(crate) fn goals_by_project(
    store: &Store,
    period: Period,
    at: NaiveDate,
    settle: Settle,
) -> Result<BTreeMap<Option<String>, Vec<GoalView>>, Error> {
    let mut by = BTreeMap::<Option<String>, Vec<GoalView>>::new();
    let mut projects = horizon::GoalProjects::new(settle);
    for g in store.goals_between(at, at)? {
        if g.period != period {
            continue;
        }
        let owners: Vec<Option<String>> = match projects.on(store, &g, at)? {
            None => vec![None],
            Some(list) => list.into_iter().map(Some).collect(),
        };
        if owners.is_empty() {
            continue;
        }
        let view = goals::view(store, g, at)?;
        for owner in owners {
            by.entry(owner).or_default().push(view.clone());
        }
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
        let coverage = Coverage::load(store)?;
        if coverage.horizons().is_empty() {
            return Ok(DayReport {
                day,
                available: false,
                horizon: None,
                projects: vec![],
                all_work,
            });
        }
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
        for (m, _, horizons) in projects_between(&coverage, None, day, day) {
            let (total, count, _) = minutes.of(&m.project_id);
            let project_goals = goals
                .remove(&Some(m.project_id.clone()))
                .unwrap_or_default();
            let (colour, over) = day_colour(project_goals.iter().map(|g| g.progress.state));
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
                horizons,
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
            available: coverage.running(day),
            horizon: Some(horizon::summary(store, &coverage, day, settle)?),
            projects,
            all_work,
        })
    })
}

/// The earliest Day 1 of a live horizon.
pub(crate) fn first_day(coverage: &Coverage) -> Option<NaiveDate> {
    coverage.horizons().iter().map(|h| h.start_day).min()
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
        let last = sunday.min(today);
        let colouring = DayColours::load(store, monday, last, settle)?;
        let coverage = &colouring.coverage;
        let Some(first) = first_day(coverage) else {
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
        let mut planned = BTreeMap::<String, i64>::new();
        for date in monday.iter_days().take(7) {
            for line in snapshot(store, config, date, today)?.plan {
                if let (Some(p), Some(m)) = (line.project_id, line.planned_minutes) {
                    *planned.entry(p).or_default() += m;
                }
            }
        }
        let mut projects = Vec::new();
        for (m, _, horizons) in projects_between(coverage, None, monday, sunday) {
            let (total, count, rate) = minutes.of(&m.project_id);
            projects.push(ProjectWeek {
                membership_id: m.id.clone(),
                project: project_ref(store, &m.project_id)?,
                kind: m.kind,
                horizons,
                planned_minutes: planned.get(&m.project_id).copied().unwrap_or(0),
                minutes: total,
                sessions: count,
                distractions_per_hour: rate,
                goals: goals
                    .remove(&Some(m.project_id.clone()))
                    .unwrap_or_default(),
                colours: colouring.project(&m.project_id, None, monday, last),
            });
        }
        Ok(WeekReport {
            week: monday,
            to: sunday,
            available: first
                .checked_add_days(Days::new(7))
                .is_some_and(|day8| today >= day8),
            days: colouring.listed(monday, last),
            colours: colouring.overall(monday, last),
            projects,
            all_work,
        })
    })
}

/// The longest range `horizon.colours` reads.
pub const MAX_COLOUR_DAYS: i64 = 400;

/// `horizon.colours`: the colour of each running day in `from..=to` through
/// today (the calendar's marks), the same colours `report.week` lists.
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
        let last = to.min(today);
        Ok(DayColours::load(store, from, last, settle)?.listed(from, last))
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
