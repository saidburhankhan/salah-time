//! The Month, Block and Horizon reports. All-work minutes come from
//! `stats.table` over the same range; day colours from the same day goals as
//! the bar; goals are those of each horizon.
use super::{ColourCounts, DayColours, Minutes, PeriodHorizon, first_day, period_horizons};
use crate::{
    Store,
    config::Config,
    goals::{GoalPeriods, StateCounts},
    horizon::{self, CheckpointView, HorizonView, checkpoint_views},
    stats::Range,
};
use chrono::{Datelike, Days, Months, NaiveDate};
use salah_domain::{
    error::Error,
    goal::{GoalView, Period},
    horizon::{Horizon, OutcomeTest},
};
use serde::Serialize;

/// Day colours with each colour's share of the scored (red, yellow or green)
/// days. Days without a scoring goal stay out of the denominator and are
/// counted on their own.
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

#[derive(Clone, Debug, Serialize)]
pub struct MonthAllWork {
    pub minutes: i64,
    pub previous_minutes: i64,
    pub change_minutes: i64,
}

/// `report.month`.
#[derive(Clone, Debug, Serialize)]
pub struct MonthReport {
    /// `YYYY-MM`.
    pub month: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The earliest horizon has completed its first month (today is on or
    /// after its Day 1 plus one calendar month).
    pub available: bool,
    /// Day colours of the running days through today within the month.
    pub colours: ColourCounts,
    /// Every live horizon whose span meets the month, with its month goals.
    pub horizons: Vec<PeriodHorizon>,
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

/// Whether the first month is complete: today is on or after `first` plus
/// one calendar month.
fn after_first_month(first: NaiveDate, today: NaiveDate) -> bool {
    first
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
    let range = |from, to| Range { from, to };
    let minutes = Minutes::load(store, config, today, range(first, last))?;
    let previous = Minutes::load(store, config, today, range(prev_first, prev_last))?;
    store.read_snapshot(|store| {
        let at = last.min(today).max(first);
        let all_work = MonthAllWork {
            minutes: minutes.all_work,
            previous_minutes: previous.all_work,
            change_minutes: minutes.all_work - previous.all_work,
        };
        let label = format!("{:04}-{:02}", first.year(), first.month());
        let seen = last.min(today);
        let colouring = DayColours::load(store, first, seen)?;
        let Some(day1) = first_day(&colouring.coverage) else {
            return Ok(MonthReport {
                month: label,
                from: first,
                to: last,
                available: false,
                colours: ColourCounts::default(),
                horizons: vec![],
                all_work,
            });
        };
        Ok(MonthReport {
            month: label,
            from: first,
            to: last,
            available: after_first_month(day1, today),
            colours: colouring.overall(first, seen),
            horizons: period_horizons(store, &colouring, Period::Month, first, last, seen, at)?,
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
    let size = u64::from(h.effective_block_days());
    let from = h
        .start_day
        .checked_add_days(Days::new((k - 1) * size))
        .ok_or_else(error)?;
    let to = from
        .checked_add_days(Days::new(size - 1))
        .ok_or_else(error)?;
    Ok((from, to))
}

/// Outcome-test sessions in `from..=to` stored on the projects the
/// horizon's goals cover, by day.
pub(crate) fn horizon_tests(
    store: &Store,
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
    today: NaiveDate,
) -> Result<Vec<OutcomeTest>, Error> {
    if from > to {
        return Ok(vec![]);
    }
    let mut tests = Vec::new();
    for p in horizon::derived_projects(store, h, today)? {
        tests.extend(store.outcome_tests(from, to, Some(&p.id))?);
    }
    tests.sort_by(|a, b| (a.day, &a.session_id).cmp(&(b.day, &b.session_id)));
    Ok(tests)
}

/// `report.block`: one block of one horizon.
#[derive(Clone, Debug, Serialize)]
pub struct BlockReport {
    pub horizon: HorizonView,
    pub block: i64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The horizon's first block has ended (today is past its last day).
    pub available: bool,
    /// The horizon's day colours (its own day goals) from the block's first
    /// day through today.
    pub adherence: Adherence,
    /// Each goal of the horizon live in the block: its view on the last day
    /// read, every scored period of the block so far and their states.
    pub goals: Vec<GoalPeriods>,
    /// Outcome-test sessions on the horizon's projects in the block, by day.
    pub tests: Vec<OutcomeTest>,
    /// Minutes without projects excluded from all work.
    pub all_work_minutes: i64,
}

pub fn block(
    store: &Store,
    config: &Config,
    horizon_id: &str,
    block: Option<i64>,
    today: NaiveDate,
) -> Result<BlockReport, Error> {
    let h = horizon::find(store, horizon_id)?;
    let k = block.unwrap_or_else(|| h.block(today).unwrap_or(1));
    let (from, to) = block_bounds(&h, k)?;
    let minutes = Minutes::load(store, config, today, Range { from, to })?;
    store.read_snapshot(|store| {
        let seen = to.min(today);
        let colouring = DayColours::load(store, from, seen)?;
        let (_, first_end) = block_bounds(&h, 1)?;
        Ok(BlockReport {
            block: k,
            from,
            to,
            available: today > first_end,
            adherence: colouring.in_horizon(&h.id, from, seen).into(),
            goals: crate::goals::periods_between(store, Some(&h.id), from, to, today)?,
            tests: horizon_tests(store, &h, from, to.min(today), today)?,
            all_work_minutes: minutes.all_work,
            horizon: horizon::horizon_view(store, h.clone(), today)?,
        })
    })
}

/// One block of a span with the horizon's day colours in it.
#[derive(Clone, Debug, Serialize)]
pub struct BlockAdherence {
    pub block: i64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    #[serde(flatten)]
    pub adherence: Adherence,
}

/// One block with the states of one goal's scored periods that began in it.
#[derive(Clone, Debug, Serialize)]
pub struct BlockStates {
    pub block: i64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    #[serde(flatten)]
    pub counts: StateCounts,
}

/// A goal of the horizon over the whole horizon so far.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonGoal {
    #[serde(flatten)]
    pub goal: GoalView,
    /// Its period states per block so far (a period counts in the block its
    /// first day falls in).
    pub blocks: Vec<BlockStates>,
    pub counts: StateCounts,
}

/// `report.horizon`: one horizon with its checkpoints and every goal.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonReport {
    /// From the horizon's Day 1 on.
    pub available: bool,
    pub horizon: HorizonView,
    pub checkpoints: Vec<CheckpointView>,
    /// The horizon's day colours per block so far.
    pub adherence: Vec<BlockAdherence>,
    /// Every live goal of the horizon (ended ones included), active first,
    /// each in position order.
    pub goals: Vec<HorizonGoal>,
    /// Outcome-test sessions on the horizon's projects so far, by day.
    pub tests: Vec<OutcomeTest>,
}

/// Blocks `k` of `h` overlapping `from..=to`, each with the counts `f`
/// returns for the overlap.
fn per_block(
    h: &Horizon,
    from: NaiveDate,
    to: NaiveDate,
    f: impl Fn(NaiveDate, NaiveDate) -> ColourCounts,
) -> Result<Vec<BlockAdherence>, Error> {
    let mut out = Vec::new();
    let from = from.max(h.start_day);
    if from > to {
        return Ok(out);
    }
    let mut k = h.block(from).unwrap_or(1);
    loop {
        let (a, b) = block_bounds(h, k)?;
        if a > to {
            break;
        }
        out.push(BlockAdherence {
            block: k,
            from: a,
            to: b,
            adherence: f(a.max(from), b.min(to)).into(),
        });
        k += 1;
    }
    Ok(out)
}

pub fn horizon(
    store: &Store,
    _config: &Config,
    horizon_id: &str,
    today: NaiveDate,
) -> Result<HorizonReport, Error> {
    store.read_snapshot(|store| {
        let h = horizon::find(store, horizon_id)?;
        let end = h.ended_on.unwrap_or(today).min(today);
        let colouring = DayColours::load(store, h.start_day, end)?;
        let mut list = store.horizon_goals(&h.id, true)?;
        list.sort_by_key(|g| g.ends_on.is_some_and(|e| e < today));
        let mut goals = Vec::new();
        for g in list {
            let mut blocks: Vec<BlockStates> = Vec::new();
            let mut counts = StateCounts::default();
            for (from, _, state) in crate::goals::scored_states(store, &g, h.start_day, end)? {
                counts.add(state);
                let k = h.block(from).unwrap_or(1);
                if blocks.last().is_none_or(|b| b.block != k) {
                    let (a, b) = block_bounds(&h, k)?;
                    blocks.push(BlockStates {
                        block: k,
                        from: a,
                        to: b,
                        counts: StateCounts::default(),
                    });
                }
                if let Some(b) = blocks.last_mut() {
                    b.counts.add(state);
                }
            }
            goals.push(HorizonGoal {
                goal: crate::goals::view(store, g, end.max(h.start_day))?,
                blocks,
                counts,
            });
        }
        let adherence = per_block(&h, h.start_day, end, |a, b| {
            colouring.in_horizon(&h.id, a, b)
        })?;
        Ok(HorizonReport {
            available: today >= h.start_day,
            checkpoints: checkpoint_views(store, &h, today)?,
            adherence,
            goals,
            tests: horizon_tests(store, &h, h.start_day, end, today)?,
            horizon: horizon::horizon_view(store, h, today)?,
        })
    })
}
