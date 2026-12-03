//! `report.horizons` (the Reports page: one card per horizon) and
//! `report.series` (one horizon's charts over a range). Minutes read the same
//! finished live sessions as `stats.table`; a session counts toward the
//! horizon when it counts toward any of its goals (the union of their
//! Counts / Except lists), once. A range may span a whole long horizon
//! (up to [`MAX_SERIES_DAYS`]); sessions are read in `stats` windows.
use super::{ColourCounts, WeekDay, periods::horizon_tests};
use crate::{
    Store,
    config::Config,
    goals::{GoalPeriods, periods_between},
    horizon::{self, CheckpointView, Coverage, HorizonView, checkpoint_views},
    stats::{Filter, MAX_DAYS, Range, report_scope},
};
use chrono::{Duration, NaiveDate, Timelike};
use salah_domain::{
    error::Error,
    goal::{Direction, Goal, Period, Scope, State, Target, TargetKind},
    horizon::{Colour, Horizon, OutcomeTest, day_colour},
    range::{Bucket, BucketPoint, buckets, goal_points, resolve},
    tracking::Session,
    tracking::{ItemRef, ProjectRef},
};
use serde::Serialize;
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

/// The longest `report.series` range: a century, so a long horizon's All
/// fits in one request.
pub const MAX_SERIES_DAYS: i64 = 36_600;

pub use salah_domain::range::{Interval, RangeKind, ResolvedRange, ShowBy};

/// One counted session of a single-day series (the Day view's list).
#[derive(Clone, Debug, Serialize)]
pub struct SeriesSession {
    pub id: String,
    pub started_at: Option<chrono::DateTime<chrono::Utc>>,
    pub ended_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Local start `HH:MM`; null for a log without a start time.
    pub start: Option<String>,
    pub minutes: i64,
    pub project: Option<ProjectRef>,
    pub epic_name: Option<String>,
    pub item: Option<ItemRef>,
    pub note: Option<String>,
}

/// One bar: the horizon's minutes in the period, its colour and the summed
/// floor and standard of its minutes goals.
#[derive(Clone, Debug, Serialize)]
pub struct SeriesPeriod {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// "Thu 3 Dec", "30 Nov–6 Dec", "Dec 2026".
    pub label: String,
    /// The range clips it: a week of fewer than 7 days, a month without all
    /// its days.
    pub partial: bool,
    /// Minutes of the sessions that count toward any of its goals; null for
    /// a period starting after today.
    pub minutes: Option<i64>,
    /// A day: the horizon's day colour. A week (month): the worst state of
    /// its week (month) goals in it, else the most frequent colour of its
    /// scored days (a tie takes the worse). Null in the future or with
    /// nothing scored.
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

/// One goal's chart points (`range::goal_points`) with its Counts text.
#[derive(Clone, Debug, Serialize)]
pub struct GoalBuckets {
    pub goal_id: String,
    pub label: String,
    pub points: Vec<BucketPoint>,
}

/// `report.series`.
#[derive(Clone, Debug, Serialize)]
pub struct Series {
    pub horizon: HorizonView,
    /// The resolved range of a `range` request; null for a raw from / to.
    pub range: Option<ResolvedRange>,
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
    /// Each goal of `goals` scored per bucket of `periods`.
    pub goal_buckets: Vec<GoalBuckets>,
    /// Minutes by local start hour (0–23) of the counted timed sessions, as
    /// `insights.get.by_hour`; logged sessions without a start are left out.
    pub by_hour: Vec<HourMinutes>,
    /// Outcome tests on the horizon's projects in the range through today.
    pub tests: Vec<OutcomeTest>,
    /// The horizon's whole checkpoint timeline (as `report.horizon`).
    pub checkpoints: Vec<CheckpointView>,
    /// A single-day range: the counted sessions of that day by start (logs
    /// without a start last); empty for a longer range.
    pub sessions: Vec<SeriesSession>,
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
    if scope.none {
        return Ok(false);
    }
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

fn days_in(from: NaiveDate, to: NaiveDate) -> i64 {
    (to - from).num_days() + 1
}

/// The days a goal (of horizon `h`) is live in `from..=to`.
fn live_days(h: &Horizon, g: &Goal, from: NaiveDate, to: NaiveDate) -> Result<i64, Error> {
    let first = from.max(g.starts_on).max(h.start_day);
    let mut last = to;
    for end in [g.ends_on, h.ended_on, h.last_day()?].into_iter().flatten() {
        last = last.min(end);
    }
    Ok(if first > last {
        0
    } else {
        days_in(first, last)
    })
}

/// Floor and standard lines of the bar `a..=b`: each scored goal period
/// overlapping it, and each goal period after today at the goal's current
/// tiers over its live days, prorated by the days it shares with the bar.
fn lines(
    goals: &[GoalPeriods],
    h: &Horizon,
    a: NaiveDate,
    b: NaiveDate,
    today: NaiveDate,
) -> Result<(Option<f64>, Option<f64>), Error> {
    let (mut floor, mut target, mut any) = (0.0, 0.0, false);
    for g in goals {
        let goal = &g.goal.goal;
        if goal.metric_id.is_some() || goal.direction != Direction::AtLeast {
            continue;
        }
        // Periods not scored yet (after today) at the current tiers.
        let mut day = a;
        while day <= b {
            let (pa, pb) = goal.period.bounds(day)?;
            if pa > today {
                let live = live_days(h, goal, pa.max(a), pb.min(b))?;
                if live > 0 {
                    let share = live as f64 / days_in(pa, pb) as f64;
                    target += g.goal.target * share;
                    floor += g.goal.floor.unwrap_or(g.goal.target) * share;
                    any = true;
                }
            }
            match pb.succ_opt() {
                Some(next) => day = next,
                None => break,
            }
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
    Ok(if any {
        (Some(round(floor)), Some(round(target)))
    } else {
        (None, None)
    })
}

/// A week's (month's) colour: its week (month) goals' worst state, else the
/// most frequent colour of its scored days (a tie takes the worse).
fn period_colour(
    goals: &[GoalPeriods],
    period: Period,
    a: NaiveDate,
    b: NaiveDate,
    counts: &ColourCounts,
) -> (Option<Colour>, bool) {
    let states: Vec<State> = goals
        .iter()
        .filter(|g| g.goal.goal.period == period)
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

/// The counted sessions of one horizon over `from..=last`: minutes by day,
/// by local start hour, and (with `list`) the sessions themselves.
pub(crate) struct Tally {
    pub by_day: BTreeMap<NaiveDate, i64>,
    pub hours: [i64; 24],
    pub sessions: Vec<SeriesSession>,
}

pub(crate) fn tally(
    store: &Store,
    config: &Config,
    horizon_id: &str,
    from: NaiveDate,
    last: NaiveDate,
    list: bool,
) -> Result<Tally, Error> {
    let own: Vec<Goal> = if from <= last {
        store
            .goals_between(from, last)?
            .into_iter()
            .filter(|g| g.horizon_id == horizon_id)
            .collect()
    } else {
        Vec::new()
    };
    let filter = Filter::default();
    let mut by_day = BTreeMap::<NaiveDate, i64>::new();
    let mut hours = [0_i64; 24];
    let mut offsets = HashMap::<NaiveDate, i32>::new();
    let mut live_epics = HashMap::new();
    let mut listed = Vec::new();
    // Sessions in `stats`-sized windows (only through today: nothing later
    // is finished).
    let mut window = from;
    while window <= last {
        let end = (window + Duration::days(MAX_DAYS - 1)).min(last);
        let chunk = Range {
            from: window,
            to: end,
        };
        let scope = report_scope(store, &chunk, &filter)?;
        for row in store.report_sessions(&scope, None)? {
            let s = &row.session;
            if !counted(store, &mut live_epics, &own, s)? {
                continue;
            }
            let minutes = s.minutes.unwrap_or(0);
            *by_day.entry(s.block.day).or_default() += minutes;
            let mut start_text = None;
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
                let local = start + Duration::seconds(i64::from(offset));
                hours[local.hour() as usize] += minutes;
                start_text = Some(local.format("%H:%M").to_string());
            }
            if list {
                listed.push(SeriesSession {
                    id: s.id.clone(),
                    started_at: s.started_at,
                    ended_at: s.ended_at,
                    start: start_text,
                    minutes,
                    project: row.project.clone(),
                    epic_name: row.epic_name.clone(),
                    item: row.item.clone(),
                    note: s.note.clone(),
                });
            }
        }
        match end.succ_opt() {
            Some(next) => window = next,
            None => break,
        }
    }
    listed.sort_by(|a, b| {
        (a.started_at.is_none(), a.started_at, &a.id).cmp(&(
            b.started_at.is_none(),
            b.started_at,
            &b.id,
        ))
    });
    Ok(Tally {
        by_day,
        hours,
        sessions: listed,
    })
}

/// 24 rows of minutes by local start hour.
pub(crate) fn hour_rows(hours: &[i64; 24]) -> Vec<HourMinutes> {
    (0..24)
        .map(|hour| HourMinutes {
            hour,
            minutes: hours[hour as usize],
        })
        .collect()
}

pub fn series(
    store: &Store,
    config: &Config,
    horizon_id: &str,
    range: Range,
    interval: Interval,
    today: NaiveDate,
) -> Result<Series, Error> {
    if range.to < range.from {
        return Err(Error::validation("to", "the range ends before it starts"));
    }
    if (range.to - range.from).num_days() >= MAX_SERIES_DAYS {
        return Err(Error::validation(
            "from",
            format!("a range covers at most {MAX_SERIES_DAYS} days"),
        ));
    }
    store.read_snapshot(|store| {
        let h = horizon::find(store, horizon_id)?;
        read(
            store, config, h, range.from, range.to, interval, None, today,
        )
    })
}

/// What a `range` request asks for: its kind, anchor day, custom days and
/// Show by.
#[derive(Clone, Copy, Debug)]
pub struct RangeRequest {
    pub kind: RangeKind,
    pub anchor: Option<NaiveDate>,
    pub custom: Option<(NaiveDate, NaiveDate)>,
    pub show_by: Option<ShowBy>,
}

/// `report.series` for a range kind at an anchor: resolved by
/// `range::resolve` (clipped to the horizon and today), split by its Show by.
pub fn series_range(
    store: &Store,
    config: &Config,
    horizon_id: &str,
    request: RangeRequest,
    today: NaiveDate,
) -> Result<Series, Error> {
    store.read_snapshot(|store| {
        let h = horizon::find(store, horizon_id)?;
        let range = resolve(
            &h,
            request.kind,
            request.anchor,
            request.custom,
            request.show_by,
            today,
        )?;
        let (from, to, interval) = (range.from, range.to, range.show_by.interval());
        read(store, config, h, from, to, interval, Some(range), today)
    })
}

#[allow(clippy::too_many_arguments)]
fn read(
    store: &Store,
    config: &Config,
    h: Horizon,
    from: NaiveDate,
    to: NaiveDate,
    interval: Interval,
    range: Option<ResolvedRange>,
    today: NaiveDate,
) -> Result<Series, Error> {
    let last = to.min(today);
    let goals = if from <= last {
        periods_between(store, Some(&h.id), from, to, today)?
    } else {
        Vec::new()
    };
    let Tally {
        by_day,
        hours,
        sessions: listed,
    } = tally(store, config, &h.id, from, last, from == to)?;
    let colours = if from <= last {
        own_colours(store, &h, from, last)?
    } else {
        BTreeMap::new()
    };
    // A range wholly after today: its ticks still read the goals live
    // in it, at their current tiers.
    let ahead = if from > last {
        let mut out = Vec::new();
        for g in store.goals_between(from, to)? {
            if g.horizon_id == h.id {
                out.push(GoalPeriods {
                    goal: crate::goals::view(store, g, today)?,
                    periods: Vec::new(),
                    counts: Default::default(),
                });
            }
        }
        out
    } else {
        Vec::new()
    };
    let ticks = if from > last { &ahead } else { &goals };
    let buckets = buckets(from, to, interval)?;
    let mut periods = Vec::new();
    for Bucket {
        from: a,
        to: b,
        label,
        partial,
    } in buckets.iter().cloned()
    {
        let minutes = (a <= today).then(|| by_day.range(a..=b).map(|(_, m)| m).sum());
        let mut counts = ColourCounts::default();
        for (colour, over) in colours.range(a..=b).map(|(_, v)| v) {
            counts.add(*colour, *over);
        }
        let (colour, over) = if a > today {
            (None, false)
        } else {
            match interval {
                Interval::Day => colours.get(&a).copied().unwrap_or_default(),
                Interval::Week | Interval::Month => {
                    period_colour(&goals, interval.period(), a, b, &counts)
                }
            }
        };
        let (floor, target) = lines(ticks, &h, a, b, today)?;
        periods.push(SeriesPeriod {
            from: a,
            to: b,
            label,
            partial,
            minutes,
            colour,
            over,
            colours: counts,
            floor,
            target,
        });
    }
    let goal_buckets = ticks
        .iter()
        .map(|g| GoalBuckets {
            goal_id: g.goal.goal.id.clone(),
            label: g.goal.counts_text.clone(),
            points: goal_points(&g.goal.goal, &g.periods, &buckets, interval, today),
        })
        .collect();
    Ok(Series {
        range,
        goal_buckets,
        minutes: periods.iter().filter_map(|p| p.minutes).sum(),
        days: colours
            .iter()
            .map(|(date, (colour, over))| WeekDay {
                date: *date,
                colour: *colour,
                over: *over,
            })
            .collect(),
        goals,
        by_hour: hour_rows(&hours),
        tests: horizon_tests(store, &h, from, last, today)?,
        checkpoints: checkpoint_views(store, &h, today)?,
        horizon: horizon::horizon_view(store, h, today)?,
        from,
        to,
        interval,
        periods,
        sessions: listed,
    })
}
