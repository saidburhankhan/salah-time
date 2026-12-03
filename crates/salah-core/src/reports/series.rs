//! `report.horizons` (the Reports page: one card per horizon) and
//! `report.series` (one horizon's charts over a range). Minutes read the same
//! finished live sessions as `stats.table`; a session counts toward the
//! horizon when it counts toward any of its goals (the union of their
//! Counts / Except lists), once.
use super::{ColourCounts, WeekDay, periods::horizon_tests};
use crate::{
    Store,
    config::Config,
    goals::{GoalPeriods, periods_between},
    horizon::{self, CheckpointView, Coverage, HorizonView, checkpoint_views},
    stats::{Filter, Range, report_scope},
};
use chrono::{Duration, NaiveDate, Timelike};
use salah_domain::{
    error::Error,
    goal::{Direction, Goal, Period, Scope, State, Target, TargetKind},
    horizon::{Colour, Horizon, OutcomeTest, day_colour},
    tracking::Session,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// The day colours of one horizon's running days in `from..=to`: the worst
/// state over its own day goals.
fn own_colours(
    store: &Store,
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, (Option<Colour>, bool)>, Error> {
    let coverage = Coverage::only(h.clone());
    Ok(horizon::colouring_states(store, &coverage, from, to)?
        .into_iter()
        .map(|(day, states)| (day, day_colour(states.into_iter().map(|(_, s)| s))))
        .collect())
}

/// This week (Monday to Sunday) of a card: the horizon's colours over its
/// running days through today.
#[derive(Clone, Debug, Serialize)]
pub struct CardWeek {
    pub from: NaiveDate,
    pub to: NaiveDate,
    #[serde(flatten)]
    pub counts: ColourCounts,
}

/// One horizon on the Reports page.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonCard {
    pub horizon: HorizonView,
    /// Its own colour today (its last day once ended); null when it does not
    /// run then or nothing scores.
    pub colour: Option<Colour>,
    pub over: bool,
    pub week: CardWeek,
    /// Its own streak (the `status` rule over its own day goals) at today,
    /// or at its last day once ended; 0 before Day 1.
    pub streak: u32,
}

/// `report.horizons`: every live horizon (ended ones with `include_ended`)
/// in position order.
pub fn cards(
    store: &Store,
    today: NaiveDate,
    include_ended: bool,
) -> Result<Vec<HorizonCard>, Error> {
    store.read_snapshot(|store| {
        let (monday, sunday) = Period::Week.bounds(today)?;
        let seen = sunday.min(today);
        let mut out = Vec::new();
        for h in store.horizons(include_ended)? {
            let at = h.ended_on.map_or(today, |end| end.min(today));
            let coverage = Coverage::only(h.clone());
            let mut counts = ColourCounts::default();
            for (colour, over) in own_colours(store, &h, monday, seen)?.into_values() {
                counts.add(colour, over);
            }
            let (colour, over) = if h.runs(at) {
                own_colours(store, &h, at, at)?
                    .remove(&at)
                    .unwrap_or_default()
            } else {
                (None, false)
            };
            let streak = if h.runs(at) {
                horizon::streak(store, &coverage, at, colour)?
            } else {
                0
            };
            out.push(HorizonCard {
                colour,
                over,
                week: CardWeek {
                    from: monday,
                    to: sunday,
                    counts,
                },
                streak,
                horizon: horizon::horizon_view(store, h, today)?,
            });
        }
        Ok(out)
    })
}

/// The bars of `report.series`: one per day, or per Monday-to-Sunday week
/// clipped to the range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Interval {
    #[default]
    Day,
    Week,
}

/// One bar: the horizon's minutes in the period, its colour and the summed
/// floor and standard of its minutes goals.
#[derive(Clone, Debug, Serialize)]
pub struct SeriesPeriod {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Minutes of the sessions that count toward any of its goals.
    pub minutes: i64,
    /// A day: the horizon's day colour. A week: the worst state of its week
    /// goals in that week, else the most frequent colour of its scored days
    /// (a tie takes the worse). Null in the future or with nothing scored.
    pub colour: Option<Colour>,
    pub over: bool,
    /// The horizon's day colours over the period's running days so far.
    pub colours: ColourCounts,
    /// The sum over its `at_least` minutes goals of the floor (the target
    /// without one) and of the target, each goal period prorated by the days
    /// it shares with this one; null without such a goal period.
    pub floor: Option<f64>,
    pub target: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HourMinutes {
    pub hour: u32,
    pub minutes: i64,
}

/// `report.series`.
#[derive(Clone, Debug, Serialize)]
pub struct Series {
    pub horizon: HorizonView,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub interval: Interval,
    pub periods: Vec<SeriesPeriod>,
    /// Minutes of the whole range (the sum of `periods`).
    pub minutes: i64,
    /// The horizon's colour each running day of the range through today.
    pub days: Vec<WeekDay>,
    /// Each goal of the horizon live in the range: its view on the last day
    /// read and each scored period overlapping the range through today.
    pub goals: Vec<GoalPeriods>,
    /// Minutes by local start hour (0–23) of the counted timed sessions, as
    /// `insights.get.by_hour`; logged sessions without a start are left out.
    pub by_hour: Vec<HourMinutes>,
    /// Outcome tests on the horizon's projects in the range through today.
    pub tests: Vec<OutcomeTest>,
    /// The horizon's whole checkpoint timeline (as `report.horizon`).
    pub checkpoints: Vec<CheckpointView>,
}

/// Whether a session's stored assignment matches one target. A removed epic
/// matches nothing (as the goal queries).
fn hits(
    store: &Store,
    live_epics: &mut HashMap<String, bool>,
    s: &Session,
    t: &Target,
) -> Result<bool, Error> {
    Ok(match t.kind {
        TargetKind::Project => s.project_id.as_deref() == Some(t.id.as_str()),
        TargetKind::Routine => s.item_id.as_deref() == Some(t.id.as_str()),
        TargetKind::Epic => {
            if s.epic_id.as_deref() != Some(t.id.as_str()) {
                false
            } else if let Some(live) = live_epics.get(&t.id) {
                *live
            } else {
                let live = store.epic(&t.id)?.is_some_and(|e| e.deleted_at.is_none());
                live_epics.insert(t.id.clone(), live);
                live
            }
        }
    })
}

/// Any include target (all work without one) and no exclude target.
fn in_scope(
    store: &Store,
    live_epics: &mut HashMap<String, bool>,
    s: &Session,
    scope: &Scope,
) -> Result<bool, Error> {
    let mut included = scope.include.is_empty();
    for t in &scope.include {
        if hits(store, live_epics, s, t)? {
            included = true;
            break;
        }
    }
    if !included {
        return Ok(false);
    }
    for t in &scope.exclude {
        if hits(store, live_epics, s, t)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The session counts toward some goal live on its day (with the scope of
/// that goal's period).
fn counted(
    store: &Store,
    live_epics: &mut HashMap<String, bool>,
    goals: &[Goal],
    s: &Session,
) -> Result<bool, Error> {
    let day = s.block.day;
    for g in goals {
        if g.starts_on > day || g.ends_on.is_some_and(|end| end < day) {
            continue;
        }
        let scope = g.scope_at(g.period.bounds(day)?.0);
        if in_scope(store, live_epics, s, &scope)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn bounds(
    from: NaiveDate,
    to: NaiveDate,
    interval: Interval,
) -> Result<Vec<(NaiveDate, NaiveDate)>, Error> {
    let mut out = Vec::new();
    let mut a = from;
    while a <= to {
        let b = match interval {
            Interval::Day => a,
            Interval::Week => Period::Week.bounds(a)?.1.min(to),
        };
        out.push((a, b));
        match b.succ_opt() {
            Some(next) => a = next,
            None => break,
        }
    }
    Ok(out)
}

fn days_in(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days() + 1
}

/// Floor and standard lines from the goal periods overlapping `a..=b`.
fn lines(goals: &[GoalPeriods], a: NaiveDate, b: NaiveDate) -> (Option<f64>, Option<f64>) {
    let (mut floor, mut target, mut any) = (0.0, 0.0, false);
    for g in goals {
        if g.goal.goal.metric_id.is_some() || g.goal.goal.direction != Direction::AtLeast {
            continue;
        }
        for p in &g.periods {
            let (pa, pb) = (p.progress.from, p.progress.to);
            let shared = days_in(pa.max(a), pb.min(b));
            if shared <= 0 {
                continue;
            }
            let share = shared as f64 / days_in(pa, pb) as f64;
            target += p.target * share;
            floor += p.floor.unwrap_or(p.target) * share;
            any = true;
        }
    }
    let round = |v: f64| (v * 10.).round() / 10.;
    if any {
        (Some(round(floor)), Some(round(target)))
    } else {
        (None, None)
    }
}

/// A week's colour: its week goals' worst state, else the most frequent
/// colour of its scored days (a tie takes the worse).
fn week_colour(
    goals: &[GoalPeriods],
    a: NaiveDate,
    b: NaiveDate,
    counts: &ColourCounts,
) -> (Option<Colour>, bool) {
    let states: Vec<State> = goals
        .iter()
        .filter(|g| g.goal.goal.period == Period::Week)
        .flat_map(|g| g.periods.iter())
        .filter(|p| p.progress.from <= b && p.progress.to >= a)
        .map(|p| p.progress.state)
        .collect();
    let (colour, over) = day_colour(states);
    if colour.is_some() {
        return (colour, over);
    }
    let ranked = [
        (counts.red, Colour::Red),
        (counts.yellow, Colour::Yellow),
        (counts.green, Colour::Green),
    ];
    let most = ranked.iter().map(|(n, _)| *n).max().unwrap_or(0);
    if most == 0 {
        return (None, false);
    }
    (
        ranked.iter().find(|(n, _)| *n == most).map(|(_, c)| *c),
        false,
    )
}

pub fn series(
    store: &Store,
    config: &Config,
    horizon_id: &str,
    range: Range,
    interval: Interval,
    today: NaiveDate,
) -> Result<Series, Error> {
    range.check()?;
    let (from, to) = (range.from, range.to);
    store.read_snapshot(|store| {
        let h = horizon::find(store, horizon_id)?;
        let last = to.min(today);
        let goals = if from <= last {
            periods_between(store, Some(&h.id), from, to, today)?
        } else {
            Vec::new()
        };
        let own: Vec<Goal> = if from <= last {
            store
                .goals_between(from, last)?
                .into_iter()
                .filter(|g| g.horizon_id == h.id)
                .collect()
        } else {
            Vec::new()
        };
        let filter = Filter::default();
        let scope = report_scope(store, &range, &filter)?;
        let mut by_day = BTreeMap::<NaiveDate, i64>::new();
        let mut hours = [0_i64; 24];
        let mut offsets = HashMap::<NaiveDate, i32>::new();
        let mut live_epics = HashMap::new();
        for row in store.report_sessions(&scope, None)? {
            let s = &row.session;
            if !counted(store, &mut live_epics, &own, s)? {
                continue;
            }
            let minutes = s.minutes.unwrap_or(0);
            *by_day.entry(s.block.day).or_default() += minutes;
            if let Some(start) = s.started_at {
                let day = s.block.day;
                let offset = match offsets.get(&day) {
                    Some(offset) => *offset,
                    None => {
                        let offset =
                            crate::day::historical_clock(store, config, day)?.offset_seconds;
                        offsets.insert(day, offset);
                        offset
                    }
                };
                let hour = (start + Duration::seconds(i64::from(offset))).hour();
                hours[hour as usize] += minutes;
            }
        }
        let colours = if from <= last {
            own_colours(store, &h, from, last)?
        } else {
            BTreeMap::new()
        };
        let mut periods = Vec::new();
        for (a, b) in bounds(from, to, interval)? {
            let minutes = by_day.range(a..=b).map(|(_, m)| m).sum();
            let mut counts = ColourCounts::default();
            for (colour, over) in colours.range(a..=b).map(|(_, v)| v) {
                counts.add(*colour, *over);
            }
            let (colour, over) = if a > today {
                (None, false)
            } else {
                match interval {
                    Interval::Day => colours.get(&a).copied().unwrap_or_default(),
                    Interval::Week => week_colour(&goals, a, b, &counts),
                }
            };
            let (floor, target) = lines(&goals, a, b);
            periods.push(SeriesPeriod {
                from: a,
                to: b,
                minutes,
                colour,
                over,
                colours: counts,
                floor,
                target,
            });
        }
        Ok(Series {
            minutes: periods.iter().map(|p| p.minutes).sum(),
            days: colours
                .iter()
                .map(|(date, (colour, over))| WeekDay {
                    date: *date,
                    colour: *colour,
                    over: *over,
                })
                .collect(),
            goals,
            by_hour: (0..24)
                .map(|hour| HourMinutes {
                    hour,
                    minutes: hours[hour as usize],
                })
                .collect(),
            tests: horizon_tests(store, &h, from, last, today)?,
            checkpoints: checkpoint_views(store, &h, today)?,
            horizon: horizon::horizon_view(store, h, today)?,
            from,
            to,
            interval,
            periods,
        })
    })
}
