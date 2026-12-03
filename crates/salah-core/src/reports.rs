//! Horizon reports: Day, Week and Month list every horizon of the range with
//! its own goals (a goal appears only in its own horizon); Block and Horizon
//! (in `periods`) read one horizon and its goals. The all-work minutes come
//! from `stats.table` over the same range, so they equal the Statistics
//! figure for that range.
mod periods;
mod series;
pub use periods::*;
pub use series::*;

use crate::{
    Store,
    config::Config,
    goals,
    horizon::{self, Coverage, DaySummary, HorizonDay},
    stats::{
        Calendar, Filter, NONE, Range,
        table::{self, Group},
    },
};
use chrono::{Days, NaiveDate};
use salah_domain::{
    error::Error,
    goal::{GoalView, Period, State},
    horizon::{Colour, Horizon, day_colour},
};
use serde::Serialize;
use std::collections::BTreeMap;

/// One horizon on a report's day: Day N and block while it runs (else
/// null), the countdown before Day 1, and its length.
pub(crate) fn horizon_day(h: &Horizon, day: NaiveDate) -> HorizonDay {
    let runs = h.runs(day);
    HorizonDay {
        id: h.id.clone(),
        name: h.name.clone(),
        day: runs.then(|| h.day_number(day)),
        block: if runs { h.block(day) } else { None },
        starts_in: h.starts_in(day),
        length_days: h.length_days,
    }
}

/// Live horizons whose span meets `from..=to` (begun by `to`, not ended
/// before `from`), in position order.
pub(crate) fn horizons_between(
    coverage: &Coverage,
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<&Horizon> {
    coverage
        .horizons()
        .iter()
        .filter(|h| h.deleted_at.is_none())
        .filter(|h| h.start_day <= to && h.ended_on.is_none_or(|end| end >= from))
        .collect()
}

/// The goals of `period` of one horizon live on `at`, viewed at `at`, in
/// position order.
pub(crate) fn horizon_goals_at(
    store: &Store,
    horizon_id: &str,
    period: Period,
    at: NaiveDate,
) -> Result<Vec<GoalView>, Error> {
    store
        .goals_between(at, at)?
        .into_iter()
        .filter(|g| g.horizon_id == horizon_id && g.period == period)
        .map(|g| goals::view(store, g, at))
        .collect()
}

/// One horizon on one day with its day goals.
#[derive(Clone, Debug, Serialize)]
pub struct DayHorizon {
    #[serde(flatten)]
    pub horizon: HorizonDay,
    /// The horizon runs that day: only then do its goals colour the day.
    pub running: bool,
    /// The worst state over its day goals (null when it does not run or no
    /// goal scores).
    pub colour: Option<Colour>,
    pub over: bool,
    /// Its day goals with that day's tier, value and state.
    pub goals: Vec<GoalView>,
    /// Minutes of the sessions its goals count that day (as `report.series`).
    pub minutes: i64,
    /// Those minutes by local start hour (24 rows; timed sessions only).
    pub by_hour: Vec<HourMinutes>,
}

/// `report.day`.
#[derive(Clone, Debug, Serialize)]
pub struct DayReport {
    pub day: NaiveDate,
    /// Some horizon runs that day.
    pub available: bool,
    /// Each horizon's Day N and block, the colour, over and streak.
    pub horizon: Option<DaySummary>,
    /// Every live horizon not ended before the day (begun or not), in
    /// position order.
    pub horizons: Vec<DayHorizon>,
    /// Minutes without projects excluded from all work (`stats.table`).
    pub all_work_minutes: i64,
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

/// One horizon over a week or month: its own day colours over its running
/// days so far and its goals of that period.
#[derive(Clone, Debug, Serialize)]
pub struct PeriodHorizon {
    /// Day N etc. on the last day read (the period's last day, or today).
    #[serde(flatten)]
    pub horizon: HorizonDay,
    pub colours: ColourCounts,
    /// Its week (or month) goals with the period's tier, value and state.
    pub goals: Vec<GoalView>,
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
    /// Every live horizon whose span meets the week, in position order.
    pub horizons: Vec<PeriodHorizon>,
    pub all_work_minutes: i64,
}

/// The all-work minutes of `stats.table` over a range (projects excluded
/// from all work left out).
pub(crate) struct Minutes {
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
        Ok(Self { all_work })
    }

    /// As `load` over any span: a span longer than one `stats.table` range
    /// is read in consecutive ranges and summed.
    pub(crate) fn load_span(
        store: &Store,
        config: &Config,
        today: NaiveDate,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Self, Error> {
        let step = Days::new(crate::stats::MAX_DAYS as u64 - 1);
        let mut total = Self { all_work: 0 };
        let mut start = from;
        while start <= to {
            let end = start.checked_add_days(step).unwrap_or(to).min(to);
            total.all_work += Self::load(
                store,
                config,
                today,
                Range {
                    from: start,
                    to: end,
                },
            )?
            .all_work;
            match end.succ_opt() {
                Some(next) => start = next,
                None => break,
            }
        }
        Ok(total)
    }
}

/// The day colours of a range, each running day's states tagged with their
/// goal's horizon.
pub(crate) struct DayColours {
    states: BTreeMap<NaiveDate, Vec<(String, State)>>,
    pub(crate) coverage: Coverage,
}

impl DayColours {
    /// Running days in `from..=to`; callers stop `to` at today.
    pub(crate) fn load(store: &Store, from: NaiveDate, to: NaiveDate) -> Result<Self, Error> {
        let coverage = Coverage::load(store)?;
        Ok(Self {
            states: horizon::colouring_states(store, &coverage, from, to)?,
            coverage,
        })
    }

    fn days(
        &self,
        from: NaiveDate,
        to: NaiveDate,
    ) -> impl Iterator<Item = (&NaiveDate, &Vec<(String, State)>)> {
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

    /// One horizon's colours over its running days in `from..=to`: the worst
    /// state over its own day goals.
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
                    .filter(|(owner, _)| owner == horizon_id)
                    .map(|(_, s)| *s),
            );
            counts.add(colour, over);
        }
        counts
    }
}

pub fn day(
    store: &Store,
    config: &Config,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<DayReport, Error> {
    // `stats.table` reads its own snapshot.
    let minutes = Minutes::load(store, config, today, Range { from: day, to: day })?;
    store.read_snapshot(|store| {
        let coverage = Coverage::load(store)?;
        if coverage.horizons().is_empty() {
            return Ok(DayReport {
                day,
                available: false,
                horizon: None,
                horizons: vec![],
                all_work_minutes: minutes.all_work,
            });
        }
        let mut horizons = Vec::new();
        for h in coverage
            .horizons()
            .iter()
            .filter(|h| h.ended_on.is_none_or(|end| end >= day))
        {
            let goals = horizon_goals_at(store, &h.id, Period::Day, day)?;
            let running = h.runs(day);
            let (colour, over) = if running {
                day_colour(goals.iter().map(|g| g.progress.state))
            } else {
                (None, false)
            };
            let counted = series::tally(store, config, &h.id, day, day.min(today), false)?;
            horizons.push(DayHorizon {
                horizon: horizon_day(h, day),
                running,
                colour,
                over,
                goals,
                minutes: counted.by_day.values().sum(),
                by_hour: series::hour_rows(&counted.hours),
            });
        }
        Ok(DayReport {
            day,
            available: coverage.running(day),
            horizon: Some(horizon::summary(store, &coverage, day)?),
            horizons,
            all_work_minutes: minutes.all_work,
        })
    })
}

/// The earliest Day 1 of a live horizon.
pub(crate) fn first_day(coverage: &Coverage) -> Option<NaiveDate> {
    coverage.horizons().iter().map(|h| h.start_day).min()
}

/// Each horizon meeting `from..=to` with its colours over `from..=seen` and
/// its goals of `period` viewed at `at`.
pub(crate) fn period_horizons(
    store: &Store,
    colouring: &DayColours,
    period: Period,
    from: NaiveDate,
    to: NaiveDate,
    seen: NaiveDate,
    at: NaiveDate,
) -> Result<Vec<PeriodHorizon>, Error> {
    horizons_between(&colouring.coverage, from, to)
        .into_iter()
        .map(|h| {
            Ok(PeriodHorizon {
                horizon: horizon_day(h, at),
                colours: colouring.in_horizon(&h.id, from, seen),
                goals: horizon_goals_at(store, &h.id, period, at)?,
            })
        })
        .collect()
}

pub fn week(
    store: &Store,
    config: &Config,
    week: NaiveDate,
    today: NaiveDate,
) -> Result<WeekReport, Error> {
    let (monday, sunday) = Period::Week.bounds(week)?;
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
        // Week goals are viewed on the last day so far.
        let at = sunday.min(today).max(monday);
        let last = sunday.min(today);
        let colouring = DayColours::load(store, monday, last)?;
        let Some(first) = first_day(&colouring.coverage) else {
            return Ok(WeekReport {
                week: monday,
                to: sunday,
                available: false,
                days: vec![],
                colours: ColourCounts::default(),
                horizons: vec![],
                all_work_minutes: minutes.all_work,
            });
        };
        Ok(WeekReport {
            week: monday,
            to: sunday,
            available: first
                .checked_add_days(Days::new(7))
                .is_some_and(|day8| today >= day8),
            days: colouring.listed(monday, last),
            colours: colouring.overall(monday, last),
            horizons: period_horizons(store, &colouring, Period::Week, monday, sunday, last, at)?,
            all_work_minutes: minutes.all_work,
        })
    })
}

/// The longest range `horizon.colours` reads.
pub const MAX_COLOUR_DAYS: i64 = 400;

/// `horizon.colours`: the colour of each running day in `from..=to` through
/// today (the calendar's marks), the same colours `report.week` lists.
pub fn colours(
    store: &Store,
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
    store.read_snapshot(|store| {
        let last = to.min(today);
        Ok(DayColours::load(store, from, last)?.listed(from, last))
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
        assert_eq!(long.all_work, whole.all_work);
        let short = Minutes::load_span(&w.store, &config, today, date(1), date(30)).unwrap();
        assert_eq!(short.all_work, whole.all_work);
    }
}
