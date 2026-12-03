//! Horizons (many, each with its own Day N, length, checkpoints and blocks)
//! that contain their goals, and the day colour and streak read from the day
//! goals of every horizon running that day. A horizon's projects are derived
//! from its goals' include lists.
use crate::{
    Store, WriteTx,
    guard::{ensure_version, label, not_found},
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    goal::{GoalView, Period, State, TargetKind},
    horizon::{
        self, Colour, DEFAULT_BLOCK_DAYS, DEFAULT_CHECKPOINT_EVERY, Horizon, HorizonDecision,
        NAME_MAX, OUTCOME_MAX, day_colour,
    },
    runtime::IdGenerator,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Days of colours read per step while walking the streak back.
const STREAK_CHUNK: u64 = 100;

#[derive(Clone, Debug, Serialize)]
pub struct ProjectRef {
    pub id: String,
    pub name: String,
    pub color: String,
}

pub(crate) fn project_ref(store: &Store, id: &str) -> Result<ProjectRef, Error> {
    let p = store.project(id)?.ok_or_else(|| not_found("project", id))?;
    Ok(ProjectRef {
        id: p.id,
        name: p.name,
        color: p.color,
    })
}

/// The next checkpoint of a horizon from a day.
#[derive(Clone, Debug, Serialize)]
pub struct NextCheckpoint {
    pub checkpoint: u32,
    pub date: NaiveDate,
    pub days_left: i64,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// A project a horizon covers, derived from its goals: the projects their
/// include lists name (an epic's or routine's project), and for an all-work
/// goal every live project outside its Except list. `via_goal_ids` lists the
/// goals that bring it in.
#[derive(Clone, Debug, Serialize)]
pub struct DerivedProject {
    pub id: String,
    pub name: String,
    pub color: String,
    pub via_goal_ids: Vec<String>,
}

/// The projects of a horizon, read from its goals not ended before `at`
/// (today, or the horizon's last day once it has ended), with their scope
/// in force then; by name.
pub fn derived_projects(
    store: &Store,
    h: &Horizon,
    today: NaiveDate,
) -> Result<Vec<DerivedProject>, Error> {
    let at = h.ended_on.map_or(today, |end| end.min(today));
    let projects: Vec<_> = store
        .projects()?
        .into_iter()
        .filter(|p| p.deleted_at.is_none())
        .collect();
    let mut out: Vec<DerivedProject> = Vec::new();
    for g in store.horizon_goals(&h.id, true)? {
        if g.ends_on.is_some_and(|end| end < at) {
            continue;
        }
        let scope = g.scope_at(g.period.bounds(at.max(g.starts_on))?.0);
        let ids: Vec<String> = if scope.all_work() {
            projects
                .iter()
                .filter(|p| {
                    !p.archived
                        && !scope
                            .exclude
                            .iter()
                            .any(|t| t.kind == TargetKind::Project && t.id == p.id)
                })
                .map(|p| p.id.clone())
                .collect()
        } else {
            let mut ids = Vec::new();
            for t in &scope.include {
                if let Some(p) = store.goal_scope_project(t)?
                    && !ids.contains(&p)
                {
                    ids.push(p);
                }
            }
            ids
        };
        for id in ids {
            match out.iter_mut().find(|d| d.id == id) {
                Some(d) => d.via_goal_ids.push(g.id.clone()),
                None => {
                    let Some(p) = projects.iter().find(|p| p.id == id) else {
                        continue;
                    };
                    out.push(DerivedProject {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        color: p.color.clone(),
                        via_goal_ids: vec![g.id.clone()],
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| (a.name.to_lowercase(), &a.id).cmp(&(b.name.to_lowercase(), &b.id)));
    Ok(out)
}

/// A horizon as clients list it: its fields, Day N, block and countdown of
/// `today`, its last day, next checkpoint, the number of checkpoints due,
/// its live goals (ended ones included) and the projects its goals cover.
/// `day` and `block` are null outside its running days; `starts_in` counts
/// the days to Day 1.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonView {
    #[serde(flatten)]
    pub horizon: Horizon,
    pub day: Option<i64>,
    pub block: Option<i64>,
    /// The block size in use: `block_days`, or the length when shorter.
    pub effective_block_days: u32,
    pub starts_in: Option<i64>,
    /// The date of Day L for a fixed length.
    pub ends_on: Option<NaiveDate>,
    pub next_checkpoint: Option<NextCheckpoint>,
    pub checkpoints_due: usize,
    /// Live goals, ended ones included: `horizon.remove` deletes them all.
    pub goal_count: i64,
    /// Read-only: derived from the goals.
    pub projects: Vec<DerivedProject>,
}

/// The checkpoints of a horizon due on `today` given the checkpoints its live
/// reviews hold. Nothing is due once the horizon has ended. An intermediate
/// checkpoint is due when reached (Day N ≥ it), unreviewed and after the
/// latest reviewed one: a review passes the earlier ones. The final
/// checkpoint L is due whenever it is reached and unreviewed. A reviewed
/// checkpoint that an edit took out of the schedule only counts as "latest".
pub fn due_checkpoints(h: &Horizon, reviewed: &[u32], today: NaiveDate) -> Vec<u32> {
    if h.ended_on.is_some() || h.deleted_at.is_some() {
        return Vec::new();
    }
    let cps = h.checkpoints();
    let latest = reviewed.iter().copied().max().unwrap_or(0);
    cps.through(h.day_number(today))
        .filter(|c| !reviewed.contains(c) && (*c > latest || cps.is_final(*c)))
        .collect()
}

/// The due checkpoints of a horizon, read with its live reviews.
/// `horizon.get.due`, `checkpoint.pending`, `status.horizons[].checkpoints_due`
/// and `checkpoint.review` all read this.
pub fn due_for(store: &Store, h: &Horizon, today: NaiveDate) -> Result<Vec<u32>, Error> {
    Ok(due_checkpoints(
        h,
        &store.reviewed_checkpoints(&h.id)?,
        today,
    ))
}

pub fn next_checkpoint(h: &Horizon, today: NaiveDate) -> Result<Option<NextCheckpoint>, Error> {
    if h.ended_on.is_some() || h.deleted_at.is_some() {
        return Ok(None);
    }
    let cps = h.checkpoints();
    cps.next_from(h.day_number(today))
        .map(|c| {
            let date = h.date_of(c)?;
            Ok(NextCheckpoint {
                checkpoint: c,
                date,
                days_left: (date - today).num_days(),
                is_final: cps.is_final(c),
            })
        })
        .transpose()
}

pub fn horizon_view(store: &Store, h: Horizon, today: NaiveDate) -> Result<HorizonView, Error> {
    let runs = h.runs(today);
    Ok(HorizonView {
        day: runs.then(|| h.day_number(today)),
        block: if runs { h.block(today) } else { None },
        effective_block_days: h.effective_block_days(),
        starts_in: h.starts_in(today),
        ends_on: h.last_day()?,
        next_checkpoint: next_checkpoint(&h, today)?,
        checkpoints_due: due_for(store, &h, today)?.len(),
        goal_count: store.horizon_goal_count(&h.id)?,
        projects: derived_projects(store, &h, today)?,
        horizon: h,
    })
}

/// `horizon.list`: live horizons in position order (ended ones with
/// `include_ended`).
pub fn list(
    store: &Store,
    today: NaiveDate,
    include_ended: bool,
) -> Result<Vec<HorizonView>, Error> {
    store.read_snapshot(|store| {
        store
            .horizons(include_ended)?
            .into_iter()
            .map(|h| horizon_view(store, h, today))
            .collect()
    })
}

/// A live horizon by id.
pub fn find(store: &Store, id: &str) -> Result<Horizon, Error> {
    store
        .horizon(id)?
        .filter(|h| h.deleted_at.is_none())
        .ok_or_else(|| not_found("horizon", id))
}

/// One checkpoint of a horizon with the live review that holds it.
#[derive(Clone, Debug, Serialize)]
pub struct CheckpointView {
    pub checkpoint: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
    /// Still in the schedule computed from the current length and interval
    /// (false for a review kept as history after an edit).
    pub scheduled: bool,
    pub review_id: Option<String>,
    pub horizon_decision: Option<HorizonDecision>,
}

/// Every checkpoint of a fixed-length horizon (of an open-ended one: those
/// through today and the next), plus reviewed checkpoints an edit took out
/// of the schedule.
pub fn checkpoint_views(
    store: &Store,
    h: &Horizon,
    today: NaiveDate,
) -> Result<Vec<CheckpointView>, Error> {
    let cps = h.checkpoints();
    let n = h.day_number(today);
    let reviews: BTreeMap<u32, (String, Option<HorizonDecision>)> = store
        .checkpoint_reviews(Some(&h.id))?
        .into_iter()
        .map(|r| (r.checkpoint, (r.id, r.horizon_decision)))
        .collect();
    let scheduled: BTreeSet<u32> = if h.length_days.is_some() {
        cps.iter().collect()
    } else {
        cps.through(n).chain(cps.next_from(n.max(0) + 1)).collect()
    };
    let all: BTreeSet<u32> = scheduled.iter().chain(reviews.keys()).copied().collect();
    all.into_iter()
        .map(|c| {
            let review = reviews.get(&c);
            Ok(CheckpointView {
                checkpoint: c,
                date: h.date_of(c)?,
                is_final: cps.is_final(c),
                scheduled: scheduled.contains(&c),
                review_id: review.map(|r| r.0.clone()),
                horizon_decision: review.and_then(|r| r.1),
            })
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct DueCheckpoint {
    pub checkpoint: u32,
    pub date: NaiveDate,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// `horizon.get`: one horizon, its checkpoints, the ones due and its goals
/// (active ones; ended ones too with `include_ended`) viewed today.
#[derive(Clone, Debug, Serialize)]
pub struct Detail {
    pub horizon: HorizonView,
    pub checkpoints: Vec<CheckpointView>,
    pub due: Vec<DueCheckpoint>,
    pub goals: Vec<GoalView>,
}

pub fn get(
    store: &Store,
    id: &str,
    today: NaiveDate,
    include_ended: bool,
) -> Result<Detail, Error> {
    store.read_snapshot(|store| {
        let h = find(store, id)?;
        let cps = h.checkpoints();
        let due = due_for(store, &h, today)?
            .into_iter()
            .map(|c| {
                Ok(DueCheckpoint {
                    checkpoint: c,
                    date: h.date_of(c)?,
                    is_final: cps.is_final(c),
                })
            })
            .collect::<Result<_, Error>>()?;
        let goals = store
            .horizon_goals(&h.id, true)?
            .into_iter()
            .filter(|g| include_ended || g.ends_on.is_none_or(|end| end >= today))
            .map(|g| crate::goals::view(store, g, today))
            .collect::<Result<_, Error>>()?;
        Ok(Detail {
            checkpoints: checkpoint_views(store, &h, today)?,
            due,
            goals,
            horizon: horizon_view(store, h, today)?,
        })
    })
}

/// Which horizons exist (ended ones included) and which run on a day.
pub(crate) struct Coverage {
    horizons: Vec<Horizon>,
}

impl Coverage {
    pub(crate) fn load(store: &Store) -> Result<Self, Error> {
        Ok(Self {
            horizons: store.horizons(true)?,
        })
    }

    /// One horizon alone: its own day goals colour its running days.
    pub(crate) fn only(h: Horizon) -> Self {
        Self { horizons: vec![h] }
    }

    pub(crate) fn horizons(&self) -> &[Horizon] {
        &self.horizons
    }

    /// Some horizon runs on `day`.
    pub(crate) fn running(&self, day: NaiveDate) -> bool {
        self.horizons.iter().any(|h| h.runs(day))
    }

    /// The horizon runs on `day`.
    pub(crate) fn runs(&self, horizon_id: &str, day: NaiveDate) -> bool {
        self.horizons
            .iter()
            .any(|h| h.id == horizon_id && h.runs(day))
    }

    pub(crate) fn horizon(&self, id: &str) -> Option<&Horizon> {
        self.horizons.iter().find(|h| h.id == id)
    }
}

/// The states of the day goals that colour each running day in `from..=to`
/// (a day some horizon runs), each with its goal's horizon: a goal counts
/// (once) only on the days its own horizon runs.
pub(crate) fn colouring_states(
    store: &Store,
    coverage: &Coverage,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, Vec<(String, State)>>, Error> {
    let mut by_day: BTreeMap<NaiveDate, Vec<(String, State)>> = BTreeMap::new();
    if from > to {
        return Ok(by_day);
    }
    let mut day = from;
    loop {
        if coverage.running(day) {
            by_day.insert(day, Vec::new());
        }
        if day >= to {
            break;
        }
        day = day
            .succ_opt()
            .ok_or_else(|| Error::validation("date", "date out of range"))?;
    }
    let (Some(first), Some(last)) = (by_day.keys().next().copied(), by_day.keys().last().copied())
    else {
        return Ok(by_day);
    };
    for g in store.goals_between(first, last)? {
        if g.period != Period::Day {
            continue;
        }
        for (day, state) in crate::goals::day_states(store, &g, first, last)? {
            if !coverage.runs(&g.horizon_id, day) {
                continue;
            }
            if let Some(states) = by_day.get_mut(&day) {
                states.push((g.horizon_id.clone(), state));
            }
        }
    }
    Ok(by_day)
}

/// The colour of each running day in `from..=to`: the worst state over the
/// day goals of the horizons running that day. Days without a scoring goal
/// have no colour.
pub(crate) fn colours(
    store: &Store,
    coverage: &Coverage,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<BTreeMap<NaiveDate, (Option<Colour>, bool)>, Error> {
    Ok(colouring_states(store, coverage, from, to)?
        .into_iter()
        .map(|(day, states)| (day, day_colour(states.into_iter().map(|(_, s)| s))))
        .collect())
}

/// One horizon on a day: Day N and block while it runs, or the countdown.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonDay {
    pub id: String,
    pub name: String,
    pub day: Option<i64>,
    pub block: Option<i64>,
    pub starts_in: Option<i64>,
    pub length_days: Option<u32>,
}

/// The horizons of one day, its colour and the streak.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DaySummary {
    /// Live horizons not ended before the day, in position order.
    pub horizons: Vec<HorizonDay>,
    pub colour: Option<Colour>,
    pub over: bool,
    pub streak: u32,
}

/// The summary of `day`; `None` without any live horizon.
pub fn day_summary(store: &Store, day: NaiveDate) -> Result<Option<DaySummary>, Error> {
    let coverage = Coverage::load(store)?;
    if coverage.horizons.is_empty() {
        return Ok(None);
    }
    summary(store, &coverage, day).map(Some)
}

pub(crate) fn summary(
    store: &Store,
    coverage: &Coverage,
    day: NaiveDate,
) -> Result<DaySummary, Error> {
    let horizons = coverage
        .horizons
        .iter()
        .filter(|h| h.ended_on.is_none_or(|end| end >= day))
        .map(|h| {
            let runs = h.runs(day);
            HorizonDay {
                id: h.id.clone(),
                name: h.name.clone(),
                day: runs.then(|| h.day_number(day)),
                block: if runs { h.block(day) } else { None },
                starts_in: h.starts_in(day),
                length_days: h.length_days,
            }
        })
        .collect();
    if !coverage.running(day) {
        return Ok(DaySummary {
            horizons,
            ..DaySummary::default()
        });
    }
    let (colour, over) = colours(store, coverage, day, day)?
        .remove(&day)
        .unwrap_or_default();
    Ok(DaySummary {
        horizons,
        colour,
        over,
        streak: streak(store, coverage, day, colour)?,
    })
}

/// Closed days are read back from the day before `day` in chunks until a red
/// one or a day no horizon runs.
pub(crate) fn streak(
    store: &Store,
    coverage: &Coverage,
    day: NaiveDate,
    today: Option<Colour>,
) -> Result<u32, Error> {
    let Some(first) = coverage
        .horizons
        .iter()
        .filter(|h| h.start_day <= day)
        .map(|h| h.start_day)
        .min()
    else {
        return Ok(horizon::streak(today, []));
    };
    let mut closed = Vec::new();
    let mut end = day.pred_opt();
    'walk: while let Some(to) = end.filter(|d| *d >= first) {
        let from = to
            .checked_sub_days(Days::new(STREAK_CHUNK - 1))
            .unwrap_or(first)
            .max(first);
        let chunk = colours(store, coverage, from, to)?;
        let mut d = to;
        loop {
            let Some((colour, _)) = chunk.get(&d) else {
                break 'walk;
            };
            closed.push(*colour);
            if *colour == Some(Colour::Red) {
                break 'walk;
            }
            if d <= from {
                break;
            }
            d = d.pred_opt().unwrap_or(from);
        }
        end = from.pred_opt();
    }
    Ok(horizon::streak(today, closed))
}

/// The nearest checkpoint over every running or coming horizon.
#[derive(Clone, Debug, Serialize)]
pub struct StatusCheckpoint {
    pub horizon_id: String,
    pub horizon_name: String,
    pub checkpoint: u32,
    pub date: NaiveDate,
    pub days_left: i64,
    #[serde(rename = "final")]
    pub is_final: bool,
}

/// What `status.get` adds: every horizon not ended, the nearest checkpoint
/// across them, today's colour and the streak.
pub struct StatusParts {
    pub horizons: Vec<HorizonView>,
    pub next_checkpoint: Option<StatusCheckpoint>,
    pub checkpoints_due: usize,
    pub summary: DaySummary,
}

pub fn status(store: &Store, today: NaiveDate) -> Result<StatusParts, Error> {
    store.read_snapshot(|store| {
        let horizons = store
            .horizons(false)?
            .into_iter()
            .map(|h| horizon_view(store, h, today))
            .collect::<Result<Vec<_>, _>>()?;
        let next_checkpoint = horizons
            .iter()
            .filter_map(|v| v.next_checkpoint.as_ref().map(|n| (v, n)))
            .min_by_key(|(v, n)| (n.date, v.horizon.position))
            .map(|(v, n)| StatusCheckpoint {
                horizon_id: v.horizon.id.clone(),
                horizon_name: v.horizon.name.clone(),
                checkpoint: n.checkpoint,
                date: n.date,
                days_left: n.days_left,
                is_final: n.is_final,
            });
        let checkpoints_due = horizons.iter().map(|v| v.checkpoints_due).sum();
        let coverage = Coverage::load(store)?;
        let summary = summary(store, &coverage, today)?;
        Ok(StatusParts {
            horizons,
            next_checkpoint,
            checkpoints_due,
            summary,
        })
    })
}

/// The horizons, goals and reviews a write created, changed or removed.
#[derive(Default)]
pub struct Written {
    pub horizons: Vec<Horizon>,
    /// Goals a write ended, edited or created, viewed today.
    pub goals: Vec<GoalView>,
    pub removed: Vec<String>,
}

fn name(value: &str) -> Result<String, Error> {
    label("name", value, NAME_MAX)
}

fn outcome(value: Option<String>) -> Result<Option<String>, Error> {
    value
        .filter(|v| !v.trim().is_empty())
        .map(|v| label("outcome", &v, OUTCOME_MAX))
        .transpose()
}

fn length(length_days: Option<u32>, open: bool) -> Result<Option<u32>, Error> {
    if open && length_days.is_some() {
        return Err(Error::validation(
            "length_days",
            "give a length or open-ended, not both",
        ));
    }
    horizon::validate_length(length_days)?;
    Ok(length_days)
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewHorizon {
    pub name: String,
    pub start_day: NaiveDate,
    /// Omitted or null: open-ended.
    #[serde(default)]
    pub length_days: Option<u32>,
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub checkpoint_every: Option<u32>,
    #[serde(default)]
    pub block_days: Option<u32>,
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub position: Option<i64>,
}

pub fn add(
    tx: &WriteTx<'_>,
    new: NewHorizon,
    now: DateTime<Utc>,
    ids: &dyn IdGenerator,
) -> Result<Horizon, Error> {
    let checkpoint_every = new.checkpoint_every.unwrap_or(DEFAULT_CHECKPOINT_EVERY);
    horizon::validate_every(checkpoint_every)?;
    let block_days = new.block_days.unwrap_or(DEFAULT_BLOCK_DAYS);
    Horizon::validate_block_days(block_days)?;
    let mut h = Horizon {
        id: ids.new_id(),
        name: name(&new.name)?,
        start_day: new.start_day,
        length_days: length(new.length_days, new.open)?,
        checkpoint_every,
        block_days,
        outcome: outcome(new.outcome)?,
        position: match new.position {
            Some(p) => p,
            None => tx.next_horizon_position()?,
        },
        ended_on: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        version: 1,
    };
    tx.put_horizon(&mut h)?;
    Ok(h)
}

/// Every field stays editable: past reviews stay as history and checkpoints
/// are recomputed from the new values.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct HorizonChanges {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub start_day: Option<NaiveDate>,
    /// `null` makes the horizon open-ended.
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub length_days: Option<Option<u32>>,
    #[serde(default)]
    pub checkpoint_every: Option<u32>,
    #[serde(default)]
    pub block_days: Option<u32>,
    /// `null` clears the outcome.
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub outcome: Option<Option<String>>,
    #[serde(default)]
    pub position: Option<i64>,
    /// A day ends the horizon there (ending its active goals); `null`
    /// reopens it (ended goals stay ended).
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub ended_on: Option<Option<NaiveDate>>,
}

/// Ends the horizon's active goals on `day` (see `goals::end_with_horizon`).
fn end_goals(
    tx: &WriteTx<'_>,
    h: &Horizon,
    day: NaiveDate,
    now: DateTime<Utc>,
    today: NaiveDate,
    written: &mut Written,
) -> Result<(), Error> {
    for g in tx.horizon_goals(&h.id, false)? {
        let g = crate::goals::end_with_horizon(tx, g, day, now)?;
        written.goals.push(crate::goals::view(tx, g, today)?);
    }
    Ok(())
}

pub fn edit(
    tx: &WriteTx<'_>,
    id: &str,
    changes: HorizonChanges,
    expected: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Written, Error> {
    let mut h = find(tx, id)?;
    ensure_version("horizon", &h.id, h.version, expected)?;
    let mut written = Written::default();
    if let Some(value) = &changes.name {
        h.name = name(value)?;
    }
    if let Some(value) = changes.length_days {
        h.length_days = length(value, false)?;
    }
    if let Some(value) = changes.checkpoint_every {
        horizon::validate_every(value)?;
        h.checkpoint_every = value;
    }
    if let Some(value) = changes.block_days {
        Horizon::validate_block_days(value)?;
        h.block_days = value;
    }
    if let Some(value) = changes.outcome {
        h.outcome = outcome(value)?;
    }
    if let Some(value) = changes.position {
        h.position = value;
    }
    if let Some(start) = changes.start_day {
        h.start_day = start;
    }
    match changes.ended_on {
        Some(Some(day)) if h.ended_on != Some(day) => {
            if day < h.start_day {
                return Err(Error::validation(
                    "ended_on",
                    "a horizon ends on or after its Day 1",
                ));
            }
            h.ended_on = Some(day);
            end_goals(tx, &h, day, now, today, &mut written)?;
        }
        Some(None) => h.ended_on = None,
        _ => {}
    }
    if h.ended_on.is_some_and(|end| end < h.start_day) {
        return Err(Error::validation(
            "start_day",
            "the horizon would start after it ended",
        ));
    }
    h.updated_at = now;
    tx.put_horizon(&mut h)?;
    written.horizons.insert(0, h);
    Ok(written)
}

/// Ends a horizon on `ended_on` (default yesterday, so today no longer
/// counts) and ends its active goals that day.
pub fn end(
    tx: &WriteTx<'_>,
    id: &str,
    ended_on: Option<NaiveDate>,
    expected: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Written, Error> {
    let mut h = find(tx, id)?;
    ensure_version("horizon", &h.id, h.version, expected)?;
    if h.ended_on.is_some() {
        return Err(Error::validation("id", "the horizon has already ended"));
    }
    let day = ended_on.unwrap_or(today.pred_opt().unwrap_or(today));
    if day < h.start_day {
        return Err(Error::validation(
            "ended_on",
            "the horizon has not begun by then; remove it instead",
        ));
    }
    let mut written = Written::default();
    h.ended_on = Some(day);
    h.updated_at = now;
    end_goals(tx, &h, day, now, today, &mut written)?;
    tx.put_horizon(&mut h)?;
    written.horizons.insert(0, h);
    Ok(written)
}

/// Removes a horizon with its goals (their tiers and scope rows stay as
/// history of the removed goals) and its checkpoint reviews. Sessions,
/// projects and tasks are never touched; a successor a renewal created stays.
pub fn remove(
    tx: &WriteTx<'_>,
    id: &str,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<Written, Error> {
    let mut h = find(tx, id)?;
    ensure_version("horizon", &h.id, h.version, expected)?;
    let mut written = Written::default();
    h.updated_at = now;
    h.deleted_at = Some(now);
    tx.put_horizon(&mut h)?;
    written.removed.push(h.id.clone());
    for mut g in tx.horizon_goals(&h.id, true)? {
        g.updated_at = now;
        g.deleted_at = Some(now);
        tx.close_goal(&g)?;
        written.removed.push(g.id);
    }
    for mut r in tx.checkpoint_reviews(Some(&h.id))? {
        r.updated_at = now;
        r.deleted_at = Some(now);
        tx.put_checkpoint_review(&mut r)?;
        written.removed.push(r.id);
    }
    Ok(written)
}
