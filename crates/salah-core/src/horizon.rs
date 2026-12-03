//! Horizons (many, each with its own Day N, length, checkpoints and blocks)
//! that contain their goals, and the day colour and streak read from the day
//! goals of every horizon running that day. A horizon keeps its own project
//! list; its goals pick their Counts from it.
use crate::{
    Store, WriteTx,
    guard::{ensure_version, label, not_found},
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    goal::{Goal, GoalView, Period, Scope, ScopeRow, State, TargetKind},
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

/// A project on a horizon's stored list (`horizon_projects`), in position
/// order. `via_goal_ids` lists the horizon's goals (not ended before the
/// day read) that count it: through an include entry (the project, its epic
/// or its routine) or as all work outside their Except list.
#[derive(Clone, Debug, Serialize)]
pub struct HorizonProject {
    pub id: String,
    pub name: String,
    pub color: String,
    pub position: i64,
    pub via_goal_ids: Vec<String>,
}

/// The projects a goal's scope in force on `at` counts among `listed`.
fn counted_projects(
    store: &Store,
    g: &Goal,
    at: NaiveDate,
    listed: &[String],
) -> Result<Vec<String>, Error> {
    let scope = g.scope_at(g.period.bounds(at.max(g.starts_on))?.0);
    if scope.all_work() {
        return Ok(listed
            .iter()
            .filter(|id| {
                !scope
                    .exclude
                    .iter()
                    .any(|t| t.kind == TargetKind::Project && &t.id == *id)
            })
            .cloned()
            .collect());
    }
    let mut ids = Vec::new();
    for t in &scope.include {
        if let Some(p) = store.goal_scope_project(t)?
            && !ids.contains(&p)
        {
            ids.push(p);
        }
    }
    Ok(ids)
}

/// The horizon's stored projects (live ones), each with the goals not ended
/// before `at` (today, or the horizon's last day once it has ended) that
/// count it with their scope in force then.
pub fn horizon_projects(
    store: &Store,
    h: &Horizon,
    today: NaiveDate,
) -> Result<Vec<HorizonProject>, Error> {
    let at = h.ended_on.map_or(today, |end| end.min(today));
    let mut out = Vec::new();
    for (id, position, _) in store.horizon_project_ids(&h.id)? {
        let Some(p) = store.project(&id)?.filter(|p| p.deleted_at.is_none()) else {
            continue;
        };
        out.push(HorizonProject {
            id: p.id,
            name: p.name,
            color: p.color,
            position,
            via_goal_ids: Vec::new(),
        });
    }
    let listed: Vec<String> = out.iter().map(|p| p.id.clone()).collect();
    for g in store.horizon_goals(&h.id, true)? {
        if g.ends_on.is_some_and(|end| end < at) {
            continue;
        }
        for id in counted_projects(store, &g, at, &listed)? {
            if let Some(p) = out.iter_mut().find(|p| p.id == id) {
                p.via_goal_ids.push(g.id.clone());
            }
        }
    }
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
    /// Day N while it runs; Day L while its final review is due.
    pub day: Option<i64>,
    pub block: Option<i64>,
    /// A fixed horizon past Day L that no final review has ended or renewed:
    /// its goals stopped counting after Day L.
    pub final_review_due: bool,
    /// The block size in use: `block_days`, or the length when shorter.
    pub effective_block_days: u32,
    pub starts_in: Option<i64>,
    /// The date of Day L for a fixed length.
    pub ends_on: Option<NaiveDate>,
    pub next_checkpoint: Option<NextCheckpoint>,
    pub checkpoints_due: usize,
    /// Live goals, ended ones included: `horizon.remove` deletes them all.
    pub goal_count: i64,
    /// The stored project list, in position order.
    pub projects: Vec<HorizonProject>,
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
    Ok(HorizonView {
        day: h.shown_day(today),
        block: h.shown_block(today),
        final_review_due: h.final_review_due(today),
        effective_block_days: h.effective_block_days(),
        starts_in: h.starts_in(today),
        ends_on: h.last_day()?,
        next_checkpoint: next_checkpoint(&h, today)?,
        checkpoints_due: due_for(store, &h, today)?.len(),
        goal_count: store.horizon_goal_count(&h.id)?,
        projects: horizon_projects(store, &h, today)?,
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

    /// No horizon runs on `day`, but one is past Day L awaiting its final
    /// review: the day neither breaks nor extends the streak.
    pub(crate) fn awaiting_review(&self, day: NaiveDate) -> bool {
        !self.running(day) && self.horizons.iter().any(|h| h.final_review_due(day))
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
    pub final_review_due: bool,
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
        .map(|h| crate::reports::horizon_day(h, day))
        .collect();
    if coverage.awaiting_review(day) {
        return Ok(DaySummary {
            horizons,
            streak: horizon::closed_streak(closed(store, coverage, day)?),
            ..DaySummary::default()
        });
    }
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

/// The streak on `day` given its own colour.
pub(crate) fn streak(
    store: &Store,
    coverage: &Coverage,
    day: NaiveDate,
    today: Option<Colour>,
) -> Result<u32, Error> {
    Ok(horizon::streak(today, closed(store, coverage, day)?))
}

/// The colours of the closed days before `day`, newest first, read back in
/// chunks until a red one or a day no horizon runs. Days a horizon past Day L
/// awaits its final review are skipped: they neither break nor extend it.
fn closed(
    store: &Store,
    coverage: &Coverage,
    day: NaiveDate,
) -> Result<Vec<Option<Colour>>, Error> {
    let Some(first) = coverage
        .horizons
        .iter()
        .filter(|h| h.start_day <= day)
        .map(|h| h.start_day)
        .min()
    else {
        return Ok(Vec::new());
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
            match chunk.get(&d) {
                Some((colour, _)) => {
                    closed.push(*colour);
                    if *colour == Some(Colour::Red) {
                        break 'walk;
                    }
                }
                None if coverage.awaiting_review(d) => {}
                None => break 'walk,
            }
            if d <= from {
                break;
            }
            d = d.pred_opt().unwrap_or(from);
        }
        end = from.pred_opt();
    }
    Ok(closed)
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

/// `horizon.reorder`: the listed horizons take positions 0, 1, … in the
/// given order and every other live horizon (ended ones included) follows in
/// its current order, in one transaction. Each horizon whose position
/// changes is written (version bumped) and returned, in the new order.
pub fn reorder(tx: &WriteTx<'_>, ids: &[String], now: DateTime<Utc>) -> Result<Written, Error> {
    if ids.is_empty() {
        return Err(Error::validation("ids", "list at least one horizon"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut ordered = Vec::with_capacity(ids.len());
    for id in ids {
        if !seen.insert(id.as_str()) {
            return Err(Error::validation("ids", "a horizon is listed twice"));
        }
        ordered.push(find(tx, id)?);
    }
    ordered.extend(
        tx.horizons(true)?
            .into_iter()
            .filter(|h| !seen.contains(h.id.as_str())),
    );
    let mut written = Written::default();
    for (position, mut h) in (0..).zip(ordered) {
        if h.position != position {
            h.position = position;
            h.updated_at = now;
            tx.put_horizon(&mut h)?;
            written.horizons.push(h);
        }
    }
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
    // Read the reviews while the horizon is live: the review query skips
    // removed horizons.
    let reviews = tx.checkpoint_reviews(Some(&h.id))?;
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
    for mut r in reviews {
        r.updated_at = now;
        r.deleted_at = Some(now);
        tx.put_checkpoint_review(&mut r)?;
        written.removed.push(r.id);
    }
    Ok(written)
}

/// Adds the projects of `targets` (a project, an epic's or a routine's
/// project) that are not on the horizon yet, at the end of its list, and
/// returns the horizon re-versioned when any was added.
pub(crate) fn adopt_projects(
    tx: &WriteTx<'_>,
    horizon_id: &str,
    targets: &[salah_domain::goal::Target],
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Option<Horizon>, Error> {
    let listed: Vec<String> = tx
        .horizon_project_ids(horizon_id)?
        .into_iter()
        .map(|(p, _, _)| p)
        .collect();
    let mut new: Vec<(String, String)> = Vec::new();
    for t in targets {
        if let Some(p) = tx.goal_scope_project(t)?
            && !listed.contains(&p)
            && !new.iter().any(|(id, _)| *id == p)
            && let Some(project) = tx.project(&p)?
        {
            new.push((project.name.to_lowercase(), p));
        }
    }
    // Several new projects join by name.
    new.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    let mut added = false;
    for (_, p) in new {
        added |= tx.add_horizon_project(horizon_id, &p, today)?;
    }
    if !added {
        return Ok(None);
    }
    let mut h = find(tx, horizon_id)?;
    h.updated_at = now;
    tx.put_horizon(&mut h)?;
    Ok(Some(h))
}

/// The live, non-deleted project `id`.
fn live_project(store: &Store, id: &str) -> Result<ProjectRef, Error> {
    let p = store
        .project(id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| not_found("project", id))?;
    Ok(ProjectRef {
        id: p.id,
        name: p.name,
        color: p.color,
    })
}

/// `horizon.project_add`: puts a live project at the end of the horizon's
/// list. Goals are not changed.
pub fn project_add(
    tx: &WriteTx<'_>,
    horizon_id: &str,
    project_id: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Written, Error> {
    let mut h = find(tx, horizon_id)?;
    live_project(tx, project_id)?;
    if !tx.add_horizon_project(&h.id, project_id, today)? {
        return Err(Error::validation(
            "project_id",
            "the project is already on this horizon",
        ));
    }
    h.updated_at = now;
    tx.put_horizon(&mut h)?;
    Ok(Written {
        horizons: vec![h],
        ..Written::default()
    })
}

/// The horizon's active goals whose include list names `project_id` (the
/// project, one of its epics or routines), each with its Counts after the
/// project leaves them. All-work goals are left alone.
fn narrowed(store: &Store, h: &Horizon, project_id: &str) -> Result<Vec<(Goal, Scope)>, Error> {
    let mut out = Vec::new();
    for g in store.horizon_goals(&h.id, false)? {
        let current = g.current_scope();
        let mut include = Vec::new();
        let mut hit = false;
        for t in &current.include {
            if store.goal_scope_project(t)?.as_deref() == Some(project_id) {
                hit = true;
            } else {
                include.push(t.clone());
            }
        }
        if !hit {
            continue;
        }
        let scope = if include.is_empty() {
            Scope::nothing()
        } else {
            Scope::new(include, current.exclude.clone())?
        };
        out.push((g, scope));
    }
    Ok(out)
}

/// What removing a project from a horizon would do: the goals that count it
/// (they lose it from their Counts) and those left with empty Counts.
#[derive(Clone, Debug, Serialize)]
pub struct ProjectRemoval {
    pub horizon_id: String,
    pub project: ProjectRef,
    /// Active goals of the horizon that count the project, viewed today.
    pub goals: Vec<GoalView>,
    /// The ids of those goals left with empty Counts (flagged
    /// `needs_counts`, never deleted or made all work).
    pub left_empty: Vec<String>,
}

fn on_horizon(store: &Store, h: &Horizon, project_id: &str) -> Result<ProjectRef, Error> {
    let project = live_project(store, project_id)?;
    if !store
        .horizon_project_ids(&h.id)?
        .iter()
        .any(|(p, _, _)| p == project_id)
    {
        return Err(Error::validation(
            "project_id",
            "the project is not on this horizon",
        ));
    }
    Ok(project)
}

/// `horizon.project_remove` with `preview`.
pub fn project_remove_preview(
    store: &Store,
    horizon_id: &str,
    project_id: &str,
    today: NaiveDate,
) -> Result<ProjectRemoval, Error> {
    store.read_snapshot(|store| {
        let h = find(store, horizon_id)?;
        let project = on_horizon(store, &h, project_id)?;
        let mut removal = ProjectRemoval {
            horizon_id: h.id.clone(),
            project,
            goals: Vec::new(),
            left_empty: Vec::new(),
        };
        for (g, scope) in narrowed(store, &h, project_id)? {
            if scope.none {
                removal.left_empty.push(g.id.clone());
            }
            removal.goals.push(crate::goals::view(store, g, today)?);
        }
        Ok(removal)
    })
}

/// `horizon.project_remove`: takes the project off the horizon and out of
/// the Counts of its goals from the current period on (past periods keep
/// theirs, like a scope edit). A goal left with nothing counts nothing and
/// is flagged `needs_counts`. Goals and sessions are never deleted.
pub fn project_remove(
    tx: &WriteTx<'_>,
    horizon_id: &str,
    project_id: &str,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Written, Error> {
    let mut h = find(tx, horizon_id)?;
    on_horizon(tx, &h, project_id)?;
    let mut written = Written::default();
    for (g, scope) in narrowed(tx, &h, project_id)? {
        let from_day = g.period.bounds(today)?.0.max(g.starts_on);
        tx.narrow_goal_scope(&g, &ScopeRow { from_day, scope }, now)?;
        let g = tx.goal(&g.id)?.ok_or_else(|| not_found("goal", &g.id))?;
        written.goals.push(crate::goals::view(tx, g, today)?);
    }
    tx.remove_horizon_project(&h.id, project_id)?;
    h.updated_at = now;
    tx.put_horizon(&mut h)?;
    written.horizons.push(h);
    Ok(written)
}

/// Copies a horizon's project list (in order) to another horizon, as a
/// renewal does.
pub(crate) fn copy_projects(
    tx: &WriteTx<'_>,
    from: &str,
    to: &str,
    added_on: NaiveDate,
) -> Result<(), Error> {
    for (project, _, _) in tx.horizon_project_ids(from)? {
        tx.add_horizon_project(to, &project, added_on)?;
    }
    Ok(())
}
