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
    goal::{Direction, Goal, GoalView, HistoryRow, Period, Progress, Scope, State, Tier, tier_for},
    item::Repeat,
    runtime::IdGenerator,
    tracking::{Item, Rollup},
};
use serde::Serialize;
use std::collections::BTreeMap;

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
    pub scope: Scope,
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
    fn load(store: &Store, g: &Goal) -> Result<Option<Self>, Error> {
        let Some(id) = g
            .scope
            .item_id
            .as_deref()
            .filter(|_| g.period == Period::Day)
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            history: store.item_history(id)?,
            current: store.item(id)?,
        }))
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

/// The tier of a period with `excused` of its `days` excused: a summed measure
/// (minutes, or a `sum` metric) scales each standard by the share of
/// non-excused days. An average is never scaled. A fully excused period keeps
/// its tier (it reads `paused`).
fn scaled(tier: &Tier, rollup: Rollup, excused: u32, days: u32) -> Tier {
    if rollup == Rollup::Avg || excused == 0 || excused >= days {
        return *tier;
    }
    let share = f64::from(days - excused) / f64::from(days);
    let scale = |v: f64| v * share;
    Tier {
        from_day: tier.from_day,
        floor: tier.floor.map(scale),
        target: scale(tier.target),
        ceiling: tier.ceiling.map(scale),
    }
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
    for (day, value, weight) in store.goal_samples(g, from, through)? {
        groups
            .entry(g.period.bounds(day)?.0)
            .or_default()
            .push((value, weight));
    }
    if rollup == Rollup::Avg {
        // Compare weighted numerators in the same sample order across query plans.
        for samples in groups.values_mut() {
            samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        }
    }
    let pauses = store.goal_pauses(&g.scope, from, through)?;
    let excused = store.excused_days(from, through)?;
    let schedule = Schedule::load(store, g)?;
    let mut rows = Vec::new();
    loop {
        let to = g.period.bounds(from)?.1;
        let tier = tier_for(&g.tiers, from)
            .ok_or_else(|| Error::Storage(format!("goal {} has no tier", g.id)))?;
        let paused_project = pauses
            .iter()
            .find(|p| p.from <= to && p.to >= from)
            .map(|p| p.project.clone());
        let excused_days = excused.range(from..=to).count() as u32;
        let days = (to - from).num_days() as u32 + 1;
        let tier = scaled(tier, rollup, excused_days, days);
        let mut progress = progress(
            g,
            &tier,
            from,
            to,
            rollup,
            groups.get(&from).map(Vec::as_slice).unwrap_or_default(),
        );
        if paused_project.is_some() || excused_days >= days {
            progress.state = State::Paused;
        }
        rows.push(Row {
            scored: schedule.as_ref().is_none_or(|s| s.scheduled(from)),
            row: HistoryRow {
                paused_project,
                excused_days,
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

fn goal_view(g: Goal, label: Option<String>, row: HistoryRow) -> GoalView {
    GoalView {
        paused: row.paused_project.is_some(),
        excused_days: row.excused_days,
        paused_project: row.paused_project,
        floor: row.floor,
        target: row.target,
        ceiling: row.ceiling,
        goal: g,
        scope_label: label,
        progress: row.progress,
    }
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
        let label = store.goal_scope_label(&g.scope)?;
        for Row { scored, row } in periods(store, &g, from, to)? {
            if scored && row.progress.state.reached() {
                reached.push(goal_view(g.clone(), label.clone(), row));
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

/// Every goal live in `from..=to` with its periods there through `last`
/// (today, or `to` for a closed range), in position order.
pub(crate) fn periods_between(
    store: &Store,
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
        let mut counts = StateCounts::default();
        let periods: Vec<HistoryRow> = periods(store, &g, from, last)?
            .into_iter()
            .filter(|r| r.scored)
            .map(|r| r.row)
            .collect();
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
    let label = store.goal_scope_label(&g.scope)?;
    Ok(goal_view(g, label, row))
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
        Ok(periods(store, &goal, first, last)?
            .into_iter()
            .filter(|r| r.scored)
            .map(|r| r.row)
            .collect())
    })
}

/// A new goal and, for a routine's day-minutes goal, the routine whose own
/// planned minutes it replaces.
pub struct Added {
    pub goal: GoalView,
    pub routine: Option<Item>,
}

pub fn add(
    tx: &WriteTx<'_>,
    config: &crate::config::Config,
    new: NewGoal,
    now: DateTime<Utc>,
    today: NaiveDate,
    ids: &dyn IdGenerator,
) -> Result<Added, Error> {
    let starts_on = new.period.bounds(today)?.0;
    let g = Goal {
        id: ids.new_id(),
        scope: new.scope,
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
    };
    tx.insert_goal(&g)?;
    let mut routine = None;
    if let Some(id) = &g.scope.item_id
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

/// Writes the tiers of the current period on: a tier row from the current
/// period's first day (replacing that period's row), so past periods keep
/// their tiers.
pub fn edit(
    tx: &WriteTx<'_>,
    id: &str,
    tiers: Tiers,
    expected: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<GoalView, Error> {
    let g = active(tx, id, today, expected)?;
    let start = g.period.bounds(today)?.0.max(g.starts_on);
    tx.put_goal_tier(&g, &tiers.from(start), now)?;
    let g = tx.goal(id)?.ok_or_else(|| not_found("goal", id))?;
    view(tx, g, today)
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

/// Ends the active goals of a removed project, epic or task (or of a routine
/// turned into a one-time task) at their last full period (or their first
/// period's end); they are never deleted.
pub(crate) fn end_scope(
    tx: &WriteTx<'_>,
    scope: Scope,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<(), Error> {
    for g in tx.goals_for_scope(&scope)? {
        close(tx, g, today, now)?;
    }
    Ok(())
}

/// Runs `remove` (which ends the goals of `scope`) and returns the goals it
/// ended, so a removal's result can list them.
pub fn ending_scope<T>(
    store: &Store,
    scope: &Scope,
    today: NaiveDate,
    remove: impl FnOnce() -> Result<T, Error>,
) -> Result<(T, Vec<GoalView>), Error> {
    let active = store.goals_for_scope(scope)?;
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
