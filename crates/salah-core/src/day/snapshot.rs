//! Day snapshots. Days from today on are computed live from the current
//! configuration and items and are never stored ahead. Once a day is past its
//! blocks and plan are written once, from the items that existed by the day's
//! end, and then never change.

use crate::config::Config;
use crate::{Store, WriteTx};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use salah_domain::{
    day::BoundaryId,
    error::Error,
    tracking::{DayBlock, DayBlockSource, DayClock, DayPlanLine, Item},
};
use salah_prayer::schedule;

/// A day's blocks and plan lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub clock: DayClock,
    pub blocks: Vec<DayBlock>,
    pub plan: Vec<DayPlanLine>,
    pub(crate) paused_projects: std::collections::BTreeSet<String>,
}

/// The stored snapshot of a written past day, else the computed one.
pub fn snapshot(
    store: &Store,
    config: &Config,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<Snapshot, Error> {
    let (blocks, clock, base_plan) = if day < today && store.day_written(day)? {
        (
            store.day_blocks(day)?,
            clock_for_day(store, config, day, today)?,
            store.day_plan(day)?,
        )
    } else {
        let (blocks, clock) = blocks_for_day(store, config, day, day < today)?;
        let items = if day < today {
            store.items_on(day)?
        } else {
            store.items()?
        };
        let mut plan = planned_lines(items, day, clock.sleep_at);
        // One number per routine: an active day-minutes goal plans its target.
        let goal_minutes = store.routine_goal_minutes(day)?;
        for line in &mut plan {
            if let Some(target) = goal_minutes.get(&line.item_id) {
                line.planned_minutes = Some(target.round() as i64);
            }
        }
        (blocks, clock, plan)
    };
    let paused_projects = store.paused_projects_on(day)?;
    let mut plan = base_plan;
    plan.retain(|line| {
        line.project_id
            .as_ref()
            .is_none_or(|id| !paused_projects.contains(id))
    });
    Ok(Snapshot {
        blocks,
        clock,
        plan,
        paused_projects,
    })
}

/// Resolves the same Sleep instant for day rows, running timers, and stops
/// without loading the day's items or plan.
pub(crate) fn clock_for_day(
    store: &Store,
    config: &Config,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<DayClock, Error> {
    if day < today {
        historical_clock(store, config, day)
    } else {
        Ok(blocks_for_day(store, config, day, false)?.1)
    }
}

/// Resolve this date's boundary from its frozen clock or applicable settings,
/// regardless of the date on which a historical query happens to run.
pub(crate) fn historical_clock(
    store: &Store,
    config: &Config,
    day: NaiveDate,
) -> Result<DayClock, Error> {
    if let Some(clock) = store.day_clock(day)? {
        return Ok(clock);
    }
    let (_, mut clock) = blocks_for_day(store, config, day, true)?;
    if let Some(night) = store
        .day_blocks(day)?
        .iter()
        .find(|b| b.block == BoundaryId::Night)
    {
        // Legacy snapshots only contain UTC block windows. Both nights
        // used the same fixed offset and sleep time.
        clock.sleep_at = night.starts_at + Duration::days(1);
    }
    Ok(clock)
}

/// Writes the snapshot of a past day that was never written; days from
/// `today` on are left alone.
pub fn freeze(
    tx: &WriteTx<'_>,
    config: &Config,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<(), Error> {
    if day >= today {
        return Ok(());
    }
    if tx.day_written(day)? {
        if tx.day_clock(day)?.is_none() {
            tx.put_day_clock(day, &snapshot(tx, config, day, today)?.clock)?;
        }
        return Ok(());
    }
    let Snapshot {
        blocks,
        clock,
        plan,
        ..
    } = snapshot(tx, config, day, today)?;
    tx.write_day(day, &clock, &blocks, &plan)
}

/// Freezes unwritten days in the past year before an item changes. Reads may
/// have materialized isolated days anywhere in that range.
pub fn freeze_past(tx: &WriteTx<'_>, config: &Config, today: NaiveDate) -> Result<(), Error> {
    let Some(first) = tx.items()?.iter().filter_map(|item| item.day).min() else {
        return Ok(());
    };
    let from = first.max(today - Duration::days(366));
    let written = tx.written_days(from, today)?;
    from.iter_days()
        .take_while(|day| *day < today)
        .filter(|day| !written.contains(day))
        .try_for_each(|day| freeze(tx, config, day, today))
}

/// The length of one block in minutes.
pub fn block_capacity(block: &DayBlock) -> i64 {
    (block.ends_at - block.starts_at).num_minutes().max(0)
}

/// A day's waking capacity: every block but the night (sleep to Fajr).
pub fn day_capacity<'a>(blocks: impl IntoIterator<Item = &'a DayBlock>) -> i64 {
    blocks
        .into_iter()
        .filter(|block| block.block != BoundaryId::Night)
        .map(block_capacity)
        .sum()
}

/// Frozen block boundaries take precedence over recomputing a historical timetable.
pub(crate) fn report_blocks(
    store: &Store,
    config: &Config,
    day: NaiveDate,
    today: NaiveDate,
) -> Result<Vec<DayBlock>, Error> {
    if day < today && store.day_written(day)? {
        return store.day_blocks(day);
    }
    Ok(blocks_for_day(store, config, day, day < today)?.0)
}

fn blocks_for_day(
    store: &Store,
    config: &Config,
    day: NaiveDate,
    use_history: bool,
) -> Result<(Vec<DayBlock>, DayClock), Error> {
    let historical: Option<Config> = if use_history {
        store
            .historical_config(day)?
            .map(|body| serde_json::from_str(&body))
            .transpose()
            .map_err(|e| Error::Storage(e.to_string()))?
    } else {
        None
    };
    let schedule = schedule::day_schedule(historical.as_ref().unwrap_or(config), day)?;
    let clock = DayClock {
        offset_seconds: schedule.offset_seconds,
        sunrise_minutes: schedule
            .prayers
            .iter()
            .find(|p| p.id == "sunrise")
            .map(|p| p.minutes),
        sleep_at: schedule.sleep_at,
    };
    let source = if schedule.source.id == "official" {
        DayBlockSource::Official
    } else {
        DayBlockSource::Calculated
    };
    let blocks = schedule
        .blocks
        .into_iter()
        .map(|window| DayBlock {
            day,
            block: window.key.start,
            starts_at: window.start,
            ends_at: window.end,
            source,
        })
        .collect();
    Ok((blocks, clock))
}

/// The lines of the items that existed at the day's end and recur on it.
/// Backlog items have no block and recur on no day.
fn planned_lines(items: Vec<Item>, day: NaiveDate, end: DateTime<Utc>) -> Vec<DayPlanLine> {
    let mut lines: Vec<DayPlanLine> = items
        .into_iter()
        .filter(|item| {
            item.created_at <= end
                && item.deleted_at.is_none_or(|at| at > end)
                && item.recurs_on(day)
        })
        .filter_map(|item| {
            Some(DayPlanLine {
                day,
                block: item.block?,
                item_id: item.id,
                project_id: item.project_id,
                epic_id: item.epic_id,
                planned_minutes: item.planned_minutes,
            })
        })
        .collect();
    lines.sort_by(|a, b| (a.block, &a.item_id).cmp(&(b.block, &b.item_id)));
    lines
}
