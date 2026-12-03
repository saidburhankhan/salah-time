//! Horizons (many, each with its own Day N, length, checkpoints and blocks),
//! projects attached to them, and the day colour and streak read from day
//! goals of every attached project.
use crate::{
    Store, WriteTx,
    guard::{ensure_version, label, not_found},
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use salah_domain::{
    error::Error,
    goal::{Goal, Period, State, Target, TargetKind},
    horizon::{
        self, Colour, DEFAULT_BLOCK_DAYS, DEFAULT_CHECKPOINT_EVERY, Horizon, HorizonDecision, Kind,
        Membership, NAME_MAX, OUTCOME_MAX, day_colour,
    },
    runtime::IdGenerator,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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

/// A horizon as clients list it: its fields, Day N, block and countdown of
/// `today`, its last day, next checkpoint and the number of checkpoints due.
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

/// An attached project span.
#[derive(Clone, Debug, Serialize)]
pub struct MemberView {
    #[serde(flatten)]
    pub membership: Membership,
    pub project: ProjectRef,
}

/// `horizon.get`: one horizon, its checkpoints, the ones due and its
/// attached projects.
#[derive(Clone, Debug, Serialize)]
pub struct Detail {
    pub horizon: HorizonView,
    pub checkpoints: Vec<CheckpointView>,
    pub due: Vec<DueCheckpoint>,
    pub members: Vec<MemberView>,
}

pub fn get(store: &Store, id: &str, today: NaiveDate, include_left: bool) -> Result<Detail, Error> {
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
        let members = store
            .memberships(&h.id, include_left)?
            .into_iter()
            .map(|m| {
                Ok(MemberView {
                    project: project_ref(store, &m.project_id)?,
                    membership: m,
                })
            })
            .collect::<Result<_, Error>>()?;
        Ok(Detail {
            checkpoints: checkpoint_views(store, &h, today)?,
            due,
            members,
            horizon: horizon_view(store, h, today)?,
        })
    })
}

/// How past days read a moved routine: the settle buffer (`settle_days`)
/// and the current tracking day.
#[derive(Clone, Copy, Debug)]
pub struct Settle {
    pub days: u32,
    pub today: NaiveDate,
}

impl Settle {
    pub fn new(config: &crate::config::Config, today: NaiveDate) -> Self {
        Self {
            days: config.settle_days,
            today,
        }
    }

    /// The day whose assignment `day` reads: a move re-stamps the sessions of
    /// the last `settle_days` days, so day `d` follows every move made by
    /// `d + settle_days` (and never one after today).
    fn as_of(self, day: NaiveDate) -> NaiveDate {
        day.checked_add_days(Days::new(u64::from(self.days)))
            .unwrap_or(day)
            .min(self.today)
            .max(day)
    }
}

/// The project a goal's scope belonged to on a given day. A project scope is
/// fixed and an epic never changes project; a routine is read from its
/// history as it stood when that day settled, like its sessions' stored
/// assignment, so a move recolours only days inside the settle buffer.
/// A routine's history (oldest first) and its current project.
type RoutineHistory = (
    Vec<(NaiveDate, salah_domain::tracking::Item)>,
    Option<String>,
);

pub(crate) struct ScopeProject {
    fixed: Option<String>,
    routine: Option<RoutineHistory>,
    settle: Settle,
}

impl ScopeProject {
    pub(crate) fn load(store: &Store, target: &Target, settle: Settle) -> Result<Self, Error> {
        let routine = match target.kind {
            TargetKind::Routine => Some((
                store.item_history(&target.id)?,
                store.item(&target.id)?.and_then(|item| item.project_id),
            )),
            _ => None,
        };
        Ok(Self {
            fixed: if routine.is_some() {
                None
            } else {
                store.goal_scope_project(target)?
            },
            routine,
            settle,
        })
    }

    pub(crate) fn on(&self, day: NaiveDate) -> Option<&str> {
        let Some((history, current)) = &self.routine else {
            return self.fixed.as_deref();
        };
        let at = self.settle.as_of(day);
        history
            .iter()
            .find(|(until, _)| *until > at)
            .map(|(_, item)| item.project_id.as_deref())
            .unwrap_or(current.as_deref())
    }
}

/// The projects a goal's included targets lay in on `day` (each once, in
/// target order); `None` for an all-work goal that day.
pub(crate) struct GoalProjects {
    targets: HashMap<Target, ScopeProject>,
    settle: Settle,
}

impl GoalProjects {
    pub(crate) fn new(settle: Settle) -> Self {
        Self {
            targets: HashMap::new(),
            settle,
        }
    }

    pub(crate) fn on(
        &mut self,
        store: &Store,
        g: &Goal,
        day: NaiveDate,
    ) -> Result<Option<Vec<String>>, Error> {
        let scope = g.scope_at(g.period.bounds(day)?.0);
        if scope.all_work() {
            return Ok(None);
        }
        let mut projects: Vec<String> = Vec::new();
        for t in &scope.include {
            if !self.targets.contains_key(t) {
                self.targets
                    .insert(t.clone(), ScopeProject::load(store, t, self.settle)?);
            }
            if let Some(p) = self.targets[t].on(day)
                && !projects.iter().any(|q| q == p)
            {
                projects.push(p.to_owned());
            }
        }
        Ok(Some(projects))
    }
}

/// The attached projects a goal state counts for (`None`: an all-work goal).
pub(crate) type Colouring = Option<Vec<String>>;

/// Which horizons run on a day and which projects are attached through them.
pub(crate) struct Coverage {
    horizons: Vec<Horizon>,
    spans: Vec<Membership>,
}

impl Coverage {
    pub(crate) fn load(store: &Store) -> Result<Self, Error> {
        Ok(Self {
            horizons: store.horizons(true)?,
            spans: store.all_memberships()?,
        })
    }

    pub(crate) fn horizons(&self) -> &[Horizon] {
        &self.horizons
    }

    /// Some horizon runs on `day`.
    pub(crate) fn running(&self, day: NaiveDate) -> bool {
        self.horizons.iter().any(|h| h.runs(day))
    }

    fn runs(&self, horizon_id: &str, day: NaiveDate) -> bool {
        self.horizons
            .iter()
            .any(|h| h.id == horizon_id && h.runs(day))
    }

    /// The span counts on `day`: it covers the day and its horizon runs.
    pub(crate) fn counts(&self, m: &Membership, day: NaiveDate) -> bool {
        m.covers(day) && self.runs(&m.horizon_id, day)
    }

    /// The project is attached on `day` (through `horizon`, or any horizon).
    pub(crate) fn attached(&self, project: &str, horizon: Option<&str>, day: NaiveDate) -> bool {
        self.spans.iter().any(|m| {
            m.project_id == project
                && horizon.is_none_or(|h| m.horizon_id == h)
                && self.counts(m, day)
        })
    }

    /// Spans that count on some day of `from..=to`, in horizon and span
    /// order; of one horizon with `horizon`.
    pub(crate) fn spans_between(
        &self,
        horizon: Option<&str>,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Vec<&Membership> {
        self.spans
            .iter()
            .filter(|m| horizon.is_none_or(|h| m.horizon_id == h))
            .filter(|m| {
                let Some(h) = self.horizons.iter().find(|h| h.id == m.horizon_id) else {
                    return false;
                };
                let first = from.max(m.joined_on).max(h.start_day);
                let last = [Some(to), m.left_on, h.ended_on]
                    .into_iter()
                    .flatten()
                    .min()
                    .unwrap_or(to);
                first <= last
            })
            .collect()
    }

    pub(crate) fn horizon(&self, id: &str) -> Option<&Horizon> {
        self.horizons.iter().find(|h| h.id == id)
    }
}

/// The states of the day goals that colour each running day in `from..=to`
/// (a day some horizon runs), each with the attached project it counts for:
/// goals whose scope lay inside a project attached that day (through any
/// horizon; a project counts once), plus all-work day goals.
pub(crate) fn colouring_states(
    store: &Store,
    coverage: &Coverage,
    from: NaiveDate,
    to: NaiveDate,
    settle: Settle,
) -> Result<BTreeMap<NaiveDate, Vec<(Colouring, State)>>, Error> {
    let mut by_day: BTreeMap<NaiveDate, Vec<(Colouring, State)>> = BTreeMap::new();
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
        let mut projects = GoalProjects::new(settle);
        for (day, state) in crate::goals::day_states(store, &g, first, last)? {
            let Some(states) = by_day.get_mut(&day) else {
                continue;
            };
            // Each goal counts once a day, for every attached project it
            // includes (or for all work).
            let counted = match projects.on(store, &g, day)? {
                None => Some(None),
                Some(list) => {
                    let attached: Vec<String> = list
                        .into_iter()
                        .filter(|p| coverage.attached(p, None, day))
                        .collect();
                    (!attached.is_empty()).then_some(Some(attached))
                }
            };
            if let Some(owner) = counted {
                states.push((owner, state));
            }
        }
    }
    Ok(by_day)
}

/// The colour of each running day in `from..=to`: the worst state over the
/// day goals whose scope lies inside a project attached that day, plus
/// all-work day goals. Days without a scoring goal have no colour.
pub(crate) fn colours(
    store: &Store,
    coverage: &Coverage,
    from: NaiveDate,
    to: NaiveDate,
    settle: Settle,
) -> Result<BTreeMap<NaiveDate, (Option<Colour>, bool)>, Error> {
    Ok(colouring_states(store, coverage, from, to, settle)?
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
pub fn day_summary(
    store: &Store,
    day: NaiveDate,
    settle: Settle,
) -> Result<Option<DaySummary>, Error> {
    let coverage = Coverage::load(store)?;
    if coverage.horizons.is_empty() {
        return Ok(None);
    }
    summary(store, &coverage, day, settle).map(Some)
}

pub(crate) fn summary(
    store: &Store,
    coverage: &Coverage,
    day: NaiveDate,
    settle: Settle,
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
    let (colour, over) = colours(store, coverage, day, day, settle)?
        .remove(&day)
        .unwrap_or_default();
    Ok(DaySummary {
        horizons,
        colour,
        over,
        streak: streak(store, coverage, day, colour, settle)?,
    })
}

/// Closed days are read back from the day before `day` in chunks until a red
/// one or a day no horizon runs.
fn streak(
    store: &Store,
    coverage: &Coverage,
    day: NaiveDate,
    today: Option<Colour>,
    settle: Settle,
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
        let chunk = colours(store, coverage, from, to, settle)?;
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

pub fn status(store: &Store, today: NaiveDate, settle: Settle) -> Result<StatusParts, Error> {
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
        let summary = summary(store, &coverage, today, settle)?;
        Ok(StatusParts {
            horizons,
            next_checkpoint,
            checkpoints_due,
            summary,
        })
    })
}

/// The horizons, spans and reviews a write created, changed or removed.
#[derive(Default)]
pub struct Written {
    pub horizons: Vec<Horizon>,
    pub memberships: Vec<Membership>,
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
    /// A day ends the horizon there (closing its open spans); `null` reopens
    /// it.
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub ended_on: Option<Option<NaiveDate>>,
}

/// Closes the open spans of `h` on `day`; a span that would begin after it
/// never counted and is removed.
fn close_spans(
    tx: &WriteTx<'_>,
    h: &Horizon,
    day: NaiveDate,
    now: DateTime<Utc>,
    written: &mut Written,
) -> Result<(), Error> {
    for mut m in tx.memberships(&h.id, false)? {
        m.updated_at = now;
        if m.joined_on > day {
            m.deleted_at = Some(now);
            tx.put_membership(&mut m)?;
            written.removed.push(m.id);
        } else {
            m.left_on = Some(day);
            tx.put_membership(&mut m)?;
            written.memberships.push(m);
        }
    }
    Ok(())
}

pub fn edit(
    tx: &WriteTx<'_>,
    id: &str,
    changes: HorizonChanges,
    expected: Option<i64>,
    now: DateTime<Utc>,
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
    if let Some(start) = changes.start_day
        && start != h.start_day
    {
        // Spans that joined on Day 1 keep joining on Day 1.
        for mut m in tx.memberships(&h.id, true)? {
            if m.joined_on == h.start_day && m.left_on.is_none_or(|left| left >= start) {
                m.joined_on = start;
                m.updated_at = now;
                tx.put_membership(&mut m)?;
                written.memberships.push(m);
            }
        }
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
            close_spans(tx, &h, day, now, &mut written)?;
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
/// counts) and closes its open spans that day.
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
    close_spans(tx, &h, day, now, &mut written)?;
    tx.put_horizon(&mut h)?;
    written.horizons.insert(0, h);
    Ok(written)
}

/// Removes a horizon with its spans and checkpoint reviews. Sessions,
/// projects, tasks and goals are never touched; a successor a renewal
/// created stays.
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
    for mut m in tx.memberships(&h.id, true)? {
        m.updated_at = now;
        m.deleted_at = Some(now);
        tx.put_membership(&mut m)?;
        written.removed.push(m.id);
    }
    for mut r in tx.checkpoint_reviews(Some(&h.id))? {
        r.updated_at = now;
        r.deleted_at = Some(now);
        tx.put_checkpoint_review(&mut r)?;
        written.removed.push(r.id);
    }
    Ok(written)
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewMembership {
    pub horizon_id: String,
    pub project_id: String,
    pub kind: Kind,
    /// Defaults to today, or the horizon's Day 1 if later.
    #[serde(default)]
    pub joined_on: Option<NaiveDate>,
    #[serde(default)]
    pub position: Option<i64>,
}

pub fn join(
    tx: &WriteTx<'_>,
    new: NewMembership,
    now: DateTime<Utc>,
    today: NaiveDate,
    ids: &dyn IdGenerator,
) -> Result<Membership, Error> {
    let h = find(tx, &new.horizon_id)?;
    if h.ended_on.is_some() {
        return Err(Error::validation("horizon_id", "the horizon has ended"));
    }
    crate::projects::active(tx, &new.project_id)?;
    if tx.open_membership(&h.id, &new.project_id)?.is_some() {
        return Err(Error::validation(
            "project_id",
            "the project is already attached to this horizon",
        ));
    }
    let joined_on = new.joined_on.unwrap_or(today.max(h.start_day));
    if joined_on < h.start_day {
        return Err(Error::validation(
            "joined_on",
            "a project joins on or after the horizon's Day 1",
        ));
    }
    if tx
        .memberships(&h.id, true)?
        .iter()
        .any(|m| m.project_id == new.project_id && m.left_on.is_some_and(|l| l >= joined_on))
    {
        return Err(Error::validation(
            "joined_on",
            "the project's previous span covers that day",
        ));
    }
    let mut m = Membership {
        id: ids.new_id(),
        horizon_id: h.id.clone(),
        project_id: new.project_id,
        kind: new.kind,
        joined_on,
        left_on: None,
        position: match new.position {
            Some(p) => p,
            None => tx.next_membership_position(&h.id)?,
        },
        created_at: now,
        updated_at: now,
        deleted_at: None,
        version: 1,
    };
    tx.put_membership(&mut m)?;
    Ok(m)
}

/// A span by its `id`, or by `horizon_id` + `project_id` (the open span; for
/// an edit or removal the latest span when none is open).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemberTarget {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub horizon_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
}

fn span(store: &Store, target: &MemberTarget, open_only: bool) -> Result<Membership, Error> {
    let m = match (&target.id, &target.horizon_id, &target.project_id) {
        (Some(id), None, None) => store
            .membership(id)?
            .filter(|m| m.deleted_at.is_none())
            .ok_or_else(|| not_found("membership", id))?,
        (None, Some(horizon), Some(project)) => {
            let h = find(store, horizon)?;
            match store.open_membership(&h.id, project)? {
                Some(m) => m,
                None if !open_only => store
                    .memberships(&h.id, true)?
                    .into_iter()
                    .filter(|m| m.project_id == *project)
                    .max_by_key(|m| m.joined_on)
                    .ok_or_else(|| not_found("membership", project))?,
                None => return Err(not_found("membership", project)),
            }
        }
        _ => {
            return Err(Error::validation(
                "id",
                "give the span id, or horizon_id and project_id",
            ));
        }
    };
    if open_only && m.left_on.is_some() {
        return Err(Error::validation("id", "the project has left the horizon"));
    }
    Ok(m)
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MembershipChanges {
    #[serde(default)]
    pub kind: Option<Kind>,
    #[serde(default)]
    pub joined_on: Option<NaiveDate>,
    /// `null` attaches the project again (reopens the span).
    #[serde(default, deserialize_with = "crate::guard::nullable")]
    pub left_on: Option<Option<NaiveDate>>,
    #[serde(default)]
    pub position: Option<i64>,
}

pub fn edit_membership(
    tx: &WriteTx<'_>,
    target: &MemberTarget,
    changes: MembershipChanges,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<Membership, Error> {
    let mut m = span(tx, target, false)?;
    ensure_version("membership", &m.id, m.version, expected)?;
    if let Some(kind) = changes.kind {
        m.kind = kind;
    }
    if let Some(day) = changes.joined_on {
        m.joined_on = day;
    }
    if let Some(left) = changes.left_on {
        if left.is_none()
            && m.left_on.is_some()
            && tx.open_membership(&m.horizon_id, &m.project_id)?.is_some()
        {
            return Err(Error::validation(
                "left_on",
                "the project already has an open span in this horizon",
            ));
        }
        m.left_on = left;
    }
    if m.left_on.is_some_and(|left| left < m.joined_on) {
        return Err(Error::validation(
            "left_on",
            "a span leaves on or after the day it joined",
        ));
    }
    if let Some(position) = changes.position {
        m.position = position;
    }
    m.updated_at = now;
    tx.put_membership(&mut m)?;
    Ok(m)
}

/// Closes the open span: its last day is yesterday, so today no longer
/// counts. A span that has not begun before today is removed instead.
pub fn leave(
    tx: &WriteTx<'_>,
    target: &MemberTarget,
    expected: Option<i64>,
    now: DateTime<Utc>,
    today: NaiveDate,
) -> Result<Written, Error> {
    let mut m = span(tx, target, true)?;
    ensure_version("membership", &m.id, m.version, expected)?;
    m.updated_at = now;
    if m.joined_on >= today {
        m.deleted_at = Some(now);
        tx.put_membership(&mut m)?;
        return Ok(Written {
            removed: vec![m.id],
            ..Written::default()
        });
    }
    m.left_on = today.pred_opt();
    tx.put_membership(&mut m)?;
    Ok(Written {
        memberships: vec![m],
        ..Written::default()
    })
}

/// Deletes a span (soft delete): its days no longer count for the horizon.
/// Decisions reviews recorded on it stay as history.
pub fn remove_membership(
    tx: &WriteTx<'_>,
    target: &MemberTarget,
    expected: Option<i64>,
    now: DateTime<Utc>,
) -> Result<String, Error> {
    let mut m = span(tx, target, false)?;
    ensure_version("membership", &m.id, m.version, expected)?;
    m.updated_at = now;
    m.deleted_at = Some(now);
    tx.put_membership(&mut m)?;
    Ok(m.id)
}
