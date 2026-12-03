//! Day, Monday-first week and calendar-month goals with floor / target /
//! ceiling tiers. Each period's value and state are computed on read.
use crate::{
    Store, WriteTx,
    guard::{ensure_version, not_found},
    stats,
};
use chrono::{DateTime, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    goal::{
        Direction, Goal, GoalPause, GoalView, HistoryRow, Kind, Period, Progress, Scope, ScopeRow,
        State, Target, TargetKind, Tier, tier_for,
    },
    item::Repeat,
    runtime::IdGenerator,
    tracking::{Item, Rollup},
};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// The standards of a goal's period. `floor` only for `at_least` goals.
#[derive(Clone, Copy, Debug)]
pub struct Tiers {
    pub floor: Option<f64>,
    pub target: f64,
    pub ceiling: Option<f64>,
}

impl Tiers {
    fn from(self, day: NaiveDate) -> Tier {
        Tier {
            from_day: day,
            floor: self.floor,
            target: self.target,
            ceiling: self.ceiling,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NewGoal {
    /// The horizon that contains the goal: live and not ended.
    pub horizon_id: String,
    pub kind: Option<Kind>,
    /// Projects, epics and routines the goal counts. `Some(vec![])` is all
    /// work; `None` (without `all_work`) counts the horizon's projects.
    pub include: Option<Vec<Target>>,
    /// Count all work (minus `exclude`).
    pub all_work: bool,
    /// Targets left out. `None` on an all-work goal is prefilled with the
    /// projects excluded from all work; `Some(vec![])` is truly all work.
    pub exclude: Option<Vec<Target>>,
    pub period: Period,
    pub metric_id: Option<String>,
    pub direction: Direction,
    pub tiers: Tiers,
}

/// Parse an external calendar date without chrono's abbreviated month/day or extended years.
pub fn parse_day(field: &'static str, s: &str) -> Result<NaiveDate, Error> {
    s.parse::<NaiveDate>()
        .ok()
        .filter(|d| s.len() == 10 && d.to_string() == s)
        .ok_or_else(|| Error::validation(field, "use a valid YYYY-MM-DD date"))
}

/// Compare the weighted numerator to target × weight before rounding the
/// quotient. Keep the low-order terms of both the products and their sum.
/// All metric samples and weights are finite and nonnegative.
fn weighted_progress(samples: &[(f64, f64)], target: f64) -> (f64, std::cmp::Ordering) {
    let weight: f64 = samples.iter().map(|(_, w)| w).sum();
    let largest = samples.iter().map(|(v, _)| *v).fold(0., f64::max);
    // Scale the weights by an exact power of two only if the numerator
    // might overflow. The mean of even the largest finite counts is finite.
    let divisor = if largest >= (f64::MAX / 2.) / weight {
        2.0_f64.powi(weight.log2().ceil() as i32 + 1)
    } else {
        1.
    };
    let weight = weight / divisor;
    let mut sum = 0.;
    let mut correction = 0.;
    for &(v, w) in samples {
        let w = w / divisor;
        let product = v * w;
        let next = sum + product;
        // Neumaier summation also handles a term larger than the partial sum.
        correction += if sum >= product {
            (sum - next) + product
        } else {
            (product - next) + sum
        };
        correction += v.mul_add(w, -product);
        sum = next;
    }
    let threshold = target * weight;
    let ordering = if threshold.is_infinite() {
        std::cmp::Ordering::Less
    } else {
        let residual = (sum - threshold) + (correction - target.mul_add(weight, -threshold));
        residual
            .partial_cmp(&0.)
            .expect("finite weighted difference")
    };
    let value = if ordering.is_eq() {
        target
    } else {
        ((sum + correction) / weight).min(largest)
    };
    (value, ordering)
}

fn progress(
    goal: &Goal,
    tier: &Tier,
    from: NaiveDate,
    to: NaiveDate,
    rollup: Rollup,
    samples: &[(f64, f64)],
) -> Progress {
    let (value, state) = if rollup == Rollup::Avg && !samples.is_empty() {
        let value = weighted_progress(samples, tier.target).0;
        let state = tier.state(goal.direction, |threshold| {
            Some(weighted_progress(samples, threshold).1)
        });
        (Some(value), state)
    } else {
        let value = stats::aggregate(rollup, samples.iter().copied())
            .or_else(|| goal.metric_id.is_none().then_some(0.));
        let state = tier.state(goal.direction, |threshold| {
            value.and_then(|v| v.partial_cmp(&threshold))
        });
        (value, state)
    };
    // A sum past the finite range has no value to score.
    let overflow = value.is_some_and(|v| !v.is_finite());
    Progress {
        from,
        to,
        value: value.filter(|v| v.is_finite()),
        state: if overflow { State::None } else { state },
        error: overflow.then_some("sum_overflow"),
    }
}

/// Which days a routine's day goal scores: the days the routine (as it stood
/// on each day) is scheduled. Other goals score every period.
struct Schedule {
    history: Vec<(NaiveDate, Item)>,
    current: Option<Item>,
}

impl Schedule {
    fn load(store: &Store, id: &str) -> Result<Self, Error> {
        Ok(Self {
            history: store.item_history(id)?,
            current: store.item(id)?,
        })
    }

    fn scheduled(&self, day: NaiveDate) -> bool {
        self.history
            .iter()
            .find(|(until, _)| *until > day)
            .map(|(_, item)| item)
            .or(self.current.as_ref())
            .is_some_and(|item| item.repeat != Repeat::None && item.recurs_on(day))
    }
}

/// The days in `from..=to` on which every included project is paused (a
/// goal is paused only when all of them are); all-work goals never pause.
fn scope_pauses(
    store: &Store,
    scope: &Scope,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<GoalPause>, Error> {
    let mut acc: Option<Vec<GoalPause>> = None;
    for target in &scope.include {
        let spans = store.goal_pauses(target, from, to)?;
        let next = match acc {
            None => spans,
            Some(prev) => {
                let mut both = Vec::new();
                for a in &prev {
                    for b in &spans {
                        let (lo, hi) = (a.from.max(b.from), a.to.min(b.to));
                        if lo <= hi {
                            both.push(GoalPause {
                                from: lo,
                                to: hi,
                                project: a.project.clone(),
                            });
                        }
                    }
                }
                both
            }
        };
        if next.is_empty() {
            return Ok(next);
        }
        acc = Some(next);
    }
    Ok(acc.unwrap_or_default())
}

/// The scope segments of `from..=through`: each start, end and its scope.
fn segments(g: &Goal, from: NaiveDate, through: NaiveDate) -> Vec<(NaiveDate, NaiveDate, Scope)> {
    let mut starts = vec![from];
    starts.extend(
        g.scopes
            .iter()
            .map(|r| r.from_day)
            .filter(|d| *d > from && *d <= through),
    );
    starts
        .iter()
        .enumerate()
        .map(|(i, start)| {
            let end = starts
                .get(i + 1)
                .and_then(|next| next.pred_opt())
                .unwrap_or(through);
            (*start, end, g.scope_at(*start))
        })
        .collect()
}

/// A period row and whether the goal scores it (a routine's day goal scores
/// only the routine's scheduled days).
struct Row {
    scored: bool,
    row: HistoryRow,
}

/// One read per goal for the full range, including empty periods.
fn periods(store: &Store, g: &Goal, first: NaiveDate, last: NaiveDate) -> Result<Vec<Row>, Error> {
    let mut from = g.period.bounds(first)?.0.max(g.starts_on);
    let through = g
        .period
        .bounds(last)?
        .1
        .min(g.ends_on.unwrap_or(NaiveDate::MAX));
    if from > through {
        return Ok(vec![]);
    }
    let rollup = match &g.metric_id {
        None => Rollup::Sum,
        Some(id) => {
            store
                .metric(id)?
                .ok_or_else(|| not_found("metric", id))?
                .rollup
        }
    };
    let mut groups = BTreeMap::<NaiveDate, Vec<(f64, f64)>>::new();
    let mut pauses = Vec::new();
    for (start, end, scope) in segments(g, from, through) {
        for (day, value, weight) in store.goal_samples(g, &scope, start, end)? {
            groups
                .entry(g.period.bounds(day)?.0)
                .or_default()
                .push((value, weight));
        }
        pauses.extend(scope_pauses(store, &scope, start, end)?);
    }
    if rollup == Rollup::Avg {
        // Compare weighted numerators in the same sample order across query plans.
        for samples in groups.values_mut() {
            samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        }
    }
    let mut schedules = HashMap::<String, Schedule>::new();
    let mut rows = Vec::new();
    loop {
        let to = g.period.bounds(from)?.1;
        let tier = tier_for(&g.tiers, from)
            .ok_or_else(|| Error::Storage(format!("goal {} has no tier", g.id)))?;
        let scope = g.scope_at(from);
        let paused_project = pauses
            .iter()
            .find(|p| p.from <= to && p.to >= from)
            .map(|p| p.project.clone());
        let scored = match scope.routine().filter(|_| g.period == Period::Day) {
            Some(id) => {
                if !schedules.contains_key(id) {
                    schedules.insert(id.to_owned(), Schedule::load(store, id)?);
                }
                schedules[id].scheduled(from)
            }
            None => true,
        };
        let mut progress = progress(
            g,
            tier,
            from,
            to,
            rollup,
            groups.get(&from).map(Vec::as_slice).unwrap_or_default(),
        );
        if paused_project.is_some() {
            progress.state = State::Paused;
        }
        rows.push(Row {
            scored,
            row: HistoryRow {
                paused_project,
                scope_set: scope,
                scope: None,
                counts_text: None,
                progress,
                floor: tier.floor,
                target: tier.target,
                ceiling: tier.ceiling,
            },
        });
        if to >= through {
            break;
        }
        from = to
            .succ_opt()
            .ok_or_else(|| Error::validation("to", "date out of range"))?;
    }
    Ok(rows)
}

/// The state of each scored day of a day goal in `from..=to` (within its
/// span). A routine's goal on a day the routine is not scheduled reads `none`.
pub(crate) fn day_states(
    store: &Store,
    g: &Goal,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<(NaiveDate, State)>, Error> {
    let from = from.max(g.starts_on);
    let to = to.min(g.ends_on.unwrap_or(to));
    if g.period != Period::Day || from > to {
        return Ok(vec![]);
    }
    Ok(periods(store, g, from, to)?
        .into_iter()
        .map(|Row { scored, row }| {
            let state = match row.progress.state {
                State::Paused => State::Paused,
                _ if !scored => State::None,
                state => state,
            };
            (row.progress.from, state)
        })
        .collect())
}

fn goal_view(store: &Store, g: Goal, mut row: HistoryRow) -> Result<GoalView, Error> {
    let scope = std::mem::take(&mut row.scope_set);
    let single = |kind| {
        scope
            .single()
            .filter(|t| t.kind == kind)
            .map(|t| t.id.clone())
    };
    let view = store.goal_scope_view(&scope)?;
    let labels: Vec<&str> = view.include.iter().map(|t| t.label.as_str()).collect();
    let scope_label = (!labels.is_empty()).then(|| labels.join(" + "));
    let horizon_name = store
        .horizon(&g.horizon_id)?
        .map(|h| h.name)
        .unwrap_or_default();
    let tier = Tier {
        from_day: row.progress.from,
        floor: row.floor,
        target: row.target,
        ceiling: row.ceiling,
    };
    Ok(GoalView {
        progress_fraction: tier.fraction(g.direction, row.progress.value),
        horizon_name,
        paused: row.paused_project.is_some(),
        paused_project: row.paused_project,
        project_id: single(TargetKind::Project),
        epic_id: single(TargetKind::Epic),
        item_id: single(TargetKind::Routine),
        floor: row.floor,
        target: row.target,
        ceiling: row.ceiling,
        scope_label,
        counts_text: view.counts_text(g.current_scope().none),
        scope: view,
        needs_counts: g.current_scope().none,
        goal: g,
        progress: row.progress,
    })
}

/// History rows carry their scope only where it differs from the goal's
/// current scope.
fn mark_scope(store: &Store, g: &Goal, rows: &mut [HistoryRow]) -> Result<(), Error> {
    let current = g.current_scope();
    for row in rows {
        if row.scope_set != current {
            row.scope = Some(store.goal_scope_view(&row.scope_set)?);
        }
    }
    Ok(())
}

/// Day, week and month periods inside `from..=to` that reached their
/// standard (`green` or `over`), for the weekly review.
pub(crate) fn reached_between(
    store: &Store,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<GoalView>, Error> {
    let mut reached = Vec::new();
    if from > to {
        return Ok(reached);
    }
    for g in store.goals_between(from, to)? {
        for Row { scored, row } in periods(store, &g, from, to)? {
            if scored && row.progress.state.reached() {
                reached.push(goal_view(store, g.clone(), row)?);
            }
        }
    }
    Ok(reached)
}

/// How many scored periods ended in each state.
#[derive(Clone, Debug, Default, Serialize)]
pub struct StateCounts {
    pub red: u32,
    pub yellow: u32,
    pub green: u32,
    pub over: u32,
    pub none: u32,
    pub paused: u32,
}

impl StateCounts {
    pub fn add(&mut self, state: State) {
        *match state {
            State::Red => &mut self.red,
            State::Yellow => &mut self.yellow,
            State::Green => &mut self.green,
            State::Over => &mut self.over,
            State::None => &mut self.none,
            State::Paused => &mut self.paused,
        } += 1;
    }
}

/// A goal over a range: its view at the range's last scored day, every
/// scored period overlapping the range (through `last`) and their states.
#[derive(Clone, Debug, Serialize)]
pub struct GoalPeriods {
    #[serde(flatten)]
    pub goal: GoalView,
    pub periods: Vec<HistoryRow>,
    pub counts: StateCounts,
}

/// Every goal live in `from..=to` (of one horizon with `horizon`) with its
/// periods there through `last` (today, or `to` for a closed range), in
/// position order.
pub(crate) fn periods_between(
    store: &Store,
    horizon: Option<&str>,
    from: NaiveDate,
    to: NaiveDate,
    last: NaiveDate,
) -> Result<Vec<GoalPeriods>, Error> {
    let last = last.min(to);
    let mut out = Vec::new();
    if from > last {
        return Ok(out);
    }
    for g in store.goals_between(from, last)? {
        if horizon.is_some_and(|h| h != g.horizon_id) {
            continue;
        }
        let mut counts = StateCounts::default();
        let mut periods: Vec<HistoryRow> = periods(store, &g, from, last)?
            .into_iter()
            .filter(|r| r.scored)
            .map(|r| r.row)
            .collect();
        mark_scope(store, &g, &mut periods)?;
        for p in &periods {
            counts.add(p.progress.state);
        }
        out.push(GoalPeriods {
            goal: view(store, g, last)?,
            periods,
            counts,
        });
    }
    Ok(out)
}

/// The goal with the period containing `at` (clamped to its own span). A
/// routine's day goal on a day the routine is not scheduled reads `none`.
pub fn view(store: &Store, g: Goal, at: NaiveDate) -> Result<GoalView, Error> {
    let at = at.min(g.ends_on.unwrap_or(at)).max(g.starts_on);
    let Row { scored, mut row } = periods(store, &g, at, at)?
        .pop()
        .ok_or_else(|| Error::Storage("goal has no valid period".into()))?;
    if !scored && row.progress.state != State::Paused {
        row.progress.state = State::None;
    }
    goal_view(store, g, row)
}

pub fn list(
    store: &Store,
    config: &crate::config::Config,
    at: NaiveDate,
    include_ended: bool,
) -> Result<Vec<GoalView>, Error> {
    store.read_snapshot(|store| {
        let mut goals = store.goals_at(at, include_ended)?;
        if !include_ended && goals.iter().any(|g| g.ends_on.is_some()) {
            // An ended goal's last update is its closing instant.
            // A close exactly at Sleep belongs to the next tracking day.
            let sleep = crate::day::historical_clock(store, config, at)?.sleep_at;
            goals.retain(|g| g.ends_on.is_none() || g.updated_at >= sleep);
        }
        goals.into_iter().map(|g| view(store, g, at)).collect()
    })
}

/// Each scored period of the goal within `from..=to`, up to today's period,
/// with the tier that period had.
pub fn history(
    store: &Store,
    id: &str,
    from: NaiveDate,
    to: NaiveDate,
    today: NaiveDate,
) -> Result<Vec<HistoryRow>, Error> {
    if from > to {
        return Err(Error::validation("to", "range ends before its start"));
    }
    if (to - from).num_days() >= stats::MAX_DAYS {
        return Err(Error::validation(
            "to",
            format!("a range covers at most {} days", stats::MAX_DAYS),
        ));
    }
    store.read_snapshot(|store| {
        let goal = store
            .goal(id)?
            .filter(|g| g.deleted_at.is_none())
            .ok_or_else(|| not_found("goal", id))?;
        let first = from.max(goal.starts_on);
        let last = to.min(today).min(goal.ends_on.unwrap_or(to));
        if first > last {
            return Ok(vec![]);
        }
        let mut rows: Vec<HistoryRow> = periods(store, &goal, first, last)?
            .into_iter()
            .filter(|r| r.scored)
            .map(|r| r.row)
            .collect();
        mark_scope(store, &goal, &mut rows)?;
        let mut last: Option<(Scope, String)> = None;
        for row in &mut rows {
            let text = match &last {
                Some((scope, text)) if *scope == row.scope_set => text.clone(),
                _ => {
                    let view = store.goal_scope_view(&row.scope_set)?;
                    let text = view.counts_text(row.scope_set.none);
                    last = Some((row.scope_set.clone(), text.clone()));
                    text
                }
            };
            row.counts_text = Some(text);
        }
        Ok(rows)
    })
}

/// A new goal and, for a routine's day-minutes goal, the routine whose own
/// planned minutes it replaces; the horizon when the goal's Counts added
/// projects to it.
pub struct Added {
    pub goal: GoalView,
    pub routine: Option<Item>,
    pub horizon: Option<salah_domain::horizon::Horizon>,
}

pub fn add(
    tx: &WriteTx<'_>,
    config: &crate::config::Config,
    new: NewGoal,
    now: DateTime<Utc>,
    today: NaiveDate,
    ids: &dyn IdGenerator,
) -> Result<Added, Error> {
    let h = crate::horizon::find(tx, &new.horizon_id)?;
    if h.ended_on.is_some() {
        return Err(Error::validation("horizon_id", "the horizon has ended"));
    }
    let starts_on = new.period.bounds(today)?.0;
    let include = match (new.include, new.all_work) {
        (Some(list), true) if !list.is_empty() => {
            return Err(Error::validation(
                "all_work",
                "give include or all_work, not both",
            ));
        }
        (_, true) => Vec::new(),
        (Some(list), false) => list,
        // Counts default to every project of the horizon.
        (None, false) => {
            let listed: Vec<Target> = crate::horizon::horizon_projects(tx, &h, today)?
                .into_iter()
                .map(|p| Target::project(p.id))
                .collect();
            if listed.is_empty() {
                return Err(Error::validation(
                    "include",
                    "the horizon has no projects: give include or all_work",
                ));
            }
            listed
        }
    };
    let exclude = match new.exclude {
        Some(list) => list,
        None if include.is_empty() => tx.default_goal_excludes()?,
        None => Vec::new(),
    };
    let scope = Scope::new(include, exclude)?;
    let g = Goal {
        id: ids.new_id(),
        horizon_id: h.id.clone(),
        kind: new.kind,
        period: new.period,
        metric_id: new.metric_id,
        direction: new.direction,
        starts_on,
        ends_on: None,
        position: tx.next_goal_position()?,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        version: 1,
        tiers: vec![new.tiers.from(starts_on)],
        scopes: if scope == Scope::default() {
            vec![]
        } else {
            vec![ScopeRow {
                from_day: starts_on,
                scope: scope.clone(),
            }]
        },
    };
    tx.insert_goal(&g)?;
    // A Counts entry outside the horizon brings its project onto it.
    let horizon = crate::horizon::adopt_projects(tx, &h.id, &scope.include, now, today)?;
    let mut routine = None;
    if let Some(id) = scope.routine()
        && g.period == Period::Day
        && g.metric_id.is_none()
    {
        // One number per routine: the goal's target is its planned minutes.
        let mut item = crate::items::find(tx, id)?;
        if item.planned_minutes.is_some() {
            crate::day::freeze_past(tx, config, today)?;
            tx.preserve_item(&item, today)?;
            item.planned_minutes = None;
            item.updated_at = now;
            item.version = tx.put_item(&item)?;
            routine = Some(item);
        }
    }
    Ok(Added {
        goal: view(tx, g, today)?,
        routine,
        horizon,
    })
}

fn active(store: &Store, id: &str, today: NaiveDate, expected: Option<i64>) -> Result<Goal, Error> {
    let g = store
        .goal(id)?
        .filter(|g| g.deleted_at.is_none())
        .ok_or_else(|| not_found("goal", id))?;
    ensure_version("goal", id, g.version, expected)?;
    if g.ends_on.is_some() || today < g.starts_on {
        return Err(Error::validation("id", "goal is outside its active period"));
    }
    Ok(g)
}

/// A goal edit: the full tier and/or full include and exclude lists, each
/// applying from the current period's first day, and/or the kind (`Some(None)`
/// clears it; not historied).
#[derive(Clone, Debug, Default)]
pub struct GoalEdit {
    pub kind: Option<Option<Kind>>,
    pub tiers: Option<Tiers>,
    pub include: Option<Vec<Target>>,
    pub exclude: Option<Vec<Target>>,
}

/// Writes the tier and/or scope of the current period on: rows from the
/// current period's first day (replacing that period's rows), so past periods
/// keep their tiers and scope. A scope that newly counts exactly one routine
/// does not take over its planned minutes (only `goal.add` does).
/// An edited goal and its horizon when new Counts brought projects onto it.
pub struct Edited {
    pub goal: GoalView,
    pub horizon: Option<salah_domain::horizon::Horizon>,
}

pub fn edit(
    tx: &WriteTx<'_>,
    id: &str,
    changes: GoalEdit,
    expected: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Edited, Error> {
    let mut g = active(tx, id, today, expected)?;
    if changes.tiers.is_none()
        && changes.include.is_none()
        && changes.exclude.is_none()
        && changes.kind.is_none()
    {
        return Err(Error::validation(
            "target",
            "give the tiers (target), the include/exclude lists or the kind to change",
        ));
    }
    if let Some(kind) = changes.kind {
        g.kind = kind;
    }
    let start = g.period.bounds(today)?.0.max(g.starts_on);
    let tier = changes.tiers.map(|t| t.from(start));
    let scope = if changes.include.is_some() || changes.exclude.is_some() {
        let current = g.current_scope();
        if current.none && changes.include.is_none() {
            return Err(Error::validation(
                "include",
                "the goal's Counts are empty: give include (an empty list is all work)",
            ));
        }
        let include = changes.include.unwrap_or(current.include);
        let exclude = changes.exclude.unwrap_or(current.exclude);
        Some(ScopeRow {
            from_day: start,
            scope: Scope::new(include, exclude)?,
        })
    } else {
        None
    };
    tx.edit_goal(&g, tier.as_ref(), scope.as_ref(), now)?;
    let horizon = match &scope {
        Some(r) => crate::horizon::adopt_projects(tx, &g.horizon_id, &r.scope.include, now, today)?,
        None => None,
    };
    let g = tx.goal(id)?.ok_or_else(|| not_found("goal", id))?;
    Ok(Edited {
        goal: view(tx, g, today)?,
        horizon,
    })
}

fn close(
    tx: &WriteTx<'_>,
    mut g: Goal,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Goal, Error> {
    let (start, end) = g.period.bounds(today)?;
    g.ends_on = Some(if start <= g.starts_on {
        g.period.bounds(g.starts_on)?.1
    } else {
        start.pred_opt().unwrap_or(end)
    });
    g.updated_at = now;
    g.version = tx.close_goal(&g)?;
    Ok(g)
}

/// Ends a goal with its horizon on `day` (`Period::end_with`). An ended goal
/// that reaches past `day` is cut back the same way.
pub(crate) fn end_with_horizon(
    tx: &WriteTx<'_>,
    mut g: Goal,
    day: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Goal, Error> {
    let end = g.period.end_with(g.starts_on, day)?;
    if g.ends_on.is_some_and(|e| e <= end) {
        return Ok(g);
    }
    g.ends_on = Some(end);
    g.updated_at = now;
    g.version = tx.close_goal(&g)?;
    Ok(g)
}

/// Copies a goal into `horizon_id` starting on the first period start on or
/// after `from`: same period, measure, direction, kind, current scope and the
/// tier in force last.
pub(crate) fn copy_into(
    tx: &WriteTx<'_>,
    g: &Goal,
    horizon_id: &str,
    from: NaiveDate,
    now: DateTime<Utc>,
    ids: &dyn IdGenerator,
) -> Result<Goal, Error> {
    let (first, _) = g.period.bounds(from)?;
    let starts_on = if first == from {
        from
    } else {
        g.period
            .bounds(from)?
            .1
            .succ_opt()
            .ok_or_else(|| Error::validation("date", "date out of range"))?
    };
    let tier = g
        .tiers
        .last()
        .copied()
        .ok_or_else(|| Error::Storage(format!("goal {} has no tier", g.id)))?;
    let scope = g.current_scope();
    let copy = Goal {
        id: ids.new_id(),
        horizon_id: horizon_id.to_owned(),
        kind: g.kind,
        period: g.period,
        metric_id: g.metric_id.clone(),
        direction: g.direction,
        starts_on,
        ends_on: None,
        position: tx.next_goal_position()?,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        version: 1,
        tiers: vec![Tier {
            from_day: starts_on,
            ..tier
        }],
        scopes: if scope == Scope::default() {
            vec![]
        } else {
            vec![ScopeRow {
                from_day: starts_on,
                scope,
            }]
        },
    };
    tx.insert_goal(&copy)?;
    Ok(copy)
}

/// The scored periods of a goal in `from..=to` (within its span): each
/// period's first and last day and its state.
pub(crate) fn scored_states(
    store: &Store,
    g: &Goal,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<(NaiveDate, NaiveDate, State)>, Error> {
    let from = from.max(g.starts_on);
    let to = to.min(g.ends_on.unwrap_or(to));
    if from > to {
        return Ok(vec![]);
    }
    Ok(periods(store, g, from, to)?
        .into_iter()
        .filter(|r| r.scored)
        .map(|r| (r.row.progress.from, r.row.progress.to, r.row.progress.state))
        .collect())
}

pub fn end(
    tx: &WriteTx<'_>,
    id: &str,
    expected: Option<i64>,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<GoalView, Error> {
    view(
        tx,
        close(tx, active(tx, id, today, expected)?, today, now)?,
        today,
    )
}

/// Ends the active goals that count only a removed epic or task (or a
/// routine turned into a one-time task) at their last full period (or their
/// first period's end); they are never deleted. A goal that also counts other
/// targets keeps running (a removed epic matches nothing).
pub(crate) fn end_scope(
    tx: &WriteTx<'_>,
    target: Target,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    for g in tx.goals_for_target(&target)? {
        close(tx, g, today, now)?;
    }
    Ok(())
}

/// Runs `remove` (which ends the goals of `target`) and returns the goals it
/// ended, so a removal's result can list them.
pub fn ending_scope<T>(
    store: &Store,
    target: &Target,
    today: NaiveDate,
    remove: impl FnOnce() -> Result<T, Error>,
) -> Result<(T, Vec<GoalView>), Error> {
    let active = store.goals_for_target(target)?;
    let removed = remove()?;
    let mut ended = Vec::new();
    for g in active {
        if let Some(g) = store.goal(&g.id)? {
            ended.push(view(store, g, today)?);
        }
    }
    Ok((removed, ended))
}

pub fn remove(
    tx: &WriteTx<'_>,
    id: &str,
    expected: Option<i64>,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    let mut g = tx
        .goal(id)?
        .filter(|g| g.deleted_at.is_none())
        .ok_or_else(|| not_found("goal", id))?;
    ensure_version("goal", id, g.version, expected)?;
    if g.period.bounds(today)?.0 != g.starts_on {
        return Err(Error::validation(
            "id",
            "only a goal in its first period can be removed",
        ));
    }
    g.updated_at = now;
    g.deleted_at = Some(now);
    tx.close_goal(&g)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::weighted_progress;
    use std::cmp::Ordering;

    #[test]
    fn weighted_comparison_preserves_large_means_and_nearby_unequal_targets() {
        assert_eq!(
            weighted_progress(&[(1e308, 10.), (0., 10.)], 5e307),
            (5e307, Ordering::Equal)
        );
        assert_eq!(
            weighted_progress(&[(f64::MAX, 11.)], f64::MAX),
            (f64::MAX, Ordering::Equal)
        );
        assert_eq!(
            weighted_progress(&[(2., 1.), (2_f64.next_up(), 1.)], 2.).1,
            Ordering::Greater
        );
        assert_eq!(
            weighted_progress(&[(2_f64.next_down(), 1.), (2., 1.)], 2.).1,
            Ordering::Less
        );
        assert_eq!(
            weighted_progress(&[(1., 1.), (2., 11.), (3., 1.)], f64::MAX).1,
            Ordering::Less
        );
    }
}
