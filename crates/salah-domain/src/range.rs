//! Report ranges and buckets: resolving a horizon's Day / Week / Month /
//! Block / All / Custom range at an anchor day (clipped to the horizon and
//! today, with the previous and next anchors), splitting a range into day,
//! Monday-first week or calendar month buckets, and scoring each goal per
//! bucket with the goal's own tier rules. The labels are the ones the
//! Reports page shows.
use crate::error::Error;
use crate::goal::{Direction, Goal, HistoryRow, Period, State, Tier};
use crate::horizon::Horizon;
use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};

/// What a report range covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RangeKind {
    Day,
    Week,
    Month,
    Block,
    All,
    Custom,
}

/// How a range is split into chart buckets. `hour` is the Day range's own:
/// its one day bucket plus the series' `by_hour` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowBy {
    Hour,
    Day,
    Week,
    Month,
}

/// The bars of a series: one per day, per Monday-to-Sunday week or per
/// calendar month, clipped to the range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Interval {
    #[default]
    Day,
    Week,
    Month,
}

impl Interval {
    pub fn period(self) -> Period {
        match self {
            Self::Day => Period::Day,
            Self::Week => Period::Week,
            Self::Month => Period::Month,
        }
    }
}

impl ShowBy {
    /// The bucket size: `hour` reads its one day.
    pub fn interval(self) -> Interval {
        match self {
            Self::Hour | Self::Day => Interval::Day,
            Self::Week => Interval::Week,
            Self::Month => Interval::Month,
        }
    }
}

impl RangeKind {
    /// The Show by choices the range allows.
    pub fn allowed_show_by(self) -> &'static [ShowBy] {
        match self {
            Self::Day => &[ShowBy::Hour],
            Self::Week => &[ShowBy::Day],
            Self::Month => &[ShowBy::Day, ShowBy::Week],
            Self::Block | Self::All | Self::Custom => &[ShowBy::Day, ShowBy::Week, ShowBy::Month],
        }
    }

    /// The default Show by for a range of `days` days: Day by hour, Week and
    /// Month by day, Block by week; All and Custom by day up to 62 days, by
    /// week up to 366, else by month.
    pub fn default_show_by(self, days: i64) -> ShowBy {
        match self {
            Self::Day => ShowBy::Hour,
            Self::Week | Self::Month => ShowBy::Day,
            Self::Block => ShowBy::Week,
            Self::All | Self::Custom => {
                if days <= 62 {
                    ShowBy::Day
                } else if days <= 366 {
                    ShowBy::Week
                } else {
                    ShowBy::Month
                }
            }
        }
    }
}

/// The request params of a neighbouring range: send `from` as `anchor`
/// (any day of an anchored range resolves to it), or `from` and `to` for
/// Custom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// A resolved range: its days, its label, the previous and next range of the
/// same kind (null at the edges, and always for All), and its Show by.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResolvedRange {
    pub kind: RangeKind,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub label: String,
    pub prev: Option<Step>,
    pub next: Option<Step>,
    pub show_by: ShowBy,
    pub allowed_show_by: Vec<ShowBy>,
}

fn date_error() -> Error {
    Error::validation("anchor", "date out of range")
}

fn add(day: NaiveDate, n: i64) -> Result<NaiveDate, Error> {
    let days = Days::new(n.unsigned_abs());
    if n >= 0 {
        day.checked_add_days(days)
    } else {
        day.checked_sub_days(days)
    }
    .ok_or_else(date_error)
}

/// The horizon's own days: Day 1 through its `ended_on` or its last day,
/// whichever is first (`None`: open-ended).
fn horizon_end(h: &Horizon) -> Result<Option<NaiveDate>, Error> {
    Ok([h.ended_on, h.last_day()?]
        .into_iter()
        .flatten()
        .min()
        .map(|end| end.max(h.start_day)))
}

/// The days anchors and All / Custom may reach: Day 1 through today or the
/// horizon's end, whichever is first (Day 1 alone before it starts).
pub fn horizon_span(h: &Horizon, today: NaiveDate) -> Result<(NaiveDate, NaiveDate), Error> {
    let last = horizon_end(h)?.map_or(today, |end| end.min(today));
    Ok((h.start_day, last.max(h.start_day)))
}

/// An anchored range's days (clipped to the horizon's own days, not to
/// today) and label.
fn anchored(
    h: &Horizon,
    kind: RangeKind,
    at: NaiveDate,
) -> Result<(NaiveDate, NaiveDate, String), Error> {
    let end = horizon_end(h)?.unwrap_or(NaiveDate::MAX);
    let clip = |d: NaiveDate| d.clamp(h.start_day, end);
    Ok(match kind {
        RangeKind::Week | RangeKind::Month | RangeKind::Block => {
            let (a, b) = match kind {
                RangeKind::Week => Period::Week.bounds(at)?,
                RangeKind::Month => Period::Month.bounds(at)?,
                _ => h.block_bounds(h.block(at).unwrap_or(1))?,
            };
            let (from, to) = (clip(a), clip(b));
            let label = match kind {
                RangeKind::Week => span_label(from, to, true),
                RangeKind::Month => a.format("%B %Y").to_string(),
                _ => format!(
                    "Block {}: {}",
                    h.block(at).unwrap_or(1),
                    span_label(from, to, true)
                ),
            };
            (from, to, label)
        }
        _ => (at, at, day_label(at, true)),
    })
}

/// The range of `kind` around `anchor` (default: the last day of
/// `horizon_span`; clamped to it). Day is that day; Week, Month and Block
/// cover their whole period, clipped only to the horizon's own days (they
/// may run past today). All is `horizon_span`; Custom takes `custom`
/// (default: the span's last 30 days) clipped to it, and steps by its own
/// length. `show_by` must be one the range allows; omitted, the range's
/// default.
pub fn resolve(
    h: &Horizon,
    kind: RangeKind,
    anchor: Option<NaiveDate>,
    custom: Option<(NaiveDate, NaiveDate)>,
    show_by: Option<ShowBy>,
    today: NaiveDate,
) -> Result<ResolvedRange, Error> {
    let (lo, hi) = horizon_span(h, today)?;
    let clip = |d: NaiveDate| d.clamp(lo, hi);
    let at = clip(anchor.unwrap_or(hi));
    let step = |from, to| Step { from, to };
    let (from, to, label, prev, next) = match kind {
        RangeKind::All => (lo, hi, span_label(lo, hi, true), None, None),
        RangeKind::Custom => {
            let (a, b) = match custom {
                Some((a, b)) => {
                    if b < a {
                        return Err(Error::validation("to", "the range ends before it starts"));
                    }
                    (a, b)
                }
                None => (add(hi, -29)?, hi),
            };
            let (from, to) = (clip(a), clip(b));
            let length = (to - from).num_days() + 1;
            let prev = if from > lo {
                let a = add(from, -length)?.max(lo);
                Some(step(a, clip(add(a, length - 1)?)))
            } else {
                None
            };
            let next = if to < hi {
                let b = add(to, length)?.min(hi);
                Some(step(clip(add(b, 1 - length)?), b))
            } else {
                None
            };
            (from, to, span_label(from, to, true), prev, next)
        }
        _ => {
            let (from, to, label) = anchored(h, kind, at)?;
            let neighbour = |day: NaiveDate| -> Result<Step, Error> {
                let (a, b, _) = anchored(h, kind, day)?;
                Ok(step(a, b))
            };
            let prev = if from > lo {
                Some(neighbour(add(from, -1)?)?)
            } else {
                None
            };
            let next = if to < hi {
                Some(neighbour(add(to, 1)?)?)
            } else {
                None
            };
            (from, to, label, prev, next)
        }
    };
    let allowed = kind.allowed_show_by();
    let show_by = match show_by {
        Some(s) if allowed.contains(&s) => s,
        Some(_) => {
            return Err(Error::validation(
                "show_by",
                "this range does not allow that show_by",
            ));
        }
        None => kind.default_show_by((to - from).num_days() + 1),
    };
    Ok(ResolvedRange {
        kind,
        from,
        to,
        label,
        prev,
        next,
        show_by,
        allowed_show_by: allowed.to_vec(),
    })
}

/// "Thu 3 Dec", with the year: "Thu 3 Dec 2026".
pub fn day_label(day: NaiveDate, year: bool) -> String {
    if year {
        day.format("%a %-d %b %Y").to_string()
    } else {
        day.format("%a %-d %b").to_string()
    }
}

/// "1–7 Dec", "30 Nov–6 Dec", "29 Dec–4 Jan" (one day: "3 Dec"); with the
/// year at the end ("30 Nov–6 Dec 2026"), or on both days across years.
pub fn span_label(from: NaiveDate, to: NaiveDate, year: bool) -> String {
    let suffix = |d: NaiveDate| {
        if year {
            d.format(" %Y").to_string()
        } else {
            String::new()
        }
    };
    if from == to {
        return format!("{}{}", from.format("%-d %b"), suffix(to));
    }
    let start = if from.year() != to.year() {
        format!("{}{}", from.format("%-d %b"), suffix(from))
    } else if from.month() != to.month() {
        from.format("%-d %b").to_string()
    } else {
        from.format("%-d").to_string()
    };
    format!("{start}–{}{}", to.format("%-d %b"), suffix(to))
}

/// One bucket of a range: its days, its label ("Thu 3 Dec", "30 Nov–6 Dec",
/// "Dec 2026") and whether the range clips it (a week of fewer than 7 days,
/// a month without all its days).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Bucket {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub label: String,
    pub partial: bool,
}

/// `from..=to` split into days, Monday-to-Sunday weeks or calendar months,
/// clipped to the range.
pub fn buckets(from: NaiveDate, to: NaiveDate, interval: Interval) -> Result<Vec<Bucket>, Error> {
    let mut out = Vec::new();
    let mut a = from;
    while a <= to {
        let (pa, pb) = interval.period().bounds(a)?;
        let b = pb.min(to);
        let label = match interval {
            Interval::Day => day_label(a, false),
            Interval::Week => span_label(a, b, false),
            Interval::Month => a.format("%b %Y").to_string(),
        };
        out.push(Bucket {
            from: a,
            to: b,
            label,
            partial: a != pa || b != pb,
        });
        match b.succ_opt() {
            Some(next) => a = next,
            None => break,
        }
    }
    Ok(out)
}

/// One goal at one point of its chart: its value against the tiers summed
/// over the bucket (or its own period), and the state those give.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BucketPoint {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub value: Option<f64>,
    pub target: f64,
    pub floor: Option<f64>,
    pub ceiling: Option<f64>,
    /// Null after today.
    pub state: Option<State>,
}

impl BucketPoint {
    fn of(row: &HistoryRow) -> Self {
        Self {
            from: row.progress.from,
            to: row.progress.to,
            value: row.progress.value,
            target: row.target,
            floor: row.floor,
            ceiling: row.ceiling,
            state: Some(row.progress.state),
        }
    }
}

fn rank(period: Period) -> u8 {
    match period {
        Period::Day => 1,
        Period::Week => 2,
        Period::Month => 3,
    }
}

/// A goal's chart points over `buckets` from its scored `periods` (through
/// today). A minutes goal whose period is shorter than the buckets (a day
/// goal by week) gets one point per bucket holding any of its periods (each
/// period goes to the bucket containing its first day in the range): the
/// values and tiers of its periods there summed (a floor only for `at_least`
/// when some period has one, the target standing in for the others; a
/// ceiling only when all have one), scored with the goal's own tier rule
/// (`over`, the `at_most` yellow band). Paused periods leave the sums; a
/// bucket of only paused periods is `paused`. Otherwise (a metric goal, or a
/// period as long as the buckets or longer) the points are its own periods
/// as scored. After today (periods starting after it; buckets starting after
/// it) points carry the goal's latest tiers with a null value and state.
/// Buckets without a period of the goal have no point.
pub fn goal_points(
    goal: &Goal,
    periods: &[HistoryRow],
    buckets: &[Bucket],
    interval: Interval,
    today: NaiveDate,
) -> Vec<BucketPoint> {
    let (Some(first), Some(last)) = (buckets.first(), buckets.last()) else {
        return Vec::new();
    };
    let (first, last) = (first.from, last.to);
    // The goal's periods after today in the range, at the tiers they will
    // have (the latest).
    let mut ahead = Vec::new();
    let mut day = first.max(goal.starts_on);
    while day <= last && goal.ends_on.is_none_or(|end| day <= end) {
        let Ok((a, b)) = goal.period.bounds(day) else {
            break;
        };
        if a > today
            && let Some(tier) = crate::goal::tier_for(&goal.tiers, a)
        {
            ahead.push((a.max(goal.starts_on), b, *tier));
        }
        match b.succ_opt() {
            Some(next) => day = next,
            None => break,
        }
    }
    let future = |from, to, tier: Tier| BucketPoint {
        from,
        to,
        value: None,
        target: tier.target,
        floor: tier.floor,
        ceiling: tier.ceiling,
        state: None,
    };
    if goal.metric_id.is_some() || rank(goal.period) >= rank(interval.period()) {
        let mut out: Vec<BucketPoint> = periods.iter().map(BucketPoint::of).collect();
        out.extend(ahead.iter().map(|(a, b, t)| future(*a, *b, *t)));
        return out;
    }
    let mut out = Vec::new();
    for bucket in buckets {
        let holds = |from: NaiveDate, to: NaiveDate| {
            let start = from.max(first);
            to >= first && bucket.from <= start && start <= bucket.to
        };
        if bucket.from > today {
            let tiers: Vec<Tier> = ahead
                .iter()
                .filter(|(a, b, _)| holds(*a, *b))
                .map(|(_, _, t)| *t)
                .collect();
            if tiers.is_empty() {
                continue;
            }
            let mut point = future(bucket.from, bucket.to, tiers[0]);
            point.target = tiers.iter().map(|t| t.target).sum();
            point.floor = (goal.direction == Direction::AtLeast
                && tiers.iter().any(|t| t.floor.is_some()))
            .then(|| tiers.iter().map(|t| t.floor.unwrap_or(t.target)).sum());
            point.ceiling = tiers
                .iter()
                .map(|t| t.ceiling)
                .try_fold(0.0, |sum, c| c.map(|c| sum + c));
            out.push(point);
            continue;
        }
        let inside: Vec<&HistoryRow> = periods
            .iter()
            .filter(|p| holds(p.progress.from, p.progress.to))
            .collect();
        if inside.is_empty() {
            continue;
        }
        let live: Vec<&HistoryRow> = inside
            .iter()
            .copied()
            .filter(|p| p.progress.state != State::Paused)
            .collect();
        let paused = live.is_empty();
        let rows = if paused { &inside } else { &live };
        let value = rows
            .iter()
            .map(|p| p.progress.value)
            .try_fold(0.0, |sum, v| v.map(|v| sum + v));
        let target: f64 = rows.iter().map(|p| p.target).sum();
        let floor = (goal.direction == Direction::AtLeast
            && rows.iter().any(|p| p.floor.is_some()))
        .then(|| rows.iter().map(|p| p.floor.unwrap_or(p.target)).sum());
        let ceiling = rows
            .iter()
            .map(|p| p.ceiling)
            .try_fold(0.0, |sum, c| c.map(|c| sum + c));
        let state = if paused {
            State::Paused
        } else {
            let tier = Tier {
                from_day: bucket.from,
                floor,
                target,
                ceiling,
            };
            tier.state(goal.direction, |t| value.and_then(|v| v.partial_cmp(&t)))
        };
        out.push(BucketPoint {
            from: bucket.from,
            to: bucket.to,
            value,
            target,
            floor,
            ceiling,
            state: Some(state),
        });
    }
    out
}

#[cfg(test)]
mod tests;
